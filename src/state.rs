//! Reactive application state shared through context.

use std::cell::Cell;
use std::rc::Rc;

use chrono::{Duration, NaiveDate, NaiveDateTime};
use dioxus::html::geometry::PixelsVector2D;
use dioxus::html::ScrollBehavior;
use dioxus::prelude::*;

use crate::cal::{self, add_months, month_grid, start_of_week};
use crate::i18n::{tr, Tr};
use crate::model::{snap, Category, Data, Event, Id, Lang, Repeat, View};
use crate::platform;

/// Height of one hour in the time grid, in CSS pixels. Must match `--hour` in style.css.
/// Height of one hour in the time grid, in px (Customization → density; keep CSS --hour in sync).
static HOUR_PX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(52);

pub fn hour_h() -> f64 {
    HOUR_PX.load(std::sync::atomic::Ordering::Relaxed) as f64
}

pub fn set_hour_h(px: u32) {
    HOUR_PX.store(px.clamp(36, 96), std::sync::atomic::Ordering::Relaxed);
}
const HISTORY: usize = 120;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Anim {
    #[default]
    Fade,
    Next,
    Prev,
    Zoom,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sel {
    pub id: Id,
    /// Start date of the selected occurrence.
    pub date: NaiveDate,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Choice {
    Move { id: Id, date: NaiveDate, delta: Duration },
    Resize { id: Id, date: NaiveDate, delta: Duration },
    Delete { id: Id, date: NaiveDate },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Ui {
    pub view: View,
    pub anchor: NaiveDate,
    pub anim: Anim,
    pub nav_seq: u64,
    pub sel: Option<Sel>,
    /// Undo snapshot already taken for the current editing session.
    pub edit_snap: bool,
    /// Freshly created: focus the title field.
    pub fresh: bool,
    pub palette: bool,
    pub palette_seq: u64,
    pub settings: bool,
    pub help: bool,
    pub sidebar: bool,
    pub choice: Option<Choice>,
    pub show_done: bool,
    /// A just-created event as it was created + undo depth at that moment.
    /// If it is still untouched when the user moves on, it is quietly removed.
    pub fresh_snap: Option<(Event, usize)>,
    /// Inspector in edit mode (otherwise a read-only card is shown).
    pub editing: bool,
    /// Where the event was clicked (anchors the info card).
    pub pop_at: Option<(f64, f64)>,
    /// Most recently created event / task (plays an entrance animation once).
    pub born: Option<Id>,
    /// Move keyboard focus into the editor (or back to the card) when it mounts next; cleared
    /// by whichever takes it, so later cards don't grab the focus (⌫ would stop deleting).
    pub focus_req: bool,
    /// Round 42 — a phone's new event, not saved yet: its editor is the compact sheet along the
    /// foot of the screen and the grid shows it as a box with handles (ui/quick_create.rs).
    /// Save keeps it; ×, a tap elsewhere on the grid or a swipe down leave nothing behind.
    pub quick: bool,
    /// …and that sheet pulled up into the whole editor.
    pub quick_full: bool,
    /// Settings tab to open next time (index into the tab list; reset after use).
    pub settings_tab: usize,
    /// Text to start quick add with (taken once when the palette opens).
    pub palette_prefill: String,
    /// Bumped to remount the settings sheet (e.g. "New calendar" while it is open).
    pub settings_seq: u64,
    /// Files that could not be read (shown in the import sheet).
    pub import_errors: Vec<String>,
    /// The import sheet is open.
    pub import: bool,
    pub import_mode: ImportMode,
    /// Bumped to start the import sheet afresh (e.g. switching flavour while it is open).
    pub import_seq: u64,
    /// Files waiting for the import sheet (name, bytes) — from drag & drop or a file picker.
    pub import_files: Vec<(String, std::rc::Rc<Vec<u8>>)>,
    /// Calendar that was just created (its settings row gets focus).
    pub new_cal: Option<Id>,
    /// Calendar whose settings row should open (without focusing the name).
    pub cal_open: Option<Id>,
    /// The ⋯ menu of a calendar in the sidebar: (calendar, x, y) in window coordinates.
    pub cal_menu: Option<(Id, f64, f64)>,
    /// The "+" menu beside "Other calendars" (subscribe / import / open a link), at (x, y).
    pub others_menu: Option<(f64, f64)>,
    /// The share sheet for a calendar.
    pub share_cal: Option<Id>,
    /// Bumped when a background photo changes (reloads it).
    pub photo_rev: u64,
    /// A look that was just reset (toast seq, look index): its background file is deleted once
    /// the toast's Undo is gone, unless Undo or a new file came first.
    pub look_reset: Option<(u64, usize)>,
    /// The feature tour: which slide is showing (None = not running), and fading out.
    pub tour: Option<usize>,
    pub tour_closing: bool,
    /// A calendar someone shared (from a link). `Some(None)` = ask to paste a link.
    pub incoming: Option<Option<crate::share::Shared>>,
    /// A link that could not be read: shown in the paste field with an error.
    pub incoming_text: String,
    /// The morning summary card is showing.
    pub summary: bool,
    /// The print sheet is open / what was last sent to the printer.
    pub print: bool,
    pub print_job: Option<crate::ui::print::PrintJob>,
    /// The wider view (week, 4 days, month, year) to go back to from the day view,
    /// e.g. by clicking the day's header again.
    pub last_wide: View,
    /// …and where that view was (so "4 Days" comes back to the same four days).
    pub last_wide_anchor: NaiveDate,
    /// The "Subscribe by link" sheet is open, with this link filled in (may be empty).
    pub subscribe: Option<String>,
    /// Subscribed calendars whose feed is being read right now.
    pub feeds_busy: Vec<Id>,
    /// "Join sync?" for a pairing link that was opened; `Some(None)` = paste a link or code.
    pub sync_join: Option<Option<crate::sync::Invite>>,
}

/// What the import sheet brings in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ImportMode {
    /// Decide from the dropped files (events → calendar, only tasks → tasks).
    #[default]
    Auto,
    /// Calendar files into a calendar the user picks.
    Calendar,
    /// Task lists into the to-do list.
    Tasks,
}

fn next_toast_seq() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Toast {
    pub msg: String,
    pub seq: u64,
    pub undo: bool,
    /// Undo puts this look back (index, look as it was) instead of stepping back the
    /// calendar: looks are preferences, which history leaves out.
    pub look: Option<(usize, crate::model::Look)>,
    /// A file just saved (desktop): the toast offers to show it in Finder / Explorer.
    pub reveal: Option<std::path::PathBuf>,
    /// Round 16 — a button of its own ("Restart" for a downloaded update, "Reload" on the web).
    pub action: Option<ToastAction>,
}

/// Round 16 — what a toast's own button does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastAction {
    /// Desktop: restart into the downloaded update (`update::service::restart`).
    #[cfg_attr(not(feature = "desktop"), allow(dead_code))]
    Restart,
    /// Web: reload onto the new build the service worker brought.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Reload,
    /// Desktop: a newer version is out, but this copy can't install it: the website.
    #[cfg_attr(not(feature = "desktop"), allow(dead_code))]
    Download,
}

/// An in-app reminder banner.
#[derive(Clone, PartialEq, Debug)]
pub struct Banner {
    pub id: Id,
    pub date: NaiveDate,
    pub title: String,
    pub when: String,
    pub seq: u64,
    /// When it came on screen (steady clock, ms; see [`banner_clock`]). None while it waits in
    /// the "+N" line.
    pub shown_since: Option<f64>,
    /// "+N" was clicked while this was in the stack: the whole stack shows (a newer reminder
    /// folds it again).
    pub all: bool,
}

/// Reminder banners on screen at once; the rest of the stack is summed up in a "+N" line.
pub const BANNERS_SHOWN: usize = 3;
/// How long a reminder banner stays on screen.
const BANNER_MS: u32 = 12_000;

thread_local! {
    /// The newest run of the banners' clock (an older timer that wakes up just stops).
    static BANNER_GEN: Cell<u64> = const { Cell::new(0) };
    /// A mouse pointer rests on the reminder stack.
    static BANNER_HOVER: Cell<bool> = const { Cell::new(false) };
}

/// Is the whole stack open ("+N" clicked)?
pub fn stack_unfolded(stack: &[Banner]) -> bool {
    stack.last().is_some_and(|b| b.all)
}

/// The banners to draw from the stack (oldest first, as pushed), newest on top, and how many
/// more there are. `all`: the "+N" line was clicked.
pub fn banners_shown(stack: &[Banner], all: bool) -> (Vec<Banner>, usize) {
    let n = if all { stack.len() } else { stack.len().min(BANNERS_SHOWN) };
    (stack.iter().rev().take(n).cloned().collect(), stack.len() - n)
}

/// The stack's clock at `now` (steady ms). A banner's time runs from when it is on screen, not
/// from when its reminder fired: one folded into "+N" waits its turn (its time starts over when
/// it shows again), and a banner on screen goes [`BANNER_MS`] after it came. Returns when to
/// look again (None: nothing left).
pub fn banner_clock(stack: &mut Vec<Banner>, now: f64) -> Option<f64> {
    fn mark(stack: &mut [Banner], now: f64) {
        let n = stack.len();
        let shown = if stack_unfolded(stack) { n } else { n.min(BANNERS_SHOWN) };
        for (i, b) in stack.iter_mut().enumerate() {
            if i + shown >= n {
                b.shown_since.get_or_insert(now);
            } else {
                b.shown_since = None;
            }
        }
    }
    let ms = f64::from(BANNER_MS);
    mark(stack, now);
    stack.retain(|b| b.shown_since.is_none_or(|t| now - t < ms));
    // The ones that move up into view start now.
    mark(stack, now);
    stack.iter().filter_map(|b| b.shown_since).map(|t| t + ms).reduce(f64::min)
}

/// The pointer left the stack: banners whose time ran out while it rested there get a few
/// seconds more (they don't vanish the moment you look away).
pub fn banner_grace(stack: &mut [Banner], now: f64) {
    let latest = now - f64::from(BANNER_MS) + 3000.0;
    for t in stack.iter_mut().filter_map(|b| b.shown_since.as_mut()) {
        *t = t.max(latest);
    }
}

/// Take banner `seq` off the stack (closed, clicked or its time is up). False if it was gone.
pub fn drop_banner(stack: &mut Vec<Banner>, seq: u64) -> bool {
    let n = stack.len();
    stack.retain(|b| b.seq != seq);
    stack.len() != n
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, p: (f64, f64)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum DragKind {
    /// Drag on empty grid space to create an event.
    Create { day: NaiveDate },
    /// Move a timed event in the time grid.
    Move { id: Id, date: NaiveDate, start: NaiveDateTime, end: NaiveDateTime },
    /// Drag the bottom edge of a timed event.
    Resize { id: Id, date: NaiveDate, start: NaiveDateTime, end: NaiveDateTime },
    /// Move an event between days (month view, all-day row).
    DayMove { id: Id, date: NaiveDate, start: NaiveDateTime, end: NaiveDateTime, month: bool },
    /// A task dragged from the sidebar.
    Task { task: Id, title: String, minutes: u32 },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Drag {
    pub kind: DragKind,
    pub origin: (f64, f64),
    pub cur: (f64, f64),
    pub active: bool,
    pub grid: Option<Rect>,
    pub month: Option<Rect>,
    /// Visible part of the time grid (the scroller).
    pub view: Option<Rect>,
    /// Round 19 — started by a finger: it becomes a drag only after a long press (POINTER_JS
    /// sends "lp"); moving first is a scroll or a swipe, and the press is dropped.
    pub touch: bool,
}

/// What a drag would do if released now.
#[derive(Clone, PartialEq, Debug)]
pub enum Preview {
    /// Timed block in the time grid.
    Block { day: NaiveDate, start: NaiveDateTime, end: NaiveDateTime },
    /// Highlight a whole day (month view / all-day row).
    Day { date: NaiveDate },
    /// Floating chip under the cursor, not over a target.
    Free,
}

#[derive(Clone, Default)]
pub struct Geom {
    pub grid: Option<Rc<MountedData>>,
    pub month: Option<Rc<MountedData>>,
    pub scroller: Option<Rc<MountedData>>,
}

#[derive(Clone, Copy)]
pub struct App {
    pub data: Signal<Data>,
    pub ui: Signal<Ui>,
    pub drag: Signal<Option<Drag>>,
    pub toast: Signal<Option<Toast>>,
    pub now: Signal<NaiveDateTime>,
    pub undo: Signal<Vec<Data>>,
    pub redo: Signal<Vec<Data>>,
    pub geom: Signal<Geom>,
    /// Where the last theme switch was clicked (origin of the circular reveal).
    pub theme_origin: Signal<Option<(f64, f64)>>,
    /// Reminder banners on screen, in the order they came (several can fire in one minute).
    pub banner: Signal<Vec<Banner>>,
    /// The OS prefers a dark appearance (resolves Theme::System).
    pub system_dark: Signal<bool>,
    /// Reminders already shown: (event, occurrence start, minutes before).
    pub fired: Signal<Vec<(Id, NaiveDateTime, i64)>>,
    /// Today's date — changes once a day, so things that only need the date (month grids,
    /// task lists) don't redraw every minute along with the clock.
    pub today: Memo<NaiveDate>,
    /// Pixels per hour of the time grid (from the active look). Reading it keeps
    /// [`hour_h`] up to date and redraws the reader when the density changes.
    pub hour: Memo<u32>,
}

/// App::init changed the loaded data (first run, upgrade, expired trash…): save it once.
pub static INIT_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The saved calendar couldn't be read (see `platform::keep_unreadable`), so nothing is
/// written over it: 1 = until you change something yourself (a copy of it was kept),
/// 2 = for this whole session (no copy could be kept).
static SAVE_HOLD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Is saving held back (see [`SAVE_HOLD`])?
pub fn saves_held() -> bool {
    SAVE_HOLD.load(std::sync::atomic::Ordering::Relaxed) != 0
}

/// You changed your calendar or a setting: a calendar that couldn't be read, and was copied
/// aside, may be saved over now. (Start-up's own changes — holidays, the morning summary —
/// never count.)
pub fn user_changed() {
    let _ = SAVE_HOLD.compare_exchange(1, 0, std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed);
}

pub fn use_app() -> App {
    use_context::<App>()
}

/// Round 18 — [`App::default_calendar`] on any `Data` (the quick-add panel previews the
/// calendar from its own copy).
pub fn default_calendar_in(d: &Data, hint: Option<Category>) -> Id {
    // A calendar open as a project takes everything new.
    if let Some(f) = d.focus().filter(|f| !d.is_read_only(*f)) {
        return f;
    }
    let writable = |id: &Id| !d.is_read_only(*id);
    if let Some(id) = hint.and_then(|k| d.calendar_of_kind(k)) {
        if !d.is_hidden(id) && writable(&id) {
            return id;
        }
    }
    d.calendars
        .iter()
        .map(|c| c.id)
        .find(|id| !d.is_hidden(*id) && writable(id))
        .or_else(|| d.calendars.iter().map(|c| c.id).find(writable))
        .or_else(|| d.calendars.iter().find(|c| !crate::holiday_cal::is_holidays(c)).map(|c| c.id))
        .or_else(|| d.calendars.first().map(|c| c.id))
        .unwrap_or(0)
}

impl App {
    pub fn init() -> App {
        // The chosen time zone must be in place before "now" (and today's date) is read.
        let loaded = platform::load();
        // A saved calendar this version can't read is never replaced by the example one: a
        // copy of it is kept, Mono starts empty, and nothing is written until you change
        // something yourself.
        let unreadable = if loaded.is_none() { platform::keep_unreadable() } else { None };
        platform::set_time_zone(loaded.as_ref().and_then(|d| d.settings.time_zone.as_deref()));
        let now = platform::now();
        let now_sig = Signal::new(now);
        // Did start-up change anything that must be written back? (Otherwise nothing is
        // re-saved on launch.)
        let mut dirty = (loaded.is_none() && unreadable.is_none()) || crate::model::MIGRATED.swap(false, std::sync::atomic::Ordering::Relaxed);
        let mut data = match loaded {
            Some(d) => d,
            None if unreadable.is_some() => Data::blank(),
            // A new user starts with an empty calendar: no example events or tasks.
            None => Data::fresh(),
        };
        let trash = data.trash.len();
        data.purge_trash(now);
        dirty |= data.trash.len() != trash;
        // First run: follow the system language until the user picks one.
        if !data.settings.lang_chosen && data.settings.lang == crate::model::Lang::En {
            if let Some(l) = platform::system_lang().and_then(|t| crate::model::Lang::from_tag(&t)) {
                dirty |= data.settings.lang != l;
                data.settings.lang = l;
            }
        }
        if let Some(u) = &unreadable {
            dirty = false;
            SAVE_HOLD.store(if u.kept { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
        }
        INIT_DIRTY.store(dirty, std::sync::atomic::Ordering::Relaxed);
        let saved_wide = data.settings.last_wide;
        // The grid's hour height is right from the very first frame.
        set_hour_h(data.settings.hour_px());
        let width = platform::viewport_width().unwrap_or(1440.0);
        // Phones open on the 4-day view (seven slivers are too narrow, one day too little);
        // narrow screens start with the sidebar hidden.
        let view = if width < 640.0 && matches!(data.settings.view, View::Week | View::Day) { View::Days } else { data.settings.view };
        let data_sig = Signal::new(data);
        let app = App {
            data: data_sig,
            hour: Memo::new(move || {
                let px = data_sig.read().settings.hour_px();
                set_hour_h(px);
                px
            }),
            ui: Signal::new(Ui {
                view,
                anchor: now.date(),
                anim: Anim::Fade,
                nav_seq: 0,
                sel: None,
                edit_snap: false,
                fresh: false,
                palette: false,
                palette_seq: 0,
                settings: false,
                help: false,
                sidebar: width >= 980.0,
                choice: None,
                show_done: false,
                fresh_snap: None,
                editing: false,
                pop_at: None,
                born: None,
                focus_req: false,
                quick: false,
                quick_full: false,
                settings_tab: 0,
                palette_prefill: String::new(),
                settings_seq: 0,
                import_errors: vec![],
                import: false,
                import_mode: ImportMode::Auto,
                import_seq: 0,
                import_files: vec![],
                new_cal: None,
                cal_open: None,
                cal_menu: None,
                others_menu: None,
                share_cal: None,
                incoming: None,
                incoming_text: String::new(),
                last_wide: if view == View::Day { saved_wide.unwrap_or(View::Week) } else { view },
                last_wide_anchor: now.date(),
                summary: false,
                print: false,
                print_job: None,
                tour: None,
                tour_closing: false,
                photo_rev: 0,
                look_reset: None,
                subscribe: None,
                feeds_busy: vec![],
                sync_join: None,
            }),
            drag: Signal::new(None),
            toast: Signal::new(None),
            now: now_sig,
            today: Memo::new(move || now_sig.read().date()),
            undo: Signal::new(vec![]),
            redo: Signal::new(vec![]),
            geom: Signal::new(Geom::default()),
            theme_origin: Signal::new(None),
            banner: Signal::new(vec![]),
            system_dark: Signal::new(true),
            fired: Signal::new(vec![]),
        };
        if let Some(u) = unreadable {
            app.notify_unreadable(u);
        }
        app
    }

    /// Mutate UI state from anywhere (closures capture `App` immutably).
    pub fn with_ui(self, f: impl FnOnce(&mut Ui)) {
        let mut s = self.ui;
        f(&mut s.write());
    }

    pub fn sound(&self, s: crate::sound::Sound) {
        crate::sound::play(&self.data.peek().settings, s);
    }

    pub fn set_theme(self, theme: crate::model::Theme, origin: Option<(f64, f64)>) {
        if self.data.peek().settings.theme == theme && !self.data.peek().settings.day_night {
            return;
        }
        let mut o = self.theme_origin;
        o.set(origin);
        self.sound(crate::sound::Sound::Theme);
        user_changed();
        let mut data = self.data;
        let mut d = data.write();
        d.settings.theme = theme;
        d.settings.day_night = false;
    }

    /// Round 48 — "Day and night": light by day, dark after sunset, until a theme is chosen.
    pub fn set_day_night(self, origin: Option<(f64, f64)>) {
        if self.data.peek().settings.day_night {
            return;
        }
        let mut o = self.theme_origin;
        o.set(origin);
        self.sound(crate::sound::Sound::Theme);
        user_changed();
        let mut data = self.data;
        data.write().settings.day_night = true;
    }

    pub fn set_palette(self, palette: crate::model::Palette, origin: Option<(f64, f64)>) {
        if self.data.peek().settings.palette == palette {
            return;
        }
        let mut o = self.theme_origin;
        o.set(origin);
        self.sound(crate::sound::Sound::Theme);
        user_changed();
        let mut data = self.data;
        data.write().settings.palette = palette;
    }

    /// Whether the UI currently looks dark.
    pub fn is_dark(&self) -> bool {
        match self.data.read().settings.theme_at(*self.now.read()) {
            crate::model::Theme::Dark => true,
            crate::model::Theme::Light => false,
            crate::model::Theme::System => *self.system_dark.read(),
        }
    }

    /// Calendar for something new: the built-in one for `hint` unless it is hidden or gone,
    /// otherwise the first visible calendar.
    pub fn default_calendar(&self, hint: Option<Category>) -> Id {
        default_calendar_in(&self.data.peek(), hint)
    }

    /// "Project" mode: show only `cal` (None = all calendars again).
    pub fn set_focus(self, cal: Option<Id>) {
        let mut data = self.data;
        data.write().settings.focus_calendar = cal;
        if let Some(c) = cal {
            data.write().settings.hidden_calendars.retain(|h| *h != c);
        }
        self.sound(crate::sound::Sound::Theme);
        self.fix_selection();
    }

    /// Say that a calendar can't be changed (shared with you, or subscribed by link).
    pub fn read_only_notice(self, cal: Id) {
        let subscribed = self.data.peek().calendar(cal).is_some_and(|c| c.is_subscribed());
        let msg = if subscribed { self.t().sub_ro_hint } else { self.t().read_only_hint };
        self.notify(msg, false);
    }

    /// Add a calendar (undoable) and return its id.
    pub fn add_calendar(self, name: String, icon: crate::model::CalIcon) -> Id {
        let mut id = 0;
        self.commit(|d| {
            id = d.new_id();
            let color = d.free_color();
            d.calendars.push(crate::model::Calendar { id, name, kind: None, color, icon, ..Default::default() });
        });
        id
    }

    /// Delete a calendar together with its events (undoable). The last calendar stays.
    pub fn delete_calendar(self, id: Id) {
        // Your last own calendar stays (shared and holiday calendars don't count).
        let own = |d: &Data| d.calendars.iter().filter(|c| !c.read_only && !crate::holiday_cal::is_holidays(c)).count();
        let deleting_own = self.data.peek().calendar(id).is_some_and(|c| !c.read_only && !crate::holiday_cal::is_holidays(c));
        if deleting_own && own(&self.data.peek()) <= 1 {
            return;
        }
        let now = *self.now.peek();
        // Removing the holidays calendar switches holidays off (else it would come back).
        let holidays = self.data.peek().calendar(id).is_some_and(crate::holiday_cal::is_holidays);
        if holidays {
            let mut data = self.data;
            let lang = self.lang();
            let today = now.date();
            let mut d = data.write();
            d.settings.holidays = crate::model::HolidayPref::Off;
            crate::holiday_cal::sync(&mut d, None, lang, today);
            drop(d);
            self.fix_selection();
            return;
        }
        // Unsubscribing: this undo step keeps the feed's events, so undo brings them back.
        let keep = if self.data.peek().calendar(id).is_some_and(|c| c.is_subscribed()) {
            crate::subscribe::KeepFeeds::One(id)
        } else {
            crate::subscribe::KeepFeeds::None
        };
        self.commit_keeping(keep, |d| {
            let subscribed = d.calendar(id).is_some_and(|c| c.is_subscribed());
            d.calendars.retain(|c| c.id != id);
            if subscribed {
                // Unsubscribing: the events were the feed's, not yours (undo brings them back).
                d.events.retain(|e| e.calendar != id);
                return;
            }
            // Its events go to "Recently deleted" (put back into another calendar).
            let gone: Vec<Id> = d.events.iter().filter(|e| e.calendar == id).map(|e| e.id).collect();
            for e in gone {
                d.trash_event(e, now);
            }
        });
        let mut data = self.data;
        data.write().settings.hidden_calendars.retain(|h| *h != id);
        self.fix_selection();
    }

    /// Play the entrance animation for `id` once.
    pub fn mark_born(self, id: Id) {
        self.with_ui(|u| u.born = Some(id));
        dioxus::core::spawn_forever(async move {
            platform::sleep_ms(900).await;
            self.with_ui(|u| {
                if u.born == Some(id) {
                    u.born = None;
                }
            });
        });
    }

    /// Text size in percent (Settings → Appearance; ⌘+ / ⌘− / ⌘0 in the desktop app).
    pub fn set_text_size(self, pct: u16) {
        let pct = pct.clamp(crate::model::TEXT_SIZES[0], crate::model::TEXT_SIZES[crate::model::TEXT_SIZES.len() - 1]);
        if self.data.peek().settings.text_size == pct {
            return;
        }
        user_changed();
        let mut data = self.data;
        data.write().settings.text_size = pct;
    }

    /// One text size step bigger (+1), smaller (−1) or back to 100 % (0), with a short note.
    pub fn step_text_size(self, dir: i32) {
        let next = self.data.peek().settings.text_size_step(dir);
        let changed = next != self.data.peek().settings.text_size;
        self.set_text_size(next);
        if changed || dir == 0 {
            let t = self.t();
            self.notify(&format!("{} · {}", t.text_size, t.pct.replace("{n}", &next.to_string())), false);
        }
    }

    /// Dark ↔ light (System resolves to the opposite of what is shown now).
    pub fn toggle_theme(self, origin: Option<(f64, f64)>) {
        use crate::model::Theme;
        let next = if self.is_dark() { Theme::Light } else { Theme::Dark };
        self.set_theme(next, origin);
    }

    /// Fire reminders that are due (called from the clock loop). Each reminder of an
    /// occurrence fires once.
    pub fn check_reminders(self, now: NaiveDateTime) {
        if !self.data.peek().settings.notifications {
            return;
        }
        let today = now.date();
        // Reminders can be up to four weeks ahead: look that far for occurrences.
        let horizon = data_reminder_horizon(&self.data.peek());
        let due: Vec<(Id, NaiveDateTime, NaiveDate, bool, String, i64)> = {
            let data = self.data.peek();
            let fired = self.fired.peek();
            // (Round 15 perf: only events with a reminder are expanded.)
            cal::occurrences_where(&data, today, today + Duration::days(horizon), |e| e.has_reminders())
                .into_iter()
                .flat_map(|(o, e)| {
                    let title = if e.title.trim().is_empty() { self.t().new_event.to_string() } else { e.title.clone() };
                    // (Negative: later on an all-day event's own day.)
                    e.alarms()
                        .into_iter()
                        .filter(|&r| {
                            let at = o.start - Duration::minutes(r);
                            // Due now, and not something that was due long ago (e.g. after a reload).
                            let fresh = now >= at && now - at < Duration::minutes(2) && now < o.end;
                            fresh && !fired.contains(&(o.id, o.start, r))
                        })
                        .map(|r| (o.id, o.start, o.date, o.all_day, title.clone(), r))
                        .collect::<Vec<_>>()
                })
                .collect()
        };
        // One chime for everything that fires in this minute, not one per reminder.
        let mut chime = false;
        let mut fired_any = false;
        for (id, start, date, all_day, title, r) in due {
            let mut f = self.fired;
            f.write().push((id, start, r));
            // Rounded up: fired on time, a "10 minutes before" reminder says 10, not 9.
            let mins = ((start - now).num_seconds() + 59).div_euclid(60);
            let when = reminder_when(self.lang(), mins, start, all_day, today, self.data.peek().settings.use_24h);
            // The macOS app hands reminders to the system ahead of time: then the system shows
            // this one itself (and, unless Mono's window is in front, plays its own sound — in
            // front too when it came late).
            // Turned off for Mono in System Settings: no notification from Mono either.
            #[cfg(all(feature = "desktop", target_os = "macos"))]
            let (by_system, system_sound) = {
                let c = crate::mac_notify::covers_reminder(id, start, r);
                (c || crate::mac_notify::denied(), c && crate::mac_notify::system_sounds_reminder(id, start, r))
            };
            #[cfg(not(all(feature = "desktop", target_os = "macos")))]
            let (by_system, system_sound) = (false, false);
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // Each reminder gets a banner of its own (two can come due in the same minute).
            let mut b = self.banner;
            b.write().push(Banner { id, date, title: title.clone(), when: when.clone(), seq, shown_since: None, all: false });
            chime |= !system_sound;
            if !by_system {
                platform::notify(&title, &when);
            }
            fired_any = true;
        }
        if fired_any {
            self.banners_changed();
        }
        if chime {
            self.sound(crate::sound::Sound::Reminder);
        }
    }

    /// Run the reminder banners' clock ([`banner_clock`]) now, and again when the next banner's
    /// time is up. Call after the stack changed: a reminder fired, one was closed, "+N" opened.
    pub fn banners_changed(self) {
        let mut b = self.banner;
        let now = platform::mono_ms();
        let mut stack = b.peek().clone();
        let next = banner_clock(&mut stack, now);
        if stack.is_empty() {
            // Gone from under the pointer: no "leave" comes.
            BANNER_HOVER.with(|h| h.set(false));
        }
        if *b.peek() != stack {
            *b.write() = stack;
        }
        // Only the newest timer goes on.
        let gen = BANNER_GEN.with(|g| {
            g.set(g.get() + 1);
            g.get()
        });
        let Some(at) = next else { return };
        dioxus::core::spawn_forever(async move {
            platform::sleep_ms((at - now).clamp(0.0, f64::from(BANNER_MS)) as u32 + 30).await;
            // While the pointer rests on the stack nothing goes: read it in peace.
            while BANNER_HOVER.with(Cell::get) && BANNER_GEN.with(Cell::get) == gen {
                platform::sleep_ms(1000).await;
            }
            if BANNER_GEN.with(Cell::get) == gen {
                self.banners_changed();
            }
        });
    }

    /// The pointer (a mouse, not a finger) is on the reminder stack, or left it.
    pub fn banners_hovered(self, on: bool) {
        BANNER_HOVER.with(|h| h.set(on));
        if !on {
            let mut b = self.banner;
            let mut stack = b.peek().clone();
            banner_grace(&mut stack, platform::mono_ms());
            if *b.peek() != stack {
                *b.write() = stack;
            }
            self.banners_changed();
        }
    }

    /// Send the morning summary notification when its time has come (once a day).
    pub fn check_summary(self, now: NaiveDateTime) {
        if !crate::summary::notification_due(&self.data.peek(), now) {
            return;
        }
        let lang = self.lang();
        let (title, body) = crate::summary::notification(lang, &self.data.peek(), now, self.t().new_event);
        let mut data = self.data;
        data.write().settings.summary_sent = Some(now.date());
        // The macOS app scheduled it with the system, which has shown it already (or Mono may
        // not notify at all).
        #[cfg(all(feature = "desktop", target_os = "macos"))]
        let by_system = crate::mac_notify::covers_summary(&self.data.peek().settings, now.date()) || crate::mac_notify::denied();
        #[cfg(not(all(feature = "desktop", target_os = "macos")))]
        let by_system = false;
        if !by_system {
            platform::notify(&title, &body);
            // (Shown by the system, the notification brings its own sound.)
            crate::sound::play_summary(&self.data.peek().settings, true);
        }
    }

    /// Show only this calendar; if it already is the only one shown, show all again.
    pub fn solo_calendar(self, id: Id) {
        let mut data = self.data;
        let mut d = data.write();
        let others: Vec<Id> = d.calendars.iter().map(|c| c.id).filter(|c| *c != id).collect();
        let already = others.iter().all(|o| d.settings.hidden_calendars.contains(o)) && !d.settings.hidden_calendars.contains(&id);
        d.settings.hidden_calendars = if already { vec![] } else { others };
        drop(d);
        self.fix_selection();
    }

    /// Show / hide a calendar.
    pub fn toggle_calendar(self, id: Id) {
        let mut data = self.data;
        let mut d = data.write();
        let h = &mut d.settings.hidden_calendars;
        if let Some(i) = h.iter().position(|x| *x == id) {
            h.remove(i);
        } else {
            h.push(id);
        }
        drop(d);
        self.fix_selection();
    }

    /// Make sure a calendar something was just put into is visible.
    pub fn reveal_calendar(self, id: Id) {
        if self.data.peek().is_hidden(id) {
            let mut data = self.data;
            let mut d = data.write();
            // Something landed outside the project in focus: show everything again.
            if d.settings.focus_calendar.is_some_and(|f| f != id) {
                d.settings.focus_calendar = None;
            }
            d.settings.hidden_calendars.retain(|h| *h != id);
        }
    }

    /// Open Settings on a given tab (see settings::Tab order).
    pub fn open_settings_tab(self, tab: usize) {
        self.with_ui(|u| {
            u.settings_tab = tab;
            u.settings = true;
            u.settings_seq += 1;
        });
    }

    /// Open the import sheet, optionally with files already chosen / dropped.
    pub fn open_import(self, files: Vec<(String, std::rc::Rc<Vec<u8>>)>) {
        self.with_ui(|u| {
            if !u.import {
                u.import_mode = ImportMode::Auto;
            }
        });
        self.open_import_as(None, files);
    }

    /// Open the import sheet for calendar files or for task lists.
    pub fn open_import_as(self, mode: Option<ImportMode>, files: Vec<(String, std::rc::Rc<Vec<u8>>)>) {
        self.with_ui(|u| {
            if let Some(m) = mode {
                if u.import && u.import_mode != m {
                    // Another flavour while the sheet is open: start over.
                    u.import_seq += 1;
                    u.import_errors.clear();
                }
                u.import_mode = m;
            }
            u.import_files.extend(files);
            u.import = true;
            u.settings = false;
            u.palette = false;
        });
    }

    pub fn open_palette(self) {
        self.with_ui(|u| {
            u.palette = true;
            u.palette_seq += 1;
        });
    }

    /// Open quick add with some text already typed (e.g. "task ").
    pub fn open_palette_with(self, text: &str) {
        self.with_ui(|u| {
            u.palette_prefill = text.to_string();
            u.palette = true;
            u.palette_seq += 1;
        });
    }

    // ---------- reading helpers ----------

    pub fn lang(&self) -> Lang {
        self.data.read().settings.lang
    }
    pub fn t(&self) -> &'static Tr {
        tr(self.lang())
    }
    pub fn today(&self) -> NaiveDate {
        (self.today)()
    }
    pub fn monday(&self) -> bool {
        self.data.read().settings.week_starts_monday
    }
    pub fn h24(&self) -> bool {
        self.data.read().settings.use_24h
    }
    pub fn cal_name(&self, id: Id) -> String {
        let d = self.data.read();
        crate::i18n::cal_name(d.settings.lang, &d, id)
    }

    /// Dates shown as columns of the current view.
    /// From the day view back to the wider view you came from: the same days as before if
    /// `date` is still among them, else the period around `date`.
    pub fn back_to_wide(self, date: NaiveDate) {
        let (view, anchor) = {
            let u = self.ui.peek();
            (u.last_wide, u.last_wide_anchor)
        };
        let st = self.data.peek().settings.clone();
        let before = visible_days(view, anchor, st.week_starts_monday, st.days_count, st.show_weekends);
        let to = if before.contains(&date) { anchor } else { date };
        self.go(to, view);
    }

    pub fn visible_days(&self) -> Vec<NaiveDate> {
        let ui = self.ui.read();
        let monday = self.data.read().settings.week_starts_monday;
        let st = &self.data.peek().settings;
        visible_days(ui.view, ui.anchor, monday, st.days_count, st.show_weekends)
    }

    // ---------- history ----------

    /// Apply a change as one undoable step.
    pub fn commit(self, f: impl FnOnce(&mut Data)) {
        self.commit_keeping(crate::subscribe::KeepFeeds::None, f);
    }

    /// [`App::commit`], keeping the events of the subscribed calendars that `keep` names in
    /// the undo step (history leaves feed events out otherwise: see
    /// [`crate::subscribe::snapshot`]). For changes that remove a subscription or replace the
    /// whole calendar.
    pub fn commit_keeping(mut self, keep: crate::subscribe::KeepFeeds, f: impl FnOnce(&mut Data)) {
        user_changed();
        let snap = crate::subscribe::snapshot(&self.data.peek(), keep);
        {
            let mut d = self.data.write();
            f(&mut d);
            d.sync_task_dates();
        }
        if !crate::subscribe::same_but_feeds(&self.data.peek(), &snap) {
            let mut u = self.undo.write();
            u.push(snap);
            if u.len() > HISTORY {
                u.remove(0);
            }
            self.redo.write().clear();
        }
    }

    /// Live edits from the inspector: one snapshot per editing session.
    pub fn edit(mut self, f: impl FnOnce(&mut Data)) {
        user_changed();
        // This editing session already has its undo step: no need to copy and compare
        // the whole calendar on every keystroke.
        if self.ui.peek().edit_snap {
            let mut d = self.data.write();
            f(&mut d);
            d.sync_task_dates();
            return;
        }
        let snap = crate::subscribe::snapshot(&self.data.peek(), crate::subscribe::KeepFeeds::None);
        {
            let mut d = self.data.write();
            f(&mut d);
            d.sync_task_dates();
        }
        if crate::subscribe::same_but_feeds(&self.data.peek(), &snap) {
            return;
        }
        if !self.ui.peek().edit_snap {
            let mut u = self.undo.write();
            u.push(snap);
            if u.len() > HISTORY {
                u.remove(0);
            }
            drop(u);
            self.redo.write().clear();
            self.ui.write().edit_snap = true;
        }
    }

    pub fn do_undo(mut self) {
        let prev = self.undo.write().pop();
        if let Some(prev) = prev {
            // Round 18: the events that stay glide to their new places (src/ui/delete_fx.rs).
            crate::ui::delete_fx::settle();
            let cur = restore_step(&mut self.data.write(), prev);
            self.redo.write().push(cur);
            self.after_history();
        }
    }

    pub fn do_redo(mut self) {
        let next = self.redo.write().pop();
        if let Some(next) = next {
            crate::ui::delete_fx::settle();
            let cur = restore_step(&mut self.data.write(), next);
            self.undo.write().push(cur);
            self.after_history();
        }
    }

    fn after_history(mut self) {
        {
            let mut data = self.data;
            let mut d = data.write();
            let ids: Vec<Id> = d.calendars.iter().map(|c| c.id).collect();
            d.settings.hidden_calendars.retain(|h| ids.contains(h));
        }
        // Drop a selection that no longer exists.
        let sel = self.ui.peek().sel;
        if let Some(s) = sel {
            if self.data.peek().event(s.id).is_none() {
                self.ui.write().sel = None;
            }
        }
        let mut ui = self.ui.write();
        ui.edit_snap = false;
        ui.fresh = false;
        ui.fresh_snap = None;
        ui.born = None;
        ui.quick = false;
        ui.quick_full = false;
        drop(ui);
        self.fix_selection();
        self.toast.set(None);
    }

    // ---------- feedback ----------

    pub fn notify(self, msg: impl Into<String>, undo: bool) {
        self.show_toast(Toast { msg: msg.into(), seq: next_toast_seq(), undo, look: None, reveal: None, action: None });
    }

    /// Round 16 — a toast with a button of its own, on screen for `ms`.
    #[cfg_attr(not(any(feature = "desktop", target_arch = "wasm32")), allow(dead_code))]
    pub fn notify_action(self, msg: impl Into<String>, action: ToastAction, ms: u32) {
        self.show_toast_for(Toast { msg: msg.into(), seq: next_toast_seq(), undo: false, look: None, reveal: None, action: Some(action) }, ms);
    }

    /// "Look reset · Undo": Undo puts look `idx` back as it `was`. Returns the toast's seq.
    pub fn notify_look_reset(self, idx: usize, was: crate::model::Look) -> u64 {
        let seq = next_toast_seq();
        self.show_toast(Toast { msg: self.t().look_reset_done.to_string(), seq, undo: true, look: Some((idx, was)), reveal: None, action: None });
        seq
    }

    /// Round 18 — the same Undo for another change to a look, in words of its own
    /// ("Sidebar restored · Undo").
    pub fn notify_look_undo(self, idx: usize, was: crate::model::Look, msg: &str) {
        self.show_toast(Toast { msg: msg.to_string(), seq: next_toast_seq(), undo: true, look: Some((idx, was)), reveal: None, action: None });
    }

    /// Hand a file to the user (export, backup). The browser downloads it; the desktop app
    /// saves it into Downloads under a new name each time and says so, with "Show".
    pub fn save_file(self, filename: &str, mime: &str, contents: &str) {
        match platform::download(filename, mime, contents) {
            platform::Saved::Browser => {}
            platform::Saved::File(path) => {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let msg = self.t().saved_to.replace("{f}", &name);
                self.show_toast(Toast { msg, seq: next_toast_seq(), undo: false, look: None, reveal: Some(path), action: None });
            }
            platform::Saved::Failed => {
                let msg = self.t().save_failed;
                self.notify(msg, false);
            }
        }
    }

    /// The saved calendar couldn't be read (start-up): said for a while, with "Show" for the
    /// copy that was kept (desktop).
    fn notify_unreadable(self, u: platform::Unreadable) {
        let t = self.t();
        let msg = if u.kept { t.data_unreadable } else { t.data_unreadable_held };
        self.show_toast_for(Toast { msg: msg.to_string(), seq: next_toast_seq(), undo: false, look: None, reveal: u.copy, action: None }, 15_000);
    }

    fn show_toast(self, toast: Toast) {
        self.show_toast_for(toast, 4200);
    }

    fn show_toast_for(mut self, toast: Toast, ms: u32) {
        let seq = toast.seq;
        self.toast.set(Some(toast));
        let mut toast = self.toast;
        // Not tied to the calling component (it may unmount, e.g. the palette).
        dioxus::core::spawn_forever(async move {
            platform::sleep_ms(ms).await;
            if toast.peek().as_ref().map(|t| t.seq) == Some(seq) {
                toast.set(None);
            }
        });
    }

    // ---------- navigation ----------

    pub fn navigate(mut self, dir: i32) {
        let n = self.data.peek().settings.days_count.clamp(2, 7) as i64;
        let mut ui = self.ui.write();
        ui.anchor = match ui.view {
            View::Day => ui.anchor + Duration::days(dir as i64),
            View::Days => ui.anchor + Duration::days(n * dir as i64),
            View::Week => ui.anchor + Duration::days(7 * dir as i64),
            View::Month => add_months(ui.anchor, dir),
            View::Year => add_months(ui.anchor, 12 * dir),
        };
        ui.anim = if dir > 0 { Anim::Next } else { Anim::Prev };
        ui.nav_seq += 1;
    }

    pub fn go_today(mut self) {
        // The real date, even if the (resting) clock hasn't caught up yet.
        crate::ui::sync_now(self);
        let today = platform::now().date();
        let mut ui = self.ui.write();
        if ui.anchor == today {
            return;
        }
        ui.anim = if today > ui.anchor { Anim::Next } else { Anim::Prev };
        ui.anchor = today;
        ui.nav_seq += 1;
    }

    pub fn set_view(mut self, v: View) {
        {
            let mut ui = self.ui.write();
            if ui.view == v {
                return;
            }
            let wide = (v == View::Day).then(|| (ui.view, ui.anchor));
            if let Some((w, a)) = wide {
                ui.last_wide = w;
                ui.last_wide_anchor = a;
            }
            ui.view = v;
            ui.anim = Anim::Zoom;
            ui.nav_seq += 1;
            drop(ui);
            if let Some((w, _)) = wide {
                self.data.write().settings.last_wide = Some(w);
            }
        }
        self.data.write().settings.view = v;
    }

    pub fn go(mut self, date: NaiveDate, view: View) {
        let mut ui = self.ui.write();
        ui.anim = if ui.view != view {
            Anim::Zoom
        } else if date > ui.anchor {
            Anim::Next
        } else {
            Anim::Prev
        };
        let wide = (view == View::Day && ui.view != View::Day).then(|| (ui.view, ui.anchor));
        ui.anchor = date;
        if ui.view != view {
            if let Some((w, a)) = wide {
                ui.last_wide = w;
                ui.last_wide_anchor = a;
            }
            ui.view = view;
            drop(ui);
            {
                let mut d = self.data.write();
                d.settings.view = view;
                if let Some((w, _)) = wide {
                    d.settings.last_wide = Some(w);
                }
            }
            self.ui.write().nav_seq += 1;
        } else {
            ui.nav_seq += 1;
        }
    }

    // ---------- selection ----------

    pub fn select(mut self, id: Id, date: NaiveDate) {
        let same = self.ui.peek().sel.map(|s| s.id) == Some(id);
        if !same {
            self.drop_abandoned_fresh();
        }
        let mut ui = self.ui.write();
        ui.sel = Some(Sel { id, date });
        if !same {
            ui.edit_snap = false;
            ui.fresh = false;
            ui.editing = false;
            ui.pop_at = None;
            ui.focus_req = false;
        }
    }

    /// Select from a click: show the info card next to the pointer.
    pub fn select_at(self, id: Id, date: NaiveDate, at: (f64, f64)) {
        self.select(id, date);
        self.with_ui(|u| {
            u.pop_at = Some(at);
            u.editing = false;
        });
    }

    /// Open the selected event in the editor.
    pub fn start_editing(self) {
        let sel = self.ui.peek().sel;
        if let Some(s) = sel {
            let ro = { let d = self.data.peek(); d.event(s.id).filter(|e| d.is_read_only(e.calendar)).map(|e| e.calendar) };
            if let Some(cal) = ro {
                self.read_only_notice(cal);
                return;
            }
        }
        self.with_ui(|u| {
            if u.sel.is_some() && !u.editing {
                u.editing = true;
                u.edit_snap = false;
                u.focus_req = true;
            }
        });
    }

    /// Leave the editor, back to the info card.
    pub fn stop_editing(self) {
        // Round 42 — Done on a phone's new event (its title's Return) is its Save.
        if self.ui.peek().quick {
            self.quick_save();
            return;
        }
        let fresh_untouched = {
            let ui = self.ui.peek();
            ui.fresh_snap
                .as_ref()
                .map(|(e, _)| self.data.peek().event(e.id) == Some(e))
                .unwrap_or(false)
        };
        if fresh_untouched {
            self.deselect();
        } else {
            self.with_ui(|u| {
                u.editing = false;
                u.fresh = false;
                u.fresh_snap = None;
                u.focus_req = true;
            });
        }
    }

    /// Bring a time of day into view in the time grid when it is off screen (e.g. an evening
    /// event picked in the sidebar while the grid shows the morning). Run a moment later, so a
    /// grid that is still being opened has taken its own first position.
    pub fn reveal_time(self, at: NaiveDateTime) {
        let y = crate::model::minutes_of(at) as f64 / 60.0 * hour_h();
        dioxus::prelude::document::eval(&format!(
            "setTimeout(() => {{ const s = document.querySelector('.tg-scroll'); if (!s) return; const y = {y};
               if (y < s.scrollTop + 8 || y > s.scrollTop + s.clientHeight - 48)
                 s.scrollTo({{ top: Math.max(0, y - s.clientHeight / 3), behavior: 'smooth' }}); }}, 90);"
        ));
    }

    pub fn deselect(mut self) {
        {
            let mut ui = self.ui.write();
            ui.sel = None;
            ui.edit_snap = false;
            ui.fresh = false;
            ui.editing = false;
            ui.pop_at = None;
            ui.focus_req = false;
        }
        self.drop_abandoned_fresh();
    }

    /// After editing repeat rules the selected occurrence may not exist any more:
    /// fall back to the series' first occurrence.
    pub fn fix_selection(self) {
        let Some(s) = self.ui.peek().sel else { return };
        let gone = match self.data.peek().event(s.id) {
            None => true,
            Some(e) => self.data.peek().is_hidden(e.calendar),
        };
        if gone {
            // Deleted, or its calendar was hidden: close the card / inspector.
            self.with_ui(|u| {
                u.sel = None;
                u.editing = false;
                u.pop_at = None;
                u.fresh_snap = None;
                u.edit_snap = false;
            });
            return;
        }
        let Some(e) = self.data.peek().event(s.id).cloned() else { return };
        let is_occ = cal::occurrences_of(&e, s.date, s.date + Duration::days(1)).iter().any(|o| o.date == s.date);
        if is_occ {
            return;
        }
        // Nearest real occurrence, else the series start.
        let near = cal::occurrences_of(&e, s.date - Duration::days(366), s.date + Duration::days(367))
            .into_iter()
            .min_by_key(|o| (o.date - s.date).num_days().abs())
            .map(|o| o.date)
            .unwrap_or(e.start.date());
        self.with_ui(|u| {
            u.sel = Some(Sel { id: s.id, date: near });
            u.pop_at = None;
        });
    }

    /// Remove a just-created event that the user never touched.
    /// Round 42 — a phone's new event that was never saved (ui.quick) goes as well, whatever was
    /// typed into it.
    fn drop_abandoned_fresh(mut self) {
        let quick = self.ui.peek().quick;
        if quick {
            let mut ui = self.ui.write();
            ui.quick = false;
            ui.quick_full = false;
        }
        let Some((ev, depth)) = self.ui.peek().fresh_snap.clone() else { return };
        self.ui.write().fresh_snap = None;
        let untouched = self.data.peek().event(ev.id) == Some(&ev);
        if !untouched && !(quick && self.data.peek().event(ev.id).is_some()) {
            return;
        }
        if self.undo.peek().len() == depth {
            // Nothing else happened since: erase it from history too.
            self.data.write().remove_event(ev.id);
            self.undo.write().pop();
        } else {
            self.commit(|d| d.remove_event(ev.id));
        }
        let cur = self.ui.peek().sel;
        if cur.map(|s| s.id) == Some(ev.id) {
            self.ui.write().sel = None;
        }
    }

    /// Create a new event and open it in the inspector.
    pub fn create_event(self, start: NaiveDateTime, end: NaiveDateTime, all_day: bool) -> Id {
        self.create_event_as(start, end, all_day, false)
    }

    /// Round 42 — a new event from the grid (a tap, a drag) or "+ → New event": on a phone, the
    /// compact sheet and the box on the grid ([`App::quick_create`]); elsewhere the editor, as
    /// before.
    pub fn create_draft(self, start: NaiveDateTime, end: NaiveDateTime) -> Id {
        if crate::ui::quick_create::phone() {
            self.quick_create(start, end)
        } else {
            self.create_event(start, end, false)
        }
    }

    /// Round 42 — a phone's new event in the compact sheet: made now (so the whole editor can
    /// work on it), quietly (its sound and entrance come with Save), and gone again unless it
    /// is saved.
    pub fn quick_create(self, start: NaiveDateTime, end: NaiveDateTime) -> Id {
        let id = self.create_event_as(start, end, false, true);
        self.with_ui(|u| {
            u.quick = true;
            u.quick_full = false;
        });
        id
    }

    /// Round 42 — Save in the compact sheet: what the title says in words ("lunch 1pm",
    /// "tomorrow", "every week", "!!") is applied as quick add does, the event stays, and the
    /// sheet goes with "Created · Undo" (Undo takes the event away again: its creation is one
    /// step with everything typed or chosen since).
    pub fn quick_save(mut self) {
        let Some(s) = self.ui.peek().sel else { return };
        if !self.ui.peek().quick {
            return;
        }
        let today = self.today();
        let ev = self.data.peek().event(s.id).cloned();
        if let Some(ev) = ev {
            if let Some(n) = crate::ui::quick_create::words(&ev.title, ev.start, ev.end, today) {
                self.edit(|d| {
                    if let Some(e) = d.event_mut(s.id) {
                        e.title = n.title.clone();
                        e.start = n.start;
                        e.end = n.end;
                        if n.repeat != Repeat::None {
                            e.repeat = n.repeat;
                        }
                        if n.priority != crate::model::Priority::None {
                            e.priority = n.priority;
                        }
                    }
                });
            }
        }
        let date = self.data.peek().event(s.id).map(|e| e.start.date());
        {
            let mut ui = self.ui.write();
            ui.quick = false;
            ui.quick_full = false;
            ui.fresh = false;
            ui.fresh_snap = None;
            ui.editing = false;
            ui.sel = None;
            ui.edit_snap = false;
            ui.pop_at = None;
            ui.focus_req = false;
        }
        self.sound(crate::sound::Sound::Create);
        self.mark_born(s.id);
        // A new date from the words ("tomorrow"): the calendar goes there.
        if let Some(d) = date.filter(|d| !self.visible_days().contains(d)) {
            let v = self.ui.peek().view;
            self.go(d, if v == View::Year { View::Week } else { v });
        }
        let msg = self.t().created;
        self.notify(msg, true);
    }

    /// Round 42 — × in the compact sheet (or a swipe down, or a tap elsewhere on the grid): the
    /// new event goes, with its step in the history, as if it had never been made.
    pub fn quick_cancel(self) {
        if !self.ui.peek().quick {
            return;
        }
        self.deselect();
    }

    fn create_event_as(mut self, start: NaiveDateTime, end: NaiveDateTime, all_day: bool, quiet: bool) -> Id {
        self.drop_abandoned_fresh();
        let cal = self.default_calendar(Some(Category::Work));
        self.reveal_calendar(cal);
        let mut id = 0;
        self.commit(|d| {
            id = d.new_id();
            d.events.push(Event {
                id,
                title: String::new(),
                notes: String::new(),
                location: String::new(),
                start,
                end,
                all_day,
                calendar: cal,
                repeat: Repeat::None,
                repeat_until: None,
                exdates: vec![],
                task: None,
                priority: Default::default(),
                reminder: d.reminder_for(cal),
                more_reminders: vec![],
                day_reminders: vec![],
            });
        });
        if !quiet {
            self.sound(crate::sound::Sound::Create);
        }
        let created = self.data.peek().event(id).cloned();
        let depth = self.undo.peek().len();
        let mut ui = self.ui.write();
        ui.sel = Some(Sel { id, date: start.date() });
        ui.edit_snap = true; // creation already recorded
        ui.fresh = true;
        ui.fresh_snap = created.map(|e| (e, depth));
        ui.editing = true;
        ui.pop_at = None;
        drop(ui);
        if !quiet {
            self.mark_born(id);
        }
        id
    }

    /// Delete an event (or ask first when it's part of a series).
    pub fn request_delete(mut self, id: Id, date: NaiveDate) {
        let ro = { let d = self.data.peek(); d.event(id).filter(|e| d.is_read_only(e.calendar)).map(|e| e.calendar) };
        if let Some(cal) = ro {
            self.read_only_notice(cal);
            return;
        }
        let recurring = self.data.peek().event(id).map(|e| e.is_recurring()).unwrap_or(false);
        if recurring {
            self.ui.write().choice = Some(Choice::Delete { id, date });
        } else {
            self.sound(crate::sound::Sound::Delete);
            // Round 17: it crumbles where it was drawn while it is gone already.
            crate::ui::delete_fx::crumble_event(id, None);
            self.with_ui(|u| {
                u.sel = None;
                u.editing = false;
            });
            let now = *self.now.peek();
            self.commit(|d| d.trash_event(id, now));
            let msg = self.t().deleted;
            self.notify(msg, true);
        }
    }

    /// Copy an occurrence right after itself (next slot / next day) and select the copy.
    pub fn duplicate_event(self, id: Id, occ_date: NaiveDate) {
        let mut new_sel = None;
        // A copy of an event from a shared (read-only) calendar goes into one of yours.
        let target = {
            let d = self.data.peek();
            d.event(id).filter(|e| d.is_read_only(e.calendar)).map(|_| ())
        }
        .map(|_| self.default_calendar(None));
        self.commit(|d| {
            if let Some(mut src) = d.event(id).cloned() {
                if let Some(t) = target {
                    src.calendar = t;
                }
                let nid = d.new_id();
                let shift = if src.all_day { Duration::days(1) } else { src.duration() };
                let start = occ_date.and_time(src.start.time()) + shift;
                d.events.push(Event {
                    id: nid,
                    start,
                    end: start + src.duration(),
                    task: None,
                    repeat: Repeat::None,
                    repeat_until: None,
                    exdates: vec![],
                    ..src
                });
                new_sel = Some((nid, start.date()));
            }
        });
        // The copy went into one of your calendars: make sure it can be seen.
        if let Some(t) = target {
            self.reveal_calendar(t);
        }
        if let Some((nid, nd)) = new_sel {
            let editing = self.ui.peek().editing;
            let at = self.ui.peek().pop_at;
            // The source was acted upon: it is no longer an abandoned draft.
            self.with_ui(|u| {
                u.fresh = false;
                u.fresh_snap = None;
            });
            self.select(nid, nd);
            self.with_ui(|u| {
                u.editing = editing;
                u.pop_at = at.map(|(x, y)| (x, y + 24.0));
            });
            self.mark_born(nid);
            self.sound(crate::sound::Sound::Create);
        }
    }

    pub fn delete_occurrence(mut self, id: Id, date: NaiveDate) {
        self.sound(crate::sound::Sound::Delete);
        crate::ui::delete_fx::crumble_event(id, Some(date));
        self.commit(|d| {
            if let Some(e) = d.event_mut(id) {
                if !e.exdates.contains(&date) {
                    e.exdates.push(date);
                }
            }
        });
        self.ui.write().sel = None;
        let msg = self.t().deleted;
        self.notify(msg, true);
    }

    pub fn delete_series(self, id: Id) {
        self.sound(crate::sound::Sound::Delete);
        crate::ui::delete_fx::crumble_event(id, None);
        self.with_ui(|u| u.sel = None);
        let now = *self.now.peek();
        self.commit(|d| d.trash_event(id, now));
        let msg = self.t().deleted;
        self.notify(msg, true);
    }

    /// Shift a whole series by `delta`, keeping the selection on the moved occurrence.
    pub fn shift_series(mut self, id: Id, occ_date: NaiveDate, delta: Duration) {
        let new_date = self.data.peek().event(id).map(|e| (occ_date.and_time(e.start.time()) + delta).date());
        self.move_series(id, delta);
        let cur = self.ui.peek().sel;
        if let (Some(s), Some(nd)) = (cur, new_date) {
            if s.id == id {
                self.ui.write().sel = Some(Sel { id, date: nd });
            }
        }
    }

    /// Shift a whole event (series) by `delta`.
    pub fn move_series(self, id: Id, delta: Duration) {
        self.sound(crate::sound::Sound::Drop);
        self.commit(|d| {
            if let Some(e) = d.event_mut(id) {
                e.shift(delta);
            }
        });
    }

    /// Change the length of an event (or a whole series) by `delta`.
    pub fn resize_series(self, id: Id, delta: Duration) {
        self.sound(crate::sound::Sound::Drop);
        self.commit(|data| {
            if let Some(e) = data.event_mut(id) {
                e.end = (e.end + delta).max(e.start + Duration::minutes(15));
            }
        });
    }

    /// Detach one occurrence of a series into its own event with a new length.
    pub fn resize_occurrence(mut self, id: Id, date: NaiveDate, delta: Duration) {
        let mut new_sel = None;
        self.commit(|d| {
            let Some(src) = d.event(id).cloned() else { return };
            if let Some(e) = d.event_mut(id) {
                if !e.exdates.contains(&date) {
                    e.exdates.push(date);
                }
            }
            let nid = d.new_id();
            let start = date.and_time(src.start.time());
            let end = (start + src.duration() + delta).max(start + Duration::minutes(15));
            d.events.push(Event { id: nid, start, end, repeat: Repeat::None, repeat_until: None, exdates: vec![], task: None, ..src });
            new_sel = Some((nid, date));
        });
        if let Some((nid, nd)) = new_sel {
            let mut ui = self.ui.write();
            if ui.sel.map(|s| s.id) == Some(id) {
                ui.sel = Some(Sel { id: nid, date: nd });
            }
        }
    }

    /// Detach one occurrence of a series into its own event, moved by `delta`.
    pub fn move_occurrence(mut self, id: Id, date: NaiveDate, delta: Duration) {
        let mut new_id = None;
        self.commit(|d| {
            let Some(src) = d.event(id).cloned() else { return };
            if let Some(e) = d.event_mut(id) {
                if !e.exdates.contains(&date) {
                    e.exdates.push(date);
                }
            }
            let nid = d.new_id();
            let start = date.and_time(src.start.time()) + delta;
            d.events.push(Event {
                id: nid,
                start,
                end: start + src.duration(),
                repeat: Repeat::None,
                repeat_until: None,
                exdates: vec![],
                task: None,
                ..src
            });
            new_id = Some((nid, start.date()));
        });
        if let Some((nid, nd)) = new_id {
            let mut ui = self.ui.write();
            if ui.sel.map(|s| s.id) == Some(id) {
                ui.sel = Some(Sel { id: nid, date: nd });
            }
        }
    }

    /// Apply a move to a (possibly recurring) event; asks when recurring.
    pub fn apply_move(mut self, id: Id, date: NaiveDate, delta: Duration) {
        if delta == Duration::zero() {
            return;
        }
        let recurring = self.data.peek().event(id).map(|e| e.is_recurring()).unwrap_or(false);
        if recurring {
            self.ui.write().choice = Some(Choice::Move { id, date, delta });
        } else {
            self.shift_series(id, date, delta);
            let msg = self.t().moved;
            self.notify(msg, true);
        }
    }

    // ---------- tasks ----------

    pub fn toggle_task(self, id: Id) {
        let done = self.data.peek().task(id).map(|t| t.done).unwrap_or(false);
        self.sound(if done { crate::sound::Sound::Uncheck } else { crate::sound::Sound::Complete });
        self.toggle_task_quiet(id);
    }

    /// Mark done (no sound); false if the task is gone or already done.
    pub fn complete_task_quiet(self, id: Id) -> bool {
        let ok = self.data.peek().task(id).map(|t| !t.done).unwrap_or(false);
        if ok {
            let now = *self.now.peek();
            self.commit(|d| d.set_task_done(id, true, now));
        }
        ok
    }

    /// Toggle without a sound (the caller already played it, e.g. before an animation).
    pub fn toggle_task_quiet(self, id: Id) {
        let now = *self.now.peek();
        self.commit(|d| {
            let done = d.task(id).map(|t| t.done).unwrap_or(false);
            d.set_task_done(id, !done, now);
        });
    }

    /// Put a task on the calendar (or move its existing block).
    pub fn schedule_task(self, task: Id, start: NaiveDateTime, end: NaiveDateTime, all_day: bool) {
        self.sound(crate::sound::Sound::Drop);
        let cal = self.default_calendar(Some(Category::Focus));
        // A task that already has a block keeps it (and its calendar): show that one.
        let block_cal = self.data.peek().events.iter().find(|e| e.task == Some(task)).map(|e| e.calendar);
        self.reveal_calendar(block_cal.unwrap_or(cal));
        self.commit(|d| {
            let Some(t) = d.task(task).cloned() else { return };
            if let Some(e) = d.events.iter_mut().find(|e| e.task == Some(task)) {
                e.start = start;
                e.end = end;
                e.all_day = all_day;
                e.repeat = Repeat::None;
            } else {
                let id = d.new_id();
                d.events.push(Event {
                    id,
                    title: t.title.clone(),
                    notes: t.notes.clone(),
                    location: String::new(),
                    start,
                    end,
                    all_day,
                    calendar: cal,
                    repeat: Repeat::None,
                    repeat_until: None,
                    exdates: vec![],
                    task: Some(task),
                    priority: t.priority,
                    reminder: d.reminder_for(cal),
                    more_reminders: vec![],
                    day_reminders: vec![],
                });
            }
            if let Some(t) = d.task_mut(task) {
                t.due = Some(start.date());
            }
        });
        let msg = self.t().scheduled;
        self.notify(msg, true);
    }

    // ---------- drag & drop ----------

    /// Round 19 — `touch`: the press came from a finger (PointerEvent.pointerType "touch").
    pub fn begin_drag_by(mut self, kind: DragKind, at: (f64, f64), touch: bool) {
        // Pointer moves reach Rust only while something is being dragged (see POINTER_JS).
        dioxus::prelude::document::eval("window.__monoDrag && window.__monoDrag(true);");
        let grid_drag = !matches!(kind, DragKind::DayMove { month: true, .. });
        self.drag.set(Some(Drag { kind, origin: at, cur: at, active: false, grid: None, month: None, view: None, touch }));
        let geom = self.geom.peek().clone();
        let mut drag = self.drag;
        if let Some(g) = geom.grid.clone() {
            spawn(async move {
                if let Ok(r) = g.get_client_rect().await {
                    if let Some(d) = drag.write().as_mut() {
                        d.grid = Some(Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height });
                    }
                }
            });
        }
        if let Some(sc) = geom.scroller.clone() {
            spawn(async move {
                if let Ok(r) = sc.get_client_rect().await {
                    if let Some(d) = drag.write().as_mut() {
                        d.view = Some(Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height });
                    }
                }
            });
        }
        if let Some(m) = geom.month {
            spawn(async move {
                if let Ok(r) = m.get_client_rect().await {
                    if let Some(d) = drag.write().as_mut() {
                        d.month = Some(Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height });
                    }
                }
            });
        }
        // Auto-scroll the time grid while the pointer rests near its top/bottom edge.
        if grid_drag && self.ui.peek().view.is_grid() {
            if let (Some(sc), Some(g)) = (geom.scroller.clone(), geom.grid.clone()) {
                dioxus::core::spawn_forever(async move {
                    loop {
                        platform::sleep_ms(30).await;
                        let Some(d) = drag.peek().clone() else { break };
                        let (Some(v), true) = (d.view, d.active) else { continue };
                        let y = d.cur.1;
                        let edge = 48.0;
                        let dy = if y < v.y + edge {
                            -((v.y + edge - y).min(edge) / edge) * 18.0
                        } else if y > v.y + v.h - edge {
                            ((y - (v.y + v.h - edge)).min(edge) / edge) * 18.0
                        } else {
                            0.0
                        };
                        if dy == 0.0 || matches!(d.kind, DragKind::DayMove { .. }) {
                            continue;
                        }
                        let Ok(off) = sc.get_scroll_offset().await else { continue };
                        let target = PixelsVector2D::new(0.0, (off.y + dy).max(0.0));
                        let _ = sc.scroll(target, ScrollBehavior::Instant).await;
                        if let Ok(r) = g.get_client_rect().await {
                            if let Some(d) = drag.write().as_mut() {
                                d.grid = Some(Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height });
                            }
                        }
                    }
                });
            }
        }
    }

    /// Events of shared (read-only) calendars can be clicked, not dragged.
    fn drag_locked(&self, kind: &DragKind) -> bool {
        match kind {
            DragKind::Move { id, .. } | DragKind::Resize { id, .. } | DragKind::DayMove { id, .. } => {
                let data = self.data.peek();
                data.event(*id).map(|e| data.is_read_only(e.calendar)).unwrap_or(false)
            }
            _ => false,
        }
    }

    pub fn drag_move(mut self, at: (f64, f64)) {
        let mut cancel = false;
        let app = self;
        {
            let mut w = self.drag.write();
            if let Some(d) = w.as_mut() {
                d.cur = at;
                if !d.active {
                    let dx = at.0 - d.origin.0;
                    let dy = at.1 - d.origin.1;
                    if d.touch {
                        // Round 19 — a finger that moves before the long press is scrolling or
                        // swiping (POINTER_JS turns the page): no drag, no tap.
                        cancel = touch_moved(d.origin, at);
                    } else if dx * dx + dy * dy > 16.0 && !app.drag_locked(&d.kind) {
                        d.active = true;
                    }
                }
            }
        }
        if cancel {
            self.drag_cancel();
        }
    }

    /// Round 19 — a finger held still on an event, a task or the grid (POINTER_JS, "lp"): the
    /// drag starts now.
    pub fn drag_long_press(mut self) {
        let locked = match self.drag.peek().as_ref() {
            Some(d) if d.touch && !d.active && !touch_moved(d.origin, d.cur) => self.drag_locked(&d.kind),
            _ => return,
        };
        if !locked {
            let mut task = false;
            if let Some(d) = self.drag.write().as_mut() {
                d.active = true;
                task = matches!(d.kind, DragKind::Task { .. });
            }
            // Round 29 — a task picked up in the sidebar drawer (a phone, a tablet standing up):
            // the drawer covered the calendar it goes onto (a strip of it showed beside the
            // drawer). It slides away, the task stays under the finger.
            if drawer_gives_way(task, platform::viewport_width()) && self.ui.peek().sidebar {
                self.ui.write().sidebar = false;
            }
        }
    }

    /// Wheel while dragging: scroll the grid underneath and keep geometry in sync.
    pub fn drag_wheel(self, dy: f64) {
        let geom = self.geom.peek().clone();
        let mut drag = self.drag;
        if let (Some(sc), Some(g)) = (geom.scroller, geom.grid) {
            spawn(async move {
                let Ok(off) = sc.get_scroll_offset().await else { return };
                let _ = sc.scroll(PixelsVector2D::new(0.0, (off.y + dy).max(0.0)), ScrollBehavior::Instant).await;
                if let Ok(r) = g.get_client_rect().await {
                    if let Some(d) = drag.write().as_mut() {
                        d.grid = Some(Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height });
                    }
                }
            });
        }
    }

    pub fn drag_cancel(mut self) {
        dioxus::prelude::document::eval("window.__monoDrag && window.__monoDrag(false);");
        self.drag.set(None);
    }

    /// Compute what the current drag would produce.
    pub fn preview(&self, d: &Drag) -> Option<Preview> {
        let ui = self.ui.peek();
        let monday = self.data.peek().settings.week_starts_monday;
        let days = {
            let st = &self.data.peek().settings;
            visible_days(ui.view, ui.anchor, monday, st.days_count, st.show_weekends)
        };
        let in_grid = ui.view.is_grid();
        let grid_cell = |p: (f64, f64)| -> Option<(NaiveDate, i64)> {
            let r = d.grid?;
            if !in_grid || days.is_empty() {
                return None;
            }
            let col_w = r.w / days.len() as f64;
            let col = (((p.0 - r.x) / col_w).floor() as i64).clamp(0, days.len() as i64 - 1) as usize;
            let min = ((p.1 - r.y) / hour_h() * 60.0) as i64;
            Some((days[col], min))
        };
        let month_cell = |p: (f64, f64)| -> Option<NaiveDate> {
            let r = d.month?;
            if ui.view != View::Month || days.len() < 42 || !r.contains(p) {
                return None;
            }
            let col = (((p.0 - r.x) / (r.w / 7.0)).floor() as i64).clamp(0, 6) as usize;
            let row = (((p.1 - r.y) / (r.h / 6.0)).floor() as i64).clamp(0, 5) as usize;
            Some(days[row * 7 + col])
        };
        match &d.kind {
            DragKind::Create { day } => {
                let (_, a) = grid_cell(d.origin)?;
                let (_, b) = grid_cell(d.cur)?;
                let a = (a.div_euclid(15)) * 15;
                let b = snap(b, 15);
                let (s, e) = if b >= a { (a, b.max(a + 15)) } else { (b, a + 15) };
                let s = s.clamp(0, 24 * 60 - 15);
                let e = e.clamp(s + 15, 24 * 60);
                let base = cal::midnight(*day);
                Some(Preview::Block { day: *day, start: base + Duration::minutes(s), end: base + Duration::minutes(e) })
            }
            DragKind::Move { start, end, .. } => {
                let (d0, m0) = grid_cell(d.origin)?;
                let (d1, m1) = grid_cell(d.cur)?;
                let delta = Duration::days((d1 - d0).num_days()) + Duration::minutes(snap(m1 - m0, 15));
                // Keep the start inside the column under the cursor (no silent jumps to the previous/next day).
                let col_start = cal::midnight(d1);
                let s = (*start + delta).clamp(col_start, col_start + Duration::days(1) - Duration::minutes(15));
                Some(Preview::Block { day: s.date(), start: s, end: s + (*end - *start) })
            }
            DragKind::Resize { start, end, .. } => {
                let (_, m0) = grid_cell(d.origin)?;
                let (_, m1) = grid_cell(d.cur)?;
                let e = (*end + Duration::minutes(snap(m1 - m0, 15))).max(*start + Duration::minutes(15));
                Some(Preview::Block { day: start.date(), start: *start, end: e })
            }
            DragKind::DayMove { date, month, .. } => {
                if *month {
                    let d0 = month_cell(d.origin)?;
                    let d1 = month_cell(d.cur)?;
                    Some(Preview::Day { date: *date + (d1 - d0) })
                } else {
                    let (d0, _) = grid_cell(d.origin)?;
                    let (d1, _) = grid_cell(d.cur)?;
                    Some(Preview::Day { date: *date + (d1 - d0) })
                }
            }
            DragKind::Task { minutes, .. } => {
                if let Some(r) = d.grid {
                    let visible = d.view.map(|v| v.contains(d.cur)).unwrap_or(true);
                    if in_grid && r.contains(d.cur) && visible {
                        let (day, m) = grid_cell(d.cur)?;
                        let s = (snap(m - 15, 15)).clamp(0, 24 * 60 - 15);
                        let base = cal::midnight(day);
                        let start = base + Duration::minutes(s);
                        return Some(Preview::Block { day, start, end: start + Duration::minutes((*minutes).max(15) as i64) });
                    }
                }
                if let Some(date) = month_cell(d.cur) {
                    return Some(Preview::Day { date });
                }
                Some(Preview::Free)
            }
        }
    }

    pub fn drag_end(mut self) {
        let Some(d) = self.drag.peek().clone() else { return };
        dioxus::prelude::document::eval("window.__monoDrag && window.__monoDrag(false);");
        self.drag.set(None);
        // Round 19 — a long press let go where it began is a tap too.
        if !d.active || (d.touch && !touch_moved(d.origin, d.cur)) {
            // A click, not a drag.
            match d.kind {
                DragKind::Move { id, date, .. } | DragKind::Resize { id, date, .. } | DragKind::DayMove { id, date, .. } => {
                    self.select_at(id, date, d.origin)
                }
                DragKind::Create { day } => {
                    if self.ui.peek().sel.is_some() {
                        self.deselect();
                        return;
                    }
                    let min = match (d.grid, self.ui.peek().view) {
                        (Some(r), v) if v.is_grid() => ((d.origin.1 - r.y) / hour_h() * 60.0) as i64,
                        _ => 9 * 60,
                    };
                    let s = (min.div_euclid(30) * 30).clamp(0, 24 * 60 - 30);
                    let len = self.data.peek().settings.default_minutes.max(15) as i64;
                    let start = cal::midnight(day) + Duration::minutes(s);
                    self.create_draft(start, start + Duration::minutes(len));
                }
                DragKind::Task { .. } => {}
            }
            return;
        }
        let Some(p) = self.preview(&d) else { return };
        match (d.kind, p) {
            (DragKind::Create { .. }, Preview::Block { start, end, .. }) => {
                self.create_draft(start, end);
            }
            (DragKind::Move { id, date, start, .. }, Preview::Block { start: ns, .. }) => {
                self.apply_move(id, date, ns - start);
            }
            (DragKind::Resize { id, date, end, .. }, Preview::Block { end: ne, .. }) => {
                let delta = ne - end;
                if delta != Duration::zero() {
                    let recurring = self.data.peek().event(id).map(|e| e.is_recurring()).unwrap_or(false);
                    if recurring {
                        self.ui.write().choice = Some(Choice::Resize { id, date, delta });
                    } else {
                        self.resize_series(id, delta);
                        let msg = self.t().changed;
                        self.notify(msg, true);
                    }
                }
            }
            (DragKind::DayMove { id, date, .. }, Preview::Day { date: nd }) => {
                self.apply_move(id, date, Duration::days((nd - date).num_days()));
            }
            (DragKind::Task { task, minutes, .. }, Preview::Block { start, end, .. }) => {
                let _ = minutes;
                self.schedule_task(task, start, end, false);
            }
            (DragKind::Task { task, .. }, Preview::Day { date }) => {
                let s = cal::midnight(date);
                self.schedule_task(task, s, s + Duration::days(1), true);
            }
            _ => {}
        }
    }
}

