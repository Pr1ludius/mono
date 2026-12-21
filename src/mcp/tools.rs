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
    /// Round 44 — add all of these at once (create_events), as one undo step.
    AddEvents(Vec<Event>),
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
    /// Round 45 — replace the task that has this task's id (update_tasks).
    PutTask(Task),
    /// Round 45 — remove a task (delete_tasks); its calendar blocks stay, unlinked.
    DeleteTask(Id),
    /// Round 45 — several of the above from one call (delete_events, update_events and the
    /// bulk task tools), applied in the order given as one undo step, all or nothing.
    /// `skipped`: what the call asked for that needed no change (for the answer).
    Several { parts: Vec<Plan>, skipped: Vec<Value> },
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
    /// Round 44 — the other events the same call added (create_events), in order.
    pub more: Vec<Id>,
    /// Round 45 — a `Plan::Several`: what each part did, in order (the fields above are the
    /// first part's), and what needed no change.
    pub parts: Vec<Done>,
    pub skipped: Vec<Value>,
}

impl Done {
    fn new(change: Change, id: Id, title: &str, calendar: Id, date: Option<NaiveDate>) -> Done {
        Done { change, id, title: title.to_string(), calendar, date, more: vec![], parts: vec![], skipped: vec![] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Changed,
    Deleted,
    TaskAdded,
    TaskDone,
    /// Round 44 — create_events: `Done::id` and `Done::more` are the new events.
    AddedSeveral,
    /// Round 45 — update_tasks, delete_tasks.
    TaskChanged,
    TaskDeleted,
}

/// The longest timed event (31 days) and the longest all-day one (a year), and the widest
/// range one list may cover.
const MAX_TIMED_MIN: i64 = 31 * 24 * 60;
const MAX_ALL_DAY: i64 = 366;
const MAX_RANGE_DAYS: i64 = 470;
/// A reminder at most four weeks before.
const MAX_REMINDER_MIN: i64 = 4 * 7 * 24 * 60;
/// The latest reminder after the start: on an all-day event's own day, up to 23:59.
const MAX_ON_THE_DAY_MIN: i64 = 24 * 60 - 1;
/// At most this many events (or tasks) in one call of a bulk tool (create_events,
/// update_events, delete_events, create_tasks, update_tasks, delete_tasks).
const MAX_BATCH: usize = 100;
/// Round 45 — shift_days / shift_minutes move an event at most about ten years.
const MAX_SHIFT_DAYS: i64 = 3660;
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
const TASK_TOOLS: [&str; 6] = ["list_tasks", "create_task", "create_tasks", "complete_task", "update_tasks", "delete_tasks"];

/// Tools that change the calendar.
pub fn writes(name: &str) -> bool {
    matches!(
        name,
        "create_event" | "create_events" | "update_event" | "update_events" | "delete_event" | "delete_events" | "create_from_template" | "create_task" | "create_tasks" | "complete_task" | "update_tasks" | "delete_tasks"
    )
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
        json!({
            "type": "array",
            "items": { "type": "integer", "minimum": -MAX_ON_THE_DAY_MIN, "maximum": MAX_REMINDER_MIN },
            "maxItems": MAX_REMINDERS,
            "description": if update {
                "Minutes before the start, e.g. [10] or [1440, 30]; [] for none. An all-day event starts at midnight: for a time on its own day give a negative number (-540 = 9:00 that day) or use remind_at. Giving reminders or remind_at replaces the event's reminders."
            } else {
                "Minutes before the start, e.g. [10] or [1440, 30]; [] for none. An all-day event starts at midnight: for a time on its own day give a negative number (-540 = 9:00 that day) or use remind_at. Default (neither given): the calendar's usual reminder."
            },
        }),
    );
    p.insert(
        "remind_at".into(),
        json!({
            "type": "array",
            "items": { "type": "string" },
            "maxItems": MAX_REMINDERS,
            "description": "Reminders at a clock time, with or instead of reminders (at most 5 in all). \"09:00\": that time on the event's day (an all-day event's own day; for a timed event it must be before the start). A local time like 2026-12-23T18:00: then, at most four weeks before (for a repeating event: before its first occurrence, and every occurrence keeps the same distance).",
        }),
    );
    p.insert("repeat".into(), repeat_schema());
    p.insert("repeat_until".into(), json!({ "type": "string", "description": if update { "Last date a repeating event may happen on; an empty string repeats forever." } else { "Last date a repeating event may happen on." } }));
    p.insert("priority".into(), priority_schema());
    if update {
        // Round 45 — moved as it is: a week of events an hour later, a series to another
        // weekday (start alone keeps a series on its days).
        p.insert("shift_days".into(), json!({ "type": "integer", "minimum": -MAX_SHIFT_DAYS, "maximum": MAX_SHIFT_DAYS, "description": "Move it by this many days (negative: earlier), keeping its times; a whole series moves every occurrence, e.g. from Mondays to Tuesdays. Not with start or end." }));
        p.insert("shift_minutes".into(), json!({ "type": "integer", "minimum": -MAX_SHIFT_DAYS * 1440, "maximum": MAX_SHIFT_DAYS * 1440, "description": "Move it by this many minutes (negative: earlier), keeping its length; adds to shift_days. Not with start or end." }));
    }
    p
}

/// Round 45 — the fields update_event and every item of update_events take.
fn update_props() -> Map<String, Value> {
    let mut upd = event_props(true);
    upd.insert("id".into(), json!({ "type": "integer", "description": "The event's id." }));
    upd.insert("date".into(), json!({ "type": "string", "description": "For a repeating event: the date of the one occurrence to change (it becomes an event of its own). Leave out to change the whole series; start and end then set the time of day and length, and the series keeps its days (shift_days moves them)." }));
    upd
}

/// Round 45 — what delete_event and every item of delete_events take.
fn delete_props() -> Value {
    json!({
        "id": { "type": "integer" },
        "date": { "type": "string", "description": "For a repeating event: only this occurrence." },
    })
}

/// Round 45 — the fields of a new task (create_task, every item of create_tasks).
fn task_props() -> Value {
    json!({
        "title": { "type": "string" },
        "due": { "type": "string", "description": DATE },
        "notes": { "type": "string" },
        "minutes": { "type": "integer", "minimum": 5, "maximum": 1440, "description": "Estimated length (default 60)." },
        "priority": priority_schema(),
    })
}

/// Round 45 — `key`: a list of 1 to MAX_BATCH objects with `props` (a bulk tool's argument).
fn batch_schema(props: Value, required: &[&str]) -> Value {
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_BATCH,
        "items": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
    })
}

