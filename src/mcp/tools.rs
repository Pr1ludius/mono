//! Round 17 — the tools Mono offers AI assistants over MCP (see `mcp/mod.rs`).
//!
//! Pure logic over the calendar, tested below. A call is first *planned* against the data as
//! it is: the arguments are read, ids looked up, read-only calendars refused. Only a plan that
//! changes something is then applied, by the running app, as one undo step
//! (`mcp/bridge.rs`). A refused call changes nothing, so a mistaken call never leaves half an
//! edit behind.
//!
//! Times are wall-clock times in Mono's time zone, written ISO 8601 without an offset
//! ("2026-11-21T14:30"); a time with an offset ("…+01:00", "…Z") is moved onto Mono's clock.
//! All-day events use dates, and their `end` is the last day (not the day after).
//! The answers are JSON for the assistant to read; the words in them are English, the names
//! (calendars, events) are the user's own.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde_json::{json, Map, Value};

use crate::cal::{self, Occ};
use crate::freetime;
use crate::model::{Calendar, Data, Event, Id, Lang, Priority, Repeat, Task, MAX_REMINDERS};

/// What a call needs to know besides the data.
pub struct Ctx {
    /// Wall-clock time now, on Mono's clock.
    pub now: NaiveDateTime,
    pub lang: Lang,
    /// Where new events go when no calendar is named (`App::default_calendar`).
    pub default_cal: Id,
    /// The time zone's IANA name for the answers ("Europe/Berlin"); empty if unknown.
    pub zone: String,
    /// A UTC time on Mono's clock (`platform::utc_to_clock`), for times given with an offset.
    pub from_utc: fn(NaiveDateTime) -> NaiveDateTime,
}

/// What a call does.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// Nothing changes: this is the answer.
    Answer(Value),
    /// Add this event (its id is handed out when applied).
    AddEvent(Event),
    /// Replace the event that has this event's id.
    PutEvent(Event),
    /// One occurrence of a series becomes an event of its own (the series skips that day).
    Detach { series: Id, date: NaiveDate, event: Event },
    /// Into "Recently deleted" (kept 30 days).
    DeleteEvent(Id),
    /// One occurrence of a series is skipped from now on.
    DeleteOccurrence(Id, NaiveDate),
    AddTask(Task),
    CompleteTask(Id),
}

/// What an applied plan did (for the toast and the answer).
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub change: Change,
    pub id: Id,
    pub title: String,
    /// The event's calendar (shown if it was hidden), 0 for tasks.
    pub calendar: Id,
    /// The occurrence that was changed or deleted (series), or the new event's first day.
    pub date: Option<NaiveDate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Changed,
    Deleted,
    TaskAdded,
    TaskDone,
}

/// The longest timed event (31 days) and the longest all-day one (a year), and the widest
/// range one list may cover.
const MAX_TIMED_MIN: i64 = 31 * 24 * 60;
const MAX_ALL_DAY: i64 = 366;
const MAX_RANGE_DAYS: i64 = 470;
/// A reminder at most four weeks before.
const MAX_REMINDER_MIN: i64 = 4 * 7 * 24 * 60;
/// Text is cut at these lengths (a pasted page isn't a title).
const MAX_TITLE: usize = 300;
const MAX_PLACE: usize = 500;
const MAX_NOTES: usize = 10_000;
/// Notes in lists are cut here (get_event gives them whole).
const LIST_NOTES: usize = 300;

// ---------------------------------------------------------------------------------------------
// The tool list

const TIME: &str = "Local time on Mono's clock, ISO 8601 without an offset: 2026-11-21T14:30. A date alone (2026-11-21) is a whole day.";
const DATE: &str = "A date: 2026-11-21.";
const CAL: &str = "Calendar name or id (from list_calendars).";

/// The task tools, offered only while the to-do list is on.
const TASK_TOOLS: [&str; 3] = ["list_tasks", "create_task", "complete_task"];

/// Tools that change the calendar.
pub fn writes(name: &str) -> bool {
    matches!(name, "create_event" | "update_event" | "delete_event" | "create_from_template" | "create_task" | "complete_task")
}

/// Is `name` one of the tools (the task tools only while `tasks` is on)?
pub fn known(name: &str, tasks: bool) -> bool {
    list(tasks).iter().any(|t| t["name"] == name)
}

/// Does `name` belong to the to-do list?
pub fn is_task_tool(name: &str) -> bool {
    TASK_TOOLS.contains(&name)
}

fn tool(name: &str, title: &str, desc: &str, props: Value, required: &[&str], read_only: bool, destructive: bool) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": desc,
        "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
        "annotations": {
            "title": title,
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
            "idempotentHint": read_only,
            "openWorldHint": false,
        },
    })
}

fn repeat_schema() -> Value {
    json!({ "type": "string", "enum": ["none", "daily", "weekdays", "weekly", "biweekly", "monthly", "yearly"], "description": "How the event repeats." })
}

fn priority_schema() -> Value {
    json!({ "type": "string", "enum": ["none", "low", "medium", "high"] })
}

/// The event fields create_event and update_event share.
fn event_props(update: bool) -> Map<String, Value> {
    let mut p = Map::new();
    p.insert("title".into(), json!({ "type": "string" }));
    p.insert("start".into(), json!({ "type": "string", "description": TIME }));
    p.insert("end".into(), json!({ "type": "string", "description": "Local end time (exclusive), or for all-day events the last day. Leave out to use duration_minutes or the usual length." }));
    p.insert("duration_minutes".into(), json!({ "type": "integer", "minimum": 1, "description": "Length instead of an end." }));
    p.insert("all_day".into(), json!({ "type": "boolean", "description": "Default: true when start is a date alone." }));
    p.insert("calendar".into(), json!({ "type": "string", "description": format!("{CAL} Default: the user's default calendar.") }));
    p.insert("location".into(), json!({ "type": "string" }));
    p.insert("notes".into(), json!({ "type": "string" }));
    p.insert(
        "reminders".into(),
        json!({ "type": "array", "items": { "type": "integer", "minimum": 0 }, "maxItems": MAX_REMINDERS, "description": "Minutes before the start, e.g. [10] or [1440, 30]; [] for none. Default: the calendar's usual reminder." }),
    );
    p.insert("repeat".into(), repeat_schema());
    p.insert("repeat_until".into(), json!({ "type": "string", "description": if update { "Last date a repeating event may happen on; an empty string repeats forever." } else { "Last date a repeating event may happen on." } }));
    p.insert("priority".into(), priority_schema());
    p
}

