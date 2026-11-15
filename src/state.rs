//! Reactive application state shared through context.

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
pub const HOUR_H: f64 = 52.0;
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
}

#[derive(Clone, PartialEq, Debug)]
pub struct Toast {
    pub msg: String,
    pub seq: u64,
    pub undo: bool,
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
}

pub fn use_app() -> App {
    use_context::<App>()
}

impl App {
    pub fn init() -> App {
        let now = platform::now();
        let data = platform::load().unwrap_or_else(|| Data::demo(now));
        let width = platform::viewport_width().unwrap_or(1440.0);
        // Phones: a single day reads better than seven slivers; narrow screens start with the sidebar hidden.
        let view = if width < 640.0 && data.settings.view == View::Week { View::Day } else { data.settings.view };
        App {
            data: Signal::new(data),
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
            }),
            drag: Signal::new(None),
            toast: Signal::new(None),
            now: Signal::new(now),
            undo: Signal::new(vec![]),
            redo: Signal::new(vec![]),
            geom: Signal::new(Geom::default()),
        }
    }

    /// Mutate UI state from anywhere (closures capture `App` immutably).
    pub fn with_ui(self, f: impl FnOnce(&mut Ui)) {
        let mut s = self.ui;
        f(&mut s.write());
    }

    pub fn open_palette(self) {
        self.with_ui(|u| {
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
        self.now.read().date()
    }
    pub fn monday(&self) -> bool {
        self.data.read().settings.week_starts_monday
    }
    pub fn h24(&self) -> bool {
        self.data.read().settings.use_24h
    }
    pub fn cat_name(&self, c: Category) -> String {
        let d = self.data.read();
        let lang = d.settings.lang;
        d.settings
            .category_names
            .get(c.index())
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| crate::i18n::category_default_name(lang, c).to_string())
    }

    /// Dates shown as columns of the current view.
    pub fn visible_days(&self) -> Vec<NaiveDate> {
        let ui = self.ui.read();
        let monday = self.data.read().settings.week_starts_monday;
        visible_days(ui.view, ui.anchor, monday)
    }

    // ---------- history ----------

    /// Apply a change as one undoable step.
    pub fn commit(mut self, f: impl FnOnce(&mut Data)) {
        let snap = self.data.peek().clone();
        {
            let mut d = self.data.write();
            f(&mut d);
            d.sync_task_dates();
        }
        if *self.data.peek() != snap {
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
        let snap = self.data.peek().clone();
        {
            let mut d = self.data.write();
            f(&mut d);
            d.sync_task_dates();
        }
        if *self.data.peek() == snap {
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
        if let Some(mut prev) = prev {
            // Preferences are not part of history.
            prev.settings = self.data.peek().settings.clone();
            let cur = std::mem::replace(&mut *self.data.write(), prev);
            self.redo.write().push(cur);
            self.after_history();
        }
    }

    pub fn do_redo(mut self) {
        let next = self.redo.write().pop();
        if let Some(mut next) = next {
            next.settings = self.data.peek().settings.clone();
            let cur = std::mem::replace(&mut *self.data.write(), next);
            self.undo.write().push(cur);
            self.after_history();
        }
    }

    fn after_history(mut self) {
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
        drop(ui);
        self.toast.set(None);
    }

    // ---------- feedback ----------

    pub fn notify(mut self, msg: impl Into<String>, undo: bool) {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.toast.set(Some(Toast { msg: msg.into(), seq, undo }));
        let mut toast = self.toast;
        // Not tied to the calling component (it may unmount, e.g. the palette).
        dioxus::core::spawn_forever(async move {
            platform::sleep_ms(4200).await;
            if toast.peek().as_ref().map(|t| t.seq) == Some(seq) {
                toast.set(None);
            }
        });
    }

    // ---------- navigation ----------

    pub fn navigate(mut self, dir: i32) {
        let mut ui = self.ui.write();
        ui.anchor = match ui.view {
            View::Day => ui.anchor + Duration::days(dir as i64),
            View::Week => ui.anchor + Duration::days(7 * dir as i64),
            View::Month => add_months(ui.anchor, dir),
            View::Year => add_months(ui.anchor, 12 * dir),
        };
        ui.anim = if dir > 0 { Anim::Next } else { Anim::Prev };
        ui.nav_seq += 1;
    }

    pub fn go_today(mut self) {
        let today = self.now.peek().date();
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
            ui.view = v;
            ui.anim = Anim::Zoom;
            ui.nav_seq += 1;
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
        ui.anchor = date;
        if ui.view != view {
            ui.view = view;
            drop(ui);
            self.data.write().settings.view = view;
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
        }
    }

    pub fn deselect(mut self) {
        {
            let mut ui = self.ui.write();
            ui.sel = None;
            ui.edit_snap = false;
            ui.fresh = false;
        }
        self.drop_abandoned_fresh();
    }

    /// After editing repeat rules the selected occurrence may not exist any more:
    /// fall back to the series' first occurrence.
    pub fn fix_selection(self) {
        let Some(s) = self.ui.peek().sel else { return };
        let ok = self
            .data
            .peek()
            .event(s.id)
            .map(|e| !cal::occurrences_of(e, s.date, s.date + Duration::days(1)).iter().all(|o| o.date != s.date))
            .unwrap_or(false);
        if !ok {
            if let Some(start) = self.data.peek().event(s.id).map(|e| e.start.date()) {
                self.with_ui(|u| u.sel = Some(Sel { id: s.id, date: start }));
            }
        }
    }

    /// Remove a just-created event that the user never touched.
    fn drop_abandoned_fresh(mut self) {
        let Some((ev, depth)) = self.ui.peek().fresh_snap.clone() else { return };
        self.ui.write().fresh_snap = None;
        let untouched = self.data.peek().event(ev.id) == Some(&ev);
        if !untouched {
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
    pub fn create_event(mut self, start: NaiveDateTime, end: NaiveDateTime, all_day: bool) -> Id {
        self.drop_abandoned_fresh();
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
                category: Category::Work,
                repeat: Repeat::None,
                repeat_until: None,
                exdates: vec![],
                task: None,
            });
        });
        let created = self.data.peek().event(id).cloned();
        let depth = self.undo.peek().len();
        let mut ui = self.ui.write();
        ui.sel = Some(Sel { id, date: start.date() });
        ui.edit_snap = true; // creation already recorded
        ui.fresh = true;
        ui.fresh_snap = created.map(|e| (e, depth));
        id
    }

    /// Delete an event (or ask first when it's part of a series).
    pub fn request_delete(mut self, id: Id, date: NaiveDate) {
        let recurring = self.data.peek().event(id).map(|e| e.is_recurring()).unwrap_or(false);
        if recurring {
            self.ui.write().choice = Some(Choice::Delete { id, date });
        } else {
            self.commit(|d| d.remove_event(id));
            self.ui.write().sel = None;
            let msg = self.t().deleted;
            self.notify(msg, true);
        }
    }

    pub fn delete_occurrence(mut self, id: Id, date: NaiveDate) {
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

    pub fn delete_series(mut self, id: Id) {
        self.commit(|d| d.remove_event(id));
        self.ui.write().sel = None;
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
        self.commit(|d| {
            if let Some(e) = d.event_mut(id) {
                e.shift(delta);
            }
        });
    }

    /// Change the length of an event (or a whole series) by `delta`.
    pub fn resize_series(self, id: Id, delta: Duration) {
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
        let now = *self.now.peek();
        self.commit(|d| {
            let done = d.task(id).map(|t| t.done).unwrap_or(false);
            d.set_task_done(id, !done, now);
        });
    }

    /// Put a task on the calendar (or move its existing block).
    pub fn schedule_task(self, task: Id, start: NaiveDateTime, end: NaiveDateTime, all_day: bool) {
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
                    category: Category::Focus,
                    repeat: Repeat::None,
                    repeat_until: None,
                    exdates: vec![],
                    task: Some(task),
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

    pub fn begin_drag(mut self, kind: DragKind, at: (f64, f64)) {
        let grid_drag = !matches!(kind, DragKind::DayMove { month: true, .. });
        self.drag.set(Some(Drag { kind, origin: at, cur: at, active: false, grid: None, month: None, view: None }));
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
        if grid_drag && matches!(self.ui.peek().view, View::Day | View::Week) {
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

    pub fn drag_move(mut self, at: (f64, f64)) {
        let mut w = self.drag.write();
        if let Some(d) = w.as_mut() {
            d.cur = at;
            if !d.active {
                let dx = at.0 - d.origin.0;
                let dy = at.1 - d.origin.1;
                if dx * dx + dy * dy > 16.0 {
                    d.active = true;
                }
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
        self.drag.set(None);
    }

    /// Compute what the current drag would produce.
    pub fn preview(&self, d: &Drag) -> Option<Preview> {
        let ui = self.ui.peek();
        let monday = self.data.peek().settings.week_starts_monday;
        let days = visible_days(ui.view, ui.anchor, monday);
        let in_grid = matches!(ui.view, View::Day | View::Week);
        let grid_cell = |p: (f64, f64)| -> Option<(NaiveDate, i64)> {
            let r = d.grid?;
            if !in_grid || days.is_empty() {
                return None;
            }
            let col_w = r.w / days.len() as f64;
            let col = (((p.0 - r.x) / col_w).floor() as i64).clamp(0, days.len() as i64 - 1) as usize;
            let min = ((p.1 - r.y) / HOUR_H * 60.0) as i64;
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
        self.drag.set(None);
        if !d.active {
            // A click, not a drag.
            match d.kind {
                DragKind::Move { id, date, .. } | DragKind::Resize { id, date, .. } | DragKind::DayMove { id, date, .. } => {
                    self.select(id, date)
                }
                DragKind::Create { day } => {
                    if self.ui.peek().sel.is_some() {
                        self.deselect();
                        return;
                    }
                    let min = match (d.grid, self.ui.peek().view) {
                        (Some(r), View::Day | View::Week) => ((d.origin.1 - r.y) / HOUR_H * 60.0) as i64,
                        _ => 9 * 60,
                    };
                    let s = (min.div_euclid(30) * 30).clamp(0, 24 * 60 - 30);
                    let len = self.data.peek().settings.default_minutes.max(15) as i64;
                    let start = cal::midnight(day) + Duration::minutes(s);
                    self.create_event(start, start + Duration::minutes(len), false);
                }
                DragKind::Task { .. } => {}
            }
            return;
        }
        let Some(p) = self.preview(&d) else { return };
        match (d.kind, p) {
            (DragKind::Create { .. }, Preview::Block { start, end, .. }) => {
                self.create_event(start, end, false);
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

pub fn visible_days(view: View, anchor: NaiveDate, monday: bool) -> Vec<NaiveDate> {
    match view {
        View::Day => vec![anchor],
        View::Week => {
            let s = start_of_week(anchor, monday);
            (0..7).map(|i| s + Duration::days(i)).collect()
        }
        View::Month => month_grid(anchor, monday),
        View::Year => vec![],
    }
}