/// Every tool, as `tools/list` shows it (the task tools only while `tasks` is on). Always in
/// the same order, so clients can cache the list.
pub fn list(tasks: bool) -> Vec<Value> {
    let range_from = json!({ "type": "string", "description": "Start of the range: a date or a local time. Default: today." });
    let range_to = json!({ "type": "string", "description": "End of the range; a date counts as the whole day. Default: a week after from." });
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
            "create_events",
            "Create events",
            "Add several events in one go (up to 100), e.g. a term's classes or a trip's bookings; each takes the same fields as create_event. All or nothing: if one of them can't be made, none is, and the error says which. In Mono it is one change the user can undo at once. For an event that simply repeats (every Monday), one create_event with repeat is better.",
            json!({ "events": batch_schema(Value::Object(event_props(false)), &["title", "start"]) }),
            &["events"],
            false,
            false,
        ),
        tool(
            "update_event",
            "Update event",
            "Change an event: only the fields given change. For one occurrence of a repeating event pass its date. shift_days / shift_minutes move it as it is (a whole series too, e.g. to another weekday).",
            Value::Object(update_props()),
            &["id"],
            false,
            false,
        ),
        tool(
            "update_events",
            "Update events",
            "Change several events in one go (up to 100), e.g. move next week's meetings an hour later or put a set of events into another calendar; each item takes update_event's fields (id, date for one occurrence of a repeating event, and only the fields to change). Each event or occurrence once per call. All or nothing: if one change can't be made, none is, and the error says which. In Mono it is one change the user can undo at once.",
            json!({ "events": batch_schema(Value::Object(update_props()), &["id"]) }),
            &["events"],
            false,
            false,
        ),
        tool(
            "delete_event",
            "Delete event",
            "Delete an event (it stays in Mono's Recently deleted for 30 days, and the user can undo it). For a repeating event pass date to delete only that occurrence; without it the whole series goes.",
            delete_props(),
            &["id"],
            false,
            true,
        ),
        tool(
            "delete_events",
            "Delete events",
            "Delete several events in one go (up to 100); each item is what delete_event takes: id, and date to delete only that occurrence of a repeating event. All or nothing: if one can't be deleted, none is, and the error says which. They stay in Mono's Recently deleted for 30 days, and the user can undo the whole call at once.",
            json!({ "events": batch_schema(delete_props(), &["id"]) }),
            &["events"],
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
            "The user's to-do list: open tasks with their due date, priority and estimated length (and, with include_done, the completed ones and when).",
            json!({
                "include_done": { "type": "boolean", "description": "Also the completed ones (default false)." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 500, "description": "Default 100." },
            }),
            &[],
            true,
            false,
        ));
        v.push(tool("create_task", "Create task", "Add a task to the user's to-do list.", task_props(), &["title"], false, false));
        v.push(tool(
            "create_tasks",
            "Create tasks",
            "Add several tasks to the to-do list in one go (up to 100); each takes create_task's fields. All or nothing: if one can't be made, none is, and the error says which. In Mono it is one change the user can undo at once.",
            json!({ "tasks": batch_schema(task_props(), &["title"]) }),
            &["tasks"],
            false,
            false,
        ));
        v.push(tool(
            "complete_task",
            "Complete task",
            "Mark a task as done (several at once: update_tasks with done: true).",
            json!({ "id": { "type": "integer" } }),
            &["id"],
            false,
            false,
        ));
        v.push(tool(
            "update_tasks",
            "Update tasks",
            "Change one or more tasks (up to 100): each item is a task's id and only the fields to change. done: true ticks it off, false opens it again; due \"\" takes the due date away. All or nothing: if one change can't be made, none is, and the error says which. In Mono it is one change the user can undo at once.",
            json!({
                "tasks": batch_schema(
                    json!({
                        "id": { "type": "integer", "description": "The task's id (list_tasks)." },
                        "title": { "type": "string" },
                        "due": { "type": "string", "description": "A date: 2026-11-21; \"\" for none." },
                        "notes": { "type": "string" },
                        "minutes": { "type": "integer", "minimum": 5, "maximum": 1440, "description": "Estimated length." },
                        "priority": priority_schema(),
                        "done": { "type": "boolean" },
                    }),
                    &["id"],
                ),
            }),
            &["tasks"],
            false,
            false,
        ));
        v.push(tool(
            "delete_tasks",
            "Delete tasks",
            "Delete one or more tasks from the to-do list (up to 100). To tick a task off use complete_task instead. All or nothing: if one id is wrong, nothing is deleted, and the error says which. The user can undo it in Mono (tasks have no Recently deleted). A task's blocks in the calendar stay.",
            json!({ "ids": { "type": "array", "minItems": 1, "maxItems": MAX_BATCH, "items": { "type": "integer" }, "description": "The tasks' ids (list_tasks)." } }),
            &["ids"],
            false,
            true,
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

/// The reminders a call gives (`reminders` and `remind_at` together) for an event that starts
/// at `start`, as minutes before it (negative: later on an all-day event's own day). None
/// when it gives neither.
fn parse_alarms(a: &Value, ctx: &Ctx, start: NaiveDateTime, all_day: bool) -> Result<Option<Vec<i64>>, String> {
    let (mins, at) = (arg(a, "reminders"), arg(a, "remind_at"));
    if mins.is_none() && at.is_none() {
        return Ok(None);
    }
    let mut out: Vec<i64> = vec![];
    if let Some(v) = mins {
        let Some(list) = v.as_array() else { return Err("reminders must be a list of minutes, e.g. [10].".into()) };
        for x in list {
            let m = x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())).ok_or("reminders must be whole minutes, e.g. [10, 60].")?;
            out.push(check_alarm(m, all_day)?);
        }
    }
    if let Some(v) = at {
        let bad = || "remind_at must be a list of times, e.g. [\"09:00\"] or [\"2026-12-23T18:00\"].".to_string();
        let list: Vec<&Value> = match v {
            Value::Array(l) => l.iter().collect(),
            Value::String(_) => vec![v],
            _ => return Err(bad()),
        };
        for x in list {
            let raw = x.as_str().ok_or_else(bad)?.trim();
            let m = match parse_hm(raw).filter(|m| *m < 24 * 60) {
                // A clock time: on the event's (first) day.
                Some(h) => (start - (cal::midnight(start.date()) + Duration::minutes(i64::from(h)))).num_minutes(),
                None => match parse_when(raw, ctx)? {
                    When::At(t) => (start - t).num_minutes(),
                    When::Date(day) => (start - cal::midnight(day)).num_minutes(),
                },
            };
            out.push(check_alarm(m, all_day).map_err(|e| format!("remind_at “{raw}”: {e}"))?);
        }
    }
    out.sort_unstable();
    out.dedup();
    if out.len() > MAX_REMINDERS {
        return Err(format!("At most {MAX_REMINDERS} reminders per event."));
    }
    Ok(Some(out))
}

/// One reminder, in minutes before the start: at most four weeks before, and after the start
/// only on an all-day event's own day.
fn check_alarm(m: i64, all_day: bool) -> Result<i64, String> {
    if m > MAX_REMINDER_MIN {
        Err(format!("A reminder can be at most {MAX_REMINDER_MIN} minutes (four weeks) before."))
    } else if m < 0 && !all_day {
        Err("a timed event's reminder must come before it starts (0 = at the start).".into())
    } else if m < -MAX_ON_THE_DAY_MIN {
        Err("a reminder after an all-day event's start must be on its first day (-1439 = 23:59 at the latest).".into())
    } else {
        Ok(m)
    }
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
/// A name that fits more than one calendar is refused with their ids (two calendars may
/// well share a name: "Calendar" from two accounts).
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
    let tests: [fn(&str, &str) -> bool; 3] = [|n, w| n == w, |n, w| n.starts_with(w), |n, w| n.contains(w)];
    for (i, test) in tests.into_iter().enumerate() {
        let hits: Vec<Id> = named.iter().filter(|(_, n)| !want.is_empty() && test(n, &want)).map(|(id, _)| *id).collect();
        match hits.len() {
            0 => {}
            1 => return Ok(hits[0]),
            n => {
                let list = hits.iter().map(|id| describe_cal(d, lang, *id)).collect::<Vec<_>>().join("; ");
                return Err(if i == 0 {
                    format!("{} calendars are named “{raw}”: {list}. Pass the one meant by its id, e.g. calendar: \"{}\".", if n == 2 { "Two" } else { "Several" }, hits[0])
                } else {
                    format!("“{raw}” fits more than one calendar: {list}. Pass the id (or the whole name).")
                });
            }
        }
    }
    let all = d.calendars.iter().map(|c| format!("“{}” ({})", crate::i18n::calendar_name(lang, c), c.id)).collect::<Vec<_>>().join(", ");
    Err(format!("No calendar “{raw}”. The calendars are: {all}."))
}