/// Every tool, as `tools/list` shows it (the task tools only while `tasks` is on). Always in
/// the same order, so clients can cache the list.
pub fn list(tasks: bool) -> Vec<Value> {
    let range_from = json!({ "type": "string", "description": "Start of the range: a date or a local time. Default: today." });
    let range_to = json!({ "type": "string", "description": "End of the range; a date counts as the whole day. Default: a week after from." });
    let mut upd = event_props(true);
    upd.insert("id".into(), json!({ "type": "integer", "description": "The event's id." }));
    upd.insert("date".into(), json!({ "type": "string", "description": "For a repeating event: the date of the one occurrence to change (it becomes an event of its own). Leave out to change the whole series; start and end then set the time of day and length, and the series keeps its days." }));
    let mut v = vec![
        tool(
            "list_calendars",
            "List calendars",
            "The user's calendars in Mono: id, name, whether events can be added or changed in it (subscriptions, public holidays and calendars shared read-only can't), whether it is hidden, and which one new events go into. Also the time zone and the time now.",
            json!({}),
            &[],
            true,
            false,
        ),
        tool(
            "list_events",
            "List events",
            "Events in a time range, repeating events expanded into their occurrences, sorted by start. Each has an id and the date of its occurrence (use both to change or delete one occurrence). Hidden calendars are included and marked.",
            json!({
                "from": range_from,
                "to": range_to,
                "calendar": { "type": "string", "description": format!("Only this calendar. {CAL}") },
                "query": { "type": "string", "description": "Only events whose title, location or notes contain this text." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 500, "description": "At most this many (default 100)." },
            }),
            &[],
            true,
            false,
        ),
        tool(
            "search_events",
            "Search events",
            "Find events by words in their title, location or notes, from three months back to a year ahead (or the range given). Repeating events show their next few occurrences.",
            json!({
                "query": { "type": "string" },
                "from": { "type": "string", "description": "Default: 90 days ago." },
                "to": { "type": "string", "description": "Default: a year from today." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Default 50." },
            }),
            &["query"],
            true,
            false,
        ),
        tool(
            "get_event",
            "Get event",
            "Everything about one event: times, calendar, location, full notes, reminders, how it repeats.",
            json!({
                "id": { "type": "integer" },
                "date": { "type": "string", "description": "For a repeating event: the occurrence to show." },
            }),
            &["id"],
            true,
            false,
        ),
        tool(
            "create_event",
            "Create event",
            "Add an event to Mono. It appears at once and the user can undo it. Give start and either end or duration_minutes (default: the user's usual length); for an all-day event give dates.",
            Value::Object(event_props(false)),
            &["title", "start"],
            false,
            false,
        ),
        tool(
            "update_event",
            "Update event",
            "Change an event: only the fields given change. For one occurrence of a repeating event pass its date.",
            Value::Object(upd),
            &["id"],
            false,
            false,
        ),
        tool(
            "delete_event",
            "Delete event",
            "Delete an event (it stays in Mono's Recently deleted for 30 days, and the user can undo it). For a repeating event pass date to delete only that occurrence; without it the whole series goes.",
            json!({
                "id": { "type": "integer" },
                "date": { "type": "string", "description": "For a repeating event: only this occurrence." },
            }),
            &["id"],
            false,
            true,
        ),
        tool(
            "find_free_time",
            "Find free time",
            "Open stretches in the working hours where something of a given length fits, with a suggested start in each. Defaults: the rest of this week and the user's own working hours, weekends and buffer from Mono's Find free time.",
            json!({
                "minutes": { "type": "integer", "minimum": freetime::MIN_LEN, "maximum": freetime::MAX_LEN, "description": "How long the free time must be." },
                "from": { "type": "string", "description": DATE },
                "to": { "type": "string", "description": "The last day to look at (a date)." },
                "day_start": { "type": "string", "description": "Working hours start, HH:MM." },
                "day_end": { "type": "string", "description": "Working hours end, HH:MM (24:00 allowed)." },
                "weekends": { "type": "boolean", "description": "Look on Saturdays and Sundays too." },
                "buffer_minutes": { "type": "integer", "minimum": 0, "maximum": 60, "description": "Keep this much free before and after every event." },
                "calendars": { "type": "array", "items": { "type": "string" }, "description": "Calendars whose events count as busy (names or ids). Default: the ones shown in Mono." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Default 20." },
            }),
            &["minutes"],
            true,
            false,
        ),
        tool(
            "today_summary",
            "Today's summary",
            "What is still ahead today, as in Mono's morning summary (in the evening, when today is done: tomorrow), with a one-line summary in the user's language.",
            json!({}),
            &[],
            true,
            false,
        ),
        tool(
            "list_templates",
            "List templates",
            "The user's event templates (things put in the calendar again and again): name, title, length, usual start time, calendar.",
            json!({}),
            &[],
            true,
            false,
        ),
        tool(
            "create_from_template",
            "Create event from template",
            "Add an event made from one of the user's templates (list_templates). Without start it begins at the template's own time, else today at the next half hour, on another day at 9:00.",
            json!({
                "template": { "type": "string", "description": "Template name or id." },
                "date": { "type": "string", "description": "The day. Default: today." },
                "start": { "type": "string", "description": "Start time, HH:MM or a local time." },
                "calendar": { "type": "string", "description": format!("{CAL} Default: the template's calendar.") },
            }),
            &["template"],
            false,
            false,
        ),
    ];
    if tasks {
        v.push(tool(
            "list_tasks",
            "List tasks",
            "The user's to-do list: open tasks with their due date, priority and estimated length.",
            json!({
                "include_done": { "type": "boolean", "description": "Also the completed ones (default false)." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 500, "description": "Default 100." },
            }),
            &[],
            true,
            false,
        ));
        v.push(tool(
            "create_task",
            "Create task",
            "Add a task to the user's to-do list.",
            json!({
                "title": { "type": "string" },
                "due": { "type": "string", "description": DATE },
                "notes": { "type": "string" },
                "minutes": { "type": "integer", "minimum": 5, "maximum": 1440, "description": "Estimated length (default 60)." },
                "priority": priority_schema(),
            }),
            &["title"],
            false,
            false,
        ));
        v.push(tool(
            "complete_task",
            "Complete task",
            "Mark a task as done.",
            json!({ "id": { "type": "integer" } }),
            &["id"],
            false,
            false,
        ));
    }
    v
}

// ---------------------------------------------------------------------------------------------
// Reading arguments

fn arg<'a>(a: &'a Value, k: &str) -> Option<&'a Value> {
    a.get(k).filter(|v| !v.is_null())
}

fn opt_str(a: &Value, k: &str) -> Result<Option<String>, String> {
    match arg(a, k) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(Value::Number(n)) => Ok(Some(n.to_string())),
        Some(_) => Err(format!("{k} must be text.")),
    }
}

fn need_str(a: &Value, k: &str) -> Result<String, String> {
    opt_str(a, k)?.ok_or_else(|| format!("{k} is required."))
}

fn opt_bool(a: &Value, k: &str) -> Result<Option<bool>, String> {
    match arg(a, k) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(Value::String(s)) if s == "true" || s == "false" => Ok(Some(s == "true")),
        Some(_) => Err(format!("{k} must be true or false.")),
    }
}

/// A whole number (a number written as text is fine too: "30").
fn opt_int(a: &Value, k: &str) -> Result<Option<i64>, String> {
    match arg(a, k) {
        None => Ok(None),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)).map(Some).ok_or_else(|| format!("{k} must be a whole number.")),
        Some(Value::String(s)) => s.trim().parse().map(Some).map_err(|_| format!("{k} must be a whole number.")),
        Some(_) => Err(format!("{k} must be a whole number.")),
    }
}

fn need_id(a: &Value, k: &str) -> Result<Id, String> {
    match opt_int(a, k)? {
        Some(n) if n > 0 => Ok(n as Id),
        Some(_) => Err(format!("{k} must be a positive id.")),
        None => Err(format!("{k} is required.")),
    }
}

fn cut(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect()
    }
}

/// A time as an assistant may write it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Date(NaiveDate),
    At(NaiveDateTime),
}

impl When {
    fn date(self) -> NaiveDate {
        match self {
            When::Date(d) => d,
            When::At(t) => t.date(),
        }
    }
}

/// To the minute: Mono's times have no seconds.
fn minute(t: NaiveDateTime) -> NaiveDateTime {
    t.with_second(0).and_then(|t| t.with_nanosecond(0)).unwrap_or(t)
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn parse_when(raw: &str, ctx: &Ctx) -> Result<When, String> {
    let s = raw.trim();
    if let Some(d) = parse_date(s) {
        return Ok(When::Date(d));
    }
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return Ok(When::At(minute((ctx.from_utc)(t.naive_utc()))));
    }
    for f in ["%Y-%m-%dT%H:%M%:z", "%Y-%m-%dT%H:%M%z", "%Y-%m-%d %H:%M%:z", "%Y-%m-%d %H:%M:%S%:z"] {
        if let Ok(t) = chrono::DateTime::parse_from_str(s, f) {
            return Ok(When::At(minute((ctx.from_utc)(t.naive_utc()))));
        }
    }
    let (body, utc) = match s.strip_suffix(['Z', 'z']) {
        Some(b) => (b, true),
        None => (s, false),
    };
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = NaiveDateTime::parse_from_str(body, f) {
            return Ok(When::At(minute(if utc { (ctx.from_utc)(t) } else { t })));
        }
    }
    Err(format!("“{raw}” isn't a time Mono can read. Use a local time like {} or a date like {}.", hm(ctx.now), ymd(ctx.now.date())))
}

/// "14:30" / "9:05" / "24:00" → minutes after midnight.
fn parse_hm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (m < 60 && (h < 24 || (h == 24 && m == 0))).then_some(h * 60 + m)
}

fn parse_repeat(s: &str) -> Result<Repeat, String> {
    Ok(match s.trim().to_lowercase().as_str() {
        "" | "none" | "never" | "no" => Repeat::None,
        "daily" | "day" | "every day" => Repeat::Daily,
        "weekdays" | "weekday" | "workdays" => Repeat::Weekdays,
        "weekly" | "week" | "every week" => Repeat::Weekly,
        "biweekly" | "fortnightly" | "every 2 weeks" | "every two weeks" => Repeat::Biweekly,
        "monthly" | "month" | "every month" => Repeat::Monthly,
        "yearly" | "annually" | "year" | "every year" => Repeat::Yearly,
        _ => return Err(format!("repeat “{s}” isn't one of none, daily, weekdays, weekly, biweekly, monthly, yearly.")),
    })
}

fn repeat_key(r: Repeat) -> &'static str {
    match r {
        Repeat::None => "none",
        Repeat::Daily => "daily",
        Repeat::Weekdays => "weekdays",
        Repeat::Weekly => "weekly",
        Repeat::Biweekly => "biweekly",
        Repeat::Monthly => "monthly",
        Repeat::Yearly => "yearly",
    }
}

fn parse_priority(s: &str) -> Result<Priority, String> {
    Ok(match s.trim().to_lowercase().as_str() {
        "" | "none" => Priority::None,
        "low" => Priority::Low,
        "medium" | "normal" => Priority::Medium,
        "high" | "urgent" => Priority::High,
        _ => return Err(format!("priority “{s}” isn't one of none, low, medium, high.")),
    })
}

fn priority_key(p: Priority) -> &'static str {
    match p {
        Priority::None => "none",
        Priority::Low => "low",
        Priority::Medium => "medium",
        Priority::High => "high",
    }
}