/// Round 29 — a long press that picked up a task (`task`) closes the sidebar where the sidebar
/// is a drawer over the calendar (a window 980 px wide or less, style.css); never in the apps
/// (no viewport width there) or with the sidebar beside the calendar.
fn drawer_gives_way(task: bool, viewport_width: Option<f64>) -> bool {
    task && viewport_width.is_some_and(|w| w <= 980.0)
}

/// Round 19 — a finger moved further than a tap's wobble (8 px).
fn touch_moved(a: (f64, f64), b: (f64, f64)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    dx * dx + dy * dy > 64.0
}

pub fn visible_days(view: View, anchor: NaiveDate, monday: bool, n: u8, weekends: bool) -> Vec<NaiveDate> {
    use chrono::Datelike;
    match view {
        View::Day => vec![anchor],
        View::Days => (0..n.clamp(2, 7) as i64).map(|i| anchor + Duration::days(i)).collect(),
        View::Week => {
            let s = start_of_week(anchor, monday);
            (0..7)
                .map(|i| s + Duration::days(i))
                .filter(|d| weekends || !matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun))
                .collect()
        }
        View::Month => month_grid(anchor, monday),
        View::Year => vec![],
    }
}

/// What a reminder says under the title: "In 10 min · 10:15" / "Starting now · 10:15", and for
/// one an hour or more ahead the day instead ("Today · 18:00", "Tomorrow · 9am") — clearer
/// than "In 1440 min". All-day events only name the day. `mins` = minutes until the start,
/// `on` = the day it is shown.
pub fn reminder_when(lang: Lang, mins: i64, start: NaiveDateTime, all_day: bool, on: NaiveDate, use_24h: bool) -> String {
    let t = tr(lang);
    if all_day {
        return crate::i18n::fmt_relative_day(lang, start.date(), on);
    }
    let when = if mins <= 0 {
        t.starting_now.to_string()
    } else if mins < 60 {
        t.starts_in.replace("{n}", &mins.to_string())
    } else {
        crate::i18n::fmt_relative_day(lang, start.date(), on)
    };
    format!("{when} · {}", crate::i18n::fmt_dt_time(start, use_24h))
}