/// “Calendar” (id 7, own, 152 events): enough to tell calendars of the same name apart.
fn describe_cal(d: &Data, lang: Lang, id: Id) -> String {
    let Some(c) = d.calendar(id) else { return format!("id {id}") };
    let mut bits = vec![format!("id {id}"), cal_kind(c).to_string()];
    if read_only_why(c).is_some() {
        bits.push("read-only".into());
    }
    if d.is_hidden(id) {
        bits.push("hidden".into());
    }
    let n = d.events.iter().filter(|e| e.calendar == id).count();
    bits.push(format!("{n} event{}", if n == 1 { "" } else { "s" }));
    format!("“{}” ({})", crate::i18n::calendar_name(lang, c), bits.join(", "))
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
    // Round 44 — the reminders in every answer that has any: minutes before the start
    // (negative: later on an all-day event's own day), and when they go off for this
    // occurrence.
    let alarms = e.alarms();
    if full || !alarms.is_empty() {
        m.insert("remind_at".into(), json!(alarms.iter().map(|r| hm(o.start - Duration::minutes(*r))).collect::<Vec<_>>()));
        m.insert("reminders".into(), json!(alarms));
    }
    if full {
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

fn no_task(id: Id) -> String {
    format!("There is no task with id {id} (it may have been deleted). See list_tasks.")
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
        "create_events" => plan_batch(d, ctx, a),
        "update_event" => plan_update(d, ctx, a),
        "update_events" => plan_update_many(d, ctx, a),
        "delete_event" => plan_delete(d, ctx, a),
        "delete_events" => plan_delete_many(d, ctx, a),
        "find_free_time" => find_free_time(d, ctx, a).map(Plan::Answer),
        "today_summary" => Ok(Plan::Answer(today_summary(d, ctx))),
        "list_templates" => Ok(Plan::Answer(list_templates(d, ctx))),
        "create_from_template" => plan_from_template(d, ctx, a),
        "list_tasks" => list_tasks(d, ctx, a).map(Plan::Answer),
        "create_task" => plan_task(ctx, a),
        "create_tasks" => plan_tasks(ctx, a),
        "update_tasks" => plan_task_updates(d, ctx, a),
        "delete_tasks" => plan_task_deletes(d, a),
        "complete_task" => {
            let id = need_id(a, "id")?;
            let t = d.task(id).ok_or_else(|| no_task(id))?;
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
    // Round 44 — calendars that share a name: say so, and to use the ids.
    let mut seen: Vec<(String, Vec<Id>)> = vec![];
    for c in &d.calendars {
        let n = crate::i18n::calendar_name(ctx.lang, c).to_lowercase();
        match seen.iter_mut().find(|(x, _)| *x == n) {
            Some((_, ids)) => ids.push(c.id),
            None => seen.push((n, vec![c.id])),
        }
    }
    let same: Vec<String> = seen
        .iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(_, ids)| format!("“{}” (ids {})", d.calendar(ids[0]).map(|c| crate::i18n::calendar_name(ctx.lang, c)).unwrap_or_default(), ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ")))
        .collect();
    if !same.is_empty() {
        m.insert("note".into(), json!(format!("More than one calendar has the same name: {}. Name these by id.", same.join("; "))));
    }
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
            // (Round 45 — bounded first: a huge number is refused below, not an overflow.)
            (None, Some(m)) => first + Duration::days((m.clamp(1, (MAX_ALL_DAY + 1) * 1440) + 1439) / 1440 - 1),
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
    let alarms = match parse_alarms(a, ctx, s, all_day)? {
        Some(v) => v,
        None => d.reminder_for(cal).into_iter().map(i64::from).collect(),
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
        day_reminders: vec![],
    };
    ev.set_alarms(&alarms);
    Ok(Plan::AddEvent(ev))
}

/// Round 45 — the list a bulk tool works through: `key` holds 1 to MAX_BATCH items. `bad`:
/// what to say when it isn't a list.
fn batch<'a>(a: &'a Value, key: &str, bad: &str) -> Result<&'a Vec<Value>, String> {
    let list = match arg(a, key) {
        Some(Value::Array(l)) => l,
        Some(_) => return Err(bad.into()),
        None => return Err(format!("{key} is required.")),
    };
    if list.is_empty() {
        return Err(format!("{key} is empty."));
    }
    if list.len() > MAX_BATCH {
        return Err(format!("At most {MAX_BATCH} {key} in one call: split the list."));
    }
    Ok(list)
}

/// How an error names item `i` of a bulk call: events[3] (“Physics”).
fn item_name(key: &str, i: usize, title: Option<&str>) -> String {
    match title {
        Some(t) => format!("{key}[{i}] (“{}”)", cut(t, 60)),
        None => format!("{key}[{i}]"),
    }
}

/// create_events: every event planned as create_event plans one; all or nothing.
fn plan_batch(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let list = batch(a, "events", "events must be a list of events, each with create_event's fields.")?;
    let mut out = Vec::with_capacity(list.len());
    for (i, one) in list.iter().enumerate() {
        let which = item_name("events", i, one.get("title").and_then(Value::as_str));
        if !one.is_object() {
            return Err(format!("{which} isn't an event (an object with title, start, …). Nothing was created."));
        }
        match plan_create(d, ctx, one) {
            Ok(Plan::AddEvent(e)) => out.push(e),
            Ok(_) => return Err(format!("{which} can't be added. Nothing was created.")),
            Err(e) => return Err(format!("{which}: {e} Nothing was created.")),
        }
    }
    Ok(Plan::AddEvents(out))
}

/// Round 45 — an item of a bulk call that names an event by id: an object, or the id alone
/// (delete_events: [12, 15]).
fn item_obj(one: &Value) -> Option<Value> {
    match one {
        Value::Object(_) => Some(one.clone()),
        Value::Number(_) | Value::String(_) => Some(json!({ "id": one })),
        _ => None,
    }
}

/// Round 45 — the title of the event an item names, for its errors.
fn event_title<'a>(d: &'a Data, one: &Value) -> Option<&'a str> {
    need_id(one, "id").ok().and_then(|id| d.event(id)).map(|e| e.title.as_str())
}

/// Round 45 — update_events: every item planned as update_event plans one; all or nothing.
/// An event (or one occurrence) is changed once per call: two changes planned against the
/// same event would overwrite each other, and a series changed whole would undo its
/// occurrence's detaching.
fn plan_update_many(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let list = batch(a, "events", "events must be a list of changes, each with update_event's fields (id, and date for one occurrence).")?;
    let mut parts = Vec::with_capacity(list.len());
    let mut skipped = vec![];
    // (item, event, occurrence) of the items so far.
    let mut seen: Vec<(usize, Id, Option<NaiveDate>)> = vec![];
    for (i, one) in list.iter().enumerate() {
        let which = item_name("events", i, event_title(d, one));
        if !one.is_object() {
            return Err(format!("{which} isn't a change (an object with id and the fields to change). Nothing was changed."));
        }
        let planned = plan_update(d, ctx, one).map_err(|e| format!("{which}: {e} Nothing was changed."))?;
        // Planned, so the id is an event's and a date a day it happens on.
        let id = need_id(one, "id")?;
        let day = if d.event(id).is_some_and(|e| e.is_recurring()) { opt_str(one, "date")?.and_then(|s| parse_date(&s)) } else { None };
        if let Some(&(j, _, other)) = seen.iter().find(|(_, x, xd)| *x == id && (*xd == day || xd.is_none() || day.is_none())) {
            let why = match (other, day) {
                (Some(_), Some(_)) => format!("change the same occurrence of event {id}: put both changes in one item"),
                (None, None) => format!("both change event {id}: put both changes in one item"),
                _ => format!("change event {id} as a whole series and one of its occurrences: change the series and its single occurrences in two calls"),
            };
            return Err(format!("{which} and events[{j}] {why}. Nothing was changed."));
        }
        seen.push((i, id, day));
        match planned {
            Plan::Answer(_) => {
                let mut x = json!({ "index": i, "id": id, "note": "Nothing to change: it is like that already." });
                if let Some(day) = day {
                    x["date"] = json!(ymd(day));
                }
                skipped.push(x);
            }
            p => parts.push(p),
        }
    }
    if parts.is_empty() {
        let mut m = head(ctx);
        m.insert("unchanged".into(), json!(true));
        m.insert("note".into(), json!("Nothing to change: every event is like that already."));
        return Ok(Plan::Answer(Value::Object(m)));
    }
    Ok(Plan::Several { parts, skipped })
}