fn parse_reminders(v: &Value) -> Result<Vec<u32>, String> {
    let Some(list) = v.as_array() else { return Err("reminders must be a list of minutes, e.g. [10].".into()) };
    let mut out = vec![];
    for x in list {
        let m = x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())).ok_or("reminders must be whole minutes, e.g. [10, 60].")?;
        if !(0..=MAX_REMINDER_MIN).contains(&m) {
            return Err(format!("A reminder can be at most {MAX_REMINDER_MIN} minutes (four weeks) before."));
        }
        out.push(m as u32);
    }
    out.sort_unstable();
    out.dedup();
    if out.len() > MAX_REMINDERS {
        return Err(format!("At most {MAX_REMINDERS} reminders per event."));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Writing answers

fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn hm(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M").to_string()
}

fn clock(mins: u32) -> String {
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

/// The time zone and the time now, at the head of the answers that list things.
fn head(ctx: &Ctx) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("now".into(), json!(hm(ctx.now)));
    if !ctx.zone.is_empty() {
        m.insert("time_zone".into(), json!(ctx.zone));
    }
    m
}

fn cal_name(d: &Data, lang: Lang, id: Id) -> String {
    crate::i18n::cal_name(lang, d, id)
}

/// Why a calendar can't be changed, or None if it can.
fn read_only_why(c: &Calendar) -> Option<&'static str> {
    if crate::holiday_cal::is_holidays(c) {
        Some("public holidays, kept up to date by Mono")
    } else if c.is_subscribed() {
        Some("it follows a subscribed link")
    } else if c.read_only {
        Some("it was shared with the user read-only")
    } else {
        None
    }
}

fn cal_kind(c: &Calendar) -> &'static str {
    if crate::holiday_cal::is_holidays(c) {
        "holidays"
    } else if c.is_subscribed() {
        "subscribed"
    } else if c.other || c.read_only {
        "shared"
    } else {
        "own"
    }
}

fn writable_names(d: &Data, lang: Lang) -> String {
    d.calendars.iter().filter(|c| read_only_why(c).is_none()).map(|c| format!("“{}”", crate::i18n::calendar_name(lang, c))).collect::<Vec<_>>().join(", ")
}

/// Events can go into calendar `id` (it exists and is the user's to change).
fn check_writable(d: &Data, lang: Lang, id: Id) -> Result<(), String> {
    let Some(c) = d.calendar(id) else { return Err(format!("There is no calendar with id {id}.")) };
    match read_only_why(c) {
        None => Ok(()),
        Some(why) => Err(format!(
            "“{}” is read-only ({why}): its events can't be added, changed or deleted in Mono. Calendars that can: {}.",
            crate::i18n::calendar_name(lang, c),
            writable_names(d, lang)
        )),
    }
}

/// A calendar by id or name (exact, else the only one that starts with it or contains it).
fn find_cal(d: &Data, lang: Lang, v: &Value) -> Result<Id, String> {
    let raw = match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.trim().to_string(),
        _ => return Err("calendar must be a name or an id.".into()),
    };
    if let Ok(id) = raw.parse::<Id>() {
        if d.calendar(id).is_some() {
            return Ok(id);
        }
    }
    let want = raw.to_lowercase();
    let named: Vec<(Id, String)> = d.calendars.iter().map(|c| (c.id, crate::i18n::calendar_name(lang, c).to_lowercase())).collect();
    if let Some((id, _)) = named.iter().find(|(_, n)| *n == want) {
        return Ok(*id);
    }
    let tests: [fn(&str, &str) -> bool; 2] = [|n, w| n.starts_with(w), |n, w| n.contains(w)];
    for test in tests {
        let hits: Vec<Id> = named.iter().filter(|(_, n)| !want.is_empty() && test(n, &want)).map(|(id, _)| *id).collect();
        if hits.len() == 1 {
            return Ok(hits[0]);
        }
    }
    let all = d.calendars.iter().map(|c| format!("“{}” ({})", crate::i18n::calendar_name(lang, c), c.id)).collect::<Vec<_>>().join(", ");
    Err(format!("No calendar “{raw}”. The calendars are: {all}."))
}

/// The occurrence of `e` on `date` (a repeating event), or its own times.
fn occ_of(e: &Event, date: Option<NaiveDate>) -> Occ {
    if let Some(day) = date.filter(|_| e.is_recurring()) {
        if let Some(o) = cal::occurrences_of(e, day, day + Duration::days(1)).into_iter().find(|o| o.date == day) {
            return o;
        }
    }
    Occ { id: e.id, start: e.start, end: e.start + e.duration(), date: e.start.date(), all_day: e.all_day, recurring: e.is_recurring() }
}

/// The last day of an all-day stretch [start, end).
fn last_day(start: NaiveDateTime, end: NaiveDateTime) -> NaiveDate {
    if end > start {
        (end - Duration::minutes(1)).date()
    } else {
        start.date()
    }
}

/// One event (or one occurrence of it) for an answer. `full`: the notes whole, and the
/// reminders and the end of the series.
fn event_json(d: &Data, lang: Lang, e: &Event, o: &Occ, full: bool) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(e.id));
    m.insert("title".into(), json!(e.title));
    if o.all_day {
        m.insert("start".into(), json!(ymd(o.start.date())));
        m.insert("end".into(), json!(ymd(last_day(o.start, o.end))));
        m.insert("all_day".into(), json!(true));
    } else {
        m.insert("start".into(), json!(hm(o.start)));
        m.insert("end".into(), json!(hm(o.end)));
    }
    m.insert("calendar".into(), json!(cal_name(d, lang, e.calendar)));
    m.insert("calendar_id".into(), json!(e.calendar));
    if e.is_recurring() {
        m.insert("date".into(), json!(ymd(o.date)));
        m.insert("repeat".into(), json!(repeat_key(e.repeat)));
        if let Some(u) = e.repeat_until {
            m.insert("repeat_until".into(), json!(ymd(u)));
        }
    }
    if !e.location.trim().is_empty() {
        m.insert("location".into(), json!(e.location));
    }
    if !e.notes.trim().is_empty() {
        let n = if full || e.notes.chars().count() <= LIST_NOTES { e.notes.clone() } else { format!("{}…", e.notes.chars().take(LIST_NOTES).collect::<String>()) };
        m.insert("notes".into(), json!(n));
    }
    if e.priority != Priority::None {
        m.insert("priority".into(), json!(priority_key(e.priority)));
    }
    if d.calendar(e.calendar).is_some_and(|c| read_only_why(c).is_some()) {
        m.insert("read_only".into(), json!(true));
    }
    if d.is_hidden(e.calendar) {
        m.insert("hidden".into(), json!(true));
    }
    if full {
        m.insert("reminders".into(), json!(e.reminders()));
        if let Some(t) = e.task {
            m.insert("task_id".into(), json!(t));
        }
        if e.is_recurring() {
            m.insert("first".into(), json!(if e.all_day { ymd(e.start.date()) } else { hm(e.start) }));
            if !e.exdates.is_empty() {
                m.insert("skipped_dates".into(), json!(e.exdates.iter().map(|x| ymd(*x)).collect::<Vec<_>>()));
            }
        }
    }
    Value::Object(m)
}

fn no_event(id: Id) -> String {
    format!("There is no event with id {id} (it may have been deleted). Find events with list_events or search_events.")
}

/// Does `e` happen on `date`? Else say when it does.
fn check_occurrence(e: &Event, date: NaiveDate) -> Result<(), String> {
    if cal::occurrences_of(e, date, date + Duration::days(1)).iter().any(|o| o.date == date) {
        return Ok(());
    }
    let near: Vec<String> = cal::occurrences_of(e, date - Duration::days(30), date + Duration::days(60)).iter().take(5).map(|o| ymd(o.date)).collect();
    Err(if near.is_empty() {
        format!("“{}” doesn't happen on {}.", e.title, ymd(date))
    } else {
        format!("“{}” doesn't happen on {}. Its occurrences around then: {}.", e.title, ymd(date), near.join(", "))
    })
}

// ---------------------------------------------------------------------------------------------
// Planning a call

/// Plan the call `name(args)` against the data as it is.
pub fn plan(d: &Data, ctx: &Ctx, name: &str, args: &Value) -> Result<Plan, String> {
    let empty = json!({});
    let a = if args.is_object() { args } else { &empty };
    if is_task_tool(name) && !d.settings.tasks_enabled {
        return Err("The to-do list is off in Mono. The user can turn it on in Mono → Settings → General → To-do list.".into());
    }
    match name {
        "list_calendars" => Ok(Plan::Answer(list_calendars(d, ctx))),
        "list_events" => list_events(d, ctx, a).map(Plan::Answer),
        "search_events" => search_events(d, ctx, a).map(Plan::Answer),
        "get_event" => get_event(d, ctx, a).map(Plan::Answer),
        "create_event" => plan_create(d, ctx, a),
        "update_event" => plan_update(d, ctx, a),
        "delete_event" => plan_delete(d, ctx, a),
        "find_free_time" => find_free_time(d, ctx, a).map(Plan::Answer),
        "today_summary" => Ok(Plan::Answer(today_summary(d, ctx))),
        "list_templates" => Ok(Plan::Answer(list_templates(d, ctx))),
        "create_from_template" => plan_from_template(d, ctx, a),
        "list_tasks" => list_tasks(d, ctx, a).map(Plan::Answer),
        "create_task" => plan_task(ctx, a),
        "complete_task" => {
            let id = need_id(a, "id")?;
            let t = d.task(id).ok_or_else(|| format!("There is no task with id {id}. See list_tasks."))?;
            if t.done {
                Ok(Plan::Answer(json!({ "id": id, "title": t.title, "done": true, "note": "It was already done." })))
            } else {
                Ok(Plan::CompleteTask(id))
            }
        }
        _ => Err(format!("Mono has no tool “{name}”.")),
    }
}