/// Undo / redo: make the history entry `to` the live data; returns the data it replaced, for
/// the other stack.
pub(crate) fn restore_step(live: &mut Data, mut to: Data) -> Data {
    // Preferences are not part of history; ids never go backwards (hidden_calendars and
    // other settings refer to them); subscribed calendars keep their latest feed.
    to.settings = live.settings.clone();
    to.next_id = to.next_id.max(live.next_id);
    let carried = crate::subscribe::carry_feeds(&mut to, live);
    let mut was = std::mem::replace(live, to);
    // Like every undo step (crate::subscribe::snapshot), the copy for the other stack holds no
    // feed the live data now has: going back to it carries that from the live data again. A
    // copy of each feed per undo / redo would stay on the undo stack past the next commit.
    // Feeds not carried keep their events (undone subscribe, redone unsubscribe).
    if !carried.is_empty() {
        was.events.retain(|e| !carried.contains(&e.calendar));
    }
    was
}

/// Days ahead to look for occurrences whose reminders may be due now: the longest
/// reminder in use (at least two days, at most four weeks + a day).
pub(crate) fn data_reminder_horizon(d: &Data) -> i64 {
    let max_min = d.events.iter().flat_map(|e| e.reminders()).max().unwrap_or(0) as i64;
    (max_min / (24 * 60) + 2).clamp(2, 29)
}