/// Round 45 — delete_events: every item planned as delete_event plans one; all or nothing.
/// The same event twice, or an occurrence of a series that goes whole in the same call, is
/// deleted once (and said so).
fn plan_delete_many(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let list = batch(a, "events", "events must be a list of events to delete, each { \"id\": 12 } or { \"id\": 12, \"date\": \"2026-11-30\" } as delete_event takes.")?;
    let mut planned = Vec::with_capacity(list.len());
    for (i, one) in list.iter().enumerate() {
        let Some(one) = item_obj(one) else {
            return Err(format!("{} isn't an event to delete: give {{ \"id\": 12 }}, or {{ \"id\": 12, \"date\": \"2026-11-30\" }} for one occurrence. Nothing was deleted.", item_name("events", i, None)));
        };
        let which = item_name("events", i, event_title(d, &one));
        planned.push((i, plan_delete(d, ctx, &one).map_err(|e| format!("{which}: {e} Nothing was deleted."))?));
    }
    let whole: Vec<Id> = planned.iter().filter_map(|(_, p)| if let Plan::DeleteEvent(id) = p { Some(*id) } else { None }).collect();
    let mut parts: Vec<Plan> = Vec::with_capacity(planned.len());
    let mut skipped = vec![];
    for (i, p) in planned {
        let note = match &p {
            _ if parts.contains(&p) => Some("Listed twice: deleted once."),
            Plan::DeleteOccurrence(id, _) if whole.contains(id) => Some("Its whole series is deleted in this call."),
            _ => None,
        };
        match (note, &p) {
            (Some(note), Plan::DeleteEvent(id)) => skipped.push(json!({ "index": i, "id": id, "note": note })),
            (Some(note), Plan::DeleteOccurrence(id, day)) => skipped.push(json!({ "index": i, "id": id, "date": ymd(*day), "note": note })),
            _ => parts.push(p),
        }
    }
    Ok(Plan::Several { parts, skipped })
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
    if let Some(v) = arg(a, "calendar") {
        new.calendar = find_cal(d, ctx.lang, v)?;
        check_writable(d, ctx.lang, new.calendar)?;
    }
    // Times: only what was given changes; the length stays unless an end or a length is given.
    let start = opt_str(a, "start")?.map(|s| parse_when(&s, ctx)).transpose()?;
    let end = opt_str(a, "end")?.map(|s| parse_when(&s, ctx)).transpose()?;
    let minutes = opt_int(a, "duration_minutes")?;
    let all_day = opt_bool(a, "all_day")?;
    // Round 45 — or moved as it is, by an offset: a series keeps its skipped days and its end
    // on the same occurrences (`Event::shift`, as a drag in Mono does).
    if let Some(by) = shift_of(a)? {
        if start.is_some() || end.is_some() || minutes.is_some() || all_day.is_some_and(|x| x != new.all_day) {
            return Err("shift_days / shift_minutes move the event as it is: leave out start, end, duration_minutes and all_day (or give the new start instead).".into());
        }
        if new.all_day && by % 1440 != 0 {
            return Err("An all-day event moves by whole days: use shift_days.".into());
        }
        let by = Duration::minutes(by);
        if detach.is_some() {
            new.start += by;
            new.end += by;
        } else {
            new.shift(by);
        }
    }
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
    // After the times: a clock time in remind_at is on the (new) day.
    if let Some(v) = parse_alarms(a, ctx, new.start, new.all_day)? {
        new.set_alarms(&v);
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

/// Round 45 — shift_days and shift_minutes together, in minutes (None if neither is given).
fn shift_of(a: &Value) -> Result<Option<i64>, String> {
    let days = opt_int(a, "shift_days")?;
    let mins = opt_int(a, "shift_minutes")?;
    if days.is_none() && mins.is_none() {
        return Ok(None);
    }
    let (days, mins) = (days.unwrap_or(0), mins.unwrap_or(0));
    if days.unsigned_abs() > MAX_SHIFT_DAYS as u64 || mins.unsigned_abs() > (MAX_SHIFT_DAYS * 1440) as u64 {
        return Err(format!("An event can be moved by at most {MAX_SHIFT_DAYS} days."));
    }
    Ok(Some(days * 1440 + mins))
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
    let list: Vec<Value> = v.iter().take(limit).map(|t| task_json(d, t)).collect();
    let mut m = head(ctx);
    m.insert("count".into(), json!(v.len()));
    m.insert("tasks".into(), json!(list));
    Ok(Value::Object(m))
}

/// One task for an answer.
fn task_json(d: &Data, t: &Task) -> Value {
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
        // Round 45 — the block's id: a scheduled task's due date follows it.
        m.insert("event_id".into(), json!(e.id));
    }
    // Round 45 — when it was ticked off ("what did I finish this week?").
    if let Some(c) = t.completed_at.filter(|_| t.done) {
        m.insert("completed".into(), json!(hm(c)));
    }
    Value::Object(m)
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

/// Round 45 — create_tasks: every task planned as create_task plans one; all or nothing.
fn plan_tasks(ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let list = batch(a, "tasks", "tasks must be a list of tasks, each with create_task's fields.")?;
    let mut parts = Vec::with_capacity(list.len());
    for (i, one) in list.iter().enumerate() {
        let which = item_name("tasks", i, one.get("title").and_then(Value::as_str));
        if !one.is_object() {
            return Err(format!("{which} isn't a task (an object with title, due, …). Nothing was created."));
        }
        parts.push(plan_task(ctx, one).map_err(|e| format!("{which}: {e} Nothing was created."))?);
    }
    Ok(Plan::Several { parts, skipped: vec![] })
}

/// Round 45 — one item of update_tasks: the task with only the fields given changed (an
/// answer when nothing changes; CompleteTask when it is only ticked off).
fn plan_task_update(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let id = need_id(a, "id")?;
    let old = d.task(id).ok_or_else(|| no_task(id))?;
    let mut new = old.clone();
    if let Some(t) = opt_str(a, "title")? {
        new.title = cut(&t, MAX_TITLE);
        if new.title.is_empty() {
            return Err("title can't be empty.".into());
        }
    }
    if let Some(n) = opt_str(a, "notes")? {
        new.notes = cut(&n, MAX_NOTES);
    }
    if let Some(due) = opt_str(a, "due")? {
        new.due = match due.trim() {
            "" | "none" => None,
            s => Some(parse_when(s, ctx)?.date()),
        };
        // Mono keeps a scheduled task's due date on its block's day (`Data::sync_task_dates`):
        // a new one would quietly come undone.
        if let Some(e) = d.event_for_task(id).filter(|_| new.due != old.due) {
            return Err(format!(
                "“{}” is scheduled in the calendar on {} (event {}), and its due date follows that event: move the event with update_event instead.",
                old.title,
                ymd(e.start.date()),
                e.id
            ));
        }
    }
    if let Some(m) = opt_int(a, "minutes")? {
        new.minutes = m.clamp(5, 24 * 60) as u32;
    }
    if let Some(p) = opt_str(a, "priority")? {
        new.priority = parse_priority(&p)?;
    }
    if let Some(done) = opt_bool(a, "done")?.filter(|x| *x != old.done) {
        new.done = done;
        new.completed_at = done.then_some(ctx.now);
    }
    if new == *old {
        return Ok(Plan::Answer(json!({ "id": id, "unchanged": true })));
    }
    // Only ticked off: as complete_task (Mono's toast says "Done").
    let only_done = Task { done: old.done, completed_at: old.completed_at, ..new.clone() } == *old;
    if new.done && !old.done && only_done {
        return Ok(Plan::CompleteTask(id));
    }
    Ok(Plan::PutTask(new))
}

/// Round 45 — update_tasks: every item planned on its own; all or nothing, each task once.
fn plan_task_updates(d: &Data, ctx: &Ctx, a: &Value) -> Result<Plan, String> {
    let list = batch(a, "tasks", "tasks must be a list of changes, each a task's id and the fields to change.")?;
    let mut parts = Vec::with_capacity(list.len());
    let mut skipped = vec![];
    let mut seen: Vec<(usize, Id)> = vec![];
    for (i, one) in list.iter().enumerate() {
        let title = need_id(one, "id").ok().and_then(|id| d.task(id)).map(|t| t.title.as_str());
        let which = item_name("tasks", i, title);
        if !one.is_object() {
            return Err(format!("{which} isn't a change (an object with id and the fields to change). Nothing was changed."));
        }
        let planned = plan_task_update(d, ctx, one).map_err(|e| format!("{which}: {e} Nothing was changed."))?;
        let id = need_id(one, "id")?;
        if let Some((j, _)) = seen.iter().find(|(_, x)| *x == id) {
            return Err(format!("{which} and tasks[{j}] both change task {id}: put both changes in one item. Nothing was changed."));
        }
        seen.push((i, id));
        match planned {
            Plan::Answer(_) => skipped.push(json!({ "index": i, "id": id, "note": "Nothing to change: it is like that already." })),
            p => parts.push(p),
        }
    }
    if parts.is_empty() {
        let mut m = head(ctx);
        m.insert("unchanged".into(), json!(true));
        m.insert("note".into(), json!("Nothing to change: every task is like that already."));
        return Ok(Plan::Answer(Value::Object(m)));
    }
    Ok(Plan::Several { parts, skipped })
}

/// Round 45 — delete_tasks: all or nothing; an id listed twice is deleted once.
fn plan_task_deletes(d: &Data, a: &Value) -> Result<Plan, String> {
    let list = batch(a, "ids", "ids must be a list of task ids, e.g. [12, 15].")?;
    let mut parts = Vec::with_capacity(list.len());
    let mut skipped = vec![];
    for (i, one) in list.iter().enumerate() {
        let Some(one) = item_obj(one) else {
            return Err(format!("ids[{i}] isn't a task id (a whole number from list_tasks). Nothing was deleted."));
        };
        let id = need_id(&one, "id").map_err(|e| format!("ids[{i}]: {e} Nothing was deleted."))?;
        if d.task(id).is_none() {
            return Err(format!("ids[{i}]: {} Nothing was deleted.", no_task(id)));
        }
        let p = Plan::DeleteTask(id);
        if parts.contains(&p) {
            skipped.push(json!({ "index": i, "id": id, "note": "Listed twice: deleted once." }));
        } else {
            parts.push(p);
        }
    }
    Ok(Plan::Several { parts, skipped })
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
            let done = Done::new(Change::Added, e.id, &e.title, e.calendar, Some(e.start.date()));
            d.events.push(e);
            Some(done)
        }
        Plan::AddEvents(list) => {
            let first = list.first()?;
            let (title, calendar, date) = (first.title.clone(), first.calendar, first.start.date());
            let mut ids = Vec::with_capacity(list.len());
            for mut e in list {
                e.id = d.new_id();
                ids.push(e.id);
                d.events.push(e);
            }
            Some(Done { more: ids.split_off(1), ..Done::new(Change::AddedSeveral, ids[0], &title, calendar, Some(date)) })
        }
        Plan::PutEvent(e) => {
            let slot = d.event_mut(e.id)?;
            let done = Done::new(Change::Changed, e.id, &e.title, e.calendar, (!e.is_recurring()).then(|| e.start.date()));
            *slot = e;
            Some(done)
        }
        Plan::Detach { series, date, mut event } => {
            let s = d.event_mut(series)?;
            if !s.exdates.contains(&date) {
                s.exdates.push(date);
            }
            event.id = d.new_id();
            let done = Done::new(Change::Changed, event.id, &event.title, event.calendar, Some(event.start.date()));
            d.events.push(event);
            Some(done)
        }
        Plan::DeleteEvent(id) => {
            let e = d.event(id)?;
            let done = Done::new(Change::Deleted, id, &e.title, e.calendar, None);
            d.trash_event(id, now);
            Some(done)
        }
        Plan::DeleteOccurrence(id, date) => {
            let e = d.event_mut(id)?;
            if !e.exdates.contains(&date) {
                e.exdates.push(date);
            }
            Some(Done::new(Change::Deleted, id, &e.title, e.calendar, Some(date)))
        }
        Plan::AddTask(mut t) => {
            t.id = d.new_id();
            let done = Done::new(Change::TaskAdded, t.id, &t.title, 0, t.due);
            d.tasks.push(t);
            Some(done)
        }
        Plan::CompleteTask(id) => {
            let title = d.task(id)?.title.clone();
            d.set_task_done(id, true, now);
            Some(Done::new(Change::TaskDone, id, &title, 0, None))
        }
        Plan::PutTask(t) => {
            let slot = d.task_mut(t.id)?;
            let done = Done::new(Change::TaskChanged, t.id, &t.title, 0, t.due);
            *slot = t;
            Some(done)
        }
        Plan::DeleteTask(id) => {
            let title = d.task(id)?.title.clone();
            d.remove_task(id);
            Some(Done::new(Change::TaskDeleted, id, &title, 0, None))
        }
        Plan::Several { parts, skipped } => {
            // All or nothing: the parts go into a copy, which becomes the data only once every
            // one of them went in. (Planning against this same data makes that certain; the
            // copy keeps it so even if not.)
            let mut work = d.clone();
            let mut done = Vec::with_capacity(parts.len());
            for p in parts {
                done.push(apply(&mut work, p, now)?);
            }
            *d = work;
            let first = done.first()?;
            // Only update_tasks mixes kinds (some ticked off, some changed).
            let change = if done.iter().all(|x| x.change == first.change) { first.change } else { Change::TaskChanged };
            let lead = Done::new(change, first.id, &first.title, first.calendar, first.date);
            Some(Done { parts: done, skipped, ..lead })
        }
    }
}