fn list_calendars(d: &Data, ctx: &Ctx) -> Value {
    let cals: Vec<Value> = d
        .calendars
        .iter()
        .map(|c| {
            let mut m = Map::new();
            m.insert("id".into(), json!(c.id));
            m.insert("name".into(), json!(crate::i18n::calendar_name(ctx.lang, c)));
            m.insert("type".into(), json!(cal_kind(c)));
            m.insert("writable".into(), json!(read_only_why(c).is_none()));
            if d.is_hidden(c.id) {
                m.insert("hidden".into(), json!(true));
            }
            if c.id == ctx.default_cal {
                m.insert("default".into(), json!(true));
            }
            if !c.description.trim().is_empty() {
                m.insert("description".into(), json!(c.description));
            }
            Value::Object(m)
        })
        .collect();
    let mut m = head(ctx);
    m.insert("calendars".into(), json!(cals));
    m.insert("to_do_list".into(), json!(d.settings.tasks_enabled));
    Value::Object(m)
}

/// [from, to) of a list; dates count as whole days.
fn range(a: &Value, ctx: &Ctx, back: i64, ahead: i64) -> Result<(NaiveDateTime, NaiveDateTime), String> {
    let today = ctx.now.date();
    let from = match opt_str(a, "from")? {
        Some(s) => match parse_when(&s, ctx)? {
            When::Date(x) => cal::midnight(x),
            When::At(t) => t,
        },
        None => cal::midnight(today - Duration::days(back)),
    };
    let to = match opt_str(a, "to")? {
        Some(s) => match parse_when(&s, ctx)? {
            When::Date(x) => cal::midnight(x + Duration::days(1)),
            When::At(t) => t,
        },
        None if opt_str(a, "from")?.is_some() || back == 0 => cal::midnight(from.date() + Duration::days(ahead.max(1))),
        None => cal::midnight(today + Duration::days(ahead)),
    };
    if to <= from {
        return Err("to must be after from.".into());
    }
    if to - from > Duration::days(MAX_RANGE_DAYS) {
        return Err(format!("A range can cover at most {MAX_RANGE_DAYS} days."));
    }
    Ok((from, to))
}

/// Does `e` mention `q` (lower case) in its title, location or notes?
fn mentions(e: &Event, q: &str) -> bool {
    [&e.title, &e.location, &e.notes].iter().any(|s| s.to_lowercase().contains(q))
}

/// Every occurrence overlapping [from, to) of the events `keep` accepts, sorted.
fn occs_in<'a>(d: &'a Data, from: NaiveDateTime, to: NaiveDateTime, keep: impl Fn(&Event) -> bool) -> Vec<(Occ, &'a Event)> {
    let mut v = cal::occurrences_where(d, from.date(), to.date() + Duration::days(1), keep);
    v.retain(|(o, _)| o.end.max(o.start + Duration::minutes(1)) > from && o.start < to);
    v
}

fn list_events(d: &Data, ctx: &Ctx, a: &Value) -> Result<Value, String> {
    let (from, to) = range(a, ctx, 0, 7)?;
    let cal = arg(a, "calendar").map(|v| find_cal(d, ctx.lang, v)).transpose()?;
    let q = opt_str(a, "query")?.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let limit = opt_int(a, "limit")?.unwrap_or(100).clamp(1, 500) as usize;
    let all = occs_in(d, from, to, |e| cal.is_none_or(|c| e.calendar == c) && q.as_deref().is_none_or(|q| mentions(e, q)));
    let truncated = all.len() > limit;
    let events: Vec<Value> = all.iter().take(limit).map(|(o, e)| event_json(d, ctx.lang, e, o, false)).collect();
    let mut m = head(ctx);
    m.insert("from".into(), json!(hm(from)));
    m.insert("to".into(), json!(hm(to)));
    m.insert("count".into(), json!(all.len()));
    m.insert("events".into(), json!(events));
    if truncated {
        m.insert("truncated".into(), json!(true));
        m.insert("note".into(), json!(format!("Only the first {limit} are listed: narrow the range or raise limit.")));
    }
    Ok(Value::Object(m))
}

fn search_events(d: &Data, ctx: &Ctx, a: &Value) -> Result<Value, String> {
    let q = need_str(a, "query")?.trim().to_lowercase();
    if q.is_empty() {
        return Err("query is empty.".into());
    }
    let (from, to) = range(a, ctx, 90, 365)?;
    let limit = opt_int(a, "limit")?.unwrap_or(50).clamp(1, 200) as usize;
    let mut found: Vec<(Occ, &Event)> = vec![];
    let mut per_event: std::collections::HashMap<Id, Vec<(Occ, &Event)>> = Default::default();
    for (o, e) in occs_in(d, from, to, |e| mentions(e, &q)) {
        per_event.entry(e.id).or_default().push((o, e));
    }
    for (_, occs) in per_event {
        let recurring = occs.first().is_some_and(|(_, e)| e.is_recurring());
        if recurring {
            // A weekly lecture is three upcoming dates, not fifty: the next ones, else the last.
            let upcoming: Vec<_> = occs.iter().filter(|(o, _)| o.end > ctx.now).take(3).cloned().collect();
            if upcoming.is_empty() {
                found.extend(occs.last().cloned());
            } else {
                found.extend(upcoming);
            }
        } else {
            found.extend(occs);
        }
    }
    // Soonest upcoming first, then the most recent past ones.
    found.sort_by_key(|(o, e)| {
        let (later, mins) = if o.end > ctx.now { (0, (o.start - ctx.now).num_minutes()) } else { (1, (ctx.now - o.start).num_minutes()) };
        (later, mins, e.id, o.date)
    });
    let truncated = found.len() > limit;
    let events: Vec<Value> = found.iter().take(limit).map(|(o, e)| event_json(d, ctx.lang, e, o, false)).collect();
    let mut m = head(ctx);
    m.insert("from".into(), json!(hm(from)));
    m.insert("to".into(), json!(hm(to)));
    m.insert("events".into(), json!(events));
    if truncated {
        m.insert("truncated".into(), json!(true));
    }
    if events_empty(&m) {
        m.insert("note".into(), json!(format!("Nothing mentions “{q}” between {} and {}.", ymd(from.date()), ymd(to.date()))));
    }
    Ok(Value::Object(m))
}

fn events_empty(m: &Map<String, Value>) -> bool {
    m.get("events").and_then(|e| e.as_array()).is_none_or(|a| a.is_empty())
}

fn get_event(d: &Data, ctx: &Ctx, a: &Value) -> Result<Value, String> {
    let id = need_id(a, "id")?;
    let e = d.event(id).ok_or_else(|| no_event(id))?;
    let date = opt_str(a, "date")?.map(|s| parse_date(&s).ok_or("date must be a date like 2026-11-21.")).transpose()?;
    if let Some(day) = date.filter(|_| e.is_recurring()) {
        check_occurrence(e, day)?;
    }
    let mut m = head(ctx);
    m.insert("event".into(), event_json(d, ctx.lang, e, &occ_of(e, date), true));
    Ok(Value::Object(m))
}

/// [start, end) of an event from what was given.
fn times(start: When, end: Option<When>, minutes: Option<i64>, all_day: bool, default_minutes: u32) -> Result<(NaiveDateTime, NaiveDateTime), String> {
    if all_day {
        let first = start.date();
        let last = match (end, minutes) {
            // A midnight end after the first day is the exclusive end ("…-24T00:00" = up to the 23rd).
            (Some(When::At(t)), _) if t.time() == NaiveTime::MIN && t.date() > first => t.date() - Duration::days(1),
            (Some(e), _) => e.date(),
            (None, Some(m)) => first + Duration::days((m.max(1) + 1439) / 1440 - 1),
            (None, None) => first,
        };
        if last < first {
            return Err("end is before start.".into());
        }
        if (last - first).num_days() >= MAX_ALL_DAY {
            return Err("An all-day event can last at most a year.".into());
        }
        return Ok((cal::midnight(first), cal::midnight(last + Duration::days(1))));
    }
    let s = match start {
        When::At(t) => t,
        When::Date(_) => return Err("start needs a time of day unless the event is all-day (e.g. 2026-11-21T14:30).".into()),
    };
    let e = match (end, minutes) {
        (Some(When::At(t)), _) => t,
        (Some(When::Date(_)), _) => return Err("end needs a time of day too (e.g. 2026-11-21T15:30), or give duration_minutes.".into()),
        (None, Some(m)) if m < 1 => return Err("duration_minutes must be at least 1.".into()),
        (None, Some(m)) => s + Duration::minutes(m.min(MAX_TIMED_MIN + 1)),
        (None, None) => s + Duration::minutes(default_minutes.clamp(5, 24 * 60) as i64),
    };
    if e <= s {
        return Err("end must be after start.".into());
    }
    if (e - s).num_minutes() > MAX_TIMED_MIN {
        return Err("An event can last at most 31 days (or make it all-day).".into());
    }
    Ok((s, e))
}

