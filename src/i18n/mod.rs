//! Localisation: one file per language, all sharing the same `Locale` shape.
//!
//! To add a language: copy `en.rs`, translate every string, add a `Lang` variant
//! in model.rs and a line in `locale()` below.

mod de;
mod en;
mod es;
mod fr;
mod nl;
mod ru;
mod uk;

use crate::model::{Category, Lang, Priority, Repeat, View};
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};

/// Every user-visible string.
/// Placeholders in `{braces}` are replaced at runtime and must be kept as-is.
#[allow(dead_code)]
pub struct Tr {
    // ---- navigation & views ----
    pub today: &'static str,
    pub tomorrow: &'static str,
    pub yesterday: &'static str,
    pub day: &'static str,
    /// Segmented-control label for the multi-day view, e.g. "{n} Days".
    pub n_days: &'static str,
    pub week: &'static str,
    /// "Week {n}" shown under the title.
    pub week_n: &'static str,
    pub month: &'static str,
    pub year: &'static str,
    pub view: &'static str,
    /// Short week-number prefix in the grid, e.g. "W" → "W46".
    pub wk: &'static str,
    pub search_or_add: &'static str,
    // ---- tasks ----
    pub tasks: &'static str,
    pub add_task: &'static str,
    pub completed: &'static str,
    pub clear: &'static str,
    pub no_tasks: &'static str,
    pub overdue: &'static str,
    pub upcoming: &'static str,
    pub no_date: &'static str,
    pub drag_hint: &'static str,
    pub unschedule: &'static str,
    // ---- events ----
    pub all_day: &'static str,
    pub new_event: &'static str,
    pub new_task: &'static str,
    pub starts: &'static str,
    pub ends: &'static str,
    pub repeat: &'static str,
    pub until: &'static str,
    pub forever: &'static str,
    pub category: &'static str,
    pub categories: &'static str,
    /// Settings tabs: the calendar view / the list of calendars (German has one word for both).
    pub tab_calendar: &'static str,
    pub tab_calendars: &'static str,
    pub location: &'static str,
    pub notes: &'static str,
    pub priority: &'static str,
    pub reminder: &'static str,
    pub no_reminder: &'static str,
    /// "{t} before" — {t} is a duration like "10 min".
    pub reminder_before: &'static str,
    pub at_start: &'static str,
    /// Round 44 — an all-day event's reminder on its own day: "On the day, 09:00".
    pub reminder_on_day: &'static str,
    pub edit: &'static str,
    pub done: &'static str,
    pub delete: &'static str,
    pub duplicate: &'static str,
    pub close: &'static str,
    pub up_next: &'static str,
    pub free_day: &'static str,
    /// "booked" as in "3 h booked".
    pub booked: &'static str,
    pub starting_now: &'static str,
    /// "In {n} min".
    pub starts_in: &'static str,
    // ---- recurring ----
    pub this_event: &'static str,
    pub all_events: &'static str,
    pub recurring_q_move: &'static str,
    pub recurring_q_delete: &'static str,
    pub recurring_q_change: &'static str,
    pub cancel: &'static str,
    // ---- feedback ----
    pub undo: &'static str,
    pub deleted: &'static str,
    pub moved: &'static str,
    pub created: &'static str,
    pub scheduled: &'static str,
    pub imported: &'static str,
    pub import_failed: &'static str,
    // ---- palette ----
    pub search_ph: &'static str,
    pub palette_hint: &'static str,
    pub create_event: &'static str,
    pub create_task: &'static str,
    pub commands: &'static str,
    pub events: &'static str,
    pub nothing_found: &'static str,
    pub go_today: &'static str,
    pub toggle_sidebar: &'static str,
    pub toggle_theme: &'static str,
    /// Round 44 — the window buttons on Windows (Mono's own title bar): Windows' own words.
    pub win_minimize: &'static str,
    pub win_maximize: &'static str,
    pub win_restore: &'static str,
    pub win_close: &'static str,
    pub show_widget: &'static str,
    // ---- settings ----
    pub settings: &'static str,
    pub general: &'static str,
    pub appearance: &'static str,
    pub calendar: &'static str,
    pub data: &'static str,
    pub shortcuts: &'static str,
    pub about: &'static str,
    pub about_text: &'static str,
    pub theme_dark: &'static str,
    pub theme_light: &'static str,
    pub theme_system: &'static str,
    pub theme_day_night: &'static str,
    pub set_group_look: &'static str,
    pub set_group_plan: &'static str,
    pub theme_day_night_hint: &'static str,
    /// Section headers in Settings → Appearance.
    pub theme: &'static str,
    pub palette: &'static str,
    /// One-line descriptions: Graphite, Apple, Signal, Paper, Aurora.
    pub palette_desc: [&'static str; 7],
    pub language: &'static str,
    pub sounds: &'static str,
    pub sounds_desc: &'static str,
    pub notifications: &'static str,
    pub notifications_desc: &'static str,
    pub notifications_blocked: &'static str,
    pub allow_notifications: &'static str,
    pub default_reminder: &'static str,
    pub week_starts: &'static str,
    pub monday: &'static str,
    pub sunday: &'static str,
    pub time_format: &'static str,
    pub default_len: &'static str,
    pub multi_day: &'static str,
    pub week_numbers: &'static str,
    pub categories_desc: &'static str,
    pub new_calendar: &'static str,
    pub calendar_name_ph: &'static str,
    pub color: &'static str,
    pub icon: &'static str,
    pub delete_cal: &'static str,
    pub delete_cal_confirm: &'static str,
    pub import_title: &'static str,
    pub import_into: &'static str,
    pub import_hint: &'static str,
    pub choose_files: &'static str,
    pub drop_files: &'static str,
    pub import_found: &'static str,
    pub import_nothing: &'static str,
    pub import_btn: &'static str,
    pub new_calendar_named: &'static str,
    pub import_more: &'static str,
    pub show_only: &'static str,
    pub greet_morning: &'static str,
    pub greet_afternoon: &'static str,
    pub greet_evening: &'static str,
    pub greet_night: &'static str,
    pub your_name: &'static str,
    pub your_name_ph: &'static str,
    pub until_time: &'static str,
    pub tips_title: &'static str,
    pub tip_quick: &'static str,
    pub tip_import: &'static str,
    pub tip_cals: &'static str,
    pub got_it: &'static str,
    pub empty_day_hint: &'static str,
    pub import_cal: &'static str,
    pub import_tasks: &'static str,
    pub import_cal_hint: &'static str,
    pub import_tasks_hint: &'static str,
    pub files: &'static str,
    pub which_calendar: &'static str,
    pub keep_separate: &'static str,
    pub keep_separate_desc: &'static str,
    pub choose_calendar_first: &'static str,
    pub tasks_off: &'static str,
    pub turn_on: &'static str,
    pub tasks_feature: &'static str,
    pub tasks_feature_desc: &'static str,
    pub export_ics_desc: &'static str,
    pub backup_desc: &'static str,
    pub restore_desc: &'static str,
    pub reset_desc: &'static str,
    pub export: &'static str,
    pub danger_zone: &'static str,
    pub stored_locally: &'static str,
    pub palette_more: &'static str,
    // ---- own palettes (Settings → Appearance) ----
    pub palette_wood: &'static str,
    pub palette_yours: &'static str,
    pub palette_create: &'static str,
    pub palette_create_desc: &'static str,
    pub palette_new_name: &'static str,
    pub palette_name: &'static str,
    pub palette_base: &'static str,
    pub palette_base_desc: &'static str,
    pub palette_accent: &'static str,
    pub palette_accent_desc: &'static str,
    pub palette_glow: &'static str,
    pub palette_glow_desc: &'static str,
    pub palette_surface: &'static str,
    pub palette_glass: &'static str,
    pub palette_matte: &'static str,
    pub palette_contrast: &'static str,
    pub contrast_soft: &'static str,
    pub contrast_standard: &'static str,
    pub contrast_high: &'static str,
    pub palette_auto_note: &'static str,
    pub palette_deleted: &'static str,
    pub palette_copy_name: &'static str,
    pub palette_limit: &'static str,
    pub default_tag: &'static str,
    pub collapse: &'static str,
    pub expand: &'static str,
    pub stats_line: &'static str,
    pub palette_hint_events: &'static str,
    pub search_ph_events: &'static str,
    pub stats_tasks: &'static str,
    pub skipped_tasks: &'static str,
    pub no_events_in_file: &'static str,
    pub no_tasks_in_file: &'static str,
    pub show_all: &'static str,
    pub import_ics: &'static str,
    pub export_ics: &'static str,
    pub backup: &'static str,
    pub restore: &'static str,
    pub reset: &'static str,
    pub reset_confirm: &'static str,
    // ---- units ----
    pub min: &'static str,
    pub hr: &'static str,
    pub more: &'static str,
    // ---- help ----
    pub help_quick_add: &'static str,
    pub help_new: &'static str,
    pub help_views: &'static str,
    pub help_nav: &'static str,
    pub help_today: &'static str,
    pub help_edit: &'static str,
    pub help_sidebar: &'static str,
    pub help_delete: &'static str,
    pub help_undo: &'static str,
    pub help_settings: &'static str,
    pub help_close: &'static str,
    pub help_help: &'static str,
    pub tip_drag_create: &'static str,
    pub tip_drag_move: &'static str,
    pub tip_dbl_month: &'static str,
    pub tip_drop_task: &'static str,
    pub tip_swipe: &'static str,
    // ---- widget ----
    pub now: &'static str,
    pub nothing_else_today: &'static str,
    pub open_app: &'static str,
    pub tray_item: &'static str,
    pub tray_item_desc: &'static str,
    pub notifications_desc_win: &'static str,
    pub sync_title: &'static str,
    pub sync_off_title: &'static str,
    pub sync_off_desc: &'static str,
    pub sync_turn_on: &'static str,
    pub sync_turned_on: &'static str,
    pub sync_join_btn: &'static str,
    pub sync_server: &'static str,
    pub sync_server_desc: &'static str,
    pub sync_server_desc_unset: &'static str,
    pub sync_unavailable: &'static str,
    pub sync_own_server: &'static str,
    pub sync_on_title: &'static str,
    pub sync_never: &'static str,
    pub sync_synced_now: &'static str,
    pub sync_synced_ago: &'static str,
    pub sync_synced_on: &'static str,
    pub sync_syncing: &'static str,
    pub sync_server_line: &'static str,
    pub sync_now: &'static str,
    pub sync_add_device: &'static str,
    pub sync_add_device_desc: &'static str,
    pub sync_add_device_desc_paste: &'static str,
    pub sync_show_code: &'static str,
    pub sync_hide_code: &'static str,
    pub sync_qr_label: &'static str,
    pub sync_code_warning: &'static str,
    pub sync_site_note: &'static str,
    pub sync_turn_off: &'static str,
    pub sync_turn_off_desc: &'static str,
    pub sync_off_btn: &'static str,
    pub sync_off_confirm: &'static str,
    pub sync_turned_off: &'static str,
    pub sync_paste_title: &'static str,
    pub sync_paste_desc: &'static str,
    pub sync_paste_ph: &'static str,
    pub sync_paste_bad: &'static str,
    pub sync_join_title: &'static str,
    pub sync_join_fresh: &'static str,
    pub sync_join_merge: &'static str,
    pub sync_join_switch: &'static str,
    pub sync_join_private: &'static str,
    pub sync_join_warning: &'static str,
    pub sync_join_no_server: &'static str,
    pub sync_join: &'static str,
    pub sync_joined: &'static str,
    pub sync_already: &'static str,
    pub sync_stored: &'static str,
    pub sync_err_unset: &'static str,
    pub sync_err_bad_server: &'static str,
    pub sync_err_network: &'static str,
    pub sync_err_timeout: &'static str,
    pub sync_err_server: &'static str,
    pub sync_err_denied: &'static str,
    pub sync_err_too_big: &'static str,
    pub sync_err_key: &'static str,
    pub sync_err_newer: &'static str,
    pub sync_err_relay: &'static str,
    pub notifications_desc_mac: &'static str,
    pub notifications_denied_mac: &'static str,
    pub open_system_settings: &'static str,
    /// Round 45 — how macOS shows Mono's notifications when they don't pop up, and Settings'
    /// test notification.
    pub notifications_quiet_mac: &'static str,
    pub notifications_summary_mac: &'static str,
    pub notifications_hidden_mac: &'static str,
    pub notif_test: &'static str,
    pub notif_test_desc: &'static str,
    pub notif_test_btn: &'static str,
    pub notif_test_title: &'static str,
    pub notif_test_body: &'static str,
    pub notif_test_sent: &'static str,
    pub notif_test_denied: &'static str,
    pub notif_test_failed: &'static str,
    /// Under the reminder banners when more fired than fit: "+{n} more · Show all".
    pub reminders_more: &'static str,
    pub subscribe_link: &'static str,
    pub sub_title: &'static str,
    pub sub_desc: &'static str,
    pub sub_link_label: &'static str,
    pub sub_name_label: &'static str,
    pub sub_url_ph: &'static str,
    pub sub_name_ph: &'static str,
    pub sub_btn: &'static str,
    pub sub_loading: &'static str,
    pub sub_private: &'static str,
    pub sub_note: &'static str,
    pub subscribed: &'static str,
    pub sub_already: &'static str,
    pub sub_refresh: &'static str,
    pub sub_refreshing: &'static str,
    pub sub_updated_now: &'static str,
    pub sub_updated_ago: &'static str,
    pub sub_updated_on: &'static str,
    pub sub_never: &'static str,
    pub sub_label: &'static str,
    pub sub_link: &'static str,
    pub sub_unsubscribe: &'static str,
    pub sub_unsubscribe_confirm: &'static str,
    /// Toast after unsubscribing ({name}).
    pub sub_unsubscribed: &'static str,
    pub sub_ro_hint: &'static str,
    pub sub_tile_hint: &'static str,
    pub sub_err_url: &'static str,
    pub sub_err_network: &'static str,
    pub sub_err_timeout: &'static str,
    pub sub_err_denied: &'static str,
    pub sub_err_missing: &'static str,
    pub sub_err_server: &'static str,
    pub sub_err_http: &'static str,
    pub sub_err_cors: &'static str,
    pub sub_err_secure: &'static str,
    pub sub_err_big: &'static str,
    pub sub_err_big_web: &'static str,
    pub sub_err_not_cal: &'static str,
    pub sub_err_cut: &'static str,
    pub sub_err_no_curl: &'static str,
    pub battery_saver: &'static str,
    pub battery_saver_desc: &'static str,
    /// Settings → Appearance: Mono opens out of a soft blur.
    pub launch_anim: &'static str,
    pub launch_anim_desc: &'static str,
    pub quit_app: &'static str,
    pub menu_bar_item: &'static str,
    pub menu_bar_item_desc: &'static str,
    // ---- Round 18 — menu bar countdown (src/tray.rs) and quick add from anywhere (src/quick_add.rs) ----
    /// The menu bar's next event more than an hour ahead: "at 14:30" ({t} = the time).
    pub at_time: &'static str,
    /// Settings → General: the next event beside the date (Mac) / in the tray icon's tip (Windows).
    pub mb_next: &'static str,
    pub tray_next: &'static str,
    pub mb_next_desc: &'static str,
    /// Settings → General: the system-wide quick-add shortcut.
    pub qa_title: &'static str,
    pub qa_desc: &'static str,
    /// Label in front of the shortcut choices.
    pub qa_shortcut: &'static str,
    /// The shortcut couldn't be registered (another app has it).
    pub qa_taken: &'static str,
    /// The quick-add panel: an example in its empty field (must parse as tomorrow 13:00).
    pub qa_ph: &'static str,
    /// The quick-add panel while its field is empty.
    pub qa_hint: &'static str,
    pub holidays: &'static str,
    pub holidays_desc: &'static str,
    pub holidays_in: &'static str,
    pub holiday_day_off: &'static str,
    pub off: &'static str,
    pub moon_phases: &'static str,
    pub moon_phases_desc: &'static str,
    pub print_title: &'static str,
    pub print_desc: &'static str,
    pub print_list: &'static str,
    pub print_color: &'static str,
    pub print_details: &'static str,
    pub print_btn: &'static str,
    // ---- Round 15 — Find free time (ui/freetime_sheet.rs) ----
    /// Sheet title and ⌘K command.
    pub ft_title: &'static str,
    /// Under the title.
    pub ft_desc: &'static str,
    /// Row label: how long.
    pub ft_length: &'static str,
    /// Row label: which days.
    pub ft_when: &'static str,
    /// Length chip: a length of your own (opens − / + steps).
    pub ft_custom: &'static str,
    /// Range chip: dates of your own.
    pub ft_dates: &'static str,
    pub ft_this_week: &'static str,
    pub ft_next_week: &'static str,
    /// The folded row with hours, weekends, buffer, calendars.
    pub ft_options: &'static str,
    /// Switch: look on Saturdays and Sundays too.
    pub ft_weekends: &'static str,
    /// Options summary: Monday to Friday only.
    pub ft_weekdays: &'static str,
    /// Options summary: weekends included.
    pub ft_every_day: &'static str,
    /// Row label: minutes kept free around every event.
    pub ft_buffer: &'static str,
    /// Buffer chip: none.
    pub ft_buffer_none: &'static str,
    /// Options summary: no buffer.
    pub ft_no_buffer: &'static str,
    /// Options summary: {n} = minutes.
    pub ft_buffer_n: &'static str,
    /// Row label above the calendar checkboxes.
    pub ft_cals: &'static str,
    /// On a window chip after its times: {t} = how long it is (“2 h”).
    pub ft_free: &'static str,
    /// Tooltip of a window chip: {t} = the new event's times.
    pub ft_book: &'static str,
    /// Nothing found.
    pub ft_empty: &'static str,
    /// Under “nothing found”.
    pub ft_empty_hint: &'static str,
    /// Button in the empty state.
    pub ft_try_next: &'static str,
    /// Footer: {n} = how many windows.
    pub ft_found: &'static str,
    /// Footer, after the count.
    pub ft_click_hint: &'static str,
    /// Round 19 — the same on a touch screen.
    pub ft_tap_hint: &'static str,
    pub summary_first: &'static str,
    pub summary_tasks: &'static str,
    pub morning_summary: &'static str,
    pub morning_summary_desc: &'static str,
    /// Under the summary time when notifications can't be shown here.
    pub summary_no_notif: &'static str,
    pub summary_more: &'static str,
    pub summary_tomorrow: &'static str,
    pub summary_today: &'static str,
    pub add_reminder: &'static str,
    pub remove: &'static str,
    pub back_to: &'static str,
    pub open_day: &'static str,
    pub paste_link_desc: &'static str,
    pub storage_full: &'static str,
    pub photo_too_big: &'static str,
    pub trash: &'static str,
    pub trash_desc: &'static str,
    pub trash_none: &'static str,
    pub empty_trash: &'static str,
    pub restore_one: &'static str,
    pub restored: &'static str,
    pub deleted_ago: &'static str,
    pub update_cal: &'static str,
    pub already_have: &'static str,
    pub cal_updated: &'static str,
    pub ob_use_q: &'static str,
    pub ob_use_hint: &'static str,
    pub use_study: &'static str,
    pub use_family: &'static str,
    pub use_sport: &'static str,
    pub use_travel: &'static str,
    pub use_projects: &'static str,
    pub use_birthdays: &'static str,
    pub share_busy: &'static str,
    pub share_busy_desc: &'static str,
    pub busy_title: &'static str,
    pub world_clock: &'static str,
    pub world_clock_desc: &'static str,
    pub add_city: &'static str,
    pub view_options: &'static str,
    pub show_weekends: &'static str,
    pub show_weekends_desc: &'static str,
    pub dim_past: &'static str,
    pub working_hours: &'static str,
    pub working_hours_desc: &'static str,
    pub from: &'static str,
    pub to: &'static str,
    pub secondary_tz: &'static str,
    pub secondary_tz_desc: &'static str,
    pub none_tz: &'static str,
    pub shortcuts_on: &'static str,
    pub shortcuts_on_desc: &'static str,
    pub region: &'static str,
    pub customization: &'static str,
    pub looks: &'static str,
    pub looks_desc: &'static str,
    pub look_n: &'static str,
    pub look_name_ph: &'static str,
    pub reset_look: &'static str,
    pub backdrop: &'static str,
    pub bd_glow: &'static str,
    pub bd_plain: &'static str,
    pub bd_photo: &'static str,
    pub choose_photo: &'static str,
    pub remove_photo: &'static str,
    pub photo_failed: &'static str,
    pub blur: &'static str,
    /// Hint under the background file chooser.
    pub media_formats: &'static str,
    pub media_too_big: &'static str,
    pub media_unsupported: &'static str,
    pub media_failed: &'static str,
    pub anim_too_large: &'static str,
    pub media_no_room: &'static str,
    /// A private browser window keeps no files (own backgrounds and sounds).
    pub files_private: &'static str,
    pub brightness: &'static str,
    pub saturation: &'static str,
    pub position: &'static str,
    pub pos_top: &'static str,
    pub pos_center: &'static str,
    pub pos_bottom: &'static str,
    pub speed: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    /// Hint under the playback controls of a moving background.
    pub anim_energy: &'static str,
    // Round 14: a video background's sound, and what a video really costs.
    /// Switch under a video background's controls.
    pub video_sound: &'static str,
    pub video_sound_desc: &'static str,
    /// A size in whole megabytes / gigabytes ({n}).
    pub size_mb: &'static str,
    pub size_gb: &'static str,
    /// A frame rate ({n} frames a second).
    pub vid_fps: &'static str,
    /// On the file button while a chosen background is being kept.
    pub media_saving: &'static str,
    /// Amber line under a heavy video: {why} = what makes it heavy, joined by ", ".
    pub vid_heavy: &'static str,
    /// One reason: {c} = the codec (VP9, AV1 …).
    pub vid_soft: &'static str,
    /// One reason: {s} = the file's size.
    pub vid_disk: &'static str,
    /// Under every video background: what its length and its format cost.
    pub vid_why: &'static str,
    pub glow_strength: &'static str,
    pub motion: &'static str,
    pub motion_still: &'static str,
    pub motion_slow: &'static str,
    pub motion_normal: &'static str,
    /// Tooltip of the colour picker swatch.
    pub custom_colour: &'static str,
    /// Customization section with font and texture.
    pub style_section: &'static str,
    pub font: &'static str,
    pub font_system: &'static str,
    pub font_rounded: &'static str,
    pub font_serif: &'static str,
    pub font_mono: &'static str,
    pub texture: &'static str,
    pub tex_off: &'static str,
    pub tex_grain: &'static str,
    pub tex_paper: &'static str,
    pub glass_strength: &'static str,
    pub glass_desc: &'static str,
    pub density: &'static str,
    pub compact: &'static str,
    pub normal: &'static str,
    pub roomy: &'static str,
    pub corners: &'static str,
    pub c_square: &'static str,
    pub c_round: &'static str,
    pub c_soft: &'static str,
    pub event_style: &'static str,
    pub ev_tinted: &'static str,
    pub ev_solid: &'static str,
    pub ev_outline: &'static str,
    pub sidebar_blocks: &'static str,
    pub sidebar_blocks_desc: &'static str,
    // ---- sidebar widgets & sizes ----
    /// Sidebar widget: clock
    pub w_clock: &'static str,
    /// Sidebar widget: pomodoro-style focus timer
    pub w_focus: &'static str,
    /// Sidebar widget: countdown
    pub w_countdown: &'static str,
    /// Sidebar widget: how much of the day / week / month / year is behind
    pub w_progress: &'static str,
    /// Sidebar widget: the Moon today
    pub w_moon: &'static str,
    /// Sidebar widget: a small scratch note
    pub w_note: &'static str,
    /// Sidebar widget: how busy each day of this week is
    pub w_week: &'static str,
    /// Sidebar widget: the event on now, or the next one today
    pub w_next: &'static str,
    /// Next event: how long until it starts ({t} = "25 min", "1 h 20 min")
    pub ne_in: &'static str,
    /// Next event, while it runs: after “Now · ” ({t} = "20 min")
    pub ne_left: &'static str,
    /// Next event: before the event that follows soon after (“Then 15:00 Physics”)
    pub ne_then: &'static str,
    /// Next event (large): over the events after it
    pub ne_later: &'static str,
    /// A sidebar block’s size (S / M / L)
    pub size: &'static str,
    pub size_s: &'static str,
    pub size_m: &'static str,
    pub size_l: &'static str,
    /// Under the sidebar block list
    pub sidebar_sizes_desc: &'static str,
    // ---- Round 17 — Settings → Sidebar, more sidebar widgets, the shortcuts button ----
    /// Settings → General → Keyboard shortcuts: the button that opens the whole list
    pub shortcuts_all: &'static str,
    /// Settings → Sidebar: under the title
    pub sb_desc: &'static str,
    /// Settings → Sidebar: the section over the block list
    pub sb_blocks: &'static str,
    /// Settings → Sidebar: the blocks belong to the active look; {look} = its name
    pub sb_per_look: &'static str,
    /// Customization: the card that leads to Settings → Sidebar
    pub sb_pick: &'static str,
    /// Under it
    pub sb_moved: &'static str,
    /// Sidebar widget: today's free windows (Find free time)
    pub w_free: &'static str,
    /// Sidebar widget: the focus sounds on their own
    pub w_sounds: &'static str,
    /// Sidebar widget: the next public holiday
    pub w_holiday: &'static str,
    /// Free time widget: nothing more today
    pub wf_none_today: &'static str,
    /// Free time widget (small): nothing in the days ahead
    pub wf_none: &'static str,
    /// Templates widget, while there are none
    pub wt_empty: &'static str,
    /// Holiday widget without a holidays calendar
    pub wh_none: &'static str,
    /// Its button: Settings → Calendar → Public holidays
    pub wh_pick: &'static str,
    /// Holiday widget: the holiday is a day off
    pub wh_day_off: &'static str,
    /// Heading above the widgets in the sidebar block list
    pub widgets_title: &'static str,
    /// Focus timer: the work phase
    pub focus_phase: &'static str,
    /// Focus timer: the rest phase
    pub break_phase: &'static str,
    pub focus_start: &'static str,
    pub focus_resume: &'static str,
    pub focus_reset: &'static str,
    /// Notification title when a focus session ends
    pub focus_done: &'static str,
    /// {n} = minutes
    pub focus_done_body: &'static str,
    pub break_done: &'static str,
    pub break_done_body: &'static str,
    /// Focus sessions finished today; {n} = count
    pub focus_rounds: &'static str,
    // ---- Round 15 — focus suite ----
    /// Now mode: everything but the event on now, the next ones and the focus timer fades back (toolbar, ⌘K, F)
    pub now_mode: &'static str,
    /// Now mode, when nothing more is on today
    pub now_clear: &'static str,
    /// Focus timer: the ambient sound picker's title
    pub fs_title: &'static str,
    /// Focus sound: rain
    pub fs_rain: &'static str,
    /// Focus sound: sea waves
    pub fs_waves: &'static str,
    /// Focus sound: wind in the trees, birds
    pub fs_forest: &'static str,
    /// Focus sound: a crackling fireplace
    pub fs_fire: &'static str,
    /// Focus sound: brown noise (deep, soft noise)
    pub fs_brown: &'static str,
    pub fs_thunder: &'static str,
    pub fs_stream: &'static str,
    pub fs_night: &'static str,
    pub fs_cafe: &'static str,
    pub about_sounds: &'static str,
    /// Focus sound: start with each focus session, fade out on breaks
    pub fs_auto: &'static str,
    /// Focus sound: play button
    pub fs_play: &'static str,
    /// Focus sound: stop button
    pub fs_stop: &'static str,
    /// Toast: the browser needs a click before it may play the focus sound
    pub fs_click: &'static str,
    /// Toast after the sound's name: its recording couldn't be loaded (offline, file missing)
    pub fs_failed: &'static str,
    /// ⌘K command
    pub pal_focus_start: &'static str,
    /// ⌘K command
    pub pal_focus_pause: &'static str,
    /// ⌘K command
    pub pal_sound_on: &'static str,
    /// ⌘K command
    pub pal_sound_off: &'static str,
    /// Shortcut list: Space in Now mode
    pub help_now_space: &'static str,
    /// The space bar's name on a key cap in the shortcut list
    pub key_space: &'static str,
    /// Countdown: to the next event (automatic)
    pub cd_next: &'static str,
    pub cd_none: &'static str,
    /// Countdown column label
    pub cd_days: &'static str,
    /// Countdown column label
    pub cd_hours: &'static str,
    /// Countdown column label
    pub cd_mins: &'static str,
    /// Countdown: choose your own date
    pub cd_set: &'static str,
    /// Placeholder for the countdown’s title
    pub cd_title_ph: &'static str,
    pub cd_reached: &'static str,
    /// Short for "days" in "3 d 4 h"
    pub day_short: &'static str,
    pub moon_wax_crescent: &'static str,
    pub moon_wax_gibbous: &'static str,
    pub moon_wan_gibbous: &'static str,
    pub moon_wan_crescent: &'static str,
    /// {n} = percent of the disc that is lit
    pub moon_lit: &'static str,
    pub moon_next: &'static str,
    pub note_ph: &'static str,
    pub layout: &'static str,
    pub tex_wood: &'static str,
    pub tex_stone: &'static str,
    pub tex_strength: &'static str,
    /// Customization: accent colour for buttons, today, selection and switches.
    pub accent: &'static str,
    pub accent_desc: &'static str,
    /// The first accent swatch: the palette's own accent.
    pub accent_palette: &'static str,
    /// Customization: how deep the glass panels sit (their shadows).
    pub depth: &'static str,
    pub depth_flat: &'static str,
    pub depth_soft: &'static str,
    pub depth_deep: &'static str,
    pub grid_lines: &'static str,
    pub grid_hidden: &'static str,
    pub grid_soft: &'static str,
    pub grid_strong: &'static str,
    pub today_mark: &'static str,
    pub tm_circle: &'static str,
    pub tm_square: &'static str,
    /// Short: a segmented-control label.
    pub tm_underline: &'static str,
    pub now_line: &'static str,
    pub nl_line: &'static str,
    pub nl_dot: &'static str,
    pub nl_glow: &'static str,
    pub now_accent: &'static str,
    /// Colour backdrop: the gradient moves slowly.
    pub drift: &'static str,
    pub drift_desc: &'static str,
    /// Customization section: density, corners, events, grid, today and now line.
    pub calendar_look: &'static str,
    /// A photo / GIF / WebP over the image limit (15 MB).
    pub image_too_big: &'static str,
    /// Toast after "Reset this look" (with Undo).
    pub look_reset_done: &'static str,
    /// Background "Photo" chosen, but no file yet.
    pub photo_no_file: &'static str,
    /// Customization while Battery saver is on (followed by a link to General).
    pub saver_on_note: &'static str,
    /// Customization in the Paper palette.
    pub paper_matte_note: &'static str,
    /// A percentage as the language writes it: "{n}%" or "{n}\u{a0}%" (no-break space).
    pub pct: &'static str,
    /// Under the theme cards: what Auto does, and that Light / Dark bring back the toolbar switch.
    pub theme_auto_hint: &'static str,
    /// Settings → Appearance: the size of all text.
    pub text_size: &'static str,
    /// Preview sentence under "Text size".
    pub text_size_sample: &'static str,
    /// Desktop: the text size shortcuts ({bigger}, {smaller}, {reset} are key hints).
    pub text_size_keys: &'static str,
    /// Command (⌘K): larger text.
    pub text_bigger: &'static str,
    /// Command (⌘K): smaller text.
    pub text_smaller: &'static str,
    pub ob_welcome: &'static str,
    pub ob_tagline: &'static str,
    pub ob_open: &'static str,
    pub ob_private: &'static str,
    pub ob_free: &'static str,
    pub continue_btn: &'static str,
    pub skip: &'static str,
    pub back: &'static str,
    pub start_btn: &'static str,
    pub ob_name_q: &'static str,
    pub ob_name_hint: &'static str,
    /// Round 19 — onboarding: Continue on the name step with no name (the field shakes).
    pub ob_name_need: &'static str,
    /// Round 19 — onboarding: Continue on "What will you use Mono for?" with nothing picked.
    pub ob_use_need: &'static str,
    pub ob_time_q: &'static str,
    pub ob_time_hint: &'static str,
    pub time_zone: &'static str,
    pub automatic: &'static str,
    pub tz_search: &'static str,
    pub next_btn: &'static str,
    pub skip_tour: &'static str,
    pub step_of: &'static str,
    pub tour_quick_t: &'static str,
    pub tour_quick_d: &'static str,
    pub tour_drag_t: &'static str,
    pub tour_drag_d: &'static str,
    pub tour_cals_t: &'static str,
    pub tour_cals_d: &'static str,
    pub tour_views_t: &'static str,
    pub tour_views_d: &'static str,
    /// Round 19 — the tour's first and fourth slides on a touch screen (no keys to press).
    pub tour_quick_touch: &'static str,
    pub tour_views_touch: &'static str,
    /// Round 19 — a phone (≤640 px): the first slide points at "+"; the second, on any touch
    /// screen, speaks of tapping and holding.
    pub tour_quick_phone: &'static str,
    pub tour_drag_touch_t: &'static str,
    pub tour_drag_touch: &'static str,
    pub tour_custom_t: &'static str,
    pub tour_custom_d: &'static str,
    pub license_line: &'static str,
    pub trust_code: &'static str,
    pub trust_noads: &'static str,
    pub trust_free: &'static str,
    pub source_code: &'static str,
    pub website: &'static str,
    pub terms: &'static str,
    pub privacy: &'static str,
    pub aup: &'static str,
    pub license: &'static str,
    pub show_tour: &'static str,
    pub share_title: &'static str,
    pub share_desc: &'static str,
    pub include_past: &'static str,
    pub copy_link: &'static str,
    pub link_copied: &'static str,
    pub share_ics: &'static str,
    // ---- Round 15 — send to phone ----
    /// The event card / editor button, and the sheet's title for one event.
    pub phone_send: &'static str,
    /// The sheet's title for a day; ⌘K for the day open in the Day view.
    pub phone_send_day: &'static str,
    /// ⌘K: today's events to the phone.
    pub phone_send_today: &'static str,
    /// Under an event's code.
    pub phone_hint: &'static str,
    /// Under a day's codes, one per event (with arrows).
    pub phone_day_hint: &'static str,
    /// Under a day's code that is a share link.
    pub phone_link_hint: &'static str,
    /// Copy the event's code as text.
    pub phone_copy: &'static str,
    /// Toast: the text is on the clipboard.
    pub phone_copied: &'static str,
    /// Save the event (or the day) as a calendar file.
    pub phone_save: &'static str,
    /// Paging: {i} of {n}.
    pub phone_of: &'static str,
    /// Segmented: the whole day in one code (a link).
    pub phone_all: &'static str,
    /// Segmented: one code per event.
    pub phone_each: &'static str,
    /// The notes were cut to keep the code readable.
    pub phone_notes_cut: &'static str,
    /// The notes were left out of the code.
    pub phone_notes_out: &'static str,
    /// The day is too much for one link code.
    pub phone_too_long: &'static str,
    /// Nothing on that day.
    pub phone_empty: &'static str,
    /// Button title: the previous event's code.
    pub phone_prev: &'static str,
    /// Button title: the next event's code.
    pub phone_next: &'static str,
    pub share_size: &'static str,
    pub share_long: &'static str,
    pub share_site_note: &'static str,
    pub incoming_title: &'static str,
    pub incoming_desc: &'static str,
    pub add_to_mine: &'static str,
    pub paste_link: &'static str,
    pub invalid_link: &'static str,
    pub open_shared_cmd: &'static str,
    pub calendar_added: &'static str,
    pub privacy_note: &'static str,
    pub my_calendars: &'static str,
    pub other_calendars: &'static str,
    pub other_empty: &'static str,
    pub all_calendars: &'static str,
    pub focus_on: &'static str,
    pub focus_hint: &'static str,
    pub exit_focus: &'static str,
    pub share: &'static str,
    pub share_cal: &'static str,
    pub cal_settings: &'static str,
    pub description: &'static str,
    pub description_ph: &'static str,
    pub read_only: &'static str,
    pub read_only_hint: &'static str,
    pub make_editable: &'static str,
    pub copy_to_mine: &'static str,
    pub cal_reminder: &'static str,
    pub use_general: &'static str,
    pub shared_on: &'static str,
    pub add_calendar: &'static str,
    pub open_shared: &'static str,
    pub colour_and_icon: &'static str,
    pub events_count: &'static str,
    // ---- sounds (Settings → Customization) ----
    pub pack_soft: &'static str,
    pub pack_crystal: &'static str,
    pub pack_wood: &'static str,
    pub pack_soft_desc: &'static str,
    pub pack_crystal_desc: &'static str,
    pub pack_wood_desc: &'static str,
    pub snd_volume: &'static str,
    /// Opens the list of all sounds.
    pub snd_each: &'static str,
    /// How many sounds differ from the pack: {n}.
    pub snd_changed: &'static str,
    /// Sound names (what each one is for).
    pub snd_complete: &'static str,
    pub snd_uncheck: &'static str,
    pub snd_create: &'static str,
    pub snd_delete: &'static str,
    pub snd_drop: &'static str,
    pub snd_theme: &'static str,
    pub snd_reminder: &'static str,
    pub snd_update: &'static str,
    pub snd_summary: &'static str,
    /// {p} is the pack's name.
    pub snd_from_pack: &'static str,
    pub snd_none: &'static str,
    pub snd_own: &'static str,
    pub snd_sound: &'static str,
    pub snd_no_file: &'static str,
    /// Hint under the sound file chooser (keep 10 and 30).
    pub snd_formats: &'static str,
    /// After a long file's length: it is cut at 30 s.
    pub snd_plays_30: &'static str,
    pub snd_too_big: &'static str,
    pub snd_not_audio: &'static str,
    pub snd_cant_play: &'static str,
    /// A sound file over 10 minutes is turned away (it would be decoded whole first).
    pub snd_too_long: &'static str,
    pub snd_no_room: &'static str,
    pub snd_save_failed: &'static str,
    pub snd_missing: &'static str,
    /// macOS app, reminder sound = your file.
    pub snd_mac_closed: &'static str,
    pub snd_mac_failed: &'static str,
    pub snd_stop: &'static str,
    /// Button on a sound pack card.
    pub snd_listen: &'static str,
    /// Under the Sounds section title: not part of a look.
    pub snd_desc: &'static str,
    /// Button beside the Sounds switch in General: opens Customization → Sounds.
    pub snd_pick: &'static str,
    /// Toast after an event's length changed (resize by drag, or in the editor of a series).
    pub changed: &'static str,
    /// Editor of a repeating event: what applies to the whole series.
    pub series_note: &'static str,
    /// Day agenda, 2–6 days ahead: "In {n} days" ({w} = Slavic plural of "day", see `fmt_in_days`).
    pub in_n_days: &'static str,
    /// Sidebar header chip after today's count: how many are still to come, "{n} left".
    pub n_left: &'static str,
    /// Toast after restoring a backup.
    pub restored_backup: &'static str,
    /// Toast after emptying "Recently deleted".
    pub trash_emptied: &'static str,
    /// Desktop export / backup: "Saved to Downloads — {f}" ({f} = file name).
    pub saved_to: &'static str,
    pub save_failed: &'static str,
    /// Button on the "Saved" toast: show the file in Finder / Explorer.
    pub show_file: &'static str,
    /// Start-up: the saved calendar couldn't be read; a copy was kept and it isn't saved over
    /// until you change something.
    pub data_unreadable: &'static str,
    /// …and no copy could be kept: nothing is saved in this session.
    pub data_unreadable_held: &'static str,
    /// "+" beside "Other calendars": subscribe, import or open a shared link.
    pub add_other: &'static str,
    // ---- Settings → Effects ----
    /// Settings tab: living effects (water, black magic, dark storm, snow, starry sky, noir).
    pub fx_tab: &'static str,
    /// Settings → Effects: what the tab is about.
    pub fx_desc: &'static str,
    /// Effects: none.
    pub fx_off: &'static str,
    pub fx_water: &'static str,
    pub fx_magic: &'static str,
    pub fx_storm: &'static str,
    pub fx_water_desc: &'static str,
    pub fx_magic_desc: &'static str,
    pub fx_storm_desc: &'static str,
    /// Effects: section title for where an effect shows.
    pub fx_where: &'static str,
    pub fx_edges: &'static str,
    pub fx_edges_desc: &'static str,
    pub fx_back: &'static str,
    pub fx_back_desc: &'static str,
    pub fx_clicks: &'static str,
    pub fx_clicks_desc: &'static str,
    /// Dark storm: lightning inside the clouds (Round 45: the rain and the glass catch it).
    pub fx_flash: &'static str,
    pub fx_flash_desc: &'static str,
    /// Effects: section title of the sliders.
    pub fx_tune: &'static str,
    pub fx_strength: &'static str,
    pub fx_size: &'static str,
    pub fx_density: &'static str,
    pub fx_reset: &'static str,
    /// Under the live preview.
    pub fx_try: &'static str,
    pub fx_saver_note: &'static str,
    pub fx_reduced_note: &'static str,
    pub fx_energy_note: &'static str,
    // ---- Round 15: Settings → Effects, more options and quality ----
    /// Effects: how far a click's burst reaches (slider).
    pub fx_click_size: &'static str,
    pub fx_click_size_desc: &'static str,
    /// Effects: which presses make a burst; the two choices.
    pub fx_click_where: &'static str,
    pub fx_click_buttons: &'static str,
    pub fx_click_any: &'static str,
    /// Effects: the strength of the layer behind the glass (slider).
    pub fx_back_str: &'static str,
    pub fx_back_str_desc: &'static str,
    /// Effects: how far the effect reaches from the panels' edges (slider).
    pub fx_edge_w: &'static str,
    pub fx_edge_w_desc: &'static str,
    /// Water: how many drops form on the glass.
    pub fx_rain: &'static str,
    pub fx_rain_desc: &'static str,
    /// Black magic: how thick the smoke is.
    pub fx_smoke: &'static str,
    pub fx_smoke_desc: &'static str,
    /// Black magic: how far the curls of ink reach.
    pub fx_tendrils: &'static str,
    pub fx_tendrils_desc: &'static str,
    /// Dark storm: how often lightning flashes.
    pub fx_flash_rate: &'static str,
    pub fx_flash_rate_desc: &'static str,
    /// Effects: section title over Quality.
    pub fx_quality_sec: &'static str,
    /// Effects: how finely they are drawn; the four levels and what each means.
    pub fx_quality: &'static str,
    pub fx_q_auto: &'static str,
    pub fx_q_best: &'static str,
    pub fx_q_balanced: &'static str,
    pub fx_q_saver: &'static str,
    pub fx_q_auto_desc: &'static str,
    pub fx_q_best_desc: &'static str,
    pub fx_q_balanced_desc: &'static str,
    pub fx_q_saver_desc: &'static str,
    // Round 44 — snow, the Christmas look and its December offer.
    pub fx_snow: &'static str,
    pub fx_snow_desc: &'static str,
    pub fx_snow_edges: &'static str,
    pub fx_snow_edges_desc: &'static str,
    pub fx_snow_back_desc: &'static str,
    pub fx_wind: &'static str,
    pub fx_wind_desc: &'static str,
    pub fx_garland: &'static str,
    pub fx_garland_desc: &'static str,
    pub fx_snowfall: &'static str,
    pub fx_snow_vis: &'static str,
    pub fx_snow_vis_desc: &'static str,
    pub fx_fall_speed: &'static str,
    pub fx_snow_amount: &'static str,
    pub fx_snow_amount_desc: &'static str,
    pub fx_flake_size: &'static str,
    pub fx_far_flakes: &'static str,
    pub fx_far_flakes_desc: &'static str,
    pub fx_drifts: &'static str,
    pub fx_drift_h: &'static str,
    pub fx_drift_h_desc: &'static str,
    pub fx_drift_rate: &'static str,
    pub fx_drift_rate_desc: &'static str,
    pub fx_lumps: &'static str,
    pub fx_lumps_desc: &'static str,
    pub fx_frost: &'static str,
    pub fx_frost_desc: &'static str,
    pub fx_icicles: &'static str,
    pub fx_icicles_desc: &'static str,
    pub fx_spill: &'static str,
    pub fx_spill_desc: &'static str,
    pub fx_lights: &'static str,
    pub fx_lights_blink: &'static str,
    pub fx_lights_steady: &'static str,
    pub fx_bulbs: &'static str,
    pub fx_bulbs_multi: &'static str,
    pub fx_bulbs_warm: &'static str,
    pub fx_sound_sec: &'static str,
    pub fx_snow_sound: &'static str,
    pub fx_snow_sound_desc: &'static str,
    /// Round 45 — the storm's own sections and rows (Settings → Effects).
    pub fx_lightning: &'static str,
    pub fx_flash_power: &'static str,
    pub fx_flash_power_desc: &'static str,
    pub fx_far_flash: &'static str,
    pub fx_far_flash_desc: &'static str,
    pub fx_rain_sec: &'static str,
    pub fx_storm_rain: &'static str,
    pub fx_storm_rain_desc: &'static str,
    pub fx_storm_wind_desc: &'static str,
    pub fx_splashes: &'static str,
    pub fx_splashes_desc: &'static str,
    pub fx_clouds: &'static str,
    pub fx_clouds_thick: &'static str,
    pub fx_clouds_thick_desc: &'static str,
    pub fx_cloud_size: &'static str,
    pub fx_storm_edges_desc: &'static str,
    pub fx_storm_back_desc: &'static str,
    pub fx_storm_sound: &'static str,
    pub fx_storm_sound_desc: &'static str,
    /// Round 45 — the starry sky and noir: their names, what they are, their own rows.
    pub fx_stars: &'static str,
    pub fx_stars_desc: &'static str,
    pub fx_noir: &'static str,
    pub fx_noir_desc: &'static str,
    pub fx_stars_edges_desc: &'static str,
    pub fx_stars_back_desc: &'static str,
    pub fx_stars_sec: &'static str,
    pub fx_star_count: &'static str,
    pub fx_star_count_desc: &'static str,
    pub fx_star_size: &'static str,
    pub fx_twinkle: &'static str,
    pub fx_twinkle_desc: &'static str,
    pub fx_front_stars: &'static str,
    pub fx_front_stars_desc: &'static str,
    pub fx_sky_sec: &'static str,
    pub fx_sky: &'static str,
    pub fx_sky_desc: &'static str,
    pub fx_milky: &'static str,
    pub fx_milky_desc: &'static str,
    pub fx_aurora: &'static str,
    pub fx_aurora_desc: &'static str,
    pub fx_sky_speed: &'static str,
    pub fx_sky_speed_desc: &'static str,
    pub fx_meteors: &'static str,
    pub fx_meteors_desc: &'static str,
    pub fx_meteor_rate: &'static str,
    pub fx_shower: &'static str,
    pub fx_shower_desc: &'static str,
    pub fx_noir_edges_desc: &'static str,
    pub fx_noir_back_desc: &'static str,
    pub fx_light_sec: &'static str,
    pub fx_blinds: &'static str,
    pub fx_blinds_desc: &'static str,
    pub fx_slats: &'static str,
    pub fx_angle: &'static str,
    pub fx_angle_desc: &'static str,
    pub fx_headlights: &'static str,
    pub fx_headlights_desc: &'static str,
    pub fx_film_sec: &'static str,
    pub fx_grain: &'static str,
    pub fx_grain_desc: &'static str,
    pub fx_vignette: &'static str,
    pub fx_vignette_desc: &'static str,
    pub fx_film: &'static str,
    pub fx_film_desc: &'static str,
    pub fx_noir_smoke: &'static str,
    pub fx_noir_smoke_desc: &'static str,
    pub fx_wet: &'static str,
    pub fx_wet_desc: &'static str,
    pub fx_volume: &'static str,
    pub xmas_look: &'static str,
    pub xmas_look_desc: &'static str,
    pub xmas_turn_on: &'static str,
    pub xmas_offer_kicker: &'static str,
    pub xmas_offer_title: &'static str,
    pub xmas_offer_text: &'static str,
    pub xmas_not_now: &'static str,
    pub xmas_done: &'static str,
    // ---- Settings: structure, search, action cards ----
    /// Settings tab: reminders, the morning summary and sounds.
    pub tab_notify: &'static str,
    /// General: the section of switchable features (to-do list, shortcuts, menu bar).
    pub sec_features: &'static str,
    /// Appearance: launch animation and Battery saver.
    pub sec_motion: &'static str,
    /// Calendar: public holidays and Moon phases.
    pub sec_on_calendar: &'static str,
    /// Calendar: what a new event starts with.
    pub sec_new_events: &'static str,
    // ---- Round 15 — event templates ----
    /// Settings → Calendar section and ⌘K heading: “Templates”.
    pub tpl_section: &'static str,
    /// What templates are for (Settings).
    pub tpl_desc: &'static str,
    /// No templates yet.
    pub tpl_empty: &'static str,
    /// How to make the first one.
    pub tpl_empty_desc: &'static str,
    /// Button / default name: “New template”.
    pub tpl_new: &'static str,
    /// Shown when the list is full: “Up to {n} templates”.
    pub tpl_limit: &'static str,
    /// Save sheet when the list is full ({n} = the most there can be).
    pub tpl_full: &'static str,
    /// Event card / editor action: “Save as template…”.
    pub tpl_save_as: &'static str,
    /// Title of the save sheet.
    pub tpl_save_title: &'static str,
    /// What a template keeps.
    pub tpl_save_desc: &'static str,
    /// Label of the template's name field.
    pub tpl_name: &'static str,
    /// Placeholder of the name field.
    pub tpl_name_ph: &'static str,
    /// Switch in the save sheet: “Always at {time}”.
    pub tpl_keep_time: &'static str,
    /// What happens when it is off.
    pub tpl_keep_time_desc: &'static str,
    /// Save sheet button.
    pub tpl_save_btn: &'static str,
    /// Toast: “Saved as template “{name}””.
    pub tpl_saved: &'static str,
    /// Toast after deleting one (with Undo).
    pub tpl_deleted: &'static str,
    /// “+” menu submenu: “From template”.
    pub tpl_from: &'static str,
    /// ⌘K command: “New from template…”.
    pub tpl_new_from: &'static str,
    /// ⌘K placeholder while picking a template.
    pub tpl_pick_ph: &'static str,
    /// Opens Settings → Calendar → Templates.
    pub tpl_manage: &'static str,
    /// Toast after using one: “Added from “{name}””.
    pub tpl_created: &'static str,
    /// Start choice: the next :00 / :30.
    pub tpl_next_half: &'static str,
    /// Start choice: a fixed time.
    pub tpl_at_time: &'static str,
    /// Length of the events.
    pub tpl_length: &'static str,
    /// Label: title of the events made from it.
    pub tpl_event_title: &'static str,
    /// Calendar choice: whichever is the default.
    pub tpl_default_cal: &'static str,
    /// Reorder button.
    pub tpl_move_up: &'static str,
    /// Reorder button.
    pub tpl_move_down: &'static str,
    /// Button: make an event from it today.
    pub tpl_use_now: &'static str,
    /// All-day length of one day.
    pub tpl_one_day: &'static str,
    /// All-day length of {n} days (Russian / Ukrainian use their own plurals).
    pub tpl_n_days: &'static str,
    /// A template with neither name nor title.
    pub tpl_untitled: &'static str,
    /// Settings: the search field at the top of the tabs.
    pub set_search_ph: &'static str,
    /// Settings search: the title over the results ({q} = what was typed).
    pub set_results: &'static str,
    /// Settings search found nothing: under “Nothing found”.
    pub set_nothing_hint: &'static str,
    /// Settings search: the keys under the results.
    pub set_search_keys: &'static str,
    /// Settings search: the row of sound packs.
    pub snd_pack: &'static str,
    /// The pill on the “Subscribe by link…” card.
    pub add_link: &'static str,
    /// Customization: the card that leads to the sounds (they moved to their own tab).
    pub snd_moved: &'static str,
    // ---- Round 16 — updates (Settings → About → Updates; the update toasts) ----
    /// Settings → About: the title over the updates card.
    pub upd_section: &'static str,
    /// Status line: this build has no update server or key yet.
    pub upd_unset: &'static str,
    /// Status line: no check since Mono started.
    pub upd_idle: &'static str,
    /// Status line.
    pub upd_checking: &'static str,
    /// Status line: up to date; {t} = the time of the check ("10:42").
    pub upd_latest: &'static str,
    /// Status line: {a} of {b} megabytes downloaded ("3.1", "5.2").
    pub upd_downloading: &'static str,
    /// Status line and toast: {v} = the new version, downloaded and ready.
    pub upd_ready: &'static str,
    /// Status line: a check or download failed; {why} = one of the upd_why_* below.
    pub upd_failed: &'static str,
    /// Status line: a newer version is out but this copy can't replace itself; {v} = that
    /// version, {why} = one of upd_cant_*.
    pub upd_cant: &'static str,
    /// Status line.
    pub upd_restarting: &'static str,
    /// Reasons, lowercase, after “Couldn't update:”.
    pub upd_why_network: &'static str,
    pub upd_why_timeout: &'static str,
    pub upd_why_server: &'static str,
    pub upd_why_secure: &'static str,
    pub upd_why_signature: &'static str,
    pub upd_why_damaged: &'static str,
    pub upd_why_disk: &'static str,
    pub upd_why_install: &'static str,
    /// Reasons after “Can't update this copy:”.
    pub upd_cant_not_app: &'static str,
    /// macOS ran it straight from the download (App Translocation).
    pub upd_cant_moved: &'static str,
    pub upd_cant_read_only: &'static str,
    /// Button.
    pub upd_check_now: &'static str,
    /// Switch: the automatic daily check.
    pub upd_auto: &'static str,
    pub upd_auto_desc: &'static str,
    /// Over the release notes of a downloaded update.
    pub upd_notes: &'static str,
    /// Primary button in Settings.
    pub upd_restart: &'static str,
    /// The toast's short button.
    pub upd_restart_btn: &'static str,
    /// Button: opens the website (a copy that can't update itself).
    pub upd_download: &'static str,
    /// Toast: the restart couldn't swap the new version in (all was put back).
    pub upd_install_failed: &'static str,
    /// Toast with a Download button: {v} is out, but this copy can't install it itself.
    pub upd_out: &'static str,
    /// Toast: "Restart to update" stopped because the calendar couldn't be saved first.
    pub upd_save_failed: &'static str,
    // ---- Round 17 — check for updates now; Hide in Mission Control ----
    /// ⌘K command (and, with "…", the Windows tray menu): look for an update right now.
    pub upd_check: &'static str,
    /// Toast after such a check: nothing newer; {v} = this version.
    pub upd_is_latest: &'static str,
    /// Toast: the check itself failed; {why} = one of the upd_why_*.
    pub upd_check_failed: &'static str,
    /// Web ⌘K command while a new build waits (the service worker brought it).
    pub upd_web_reload: &'static str,
    /// Settings → General (macOS): keep Mono's windows out of Mission Control.
    pub hide_mc: &'static str,
    pub hide_mc_desc: &'static str,
    /// Round 18 — Settings → General (macOS): a light trackpad tick as a dragged slider snaps
    /// onto a round value (src/ui/magnet.rs); Round 19 — also drags and swipes (src/ui/haptics.rs).
    pub haptics: &'static str,
    pub haptics_desc: &'static str,
    /// Round 19 — Settings → General and the last setup step (desktop): open Mono at login,
    /// quietly in the background (src/login_item.rs). `login_approve` / `login_open_settings`:
    /// macOS, while it waits for the user's OK in System Settings → Login Items.
    pub login_title: &'static str,
    pub login_desc: &'static str,
    pub login_approve: &'static str,
    pub login_open_settings: &'static str,
    pub login_failed: &'static str,
    /// Web toast: a new build was installed by the service worker.
    pub web_updated: &'static str,
    /// Round 19 — the desktop app started as a newer version that has no notes ("{v}").
    pub wn_updated: &'static str,
    /// Its button.
    pub web_reload: &'static str,
    // ---- Round 17 — AI assistants (MCP): Settings → Data → AI assistants, and the toasts ----
    /// Settings → Data: the section's title.
    pub mcp_section: &'static str,
    /// The switch (off by default), and under it what it allows.
    pub mcp_allow: &'static str,
    pub mcp_allow_desc: &'static str,
    /// Under the rows: how it is used, and that Mono answers only apps on this computer.
    pub mcp_how: &'static str,
    /// Row: copy the JSON block for claude_desktop_config.json (the app's name, not translated).
    pub mcp_claude: &'static str,
    pub mcp_claude_desc: &'static str,
    /// Row: copy the `claude mcp add …` command (the app's name, not translated).
    pub mcp_code: &'static str,
    pub mcp_code_desc: &'static str,
    /// The button on both rows.
    pub mcp_copy: &'static str,
    /// Link to the guide (docs/MCP.md).
    pub mcp_guide: &'static str,
    /// Status: no assistant connected now.
    pub mcp_none: &'static str,
    /// Status: {n} = the connected assistants' names (“Claude, Cursor”).
    pub mcp_connected: &'static str,
    /// After the status, lower case: {t} = the time of the last request (“10:42”).
    pub mcp_last: &'static str,
    /// macOS runs Mono from a temporary place (straight from the download): the path in the setup wouldn't last.
    pub mcp_move: &'static str,
    /// Toasts with Undo after an assistant's change; {t} = the event's or the task's title.
    pub mcp_added: &'static str,
    pub mcp_changed: &'static str,
    pub mcp_deleted: &'static str,
    pub mcp_task_added: &'static str,
    pub mcp_task_done: &'static str,
    /// Round 45 — update_tasks, delete_tasks.
    pub mcp_task_changed: &'static str,
    pub mcp_task_deleted: &'static str,
    // Round 44 — Claude in the browser and on the phone.
    pub conn_title: &'static str,
    pub conn_desc: &'static str,
    pub conn_link: &'static str,
    /// Opens claude.ai's connectors page (links::CLAUDE_CONNECTORS); conn_step1 follows it.
    pub conn_open: &'static str,
    pub conn_step1: &'static str,
    pub conn_step2: &'static str,
    pub conn_valid: &'static str,
    pub conn_expired: &'static str,
    pub conn_new_code: &'static str,
    pub conn_waiting: &'static str,
    pub conn_connecting: &'static str,
    pub conn_offline: &'static str,
    pub conn_linked: &'static str,
    pub conn_unlink: &'static str,
    pub conn_unlink_confirm: &'static str,
    pub conn_cancel: &'static str,
    pub conn_linked_toast: &'static str,
    pub conn_reset: &'static str,
    pub conn_mcp_off: &'static str,
    pub conn_failed: &'static str,
    pub conn_privacy: &'static str,
    // ---- Round 18 — Settings and About ----
    /// About: the small label over the author's Telegram handle ("Author & contact").
    pub about_author: &'static str,
    /// About: {h} = the handle ("@Pr1ludius on Telegram").
    pub about_tg: &'static str,
    /// About: the author row's tooltip.
    pub about_write: &'static str,
    /// Settings → Sidebar: back to the blocks, order and sizes a new look has.
    pub sb_reset: &'static str,
    /// Its toast (with Undo).
    pub sb_restored: &'static str,
    /// The example events of a first run: Morning run, Standup, Deep work, Design review,
    /// Lunch with Alex, Gym, Planning, Call mom, Day off (all-day).
    pub demo_events: [&'static str; 9],
    /// The example tasks: Reply to emails, Prepare slides, Book dentist, Read 20 pages.
    pub demo_tasks: [&'static str; 4],
    // ---- Round 32 — touch wording ----
    /// The same as the field without `_tap`, on a touch screen (`platform::touch_only`): "tap" for
    /// "click", "touch and hold" for "drag", the + menu for keys and dropped files.
    pub delete_cal_confirm_tap: &'static str,
    pub sub_unsubscribe_confirm_tap: &'static str,
    pub reset_confirm_tap: &'static str,
    pub sync_off_confirm_tap: &'static str,
    pub fx_try_tap: &'static str,
    pub fx_click_any_tap: &'static str,
    pub fx_desc_tap: &'static str,
    pub fx_storm_desc_tap: &'static str,
    pub fs_click_tap: &'static str,
    pub empty_day_hint_tap: &'static str,
    pub drag_hint_tap: &'static str,
    pub tip_quick_tap: &'static str,
    pub tip_drag_create_tap: &'static str,
    pub tip_drop_task_tap: &'static str,
    pub tip_import_tap: &'static str,
    pub looks_desc_tap: &'static str,
    pub tpl_desc_tap: &'static str,
    pub fx_clicks_tap: &'static str,
    pub fx_click_size_tap: &'static str,
    // ---- Round 34 ----
    /// The toolbar's arrows by name, under a finger (a computer's tooltip is `help_nav` and a key).
    pub nav_prev: &'static str,
    pub nav_next: &'static str,
    // ---- Round 40 — keep your data (web) ----
    /// The Home Screen card (iPhone / iPad Safari): its title, why, the two steps, "Not now".
    pub keep_title: &'static str,
    pub keep_body: &'static str,
    pub keep_step_share: &'static str,
    pub keep_step_add: &'static str,
    pub keep_not_now: &'static str,
    /// Settings → Data, under Backup, while the browser's storage isn't persistent: any
    /// browser / Safari on an iPhone or iPad / the installed app.
    pub keep_note: &'static str,
    pub keep_note_ios: &'static str,
    pub keep_note_installed: &'static str,
    // ---- Round 42 — a phone's quick create ----
    /// The compact sheet's title field, empty.
    pub qc_add_title: &'static str,
    /// Its button that keeps the new event.
    pub qc_save: &'static str,
    /// Its grabber: what pulling it up does (VoiceOver, tooltip).
    pub qc_more: &'static str,
    // ---- Round 43 ----
    /// First run: the living-effect step (none / water / smoke / storm).
    pub ob_fx_q: &'static str,
    pub ob_fx_hint: &'static str,
    /// Round 45 — the first run in the Duet style: the look step, the greeting shown beside the
    /// name step ({time}: a clock time), and the last words before the app.
    pub ob_look_q: &'static str,
    pub ob_look_hint: &'static str,
    pub ob_note: &'static str,
    pub ob_all_yours: &'static str,
    /// Round 45 — Settings → Appearance → App icon: the title, each icon's name, and where it shows.
    pub app_icon: &'static str,
    pub icon_black: &'static str,
    pub icon_light: &'static str,
    pub icon_colour: &'static str,
    pub icon_newyear: &'static str,
    pub icon_night: &'static str,
    pub app_icon_mac: &'static str,
    pub app_icon_win: &'static str,
    pub app_icon_web: &'static str,
    /// Round 45 — the first run's icon step (the apps only): the question and, for each system, where it shows.
    pub ob_icon_q: &'static str,
    pub ob_icon_mac: &'static str,
    pub ob_icon_win: &'static str,
    /// ⌘K with an empty field: how to write a line, (what to type, what it does). The last
    /// pair (a task) shows only while the to-do list is on. Every example must parse.
    pub pal_guide: [(&'static str, &'static str); 7],
    /// Its fold: the title while folded ("How to write"), and the button that folds it.
    pub pal_guide_show: &'static str,
    pub pal_guide_hide: &'static str,
}

impl Tr {
    /// Round 32 — the words for the screen: `touch` on a touch screen with no mouse or trackpad
    /// (`platform::touch_only`: a phone, a tablet; always `mouse` in the apps).
    pub fn tap(&self, mouse: &'static str, touch: &'static str) -> &'static str {
        if crate::platform::touch_only() { touch } else { mouse }
    }
}

pub struct Locale {
    /// Name of the language in itself ("Deutsch").
    pub name: &'static str,
    pub tr: Tr,
    /// Nominative month names ("January" / "Январь").
    pub months: [&'static str; 12],
    /// Month form used after a day number ("16 November" / "16 ноября" / "16 de noviembre").
    pub months_gen: [&'static str; 12],
    pub months_short: [&'static str; 12],
    /// Monday-first.
    pub wd_short: [&'static str; 7],
    pub wd_full: [&'static str; 7],
    /// Same order as `Repeat::ALL`.
    pub repeat: [&'static str; 7],
    /// Same order as `Category::ALL`.
    pub categories: [&'static str; 6],
    /// Same order as `Priority::ALL`.
    pub priorities: [&'static str; 4],
    /// Patterns: {d} day number, {m} month (genitive form), {ms} short month, {wd} weekday, {y} year.
    pub day_month: &'static str,
    pub day_long: &'static str,
    pub day_short: &'static str,
    /// Correct plural of "event" for a count.
    pub events_word: fn(usize) -> &'static str,
}

pub fn locale(lang: Lang) -> &'static Locale {
    match lang {
        Lang::En => &en::LOCALE,
        Lang::Ru => &ru::LOCALE,
        Lang::Uk => &uk::LOCALE,
        Lang::De => &de::LOCALE,
        Lang::Fr => &fr::LOCALE,
        Lang::Es => &es::LOCALE,
        Lang::Nl => &nl::LOCALE,
    }
}

pub fn tr(lang: Lang) -> &'static Tr {
    &locale(lang).tr
}

/// Slavic plural form: (1 событие, 2 события, 5 событий).
pub fn plural_slavic(n: usize, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let n10 = n % 10;
    let n100 = n % 100;
    if n10 == 1 && n100 != 11 {
        one
    } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
        few
    } else {
        many
    }
}

pub fn month_name(lang: Lang, m: u32) -> &'static str {
    locale(lang).months[(m.clamp(1, 12) - 1) as usize]
}

pub fn month_short(lang: Lang, m: u32) -> &'static str {
    locale(lang).months_short[(m.clamp(1, 12) - 1) as usize]
}

pub fn wd_short(lang: Lang, wd: Weekday) -> &'static str {
    locale(lang).wd_short[wd.num_days_from_monday() as usize]
}

pub fn wd_full(lang: Lang, wd: Weekday) -> &'static str {
    locale(lang).wd_full[wd.num_days_from_monday() as usize]
}

/// One or two letters for tiny calendars.
pub fn wd_narrow(lang: Lang, wd: Weekday) -> String {
    // Spanish uses "X" for miércoles so it doesn't clash with martes.
    if lang == Lang::Es && wd == Weekday::Wed {
        return "X".into();
    }
    let n = if matches!(lang, Lang::Ru | Lang::Uk) { 2 } else { 1 };
    wd_short(lang, wd).chars().take(n).collect()
}

fn fill(pattern: &str, lang: Lang, d: NaiveDate) -> String {
    let l = locale(lang);
    pattern
        .replace("{wd}", l.wd_full[d.weekday().num_days_from_monday() as usize])
        .replace("{ws}", l.wd_short[d.weekday().num_days_from_monday() as usize])
        .replace("{ms}", l.months_short[(d.month() - 1) as usize])
        .replace("{m}", l.months_gen[(d.month() - 1) as usize])
        .replace("{d}", &d.day().to_string())
        .replace("{y}", &d.year().to_string())
}

/// "Mon 16 Nov"
pub fn fmt_day_short(lang: Lang, d: NaiveDate) -> String {
    fill(locale(lang).day_short, lang, d)
}

/// "Monday, 16 November 2026"
pub fn fmt_day_long(lang: Lang, d: NaiveDate) -> String {
    fill(locale(lang).day_long, lang, d)
}

/// Round 42 — "Monday, 16 November": [`fmt_day_long`] without its year.
pub fn fmt_day_long_no_year(lang: Lang, d: NaiveDate) -> String {
    let p = locale(lang).day_long.replace(" de {y}", "").replace(" {y}", "").replace("{y}", "");
    fill(&p, lang, d)
}

/// "16 November"
pub fn fmt_day_month(lang: Lang, d: NaiveDate) -> String {
    fill(locale(lang).day_month, lang, d)
}

pub fn fmt_time(t: NaiveTime, use_24h: bool) -> String {
    if use_24h {
        format!("{:02}:{:02}", t.hour(), t.minute())
    } else {
        let (pm, h) = t.hour12();
        let suffix = if pm { "pm" } else { "am" };
        if t.minute() == 0 {
            format!("{h}{suffix}")
        } else {
            format!("{h}:{:02}{suffix}", t.minute())
        }
    }
}

pub fn fmt_dt_time(t: NaiveDateTime, use_24h: bool) -> String {
    fmt_time(t.time(), use_24h)
}

/// Gutter label for a time of day given in minutes after midnight (whole hours look like
/// [`fmt_hour`]; half-hour zones such as India get "05:30" / "5:30 AM").
pub fn fmt_hm(minutes: i64, use_24h: bool) -> String {
    let m = minutes.rem_euclid(24 * 60);
    let (h, min) = ((m / 60) as u32, (m % 60) as u32);
    if min == 0 {
        return fmt_hour(h, use_24h);
    }
    if use_24h {
        format!("{h:02}:{min:02}")
    } else {
        let (h12, pm) = match h {
            0 => (12, false),
            12 => (12, true),
            h if h < 12 => (h, false),
            h => (h - 12, true),
        };
        format!("{h12}:{min:02} {}", if pm { "PM" } else { "AM" })
    }
}

/// Hour label for the time gutter.
pub fn fmt_hour(h: u32, use_24h: bool) -> String {
    if use_24h {
        format!("{h:02}:00")
    } else {
        match h {
            0 => "12 AM".into(),
            12 => "12 PM".into(),
            h if h < 12 => format!("{h} AM"),
            h => format!("{} PM", h - 12),
        }
    }
}

pub fn fmt_duration(lang: Lang, mins: i64) -> String {
    let t = tr(lang);
    let h = mins / 60;
    let m = mins % 60;
    match (h, m) {
        (0, m) => format!("{m} {}", t.min),
        (h, 0) => format!("{h} {}", t.hr),
        (h, m) => format!("{h} {} {m} {}", t.hr, t.min),
    }
}

pub fn view_name(lang: Lang, v: View, days: u8) -> String {
    let t = tr(lang);
    match v {
        View::Day => t.day.to_string(),
        // "2/3/4 дня" but "5 дней": Slavic plurals for 2–7 days.
        View::Days => match lang {
            Lang::Ru => format!("{days} {}", plural_slavic(days as usize, "день", "дня", "дней")),
            Lang::Uk => format!("{days} {}", plural_slavic(days as usize, "день", "дні", "днів")),
            _ => t.n_days.replace("{n}", &days.to_string()),
        },
        View::Week => t.week.to_string(),
        View::Month => t.month.to_string(),
        View::Year => t.year.to_string(),
    }
}

pub fn category_default_name(lang: Lang, c: Category) -> &'static str {
    locale(lang).categories[c.index()]
}

/// The name shown for a calendar (custom name, else the localised built-in name).
pub fn calendar_name(lang: Lang, c: &crate::model::Calendar) -> String {
    if !c.name.trim().is_empty() {
        c.name.clone()
    } else if let Some(k) = c.kind {
        category_default_name(lang, k).to_string()
    } else {
        tr(lang).calendar.to_string()
    }
}

/// Name of a calendar by id (empty if it no longer exists).
pub fn cal_name(lang: Lang, d: &crate::model::Data, id: crate::model::Id) -> String {
    d.calendar(id).map(|c| calendar_name(lang, c)).unwrap_or_default()
}

pub fn repeat_name(lang: Lang, r: Repeat) -> &'static str {
    let i = Repeat::ALL.iter().position(|x| *x == r).unwrap_or(0);
    locale(lang).repeat[i]
}

pub fn priority_name(lang: Lang, p: Priority) -> &'static str {
    locale(lang).priorities[p.index()]
}