/// What the assistant hears after a change.
pub fn answer(d: &Data, ctx: &Ctx, done: &Done) -> Value {
    let mut m = head(ctx);
    if !done.parts.is_empty() {
        several(d, ctx, done, &mut m);
        return Value::Object(m);
    }
    match done.change {
        Change::AddedSeveral => {
            let events: Vec<Value> = std::iter::once(done.id).chain(done.more.iter().copied()).filter_map(|id| d.event(id)).map(|e| event_json(d, ctx.lang, e, &occ_of(e, None), false)).collect();
            m.insert("created".into(), json!(events.len()));
            m.insert("events".into(), json!(events));
            m.insert("note".into(), json!("They show in Mono now; the user can undo them there, all in one step."));
        }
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
        Change::TaskChanged => {
            m.insert("updated".into(), json!(true));
            if let Some(t) = d.task(done.id) {
                m.insert("task".into(), task_json(d, t));
            }
        }
        Change::TaskDeleted => {
            m.insert("deleted".into(), json!({ "id": done.id, "title": done.title }));
        }
    }
    Value::Object(m)
}

/// Round 45 — the answer to a bulk call: how many, each one as it is now (or what was
/// deleted), in the order given, and what needed no change.
fn several(d: &Data, ctx: &Ctx, done: &Done, m: &mut Map<String, Value>) {
    let n = done.parts.len();
    let gone = |p: &Done| {
        let mut x = json!({ "id": p.id, "title": p.title });
        if let Some(day) = p.date {
            x["date"] = json!(ymd(day));
        }
        x
    };
    let tasks = || json!(done.parts.iter().filter_map(|p| d.task(p.id)).map(|t| task_json(d, t)).collect::<Vec<_>>());
    match done.change {
        Change::Deleted => {
            m.insert("deleted".into(), json!(n));
            m.insert("events".into(), json!(done.parts.iter().map(gone).collect::<Vec<_>>()));
            let whole = done.parts.iter().any(|p| p.date.is_none());
            let days = done.parts.iter().any(|p| p.date.is_some());
            let mut note = String::new();
            if whole {
                note.push_str("Deleted events are in Mono's Recently deleted for 30 days. ");
            }
            if days {
                note.push_str("Deleted occurrences are skipped; their series go on. ");
            }
            note.push_str("The user can undo the whole call in Mono at once.");
            m.insert("note".into(), json!(note));
        }
        Change::TaskAdded => {
            m.insert("created".into(), json!(n));
            m.insert("tasks".into(), tasks());
            m.insert("note".into(), json!("They show in Mono now; the user can undo them there, all in one step."));
        }
        Change::TaskChanged | Change::TaskDone => {
            m.insert("updated".into(), json!(n));
            m.insert("tasks".into(), tasks());
            m.insert("note".into(), json!("The user can undo it in Mono, all in one step."));
        }
        Change::TaskDeleted => {
            m.insert("deleted".into(), json!(n));
            m.insert("tasks".into(), json!(done.parts.iter().map(gone).collect::<Vec<_>>()));
            m.insert("note".into(), json!("The user can undo it in Mono, all in one step."));
        }
        Change::Added | Change::AddedSeveral | Change::Changed => {
            let events: Vec<Value> = done.parts.iter().filter_map(|p| d.event(p.id).map(|e| event_json(d, ctx.lang, e, &occ_of(e, p.date), false))).collect();
            m.insert(if done.change == Change::Changed { "updated" } else { "created" }.into(), json!(n));
            m.insert("events".into(), json!(events));
            m.insert("note".into(), json!("They show in Mono now; the user can undo them there, all in one step."));
        }
    }
    if !done.skipped.is_empty() {
        m.insert("skipped".into(), json!(done.skipped));
    }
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
        assert_eq!(names(false).len(), 14);
        assert_eq!(names(true).len(), 20);
        assert_eq!(names(false), names(false));
        assert!(!known("create_task", false) && known("create_task", true) && known("list_events", false));
        for t in list(true) {
            let n = t["name"].as_str().unwrap();
            assert!(n.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{n}");
            assert_eq!(t["inputSchema"]["type"], "object");
            // Read-only hints match what really writes.
            assert_eq!(t["annotations"]["readOnlyHint"].as_bool().unwrap(), !writes(n), "{n}");
            // Only deleting is marked destructive.
            assert_eq!(t["annotations"]["destructiveHint"].as_bool().unwrap(), n.starts_with("delete_"), "{n}");
            // Round 45 — the task tools exactly while the to-do list is on.
            assert_eq!(names(false).contains(&n.to_string()), !is_task_tool(n), "{n}");
        }
        for n in TASK_TOOLS {
            assert!(names(true).contains(&n.to_string()), "{n}");
        }
        // Round 45 — the connector (connect/worker.js) keeps a tool list of up to 256 KiB, 100
        // names and 4000 characters of instructions; well within all three, so new tools reach
        // Claude on the web as Mono describes them.
        assert!(serde_json::to_string(&list(true)).unwrap().len() < 64 * 1024);
        assert!(names(true).len() <= 100);
        assert!(crate::mcp::server::instructions(true).len() < 4000);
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
        d.events.push(Event { id: ev, title: "Exam".into(), notes: String::new(), location: String::new(), start: dt("2026-11-25T09:00"), end: dt("2026-11-25T11:00"), all_day: false, calendar: feed, repeat: Repeat::None, repeat_until: None, exdates: vec![], task: None, priority: Priority::None, reminder: None, more_reminders: vec![], day_reminders: vec![] });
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

    /// Round 44 — reminders at a clock time, and all-day events reminded on their own day.
    #[test]
    fn reminders_at_a_time_and_on_an_all_day_events_day() {
        let (mut d, ctx) = setup();
        // On the day at 9:00, and the evening before at 18:00.
        let eve = run(&mut d, &ctx, "create_event", json!({ "title": "Christmas Eve", "start": "2026-12-24", "remind_at": ["09:00", "2026-12-23T18:00"] })).unwrap();
        assert_eq!(eve["event"]["reminders"], json!([-540, 360]));
        assert_eq!(eve["event"]["remind_at"], json!(["2026-12-24T09:00", "2026-12-23T18:00"]));
        let id = eve["event"]["id"].as_u64().unwrap();
        assert_eq!(d.event(id).unwrap().day_reminders, vec![540]);
        // The same as minutes: negative is later on the day.
        let same = run(&mut d, &ctx, "create_event", json!({ "title": "Fair", "start": "2026-12-05", "reminders": [-600] })).unwrap();
        assert_eq!(same["event"]["remind_at"], json!(["2026-12-05T10:00"]));
        // A timed event: a clock time before its start counts back from it; after it, no.
        let call = run(&mut d, &ctx, "create_event", json!({ "title": "Call", "start": "2026-11-24T14:00", "remind_at": ["09:00"], "reminders": [10] })).unwrap();
        assert_eq!(call["event"]["reminders"], json!([10, 300]));
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "Call", "start": "2026-11-24T14:00", "remind_at": ["15:00"] })).unwrap_err().contains("before it starts"));
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "Call", "start": "2026-11-24T14:00", "reminders": [-5] })).unwrap_err().contains("before it starts"));
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "Eve", "start": "2026-12-24", "remind_at": ["2026-12-25T09:00"] })).unwrap_err().contains("first day"));
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "Eve", "start": "2026-12-24", "remind_at": ["soon"] })).is_err());
        // An update replaces them; a clock time is on the event's new day.
        let moved = run(&mut d, &ctx, "update_event", json!({ "id": id, "start": "2026-12-26", "remind_at": ["08:30"] })).unwrap();
        assert_eq!(moved["event"]["remind_at"], json!(["2026-12-26T08:30"]));
        // Lists and searches show them; an event without any has no field.
        let found = run(&mut d, &ctx, "search_events", json!({ "query": "fair" })).unwrap();
        assert_eq!(found["events"][0]["reminders"], json!([-600]));
        run(&mut d, &ctx, "create_event", json!({ "title": "Quiet", "start": "2026-11-25T10:00", "reminders": [] })).unwrap();
        let quiet = run(&mut d, &ctx, "search_events", json!({ "query": "quiet" })).unwrap();
        assert!(quiet["events"][0].get("reminders").is_none());
        // A repeating all-day event: every occurrence on its own day.
        run(&mut d, &ctx, "create_event", json!({ "title": "Bins", "start": "2026-11-23", "repeat": "weekly", "remind_at": ["07:00"] })).unwrap();
        let bins = run(&mut d, &ctx, "list_events", json!({ "from": "2026-11-30", "to": "2026-11-30", "query": "bins" })).unwrap();
        assert_eq!(bins["events"][0]["remind_at"], json!(["2026-11-30T07:00"]));
    }

    /// Round 44 — two calendars with one name: the name alone is refused, with the ids.
    #[test]
    fn calendars_with_the_same_name_need_their_id() {
        let (mut d, ctx) = setup();
        let (a, b) = (d.new_id(), d.new_id() + 1);
        d.calendars.push(Calendar { id: a, name: "Calendar".into(), ..Default::default() });
        d.calendars.push(Calendar { id: b, name: "Calendar".into(), other: true, ..Default::default() });
        let err = plan(&d, &ctx, "create_event", &json!({ "title": "X", "start": "2026-11-24T10:00", "calendar": "calendar" })).unwrap_err();
        assert!(err.contains("Two calendars") && err.contains(&format!("id {a}")) && err.contains(&format!("id {b}")), "{err}");
        let made = run(&mut d, &ctx, "create_event", json!({ "title": "X", "start": "2026-11-24T10:00", "calendar": b.to_string() })).unwrap();
        assert_eq!(made["event"]["calendar_id"], b);
        let cals = run(&mut d, &ctx, "list_calendars", json!({})).unwrap();
        assert!(cals["note"].as_str().unwrap().contains(&format!("ids {a}, {b}")));
        // A part of a name that fits two: refused too, not "no calendar".
        assert!(plan(&d, &ctx, "list_events", &json!({ "calendar": "cal" })).unwrap_err().contains("more than one"));
        // Names that are unique still work.
        assert!(plan(&d, &ctx, "list_events", &json!({ "calendar": "personal" })).is_ok());
    }

    /// Round 44 — create_events: many at once, all or nothing.
    #[test]
    fn many_events_in_one_call() {
        let (mut d, ctx) = setup();
        let classes: Vec<Value> = (0..20).map(|i| json!({ "title": format!("Class {}", i + 1), "start": format!("2026-12-{:02}T{}:00", 1 + i / 4, 9 + i % 4), "duration_minutes": 45 })).collect();
        let made = run(&mut d, &ctx, "create_events", json!({ "events": classes })).unwrap();
        assert_eq!(made["created"], 20);
        assert_eq!(made["events"].as_array().unwrap().len(), 20);
        assert_eq!(made["events"][19]["start"], "2026-12-05T12:00");
        assert_eq!(d.events.len(), 20);
        // One bad one: nothing is made, and the error says which.
        let err = plan(&d, &ctx, "create_events", &json!({ "events": [ { "title": "A", "start": "2026-12-10T10:00" }, { "title": "B", "start": "tomorrow-ish" } ] })).unwrap_err();
        assert!(err.contains("events[1]") && err.contains("“B”") && err.contains("Nothing was created"), "{err}");
        assert!(plan(&d, &ctx, "create_events", &json!({ "events": [] })).unwrap_err().contains("empty"));
        let many: Vec<Value> = (0..101).map(|_| json!({ "title": "x", "start": "2026-12-10T10:00" })).collect();
        assert!(plan(&d, &ctx, "create_events", &json!({ "events": many })).unwrap_err().contains("At most 100"));
        assert!(writes("create_events"));
    }

    /// Round 45 — update_events: many changes at once, all or nothing, each event once.
    #[test]
    fn many_events_change_in_one_call() {
        let (mut d, ctx) = setup();
        let made = run(&mut d, &ctx, "create_events", json!({ "events": [
            { "title": "Standup", "start": "2026-11-23T09:00", "duration_minutes": 15 },
            { "title": "Review", "start": "2026-11-24T14:00" },
            { "title": "1:1", "start": "2026-11-25T11:00", "duration_minutes": 30 },
        ] }))
        .unwrap();
        let ids: Vec<u64> = made["events"].as_array().unwrap().iter().map(|e| e["id"].as_u64().unwrap()).collect();
        let series = run(&mut d, &ctx, "create_event", json!({ "title": "Lecture", "start": "2026-11-23T10:15", "duration_minutes": 90, "repeat": "weekly" })).unwrap()["event"]["id"].as_u64().unwrap();
        let personal = find_cal(&d, Lang::En, &json!("Personal")).unwrap();

        // An hour later, another calendar, and two Mondays of the series on their own.
        let p = plan(&d, &ctx, "update_events", &json!({ "events": [
            { "id": ids[0], "shift_minutes": 60 },
            { "id": ids[1], "start": "2026-11-24T15:00", "title": "Design review" },
            { "id": ids[2], "calendar": "Personal" },
            { "id": series, "date": "2026-11-30", "start": "2026-11-30T14:00" },
            { "id": series, "date": "2026-12-07", "location": "Room 2" },
        ] }))
        .unwrap();
        assert!(matches!(&p, Plan::Several { parts, .. } if parts.len() == 5), "one plan: one undo step");
        let done = apply(&mut d, p, ctx.now).unwrap();
        assert_eq!(done.parts.len(), 5);
        let out = answer(&d, &ctx, &done);
        assert_eq!(out["updated"], 5);
        let ev = out["events"].as_array().unwrap();
        assert_eq!((ev[0]["start"].as_str(), ev[0]["end"].as_str()), (Some("2026-11-23T10:00"), Some("2026-11-23T10:15")));
        assert_eq!((ev[1]["title"].as_str(), ev[1]["end"].as_str()), (Some("Design review"), Some("2026-11-24T16:00")));
        assert_eq!(ev[2]["calendar_id"], personal);
        // The occurrences became events of their own; the series skips their days.
        assert_eq!(ev[3]["start"], "2026-11-30T14:00");
        assert_eq!(ev[4]["location"], "Room 2");
        assert_ne!(ev[3]["id"], series);
        let s = d.event(series).unwrap();
        assert!(s.exdates.contains(&NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()) && s.exdates.contains(&NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()));

        // One bad item: nothing changes, and the error names it.
        let before = d.clone();
        let err = plan(&d, &ctx, "update_events", &json!({ "events": [ { "id": ids[0], "title": "X" }, { "id": 999_999, "title": "Y" } ] })).unwrap_err();
        assert!(err.contains("events[1]") && err.contains("no event with id 999999") && err.contains("Nothing was changed"), "{err}");
        let err = plan(&d, &ctx, "update_events", &json!({ "events": [ { "id": ids[0], "title": "X" }, { "id": ids[1], "start": "soon" } ] })).unwrap_err();
        assert!(err.contains("events[1] (“Design review”)"), "{err}");
        assert_eq!(d, before);
        // Each event (or occurrence) once.
        let twice = plan(&d, &ctx, "update_events", &json!({ "events": [ { "id": ids[0], "title": "X" }, { "id": ids[0], "notes": "Y" } ] })).unwrap_err();
        assert!(twice.contains("events[1] (“Standup”) and events[0] both change event") && twice.contains("one item"), "{twice}");
        let mixed = plan(&d, &ctx, "update_events", &json!({ "events": [ { "id": series, "title": "Talk" }, { "id": series, "date": "2026-12-14", "title": "Guest talk" } ] })).unwrap_err();
        assert!(mixed.contains("whole series and one of its occurrences"), "{mixed}");
        let same_day = plan(&d, &ctx, "update_events", &json!({ "events": [ { "id": series, "date": "2026-12-14", "title": "A" }, { "id": series, "date": "2026-12-14", "notes": "B" } ] })).unwrap_err();
        assert!(same_day.contains("same occurrence"), "{same_day}");
        // Already so: skipped (and when all are, nothing to apply).
        let half = run(&mut d, &ctx, "update_events", json!({ "events": [ { "id": ids[1], "title": "Design review" }, { "id": ids[2], "title": "One-on-one" } ] })).unwrap();
        assert_eq!(half["updated"], 1);
        assert_eq!(half["skipped"][0]["index"], 0);
        assert!(matches!(plan(&d, &ctx, "update_events", &json!({ "events": [ { "id": ids[2], "title": "One-on-one" } ] })), Ok(Plan::Answer(_))));
        // The cap.
        let many: Vec<Value> = (0..101).map(|_| json!({ "id": ids[0], "title": "x" })).collect();
        assert!(plan(&d, &ctx, "update_events", &json!({ "events": many })).unwrap_err().contains("At most 100"));
        assert!(plan(&d, &ctx, "update_events", &json!({ "events": [] })).unwrap_err().contains("empty"));
    }

    /// Round 45 — delete_events: many at once, all or nothing; occurrences as delete_event.
    #[test]
    fn many_events_go_in_one_call() {
        let (mut d, ctx) = setup();
        let made = run(&mut d, &ctx, "create_events", json!({ "events": (0..4).map(|i| json!({ "title": format!("Slot {i}"), "start": format!("2026-11-2{}T10:00", 3 + i) })).collect::<Vec<_>>() })).unwrap();
        let ids: Vec<u64> = made["events"].as_array().unwrap().iter().map(|e| e["id"].as_u64().unwrap()).collect();
        let series = run(&mut d, &ctx, "create_event", json!({ "title": "Lecture", "start": "2026-11-23T10:15", "duration_minutes": 90, "repeat": "weekly" })).unwrap()["event"]["id"].as_u64().unwrap();
        let feed = d.new_id();
        d.calendars.push(Calendar { id: feed, name: "Uni".into(), other: true, read_only: true, subscription: Some(Default::default()), ..Default::default() });
        let exam = d.new_id();
        d.events.push(Event { id: exam, title: "Exam".into(), start: dt("2026-11-25T09:00"), end: dt("2026-11-25T11:00"), calendar: feed, ..d.event(ids[0]).unwrap().clone() });

        // One wrong id, an occurrence that doesn't happen, a read-only calendar: nothing goes,
        // and the error says which.
        let before = d.clone();
        let err = plan(&d, &ctx, "delete_events", &json!({ "events": [ { "id": ids[0] }, { "id": 424_242 } ] })).unwrap_err();
        assert!(err.contains("events[1]") && err.contains("no event with id 424242") && err.contains("Nothing was deleted"), "{err}");
        let err = plan(&d, &ctx, "delete_events", &json!({ "events": [ { "id": ids[0] }, { "id": series, "date": "2026-11-24" } ] })).unwrap_err();
        assert!(err.contains("events[1] (“Lecture”)") && err.contains("doesn't happen"), "{err}");
        assert!(plan(&d, &ctx, "delete_events", &json!({ "events": [ { "id": exam } ] })).unwrap_err().contains("read-only"));
        assert_eq!(d, before);

        // Two events, two Mondays of the series, an id twice: one step.
        let gone = run(&mut d, &ctx, "delete_events", json!({ "events": [ { "id": ids[0] }, { "id": series, "date": "2026-11-30" }, { "id": ids[1] }, { "id": series, "date": "2026-12-07" }, { "id": ids[0] } ] })).unwrap();
        assert_eq!(gone["deleted"], 4);
        assert_eq!(gone["events"][1]["date"], "2026-11-30");
        assert_eq!(gone["events"][2]["title"], "Slot 1");
        assert_eq!(gone["skipped"][0]["index"], 4);
        assert!(gone["note"].as_str().unwrap().contains("Recently deleted") && gone["note"].as_str().unwrap().contains("series go on"));
        assert!(d.event(ids[0]).is_none() && d.event(ids[1]).is_none() && d.event(ids[2]).is_some());
        assert_eq!(d.trash.len(), 2, "into Recently deleted");
        assert_eq!(d.event(series).unwrap().exdates.len(), 2);
        // Ids alone work too; an occurrence of a series that goes whole goes with it.
        let rest = run(&mut d, &ctx, "delete_events", json!({ "events": [ { "id": series, "date": "2026-12-14" }, ids[2], ids[3].to_string(), { "id": series } ] })).unwrap();
        assert_eq!(rest["deleted"], 3);
        assert_eq!(rest["skipped"][0]["date"], "2026-12-14");
        assert!(d.event(series).is_none() && d.event(ids[3]).is_none());
        // The cap.
        let many: Vec<Value> = (0..101).map(|_| json!({ "id": exam })).collect();
        assert!(plan(&d, &ctx, "delete_events", &json!({ "events": many })).unwrap_err().contains("At most 100"));
        assert!(plan(&d, &ctx, "delete_events", &json!({ "events": "all" })).unwrap_err().contains("must be a list"));
        assert!(writes("delete_events") && writes("update_events"));
    }

    /// Round 45 — shift_days / shift_minutes: moved as it is, a series to another weekday.
    #[test]
    fn events_move_by_an_offset() {
        let (mut d, ctx) = setup();
        let call = run(&mut d, &ctx, "create_event", json!({ "title": "Call", "start": "2026-11-24T14:00", "duration_minutes": 45 })).unwrap()["event"]["id"].as_u64().unwrap();
        let moved = run(&mut d, &ctx, "update_event", json!({ "id": call, "shift_days": 1, "shift_minutes": -30 })).unwrap();
        assert_eq!((moved["event"]["start"].as_str(), moved["event"]["end"].as_str()), (Some("2026-11-25T13:30"), Some("2026-11-25T14:15")));
        // All-day: whole days only.
        let trip = run(&mut d, &ctx, "create_event", json!({ "title": "Trip", "start": "2026-11-27", "end": "2026-11-29" })).unwrap()["event"]["id"].as_u64().unwrap();
        let later = run(&mut d, &ctx, "update_event", json!({ "id": trip, "shift_days": 2, "all_day": true })).unwrap();
        assert_eq!((later["event"]["start"].as_str(), later["event"]["end"].as_str()), (Some("2026-11-29"), Some("2026-12-01")));
        assert!(plan(&d, &ctx, "update_event", &json!({ "id": trip, "shift_minutes": 30 })).unwrap_err().contains("whole days"));
        // A series from Mondays to Tuesdays: its skipped day and its end move along.
        let lecture = run(&mut d, &ctx, "create_event", json!({ "title": "Lecture", "start": "2026-11-23T10:15", "duration_minutes": 90, "repeat": "weekly", "repeat_until": "2026-12-21" })).unwrap()["event"]["id"].as_u64().unwrap();
        run(&mut d, &ctx, "delete_event", json!({ "id": lecture, "date": "2026-11-30" })).unwrap();
        run(&mut d, &ctx, "update_event", json!({ "id": lecture, "shift_days": 1 })).unwrap();
        let e = d.event(lecture).unwrap();
        assert_eq!((e.start, e.repeat_until), (dt("2026-11-24T10:15"), NaiveDate::from_ymd_opt(2026, 12, 22)));
        assert_eq!(e.exdates, vec![NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()]);
        // One occurrence alone: it becomes an event of its own.
        let one = run(&mut d, &ctx, "update_event", json!({ "id": lecture, "date": "2026-12-08", "shift_minutes": 120 })).unwrap();
        assert_eq!(one["event"]["start"], "2026-12-08T12:15");
        assert_ne!(one["event"]["id"], lecture);
        // Not with a start, and not too far.
        assert!(plan(&d, &ctx, "update_event", &json!({ "id": call, "shift_days": 1, "start": "2026-11-26T10:00" })).unwrap_err().contains("leave out start"));
        assert!(plan(&d, &ctx, "update_event", &json!({ "id": call, "shift_days": i64::MAX })).unwrap_err().contains("at most"));
        assert!(plan(&d, &ctx, "update_event", &json!({ "id": call, "shift_minutes": i64::MIN })).unwrap_err().contains("at most"));
        // Huge lengths are refused, not an overflow.
        assert!(plan(&d, &ctx, "create_event", &json!({ "title": "X", "start": "2026-11-24", "duration_minutes": i64::MAX })).unwrap_err().contains("a year"));
    }

    /// Round 45 — the to-do list in bulk: create_tasks, update_tasks, delete_tasks.
    #[test]
    fn tasks_in_bulk() {
        let (mut d, ctx) = setup();
        // The to-do list is off: the tools aren't offered, and a call says where to turn it on.
        for n in ["create_tasks", "update_tasks", "delete_tasks"] {
            assert!(is_task_tool(n) && writes(n) && !known(n, false) && known(n, true), "{n}");
            assert!(plan(&d, &ctx, n, &json!({})).unwrap_err().contains("To-do list"), "{n}");
        }
        d.settings.tasks_enabled = true;

        let made = run(&mut d, &ctx, "create_tasks", json!({ "tasks": [ { "title": "Buy milk", "due": "2026-11-22" }, { "title": "Call mum", "priority": "high" }, { "title": "Read", "minutes": 30 } ] })).unwrap();
        assert_eq!(made["created"], 3);
        let ids: Vec<u64> = made["tasks"].as_array().unwrap().iter().map(|t| t["id"].as_u64().unwrap()).collect();
        assert_eq!(made["tasks"][1]["priority"], "high");
        let err = plan(&d, &ctx, "create_tasks", &json!({ "tasks": [ { "title": "A" }, { "title": "  " } ] })).unwrap_err();
        assert!(err.contains("tasks[1]") && err.contains("Nothing was created"), "{err}");
        assert_eq!(d.tasks.len(), 3);

        // Renamed, moved, ticked off, in one step.
        let p = plan(&d, &ctx, "update_tasks", &json!({ "tasks": [ { "id": ids[0], "title": "Buy oat milk", "due": "" }, { "id": ids[1], "due": "2026-11-23", "priority": "low" }, { "id": ids[2], "done": true } ] })).unwrap();
        assert!(matches!(&p, Plan::Several { parts, .. } if matches!(parts[2], Plan::CompleteTask(_))), "only ticked off: as complete_task");
        let done = apply(&mut d, p, ctx.now).unwrap();
        assert_eq!(done.change, Change::TaskChanged);
        let out = answer(&d, &ctx, &done);
        assert_eq!(out["updated"], 3);
        assert_eq!(out["tasks"][0]["title"], "Buy oat milk");
        assert!(out["tasks"][0].get("due").is_none());
        assert_eq!(out["tasks"][1]["due"], "2026-11-23");
        assert_eq!(out["tasks"][2]["completed"], "2026-11-21T10:00");
        assert!(d.task(ids[2]).unwrap().done);
        // Opened again.
        run(&mut d, &ctx, "update_tasks", json!({ "tasks": [ { "id": ids[2], "done": false } ] })).unwrap();
        assert!(!d.task(ids[2]).unwrap().done && d.task(ids[2]).unwrap().completed_at.is_none());
        // Each task once; nothing to change is said so.
        assert!(plan(&d, &ctx, "update_tasks", &json!({ "tasks": [ { "id": ids[0], "title": "A" }, { "id": ids[0], "notes": "B" } ] })).unwrap_err().contains("both change task"));
        assert!(matches!(plan(&d, &ctx, "update_tasks", &json!({ "tasks": [ { "id": ids[0], "title": "Buy oat milk" } ] })), Ok(Plan::Answer(_))));
        let err = plan(&d, &ctx, "update_tasks", &json!({ "tasks": [ { "id": ids[0], "title": "X" }, { "id": 777_777, "title": "Y" } ] })).unwrap_err();
        assert!(err.contains("tasks[1]") && err.contains("no task with id 777777") && err.contains("Nothing was changed"), "{err}");
        // A scheduled task's due date follows its block: say so, don't let it quietly come undone.
        let block = run(&mut d, &ctx, "create_event", json!({ "title": "Read", "start": "2026-11-26T18:00" })).unwrap()["event"]["id"].as_u64().unwrap();
        d.event_mut(block).unwrap().task = Some(ids[2]);
        let err = plan(&d, &ctx, "update_tasks", &json!({ "tasks": [ { "id": ids[2], "due": "2026-11-28" } ] })).unwrap_err();
        assert!(err.contains("update_event") && err.contains(&format!("event {block}")), "{err}");
        assert_eq!(run(&mut d, &ctx, "list_tasks", json!({})).unwrap()["tasks"][2]["event_id"], block);

        // Deleted: all or nothing, an id twice once; the calendar block stays.
        let before = d.clone();
        let err = plan(&d, &ctx, "delete_tasks", &json!({ "ids": [ids[0], 31_337] })).unwrap_err();
        assert!(err.contains("ids[1]") && err.contains("Nothing was deleted"), "{err}");
        assert_eq!(d, before);
        let gone = run(&mut d, &ctx, "delete_tasks", json!({ "ids": [ids[0], ids[2], ids[0]] })).unwrap();
        assert_eq!(gone["deleted"], 2);
        assert_eq!(gone["tasks"][1]["title"], "Read");
        assert_eq!(gone["skipped"][0]["index"], 2);
        assert_eq!(d.tasks.len(), 1);
        assert_eq!(d.event(block).unwrap().task, None, "the block stays, unlinked");
        let many: Vec<u64> = vec![ids[1]; 101];
        assert!(plan(&d, &ctx, "delete_tasks", &json!({ "ids": many })).unwrap_err().contains("At most 100"));
        assert!(plan(&d, &ctx, "create_tasks", &json!({ "tasks": [] })).unwrap_err().contains("empty"));
    }

    /// Round 45 — a bulk change goes in whole or not at all, even if the data changed after
    /// it was planned.
    #[test]
    fn a_bulk_change_is_all_or_nothing_when_applied() {
        let (mut d, ctx) = setup();
        let a = run(&mut d, &ctx, "create_event", json!({ "title": "A", "start": "2026-11-24T10:00" })).unwrap()["event"]["id"].as_u64().unwrap();
        let b = run(&mut d, &ctx, "create_event", json!({ "title": "B", "start": "2026-11-24T12:00" })).unwrap()["event"]["id"].as_u64().unwrap();
        let p = plan(&d, &ctx, "delete_events", &json!({ "events": [a, b] })).unwrap();
        d.remove_event(b);
        let before = d.clone();
        assert!(apply(&mut d, p, ctx.now).is_none());
        assert_eq!(d, before, "A is still there");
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