fn plan_create(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let title = cut(&need_str(a, "title")?, MAX_TITLE);
    if title.is_empty() {
        return Err("title is empty.".into());
    }
    let start = parse_when(&need_str(a, "start")?, ctx)?;
    let end = opt_str(a, "end")?.map(|s| parse_when(&s, ctx)).transpose()?;
    let all_day = opt_bool(a, "all_day")?.unwrap_or(matches!(start, When::Date(_)));
    let cal = match arg(a, "calendar") {
        Some(v) => find_cal(d, ctx.lang, v)?,
        None => ctx.default_cal,
    };
    check_writable(d, ctx.lang, cal)?;
    let (s, e) = times(start, end, opt_int(a, "duration_minutes")?, all_day, d.settings.default_minutes)?;
    let repeat = opt_str(a, "repeat")?.map(|r| parse_repeat(&r)).transpose()?.unwrap_or_default();
    let repeat_until = match opt_str(a, "repeat_until")?.filter(|s| !s.trim().is_empty()) {
        Some(u) => Some(parse_date(&u).ok_or("repeat_until must be a date like 2026-12-31.")?),
        None => None,
    };
    if repeat_until.is_some_and(|u| u < s.date()) {
        return Err("repeat_until is before the start.".into());
    }
    let reminders = match arg(a, "reminders") {
        Some(v) => parse_reminders(v)?,
        None => d.reminder_for(cal).into_iter().collect(),
    };
    let mut ev = Event {
        id: 0,
        title,
        notes: cut(&opt_str(a, "notes")?.unwrap_or_default(), MAX_NOTES),
        location: cut(&opt_str(a, "location")?.unwrap_or_default(), MAX_PLACE),
        start: s,
        end: e,
        all_day,
        calendar: cal,
        repeat,
        repeat_until: repeat_until.filter(|_| !repeat.is_none()),
        exdates: vec![],
        task: None,
        priority: opt_str(a, "priority")?.map(|p| parse_priority(&p)).transpose()?.unwrap_or_default(),
        reminder: None,
        more_reminders: vec![],
    };
    ev.set_reminders(reminders);
    Ok(Plan::AddEvent(ev))
}

fn plan_update(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let id = need_id(a, "id")?;
    let old = d.event(id).ok_or_else(|| no_event(id))?.clone();
    check_writable(d, ctx.lang, old.calendar)?;
    let date = opt_str(a, "date")?.map(|s| parse_date(&s).ok_or("date must be a date like 2026-11-21.")).transpose()?;
    let detach = date.filter(|_| old.is_recurring());
    let mut new = old.clone();
    if let Some(day) = detach {
        check_occurrence(&old, day)?;
        if arg(a, "repeat").is_some() || arg(a, "repeat_until").is_some() {
            return Err("How an event repeats can only be changed for the whole series: leave out date.".into());
        }
        let o = occ_of(&old, Some(day));
        new.start = o.start;
        new.end = o.end;
        new.repeat = Repeat::None;
        new.repeat_until = None;
        new.exdates = vec![];
        new.task = None;
    }
    if let Some(t) = opt_str(a, "title")? {
        new.title = cut(&t, MAX_TITLE);
        if new.title.is_empty() {
            return Err("title can't be empty.".into());
        }
    }
    if let Some(l) = opt_str(a, "location")? {
        new.location = cut(&l, MAX_PLACE);
    }
    if let Some(n) = opt_str(a, "notes")? {
        new.notes = cut(&n, MAX_NOTES);
    }
    if let Some(p) = opt_str(a, "priority")? {
        new.priority = parse_priority(&p)?;
    }
    if let Some(v) = arg(a, "reminders") {
        new.set_reminders(parse_reminders(v)?);
    }
    if let Some(v) = arg(a, "calendar") {
        new.calendar = find_cal(d, ctx.lang, v)?;
        check_writable(d, ctx.lang, new.calendar)?;
    }
    // Times: only what was given changes; the length stays unless an end or a length is given.
    let start = opt_str(a, "start")?.map(|s| parse_when(&s, ctx)).transpose()?;
    let end = opt_str(a, "end")?.map(|s| parse_when(&s, ctx)).transpose()?;
    let minutes = opt_int(a, "duration_minutes")?;
    let all_day = opt_bool(a, "all_day")?;
    if start.is_some() || end.is_some() || minutes.is_some() || all_day.is_some_and(|x| x != new.all_day) {
        let all = all_day.unwrap_or_else(|| match start {
            // A date alone for a timed event makes it all-day; a time for an all-day one, timed.
            Some(When::Date(_)) => true,
            Some(When::At(_)) => false,
            None => new.all_day,
        });
        if !all && new.all_day && !matches!(start, Some(When::At(_))) {
            return Err("Give start with a time of day (e.g. 2026-11-21T14:30) to make an all-day event a timed one.".into());
        }
        let series = old.is_recurring() && detach.is_none();
        let first = new.start.date();
        let start_when = match start {
            // A series keeps its days: the new start gives the time of day only.
            Some(When::At(t)) if series => When::At(first.and_time(t.time())),
            Some(When::Date(_)) if series => When::Date(first),
            Some(w) => w,
            None if all => When::Date(first),
            None => When::At(new.start),
        };
        let end_when = match end {
            Some(When::At(t)) if series && !all => Some(When::At(start_when.date().and_time(t.time()) + if t.time() <= time_of(start_when) { Duration::days(1) } else { Duration::zero() })),
            other => other,
        };
        let keep = if end_when.is_none() && minutes.is_none() {
            if all && new.all_day {
                Some(((last_day(new.start, new.end) - new.start.date()).num_days() + 1) * 1440)
            } else if !all && !new.all_day {
                Some((new.end - new.start).num_minutes())
            } else {
                None
            }
        } else {
            minutes
        };
        let (s, e) = times(start_when, end_when, keep, all, d.settings.default_minutes)?;
        new.start = s;
        new.end = e;
        new.all_day = all;
    }
    if detach.is_none() {
        if let Some(r) = opt_str(a, "repeat")? {
            new.repeat = parse_repeat(&r)?;
        }
        if let Some(u) = opt_str(a, "repeat_until")? {
            new.repeat_until = if u.trim().is_empty() { None } else { Some(parse_date(&u).ok_or("repeat_until must be a date like 2026-12-31, or empty.")?) };
        }
        if new.repeat.is_none() {
            new.repeat_until = None;
        }
        if new.repeat_until.is_some_and(|u| u < new.start.date()) {
            return Err("repeat_until is before the start.".into());
        }
    }
    if new == old {
        let mut m = head(ctx);
        m.insert("unchanged".into(), json!(true));
        m.insert("event".into(), event_json(d, ctx.lang, &old, &occ_of(&old, date), false));
        return Ok(Plan::Answer(Value::Object(m)));
    }
    Ok(match detach {
        Some(day) => Plan::Detach { series: id, date: day, event: new },
        None => Plan::PutEvent(new),
    })
}

fn time_of(w: When) -> NaiveTime {
    match w {
        When::At(t) => t.time(),
        When::Date(_) => NaiveTime::MIN,
    }
}

fn plan_delete(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let id = need_id(a, "id")?;
    let e = d.event(id).ok_or_else(|| no_event(id))?;
    check_writable(d, ctx.lang, e.calendar)?;
    let date = opt_str(a, "date")?.map(|s| parse_date(&s).ok_or("date must be a date like 2026-11-21.")).transpose()?;
    match date.filter(|_| e.is_recurring()) {
        Some(day) => {
            check_occurrence(e, day)?;
            Ok(Plan::DeleteOccurrence(id, day))
        }
        None => Ok(Plan::DeleteEvent(id)),
    }
}

fn find_free_time(d: &Data, ctx: &Ctx, a: &Value) -> Result<Value, String> {
    let minutes = opt_int(a, "minutes")?.ok_or("minutes is required.")?;
    if !(freetime::MIN_LEN as i64..=freetime::MAX_LEN as i64).contains(&minutes) {
        return Err(format!("minutes must be between {} and {}.", freetime::MIN_LEN, freetime::MAX_LEN));
    }
    let prefs = d.settings.free_time.clone().sane();
    let today = ctx.now.date();
    let date_arg = |k: &str| -> Result<Option<NaiveDate>, String> {
        opt_str(a, k)?.map(|s| parse_when(&s, ctx).map(When::date)).transpose()
    };
    let (from, to) = match (date_arg("from")?, date_arg("to")?) {
        (None, None) => freetime::span_days(freetime::Span::ThisWeek, today, d.settings.week_starts_monday, (today, today)),
        (f, t) => {
            let f = f.unwrap_or(today);
            let t = t.unwrap_or(f + Duration::days(6));
            if t < f {
                return Err("to is before from.".into());
            }
            (f, t + Duration::days(1))
        }
    };
    let from = from.max(today);
    if from >= to {
        return Err("That range is over: look from today on.".into());
    }
    let to = to.min(from + Duration::days(freetime::MAX_DAYS));
    let cals = match arg(a, "calendars") {
        Some(Value::Array(list)) => list.iter().map(|v| find_cal(d, ctx.lang, v)).collect::<Result<Vec<_>, _>>()?,
        Some(v @ (Value::String(_) | Value::Number(_))) => vec![find_cal(d, ctx.lang, v)?],
        Some(_) => return Err("calendars must be a list of names or ids.".into()),
        None => freetime::default_cals(d),
    };
    let mut q = freetime::Query::new(&prefs, minutes as u32, (from, to), cals);
    if let Some(s) = opt_str(a, "day_start")? {
        q.day_from = parse_hm(&s).ok_or("day_start must be a time like 09:00.")?;
    }
    if let Some(s) = opt_str(a, "day_end")? {
        q.day_to = parse_hm(&s).ok_or("day_end must be a time like 18:00.")?;
    }
    if q.day_to <= q.day_from {
        return Err("day_end must be after day_start.".into());
    }
    if let Some(w) = opt_bool(a, "weekends")? {
        q.weekends = w;
    }
    if let Some(b) = opt_int(a, "buffer_minutes")? {
        q.buffer = b.clamp(0, 60) as u32;
    }
    let limit = opt_int(a, "limit")?.unwrap_or(20).clamp(1, 100) as usize;
    let zone = freetime::Zone::named(if ctx.zone.is_empty() { None } else { Some(ctx.zone.as_str()) });
    let slots = freetime::find(d, &q, ctx.now, zone);
    let list: Vec<Value> = slots
        .iter()
        .take(limit)
        .map(|s| json!({ "date": ymd(s.day), "free_from": hm(s.start), "free_until": hm(s.end), "free_minutes": s.free, "suggested_start": hm(s.at), "suggested_end": hm(s.at_end) }))
        .collect();
    let mut m = head(ctx);
    m.insert("minutes".into(), json!(minutes));
    m.insert("days".into(), json!({ "from": ymd(from), "to": ymd(to - Duration::days(1)) }));
    m.insert("working_hours".into(), json!({ "start": clock(q.day_from), "end": clock(q.day_to), "weekends": q.weekends, "buffer_minutes": q.buffer }));
    m.insert("count".into(), json!(slots.len()));
    m.insert("slots".into(), json!(list));
    if slots.is_empty() {
        m.insert("note".into(), json!("No free time of that length in those days and hours. Try other days, a shorter length, or wider hours."));
    }
    Ok(Value::Object(m))
}