pub fn events_word(lang: Lang, n: usize) -> &'static str {
    (locale(lang).events_word)(n)
}

/// One of [`crate::model::Event::alarms`]: [`reminder_label`], or for a time on an all-day
/// event's own day (negative) "On the day, 09:00".
pub fn alarm_label(lang: Lang, a: i64, use_24h: bool) -> String {
    if a >= 0 {
        return reminder_label(lang, Some(a.min(i64::from(u32::MAX)) as u32));
    }
    let m = (-a).min(24 * 60 - 1) as u32;
    let at = NaiveTime::from_hms_opt(m / 60, m % 60, 0).unwrap_or_default();
    tr(lang).reminder_on_day.replace("{t}", &fmt_time(at, use_24h))
}

/// "10 min before" / "At start of event" / "None".
pub fn reminder_label(lang: Lang, r: Option<u32>) -> String {
    let t = tr(lang);
    match r {
        None => t.no_reminder.to_string(),
        Some(0) => t.at_start.to_string(),
        Some(m) => t.reminder_before.replace("{t}", &fmt_duration(lang, m as i64)),
    }
}

/// "In 3 days" / "Через 3 дня" / "Через 5 днів".
pub fn fmt_in_days(lang: Lang, n: i64) -> String {
    let k = n.unsigned_abs() as usize;
    let w = match lang {
        Lang::Ru => plural_slavic(k, "день", "дня", "дней"),
        Lang::Uk => plural_slavic(k, "день", "дні", "днів"),
        _ => "",
    };
    tr(lang).in_n_days.replace("{n}", &n.to_string()).replace("{w}", w)
}