#[cfg(test)]
mod drawer_tests {
    /// Round 29 — a task picked up by a long press closes the sidebar only where it is a drawer
    /// (980 px or less); an event's drag, a wide window and the apps leave it as it is.
    #[test]
    fn a_picked_up_task_moves_the_drawer_aside() {
        use super::drawer_gives_way;
        assert!(drawer_gives_way(true, Some(402.0)));
        assert!(drawer_gives_way(true, Some(980.0)));
        assert!(!drawer_gives_way(true, Some(981.0)));
        assert!(!drawer_gives_way(true, Some(1366.0)));
        assert!(!drawer_gives_way(false, Some(402.0)));
        assert!(!drawer_gives_way(true, None));
    }
}

#[cfg(test)]
mod banner_tests {
    use super::*;

    fn banner(seq: u64, title: &str) -> Banner {
        let date = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        Banner { id: seq, date, title: title.into(), when: "Starting now · 10:00".into(), seq, shown_since: None, all: false }
    }

    #[test]
    fn reminders_in_the_same_minute_each_keep_a_banner() {
        // Pushed in the order they fired: Standup, then Call — both stay.
        let mut stack = vec![banner(1, "Standup"), banner(2, "Call")];
        let (shown, more) = banners_shown(&stack, false);
        assert_eq!(shown.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), vec!["Call", "Standup"], "newest on top");
        assert_eq!(more, 0);
        // Closing (or the 12 s timer of) one takes only that one away.
        assert!(drop_banner(&mut stack, 2));
        assert_eq!(stack, vec![banner(1, "Standup")]);
        assert!(!drop_banner(&mut stack, 2), "already gone");
        assert!(drop_banner(&mut stack, 1));
        assert!(banners_shown(&stack, false).0.is_empty());
    }

    /// Four reminders in the same minute: three show, the fourth waits in "+1" and gets its
    /// own twelve seconds once it shows (it used to go, unseen, with the others).
    #[test]
    fn a_folded_banner_waits_its_turn() {
        let mut stack: Vec<Banner> = (1..=4).map(|i| banner(i, &format!("R{i}"))).collect();
        assert_eq!(banner_clock(&mut stack, 0.0), Some(12_000.0));
        let on = |s: &[Banner]| s.iter().map(|b| b.shown_since.is_some()).collect::<Vec<_>>();
        assert_eq!(on(&stack), vec![false, true, true, true]);
        assert_eq!(banner_clock(&mut stack, 11_000.0), Some(12_000.0));
        assert_eq!(stack.len(), 4, "nothing goes early");
        assert_eq!(banner_clock(&mut stack, 12_000.0), Some(24_000.0));
        assert_eq!(stack.iter().map(|b| (b.seq, b.shown_since)).collect::<Vec<_>>(), vec![(1, Some(12_000.0))]);
        assert_eq!(banner_clock(&mut stack, 24_000.0), None);
        assert!(stack.is_empty());
    }

    #[test]
    fn closing_one_brings_the_next_into_view() {
        let mut stack: Vec<Banner> = (1..=4).map(|i| banner(i, &format!("R{i}"))).collect();
        banner_clock(&mut stack, 0.0);
        assert!(drop_banner(&mut stack, 4));
        assert_eq!(banner_clock(&mut stack, 5_000.0), Some(12_000.0));
        assert_eq!(stack[0].shown_since, Some(5_000.0), "R1 shows from now");
        assert_eq!(banner_clock(&mut stack, 12_000.0), Some(17_000.0));
        assert_eq!(stack.iter().map(|b| b.seq).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn show_all_and_a_moment_more_after_hovering() {
        let mut stack: Vec<Banner> = (1..=5).map(|i| banner(i, &format!("R{i}"))).collect();
        banner_clock(&mut stack, 0.0);
        // "+2" clicked at 2 s: all five show; the two that come in start then.
        for b in stack.iter_mut() {
            b.all = true;
        }
        assert!(stack_unfolded(&stack));
        assert_eq!(banner_clock(&mut stack, 2_000.0), Some(12_000.0));
        assert!(stack.iter().all(|b| b.shown_since.is_some()));
        assert_eq!(banner_clock(&mut stack, 12_000.0), Some(14_000.0));
        assert_eq!(stack.iter().map(|b| b.seq).collect::<Vec<_>>(), vec![1, 2], "still open");
        // The pointer rested on the stack past their time: a few seconds more once it leaves.
        banner_grace(&mut stack, 20_000.0);
        assert_eq!(banner_clock(&mut stack, 20_000.0), Some(23_000.0));
        assert_eq!(stack.len(), 2);
        // A newer reminder folds the stack again.
        stack.push(banner(6, "R6"));
        assert!(!stack_unfolded(&stack));
    }

    #[test]
    fn at_most_three_and_a_plus_n_line() {
        let stack: Vec<Banner> = (1..=5).map(|i| banner(i, &format!("R{i}"))).collect();
        let (shown, more) = banners_shown(&stack, false);
        assert_eq!(shown.iter().map(|b| b.seq).collect::<Vec<_>>(), vec![5, 4, 3]);
        assert_eq!(more, 2);
        assert_eq!(BANNERS_SHOWN, 3);
        // "+2" clicked: all five, still newest first.
        let (shown, more) = banners_shown(&stack, true);
        assert_eq!(shown.iter().map(|b| b.seq).collect::<Vec<_>>(), vec![5, 4, 3, 2, 1]);
        assert_eq!(more, 0);
        // The line reads well in every language.
        for lang in Lang::ALL {
            let s = tr(lang).reminders_more.replace("{n}", "2");
            assert!(s.contains('2') && !s.contains('{'), "{lang:?}: {s}");
        }
    }
}