fn today_summary(d: &Data, ctx: &Ctx) -> Value {
    let untitled = crate::i18n::tr(ctx.lang).new_event;
    let p = crate::summary::plan(d, ctx.now, untitled);
    let items: Vec<Value> = p
        .items
        .iter()
        .map(|i| {
            let mut m = Map::new();
            m.insert("id".into(), json!(i.id));
            m.insert("title".into(), json!(i.title));
            match d.event(i.id) {
                Some(e) => {
                    let o = occ_of(e, Some(i.date));
                    if o.all_day {
                        m.insert("all_day".into(), json!(true));
                    } else {
                        m.insert("start".into(), json!(hm(o.start)));
                        m.insert("end".into(), json!(hm(o.end)));
                    }
                    m.insert("calendar".into(), json!(cal_name(d, ctx.lang, e.calendar)));
                }
                None => {
                    m.insert("time".into(), json!(i.time));
                }
            }
            Value::Object(m)
        })
        .collect();
    let mut m = head(ctx);
    m.insert("day".into(), json!(ymd(p.day)));
    m.insert("is_tomorrow".into(), json!(p.tomorrow));
    m.insert("events".into(), json!(items));
    if d.settings.tasks_enabled {
        m.insert("tasks_due".into(), json!(p.tasks_due));
    }
    m.insert("summary".into(), json!(crate::summary::sentence(ctx.lang, &p)));
    Value::Object(m)
}

fn list_templates(d: &Data, ctx: &Ctx) -> Value {
    let list: Vec<Value> = d
        .templates
        .iter()
        .map(|t| {
            let mut m = Map::new();
            m.insert("id".into(), json!(t.id));
            m.insert("name".into(), json!(t.label()));
            m.insert("title".into(), json!(t.event_title()));
            if t.all_day {
                m.insert("all_day".into(), json!(true));
                m.insert("days".into(), json!(t.days()));
            } else {
                m.insert("minutes".into(), json!(t.minutes));
            }
            if let Some(s) = t.start {
                m.insert("start".into(), json!(clock(s as u32)));
            }
            if let Some(c) = t.calendar.filter(|c| d.calendar(*c).is_some()) {
                m.insert("calendar".into(), json!(cal_name(d, ctx.lang, c)));
            }
            if !t.location.is_empty() {
                m.insert("location".into(), json!(t.location));
            }
            Value::Object(m)
        })
        .collect();
    let mut m = head(ctx);
    m.insert("templates".into(), json!(list));
    if list.is_empty() {
        m.insert("note".into(), json!("No templates yet. The user makes them in Mono → Settings → Calendar → Templates, or from an event (“Save as template…”)."));
    }
    Value::Object(m)
}

fn plan_from_template(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let raw = need_str(a, "template")?;
    let want = raw.trim().to_lowercase();
    let by_id = want.parse::<u64>().ok().and_then(|id| d.templates.iter().find(|t| t.id == id));
    let exact = || d.templates.iter().find(|t| t.label().to_lowercase() == want || t.event_title().to_lowercase() == want);
    let fuzzy = || {
        let hits: Vec<_> = d.templates.iter().filter(|t| t.matches(&want)).collect();
        (hits.len() == 1).then(|| hits[0])
    };
    let Some(t) = by_id.or_else(exact).or_else(fuzzy) else {
        let names = d.templates.iter().map(|t| format!("“{}”", t.label())).collect::<Vec<_>>().join(", ");
        return Err(if names.is_empty() { "There are no templates yet.".into() } else { format!("No template “{raw}”. Templates: {names}.") });
    };
    let day = match opt_str(a, "date")? {
        Some(s) => parse_when(&s, ctx)?.date(),
        None => ctx.now.date(),
    };
    let cal = match arg(a, "calendar") {
        Some(v) => find_cal(d, ctx.lang, v)?,
        None => crate::templates::calendar_for(t, d, ctx.default_cal),
    };
    check_writable(d, ctx.lang, cal)?;
    let mut ev = t.event(0, day, ctx.now, cal);
    if let Some(s) = opt_str(a, "start")? {
        if ev.all_day {
            return Err(format!("“{}” is an all-day template: give a date, not a start time.", t.label()));
        }
        let at = match parse_hm(&s) {
            Some(m) if m < 24 * 60 => day.and_time(NaiveTime::MIN) + Duration::minutes(m as i64),
            _ => match parse_when(&s, ctx)? {
                When::At(x) => x,
                When::Date(_) => return Err("start must be a time like 10:15.".into()),
            },
        };
        let len = ev.end - ev.start;
        ev.start = at;
        ev.end = at + len;
    }
    Ok(Plan::AddEvent(ev))
}

fn list_tasks(d: &Data, ctx: &Ctx, a: &Value) -> Result<Value, String> {
    let done = opt_bool(a, "include_done")?.unwrap_or(false);
    let limit = opt_int(a, "limit")?.unwrap_or(100).clamp(1, 500) as usize;
    let mut v: Vec<&Task> = d.tasks.iter().filter(|t| done || !t.done).collect();
    // Open first, by due date (none last), then the done ones, latest first.
    v.sort_by_key(|t| (t.done, t.due.is_none(), t.due, std::cmp::Reverse(t.completed_at)));
    let list: Vec<Value> = v
        .iter()
        .take(limit)
        .map(|t| {
            let mut m = Map::new();
            m.insert("id".into(), json!(t.id));
            m.insert("title".into(), json!(t.title));
            m.insert("done".into(), json!(t.done));
            if let Some(due) = t.due {
                m.insert("due".into(), json!(ymd(due)));
            }
            if t.priority != Priority::None {
                m.insert("priority".into(), json!(priority_key(t.priority)));
            }
            m.insert("minutes".into(), json!(t.minutes));
            if !t.notes.trim().is_empty() {
                m.insert("notes".into(), json!(t.notes));
            }
            if let Some(e) = d.event_for_task(t.id) {
                m.insert("scheduled".into(), json!(if e.all_day { ymd(e.start.date()) } else { hm(e.start) }));
            }
            Value::Object(m)
        })
        .collect();
    let mut m = head(ctx);
    m.insert("count".into(), json!(v.len()));
    m.insert("tasks".into(), json!(list));
    Ok(Value::Object(m))
}

fn plan_task(ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let title = cut(&need_str(a, "title")?, MAX_TITLE);
    if title.is_empty() {
        return Err("title is empty.".into());
    }
    let due = opt_str(a, "due")?.map(|s| parse_when(&s, ctx).map(When::date)).transpose()?;
    let minutes = opt_int(a, "minutes")?.unwrap_or(60).clamp(5, 24 * 60) as u32;
    Ok(Plan::AddTask(Task {
        id: 0,
        title,
        notes: cut(&opt_str(a, "notes")?.unwrap_or_default(), MAX_NOTES),
        done: false,
        due,
        minutes,
        created: ctx.now,
        completed_at: None,
        priority: opt_str(a, "priority")?.map(|p| parse_priority(&p)).transpose()?.unwrap_or_default(),
    }))
}

// ---------------------------------------------------------------------------------------------
// Applying a plan, and the answer after it