/// The calendars offered in onboarding ("Study", "Family", …), in `lang`.
pub fn use_presets(lang: Lang) -> [&'static str; 6] {
    let t = tr(lang);
    [t.use_study, t.use_family, t.use_sport, t.use_travel, t.use_projects, t.use_birthdays]
}

/// Switch the interface language. A calendar made from an onboarding pick carries that pick's
/// label as its name: while it still does (not renamed), it follows the language along.
pub fn switch_lang(d: &mut crate::model::Data, to: Lang) {
    let from = d.settings.lang;
    if from != to {
        let new = use_presets(to);
        for c in d.calendars.iter_mut().filter(|c| !c.other) {
            // The pick's label in the language it was made in: the one being left, else any
            // (set up in another language before names followed along).
            let i = use_presets(from).iter().position(|n| *n == c.name).or_else(|| Lang::ALL.iter().find_map(|l| use_presets(*l).iter().position(|n| *n == c.name)));
            if let Some(i) = i {
                c.name = new[i].to_string();
            }
        }
    }
    d.settings.lang = to;
    d.settings.lang_chosen = true;
    // Round 18 — the untouched examples of a first run follow along while its setup is open.
    d.relabel_starter(to);
}

/// Relative label for a date: Today / Tomorrow / Yesterday / weekday / date.
pub fn fmt_relative_day(lang: Lang, d: NaiveDate, today: NaiveDate) -> String {
    let t = tr(lang);
    match (d - today).num_days() {
        0 => t.today.into(),
        1 => t.tomorrow.into(),
        -1 => t.yesterday.into(),
        2..=6 => wd_full(lang, d.weekday()).into(),
        _ => {
            if d.year() == today.year() {
                fmt_day_month(lang, d)
            } else {
                format!("{} {}", fmt_day_month(lang, d), d.year())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_locale_is_complete() {
        for lang in Lang::ALL {
            let l = locale(lang);
            assert!(!l.name.is_empty());
            for s in l.months.iter().chain(&l.months_gen).chain(&l.months_short).chain(&l.wd_short).chain(&l.wd_full) {
                assert!(!s.is_empty(), "{lang:?} has an empty date name");
            }
            assert!(l.tr.n_days.contains("{n}"), "{lang:?} n_days");
            assert!(l.tr.week_n.contains("{n}"), "{lang:?} week_n");
            assert!(l.tr.reminder_before.contains("{t}"), "{lang:?} reminder_before");
            assert!(l.tr.starts_in.contains("{n}"), "{lang:?} starts_in");
            assert!(l.tr.in_n_days.contains("{n}") && l.tr.n_left.contains("{n}"), "{lang:?} in_n_days / n_left");
            assert!(l.tr.saved_to.contains("{f}"), "{lang:?} saved_to");
            assert!(l.tr.delete_cal_confirm.contains("{n}") && l.tr.sub_unsubscribe_confirm.contains("{n}"), "{lang:?} confirm");
            assert!(l.tr.sub_unsubscribed.contains("{name}"), "{lang:?} sub_unsubscribed");
            assert_ne!(l.tr.tab_calendar, l.tr.tab_calendars, "{lang:?}: two settings tabs with one name");
            assert!(l.tr.reminders_more.contains("{n}"), "{lang:?} reminders_more");
            assert!(l.day_long.contains("{d}") && l.day_month.contains("{m}"), "{lang:?} patterns");
            assert!(!(l.events_word)(5).is_empty());
            assert!(l.tr.pct.contains("{n}") && l.tr.pct.ends_with('%'), "{lang:?} pct");
        }
    }

    #[test]
    fn in_days_is_plural_aware() {
        assert_eq!(fmt_in_days(Lang::En, 2), "In 2 days");
        assert_eq!(fmt_in_days(Lang::Ru, 2), "Через 2 дня");
        assert_eq!(fmt_in_days(Lang::Ru, 5), "Через 5 дней");
        assert_eq!(fmt_in_days(Lang::Uk, 3), "Через 3 дні");
        assert_eq!(fmt_in_days(Lang::Uk, 6), "Через 6 днів");
        assert_eq!(fmt_in_days(Lang::De, 4), "In 4 Tagen");
        for lang in Lang::ALL {
            assert!(!fmt_in_days(lang, 3).contains('{'), "{lang:?}");
        }
    }

    #[test]
    fn onboarding_calendars_follow_the_language() {
        let mut d = crate::model::Data::default();
        d.settings.lang = Lang::En;
        let mut cal = |name: &str| {
            let id = d.new_id();
            d.calendars.push(crate::model::Calendar { id, name: name.to_string(), ..Default::default() });
        };
        cal("Study");
        cal("My study");
        cal("Projects");
        switch_lang(&mut d, Lang::Ru);
        let names: Vec<&str> = d.calendars.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Учёба") && names.contains(&"Проекты"), "{names:?}");
        assert!(names.contains(&"My study"), "a name the user typed stays");
        assert!(d.settings.lang == Lang::Ru && d.settings.lang_chosen);
        // Picked in English before names followed the language; now Russian → German.
        let id = d.new_id();
        d.calendars.push(crate::model::Calendar { id, name: "Family".into(), ..Default::default() });
        // A shared calendar's name is its owner's.
        let id = d.new_id();
        d.calendars.push(crate::model::Calendar { id, name: "Travel".into(), other: true, read_only: true, ..Default::default() });
        switch_lang(&mut d, Lang::De);
        let names: Vec<&str> = d.calendars.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Familie") && names.contains(&"Studium") && names.contains(&"Travel"), "{names:?}");
        // …and back again, so onboarding still sees its picks.
        switch_lang(&mut d, Lang::En);
        assert!(d.calendars.iter().any(|c| c.name == "Study"));
        assert!(!d.calendars.iter().any(|c| c.name == "Учёба"));
    }

    #[test]
    fn half_hour_zone_labels() {
        assert_eq!(fmt_hm(5 * 60 + 30, true), "05:30");
        assert_eq!(fmt_hm(17 * 60 + 45, false), "5:45 PM");
        assert_eq!(fmt_hm(30, false), "12:30 AM");
        assert_eq!(fmt_hm(-30, true), "23:30");
        assert_eq!(fmt_hm(9 * 60, true), fmt_hour(9, true));
    }

    #[test]
    fn formats() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        assert_eq!(fmt_day_long(Lang::En, d), "Monday, 16 November 2026");
        assert_eq!(fmt_day_month(Lang::Ru, d), "16 ноября");
        assert_eq!(events_word(Lang::Ru, 3), "события");
        assert_eq!(events_word(Lang::Ru, 11), "событий");
    }
}