/// Make the change (inside the app's undo step). None for an answer, or when what it was
/// about is gone.
pub fn apply(d: &mut Data, plan: Plan, now: NaiveDateTime) -> Option<Done> {
    match plan {
        Plan::Answer(_) => None,
        Plan::AddEvent(mut e) => {
            e.id = d.new_id();
            let done = Done { change: Change::Added, id: e.id, title: e.title.clone(), calendar: e.calendar, date: Some(e.start.date()) };
            d.events.push(e);
            Some(done)
        }
        Plan::PutEvent(e) => {
            let slot = d.event_mut(e.id)?;
            let done = Done { change: Change::Changed, id: e.id, title: e.title.clone(), calendar: e.calendar, date: (!e.is_recurring()).then(|| e.start.date()) };
            *slot = e;
            Some(done)
        }
        Plan::Detach { series, date, mut event } => {
            let s = d.event_mut(series)?;
            if !s.exdates.contains(&date) {
                s.exdates.push(date);
            }
            event.id = d.new_id();
            let done = Done { change: Change::Changed, id: event.id, title: event.title.clone(), calendar: event.calendar, date: Some(event.start.date()) };
            d.events.push(event);
            Some(done)
        }
        Plan::DeleteEvent(id) => {
            let e = d.event(id)?;
            let done = Done { change: Change::Deleted, id, title: e.title.clone(), calendar: e.calendar, date: None };
            d.trash_event(id, now);
            Some(done)
        }
        Plan::DeleteOccurrence(id, date) => {
            let e = d.event_mut(id)?;
            if !e.exdates.contains(&date) {
                e.exdates.push(date);
            }
            Some(Done { change: Change::Deleted, id, title: e.title.clone(), calendar: e.calendar, date: Some(date) })
        }
        Plan::AddTask(mut t) => {
            t.id = d.new_id();
            let done = Done { change: Change::TaskAdded, id: t.id, title: t.title.clone(), calendar: 0, date: t.due };
            d.tasks.push(t);
            Some(done)
        }
        Plan::CompleteTask(id) => {
            let title = d.task(id)?.title.clone();
            d.set_task_done(id, true, now);
            Some(Done { change: Change::TaskDone, id, title, calendar: 0, date: None })
        }
    }
}

/// What the assistant hears after a change.
pub fn answer(d: &Data, ctx: &Ctx, done: &Done) -> Value {
    let mut m = head(ctx);
    match done.change {
        Change::Added | Change::Changed => {
            m.insert(if done.change == Change::Added { "created" } else { "updated" }.into(), json!(true));
            if let Some(e) = d.event(done.id) {
                m.insert("event".into(), event_json(d, ctx.lang, e, &occ_of(e, done.date), false));
            }
            m.insert("note".into(), json!("It shows in Mono now; the user can undo it there."));
        }
        Change::Deleted => {
            let mut x = json!({ "id": done.id, "title": done.title });
            match done.date {
                Some(day) => {
                    x["date"] = json!(ymd(day));
                    m.insert("note".into(), json!("Only this occurrence was deleted; the series goes on. The user can undo it in Mono."));
                }
                None => {
                    m.insert("note".into(), json!("It is in Mono's Recently deleted for 30 days, and the user can undo it."));
                }
            }
            m.insert("deleted".into(), x);
        }
        Change::TaskAdded => {
            m.insert("created".into(), json!(true));
            m.insert("task".into(), json!({ "id": done.id, "title": done.title, "due": done.date.map(ymd) }));
        }
        Change::TaskDone => {
            m.insert("task".into(), json!({ "id": done.id, "title": done.title, "done": true }));
        }
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    fn wd(d: NaiveDate) -> &'static str {
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][d.weekday().num_days_from_monday() as usize]
    }

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap()
    }

    fn utc_plus_one(t: NaiveDateTime) -> NaiveDateTime {
        t + Duration::hours(1)
    }

    /// Saturday 21 November 2026, 10:00; the user's calendars and nothing in them.
    fn setup() -> (Data, Ctx) {
        let d = Data::blank();
        let work = d.calendars[0].id;
        let ctx = Ctx { now: dt("2026-11-21T10:00"), lang: Lang::En, default_cal: work, zone: "Europe/Berlin".into(), from_utc: utc_plus_one };
        (d, ctx)
    }

    fn run(d: &mut Data, ctx: &Ctx, name: &str, args: Value) -> Result<Value, String> {
        match plan(d, ctx, name, &args)? {
            Plan::Answer(v) => Ok(v),
            p => {
                let done = apply(d, p, ctx.now).expect("applied");
                Ok(answer(d, ctx, &done))
            }
        }
    }

    #[test]
    fn the_list_is_stable_and_knows_the_task_tools() {
        let names = |t: bool| list(t).iter().map(|x| x["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names(false).len(), 11);
        assert_eq!(names(true).len(), 14);
        assert_eq!(names(false), names(false));
        assert!(!known("create_task", false) && known("create_task", true) && known("list_events", false));
        for t in list(true) {
            let n = t["name"].as_str().unwrap();
            assert!(n.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{n}");
            assert_eq!(t["inputSchema"]["type"], "object");
            // Read-only hints match what really writes.
            assert_eq!(t["annotations"]["readOnlyHint"].as_bool().unwrap(), !writes(n), "{n}");
        }
    }

    #[test]
    fn times_are_read_as_assistants_write_them() {
        let (_, ctx) = setup();
        assert_eq!(parse_when("2026-11-23T14:30", &ctx), Ok(When::At(dt("2026-11-23T14:30"))));
        assert_eq!(parse_when("2026-11-23 14:30:59", &ctx), Ok(When::At(dt("2026-11-23T14:30"))));
        assert_eq!(parse_when("2026-11-23", &ctx), Ok(When::Date(NaiveDate::from_ymd_opt(2026, 11, 23).unwrap())));
        // With an offset or Z: onto Mono's clock (UTC+1 here).
        assert_eq!(parse_when("2026-11-23T13:30:00Z", &ctx), Ok(When::At(dt("2026-11-23T14:30"))));
        assert_eq!(parse_when("2026-11-23T15:30:00+02:00", &ctx), Ok(When::At(dt("2026-11-23T14:30"))));
        assert_eq!(parse_when("2026-11-23T15:30+02:00", &ctx), Ok(When::At(dt("2026-11-23T14:30"))));
        assert!(parse_when("next tuesday", &ctx).unwrap_err().contains("2026-11-21T10:00"));
        assert_eq!(parse_hm("24:00"), Some(1440));
        assert_eq!(parse_hm("9:05"), Some(545));
        assert_eq!(parse_hm("24:30"), None);
    }

    #[test]
    fn create_list_update_and_delete_an_event() {
        let (mut d, ctx) = setup();
        let made = run(&mut d, &ctx, "create_event", json!({ "title": "Dentist", "start": "2026-11-24T15:00", "location": "Main St 4" })).unwrap();
        assert_eq!(made["created"], true);
        let id = made["event"]["id"].as_u64().unwrap();
        // The usual length (Settings: 60 min by default).
        assert_eq!(made["event"]["end"], "2026-11-24T16:00");
        assert_eq!(d.event(id).unwrap().calendar, ctx.default_cal);

        let listed = run(&mut d, &ctx, "list_events", json!({ "from": "2026-11-23", "to": "2026-11-29" })).unwrap();
        assert_eq!(listed["count"], 1);
        assert_eq!(listed["events"][0]["title"], "Dentist");
        assert_eq!(listed["time_zone"], "Europe/Berlin");
        // Outside the range: nothing.
        let none = run(&mut d, &ctx, "list_events", json!({ "from": "2026-11-25" })).unwrap();
        assert_eq!(none["count"], 0);

        // Moved by an hour: the length stays.
        let moved = run(&mut d, &ctx, "update_event", json!({ "id": id, "start": "2026-11-24T16:00" })).unwrap();
        assert_eq!(moved["event"]["end"], "2026-11-24T17:00");
        let renamed = run(&mut d, &ctx, "update_event", json!({ "id": id, "title": "Dentist (check-up)", "duration_minutes": 30 })).unwrap();
        assert_eq!(renamed["event"]["title"], "Dentist (check-up)");
        assert_eq!(renamed["event"]["end"], "2026-11-24T16:30");
        // Nothing to change: no plan to apply.
        assert!(matches!(plan(&d, &ctx, "update_event", &json!({ "id": id, "title": "Dentist (check-up)" })), Ok(Plan::Answer(_))));

        let gone = run(&mut d, &ctx, "delete_event", json!({ "id": id })).unwrap();
        assert_eq!(gone["deleted"]["title"], "Dentist (check-up)");
        assert!(d.event(id).is_none());
        assert_eq!(d.trash.len(), 1, "into Recently deleted");
        assert!(run(&mut d, &ctx, "get_event", json!({ "id": id })).unwrap_err().contains("no event"));
    }

    #[test]
    fn all_day_events_end_on_their_last_day() {
        let (mut d, ctx) = setup();
        let one = run(&mut d, &ctx, "create_event", json!({ "title": "Trip", "start": "2026-11-27", "end": "2026-11-29" })).unwrap();
        let id = one["event"]["id"].as_u64().unwrap();
        let e = d.event(id).unwrap();
        assert!(e.all_day);
        assert_eq!(e.end, dt("2026-11-30T00:00"));
        assert_eq!(one["event"]["end"], "2026-11-29");
        // An exclusive midnight end means the same.
        let two = run(&mut d, &ctx, "create_event", json!({ "title": "Fair", "start": "2026-12-01", "end": "2026-12-03T00:00", "all_day": true })).unwrap();
        assert_eq!(two["event"]["end"], "2026-12-02");
        // Moving a two-day event keeps it two days.
        let moved = run(&mut d, &ctx, "update_event", json!({ "id": id, "start": "2026-12-05" })).unwrap();
        assert_eq!((moved["event"]["start"].as_str(), moved["event"]["end"].as_str()), (Some("2026-12-05"), Some("2026-12-07")));
        // A timed event needs a time.
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "Call", "start": "2026-11-24", "all_day": false })).unwrap_err().contains("time of day"));
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "Call", "start": "2026-11-24T10:00", "end": "2026-11-24T09:00" })).unwrap_err().contains("after start"));
    }

    #[test]
    fn one_occurrence_of_a_series_can_change_or_go() {
        let (mut d, ctx) = setup();
        // Every Monday 10:15–11:45 from 23 November.
        let made = run(&mut d, &ctx, "create_event", json!({ "title": "Lecture", "start": "2026-11-23T10:15", "end": "2026-11-23T11:45", "repeat": "weekly", "reminders": [] })).unwrap();
        let id = made["event"]["id"].as_u64().unwrap();
        assert_eq!(wd(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()), "Mon");
        let listed = run(&mut d, &ctx, "list_events", json!({ "from": "2026-11-23", "to": "2026-12-13" })).unwrap();
        assert_eq!(listed["count"], 3);
        assert_eq!(listed["events"][1]["date"], "2026-11-30");

        // 30 November moves to 14:00: its own event, the series skips the day.
        let moved = run(&mut d, &ctx, "update_event", json!({ "id": id, "date": "2026-11-30", "start": "2026-11-30T14:00" })).unwrap();
        let single = moved["event"]["id"].as_u64().unwrap();
        assert_ne!(single, id);
        assert_eq!(moved["event"]["end"], "2026-11-30T15:30");
        assert!(d.event(id).unwrap().exdates.contains(&NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()));
        // 7 December is deleted alone.
        let gone = run(&mut d, &ctx, "delete_event", json!({ "id": id, "date": "2026-12-07" })).unwrap();
        assert_eq!(gone["deleted"]["date"], "2026-12-07");
        let after = run(&mut d, &ctx, "list_events", json!({ "from": "2026-11-23", "to": "2026-12-13" })).unwrap();
        let starts: Vec<&str> = after["events"].as_array().unwrap().iter().map(|e| e["start"].as_str().unwrap()).collect();
        assert_eq!(starts, ["2026-11-23T10:15", "2026-11-30T14:00"]);
        // Not a day it happens on.
        assert!(plan(&d, &ctx, "delete_event", &json!({ "id": id, "date": "2026-12-01" })).unwrap_err().contains("doesn't happen"));
        // The whole series to 9:00: it keeps its Mondays.
        run(&mut d, &ctx, "update_event", json!({ "id": id, "start": "2026-12-14T09:00" })).unwrap();
        let e = d.event(id).unwrap();
        assert_eq!((e.start, e.end), (dt("2026-11-23T09:00"), dt("2026-11-23T10:30")));
        // How it repeats is the series' business.
        assert!(plan(&d, &ctx, "update_event", &json!({ "id": id, "date": "2026-12-14", "repeat": "daily" })).unwrap_err().contains("whole series"));
    }

    #[test]
    fn read_only_calendars_are_refused_and_say_why() {
        let (mut d, ctx) = setup();
        let feed = d.new_id();
        d.calendars.push(Calendar { id: feed, name: "Uni".into(), other: true, read_only: true, subscription: Some(Default::default()), ..Default::default() });
        let err = plan(&d, &ctx, "create_event", &json!({ "title": "X", "start": "2026-11-24T10:00", "calendar": "uni" })).unwrap_err();
        assert!(err.contains("read-only") && err.contains("subscribed") && err.contains("Work"), "{err}");
        let ev = d.new_id();
        d.events.push(Event { id: ev, title: "Exam".into(), notes: String::new(), location: String::new(), start: dt("2026-11-25T09:00"), end: dt("2026-11-25T11:00"), all_day: false, calendar: feed, repeat: Repeat::None, repeat_until: None, exdates: vec![], task: None, priority: Priority::None, reminder: None, more_reminders: vec![] });
        assert!(plan(&d, &ctx, "delete_event", &json!({ "id": ev })).unwrap_err().contains("read-only"));
        assert!(plan(&d, &ctx, "update_event", &json!({ "id": ev, "title": "Y" })).unwrap_err().contains("read-only"));
        // Reading is fine, and the answer marks it.
        let got = run(&mut d, &ctx, "get_event", json!({ "id": ev })).unwrap();
        assert_eq!(got["event"]["read_only"], true);
        let cals = run(&mut d, &ctx, "list_calendars", json!({})).unwrap();
        let uni = cals["calendars"].as_array().unwrap().iter().find(|c| c["id"] == feed).unwrap().clone();
        assert_eq!((uni["writable"].as_bool(), uni["type"].as_str()), (Some(false), Some("subscribed")));
        // An unknown calendar lists the real ones.
        assert!(plan(&d, &ctx, "list_events", &json!({ "calendar": "Gym" })).unwrap_err().contains("Personal"));
    }

    #[test]
    fn free_time_avoids_events() {
        let (mut d, ctx) = setup();
        // Monday 23 November, busy 9:00–12:00 in the default working hours (9–18).
        run(&mut d, &ctx, "create_event", json!({ "title": "Block", "start": "2026-11-23T09:00", "end": "2026-11-23T12:00" })).unwrap();
        let free = run(&mut d, &ctx, "find_free_time", json!({ "minutes": 60, "from": "2026-11-23", "to": "2026-11-23" })).unwrap();
        assert_eq!(free["count"], 1);
        assert_eq!(free["slots"][0]["free_from"], "2026-11-23T12:00");
        assert_eq!(free["slots"][0]["suggested_start"], "2026-11-23T12:00");
        assert_eq!(free["slots"][0]["free_until"], "2026-11-23T18:00");
        // Hours of its own.
        let early = run(&mut d, &ctx, "find_free_time", json!({ "minutes": 30, "from": "2026-11-23", "to": "2026-11-23", "day_start": "07:00", "day_end": "10:00" })).unwrap();
        assert_eq!(early["slots"][0]["free_from"], "2026-11-23T07:00");
        assert!(plan(&d, &ctx, "find_free_time", &json!({ "minutes": 5 })).unwrap_err().contains("between"));
    }

    #[test]
    fn templates_and_tasks() {
        let (mut d, ctx) = setup();
        d.templates.push(crate::templates::Template { id: 77, name: "Gym".into(), minutes: 90, start: Some(18 * 60), ..Default::default() });
        let made = run(&mut d, &ctx, "create_from_template", json!({ "template": "gym", "date": "2026-11-24" })).unwrap();
        assert_eq!((made["event"]["start"].as_str(), made["event"]["end"].as_str()), (Some("2026-11-24T18:00"), Some("2026-11-24T19:30")));
        let later = run(&mut d, &ctx, "create_from_template", json!({ "template": "77", "date": "2026-11-25", "start": "19:15" })).unwrap();
        assert_eq!(later["event"]["start"], "2026-11-25T19:15");
        assert!(plan(&d, &ctx, "create_from_template", &json!({ "template": "Yoga" })).unwrap_err().contains("“Gym”"));

        // The to-do list is off: its tools say where to turn it on.
        assert!(plan(&d, &ctx, "create_task", &json!({ "title": "Buy milk" })).unwrap_err().contains("To-do list"));
        d.settings.tasks_enabled = true;
        let t = run(&mut d, &ctx, "create_task", json!({ "title": "Buy milk", "due": "2026-11-22", "priority": "high" })).unwrap();
        let tid = t["task"]["id"].as_u64().unwrap();
        assert_eq!(run(&mut d, &ctx, "list_tasks", json!({})).unwrap()["count"], 1);
        run(&mut d, &ctx, "complete_task", json!({ "id": tid })).unwrap();
        assert!(d.task(tid).unwrap().done);
        assert_eq!(run(&mut d, &ctx, "list_tasks", json!({})).unwrap()["count"], 0);
        assert!(matches!(plan(&d, &ctx, "complete_task", &json!({ "id": tid })), Ok(Plan::Answer(_))), "done already: nothing to apply");
    }

    #[test]
    fn search_finds_words_and_shows_the_next_of_a_series() {
        let (mut d, ctx) = setup();
        run(&mut d, &ctx, "create_event", json!({ "title": "Physics lecture", "start": "2026-11-02T10:15", "duration_minutes": 90, "repeat": "weekly" })).unwrap();
        run(&mut d, &ctx, "create_event", json!({ "title": "Lunch", "start": "2026-11-26T12:00", "notes": "talk about physics" })).unwrap();
        let hits = run(&mut d, &ctx, "search_events", json!({ "query": "PHYSICS" })).unwrap();
        let ev = hits["events"].as_array().unwrap();
        // Three upcoming lectures and the lunch, soonest first.
        assert_eq!(ev.len(), 4);
        assert_eq!(ev[0]["start"], "2026-11-23T10:15");
        assert_eq!(ev[1]["title"], "Lunch");
        assert!(run(&mut d, &ctx, "search_events", json!({ "query": "zzz" })).unwrap()["note"].as_str().unwrap().contains("Nothing"));
    }

    #[test]
    fn bad_arguments_get_helpful_errors() {
        let (d, ctx) = setup();
        assert!(plan(&d, &ctx, "create_event", &json!({ "start": "2026-11-24T10:00" })).unwrap_err().contains("title"));
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "A", "start": "2026-11-24T10:00", "repeat": "hourly" })).unwrap_err().contains("weekly"));
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "A", "start": "2026-11-24T10:00", "reminders": [10, 20, 30, 40, 50, 60] })).unwrap_err().contains("At most"));
        assert!(plan(&d, &ctx, "get_event", &json!({ "id": "abc" })).unwrap_err().contains("whole number"));
        assert!(plan(&d, &ctx, "list_events", &json!({ "from": "2026-01-01", "to": "2027-12-31" })).unwrap_err().contains("at most 470 days"));
        assert!(plan(&d, &ctx, "launch_rockets", &json!({})).is_err());
    }
}
