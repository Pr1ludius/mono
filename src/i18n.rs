//! English (primary) and Russian strings + date/time formatting.

use crate::model::{Category, Lang, Repeat, View};
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};

#[allow(dead_code)] // a few strings are reserved for upcoming UI
pub struct Tr {
    pub today: &'static str,
    pub day: &'static str,
    pub week: &'static str,
    pub month: &'static str,
    pub year: &'static str,
    pub tasks: &'static str,
    pub add_task: &'static str,
    pub completed: &'static str,
    pub clear: &'static str,
    pub no_tasks: &'static str,
    pub all_day: &'static str,
    pub new_event: &'static str,
    pub title_ph: &'static str,
    pub starts: &'static str,
    pub ends: &'static str,
    pub repeat: &'static str,
    pub until: &'static str,
    pub forever: &'static str,
    pub category: &'static str,
    pub location: &'static str,
    pub notes: &'static str,
    pub delete: &'static str,
    pub duplicate: &'static str,
    pub done: &'static str,
    pub delete_event: &'static str,
    pub delete_series: &'static str,
    pub this_event: &'static str,
    pub all_events: &'static str,
    pub recurring_q_move: &'static str,
    pub recurring_q_delete: &'static str,
    pub recurring_q_change: &'static str,
    pub cancel: &'static str,
    pub undo: &'static str,
    pub deleted: &'static str,
    pub moved: &'static str,
    pub created: &'static str,
    pub scheduled: &'static str,
    pub search_ph: &'static str,
    pub palette_hint: &'static str,
    pub create_event: &'static str,
    pub create_task: &'static str,
    pub commands: &'static str,
    pub events: &'static str,
    pub settings: &'static str,
    pub appearance: &'static str,
    pub theme_dark: &'static str,
    pub theme_light: &'static str,
    pub theme_system: &'static str,
    pub language: &'static str,
    pub week_starts: &'static str,
    pub monday: &'static str,
    pub sunday: &'static str,
    pub time_format: &'static str,
    pub default_len: &'static str,
    pub week_numbers: &'static str,
    pub data: &'static str,
    pub import_ics: &'static str,
    pub export_ics: &'static str,
    pub backup: &'static str,
    pub restore: &'static str,
    pub reset: &'static str,
    pub reset_confirm: &'static str,
    pub imported: &'static str,
    pub import_failed: &'static str,
    pub shortcuts: &'static str,
    pub more: &'static str,
    pub min: &'static str,
    pub hr: &'static str,
    pub overdue: &'static str,
    pub no_date: &'static str,
    pub upcoming: &'static str,
    pub drag_hint: &'static str,
    pub go_today: &'static str,
    pub toggle_sidebar: &'static str,
    pub toggle_theme: &'static str,
    pub nothing_found: &'static str,
    pub estimate: &'static str,
    pub due: &'static str,
    pub unschedule: &'static str,
    pub categories: &'static str,
    pub wk: &'static str,
    pub close: &'static str,
    pub up_next: &'static str,
    pub free_day: &'static str,
}

pub static EN: Tr = Tr {
    today: "Today",
    day: "Day",
    week: "Week",
    month: "Month",
    year: "Year",
    tasks: "Tasks",
    add_task: "Add a task…",
    completed: "Completed",
    clear: "Clear",
    no_tasks: "All clear. Enjoy the calm.",
    all_day: "All-day",
    new_event: "New event",
    title_ph: "Title",
    starts: "Starts",
    ends: "Ends",
    repeat: "Repeat",
    until: "Until",
    forever: "Forever",
    category: "Category",
    location: "Location",
    notes: "Notes",
    delete: "Delete",
    duplicate: "Duplicate",
    done: "Done",
    delete_event: "Delete event",
    delete_series: "Delete series",
    this_event: "This event",
    all_events: "All events",
    recurring_q_move: "This is a repeating event. Move only this one, or the whole series?",
    recurring_q_delete: "This is a repeating event. Delete only this one, or the whole series?",
    recurring_q_change: "This is a repeating event. Change only this one, or the whole series?",
    cancel: "Cancel",
    undo: "Undo",
    deleted: "Deleted",
    moved: "Moved",
    created: "Created",
    scheduled: "Scheduled",
    search_ph: "Type an event, a task, or search…",
    palette_hint: "Try “Lunch tomorrow 1pm”, “task call bank fri”, “every monday 9 standup”",
    create_event: "Create event",
    create_task: "Create task",
    commands: "Commands",
    events: "Events",
    settings: "Settings",
    appearance: "Appearance",
    theme_dark: "Dark",
    theme_light: "Light",
    theme_system: "System",
    language: "Language",
    week_starts: "Week starts on",
    monday: "Monday",
    sunday: "Sunday",
    time_format: "Time format",
    default_len: "Default event length",
    week_numbers: "Week numbers",
    data: "Data",
    import_ics: "Import .ics",
    export_ics: "Export .ics",
    backup: "Backup",
    restore: "Restore",
    reset: "Erase all data",
    reset_confirm: "Tap again to erase everything",
    imported: "Imported",
    import_failed: "That file couldn’t be read",
    shortcuts: "Keyboard shortcuts",
    more: "more",
    min: "min",
    hr: "h",
    overdue: "Overdue",
    no_date: "Someday",
    upcoming: "Upcoming",
    drag_hint: "Drag a task onto the calendar to block time for it",
    go_today: "Go to today",
    toggle_sidebar: "Toggle sidebar",
    toggle_theme: "Toggle light / dark",
    nothing_found: "Nothing found",
    estimate: "Length",
    due: "Due",
    unschedule: "Remove from calendar",
    categories: "Categories",
    wk: "W",
    close: "Close",
    up_next: "Up next",
    free_day: "Nothing scheduled",
};

pub static RU: Tr = Tr {
    today: "Сегодня",
    day: "День",
    week: "Неделя",
    month: "Месяц",
    year: "Год",
    tasks: "Задачи",
    add_task: "Новая задача…",
    completed: "Выполнено",
    clear: "Очистить",
    no_tasks: "Всё сделано. Наслаждайтесь тишиной.",
    all_day: "Весь день",
    new_event: "Новое событие",
    title_ph: "Название",
    starts: "Начало",
    ends: "Конец",
    repeat: "Повтор",
    until: "До",
    forever: "Всегда",
    category: "Категория",
    location: "Место",
    notes: "Заметки",
    delete: "Удалить",
    duplicate: "Дублировать",
    done: "Готово",
    delete_event: "Удалить событие",
    delete_series: "Удалить серию",
    this_event: "Только это",
    all_events: "Все события",
    recurring_q_move: "Это повторяющееся событие. Перенести только его или всю серию?",
    recurring_q_delete: "Это повторяющееся событие. Удалить только его или всю серию?",
    recurring_q_change: "Это повторяющееся событие. Изменить только его или всю серию?",
    cancel: "Отмена",
    undo: "Отменить",
    deleted: "Удалено",
    moved: "Перенесено",
    created: "Создано",
    scheduled: "Запланировано",
    search_ph: "Событие, задача или поиск…",
    palette_hint: "Например: «обед завтра в 13», «задача позвонить в банк пт», «каждый пн 9 планёрка»",
    create_event: "Создать событие",
    create_task: "Создать задачу",
    commands: "Команды",
    events: "События",
    settings: "Настройки",
    appearance: "Оформление",
    theme_dark: "Тёмная",
    theme_light: "Светлая",
    theme_system: "Как в системе",
    language: "Язык",
    week_starts: "Начало недели",
    monday: "Понедельник",
    sunday: "Воскресенье",
    time_format: "Формат времени",
    default_len: "Длительность по умолчанию",
    week_numbers: "Номера недель",
    data: "Данные",
    import_ics: "Импорт .ics",
    export_ics: "Экспорт .ics",
    backup: "Резервная копия",
    restore: "Восстановить",
    reset: "Стереть все данные",
    reset_confirm: "Нажмите ещё раз, чтобы стереть всё",
    imported: "Импортировано",
    import_failed: "Не удалось прочитать файл",
    shortcuts: "Горячие клавиши",
    more: "ещё",
    min: "мин",
    hr: "ч",
    overdue: "Просрочено",
    no_date: "Когда-нибудь",
    upcoming: "Скоро",
    drag_hint: "Перетащите задачу в календарь, чтобы выделить на неё время",
    go_today: "Перейти к сегодня",
    toggle_sidebar: "Показать / скрыть панель",
    toggle_theme: "Светлая / тёмная тема",
    nothing_found: "Ничего не найдено",
    estimate: "Длительность",
    due: "Срок",
    unschedule: "Убрать из календаря",
    categories: "Категории",
    wk: "Н",
    close: "Закрыть",
    up_next: "Далее",
    free_day: "Ничего не запланировано",
};

pub fn tr(lang: Lang) -> &'static Tr {
    match lang {
        Lang::En => &EN,
        Lang::Ru => &RU,
    }
}

const EN_MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
    "November", "December",
];
const RU_MONTHS: [&str; 12] = [
    "Январь", "Февраль", "Март", "Апрель", "Май", "Июнь", "Июль", "Август", "Сентябрь", "Октябрь",
    "Ноябрь", "Декабрь",
];
const RU_MONTHS_GEN: [&str; 12] = [
    "января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября",
    "ноября", "декабря",
];
const EN_WD: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const RU_WD: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];
const EN_WD_FULL: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const RU_WD_FULL: [&str; 7] = ["Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота", "Воскресенье"];

pub fn month_name(lang: Lang, m: u32) -> &'static str {
    let i = (m.clamp(1, 12) - 1) as usize;
    match lang {
        Lang::En => EN_MONTHS[i],
        Lang::Ru => RU_MONTHS[i],
    }
}

pub fn month_short(lang: Lang, m: u32) -> String {
    let full = month_name(lang, m);
    match lang {
        Lang::En => full.chars().take(3).collect(),
        Lang::Ru => {
            let s: String = full.chars().take(3).collect();
            s.to_lowercase()
        }
    }
}

pub fn wd_short(lang: Lang, wd: Weekday) -> &'static str {
    let i = wd.num_days_from_monday() as usize;
    match lang {
        Lang::En => EN_WD[i],
        Lang::Ru => RU_WD[i],
    }
}

pub fn wd_full(lang: Lang, wd: Weekday) -> &'static str {
    let i = wd.num_days_from_monday() as usize;
    match lang {
        Lang::En => EN_WD_FULL[i],
        Lang::Ru => RU_WD_FULL[i],
    }
}

pub fn wd_narrow(lang: Lang, wd: Weekday) -> String {
    wd_short(lang, wd).chars().take(if lang == Lang::Ru { 2 } else { 1 }).collect()
}

/// "Mon 16 Nov" / "Пн, 16 ноя"
pub fn fmt_day_short(lang: Lang, d: NaiveDate) -> String {
    match lang {
        Lang::En => format!("{} {} {}", wd_short(lang, d.weekday()), d.day(), month_short(lang, d.month())),
        Lang::Ru => format!("{}, {} {}", wd_short(lang, d.weekday()), d.day(), month_short(lang, d.month())),
    }
}

/// "Monday, 16 November 2026" / "Понедельник, 16 ноября 2026"
pub fn fmt_day_long(lang: Lang, d: NaiveDate) -> String {
    match lang {
        Lang::En => format!(
            "{}, {} {} {}",
            wd_full(lang, d.weekday()),
            d.day(),
            month_name(lang, d.month()),
            d.year()
        ),
        Lang::Ru => format!(
            "{}, {} {} {}",
            wd_full(lang, d.weekday()),
            d.day(),
            RU_MONTHS_GEN[(d.month() - 1) as usize],
            d.year()
        ),
    }
}

/// "16 November" / "16 ноября"
pub fn fmt_day_month(lang: Lang, d: NaiveDate) -> String {
    match lang {
        Lang::En => format!("{} {}", d.day(), month_name(lang, d.month())),
        Lang::Ru => format!("{} {}", d.day(), RU_MONTHS_GEN[(d.month() - 1) as usize]),
    }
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

/// Hour label for the time gutter.
pub fn fmt_hour(h: u32, use_24h: bool) -> String {
    if use_24h {
        format!("{h:02}:00")
    } else {
        match h {
            0 => "12 AM".into(),
            12 => "Noon".into(),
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

pub fn view_name(lang: Lang, v: View) -> &'static str {
    let t = tr(lang);
    match v {
        View::Day => t.day,
        View::Week => t.week,
        View::Month => t.month,
        View::Year => t.year,
    }
}

pub fn category_default_name(lang: Lang, c: Category) -> &'static str {
    match (lang, c) {
        (Lang::En, Category::Work) => "Work",
        (Lang::En, Category::Personal) => "Personal",
        (Lang::En, Category::Focus) => "Focus",
        (Lang::En, Category::Health) => "Health",
        (Lang::En, Category::Social) => "Social",
        (Lang::En, Category::Other) => "Other",
        (Lang::Ru, Category::Work) => "Работа",
        (Lang::Ru, Category::Personal) => "Личное",
        (Lang::Ru, Category::Focus) => "Фокус",
        (Lang::Ru, Category::Health) => "Здоровье",
        (Lang::Ru, Category::Social) => "Встречи",
        (Lang::Ru, Category::Other) => "Другое",
    }
}

pub fn repeat_name(lang: Lang, r: Repeat) -> &'static str {
    match (lang, r) {
        (Lang::En, Repeat::None) => "Never",
        (Lang::En, Repeat::Daily) => "Every day",
        (Lang::En, Repeat::Weekdays) => "Every weekday",
        (Lang::En, Repeat::Weekly) => "Every week",
        (Lang::En, Repeat::Biweekly) => "Every 2 weeks",
        (Lang::En, Repeat::Monthly) => "Every month",
        (Lang::En, Repeat::Yearly) => "Every year",
        (Lang::Ru, Repeat::None) => "Никогда",
        (Lang::Ru, Repeat::Daily) => "Каждый день",
        (Lang::Ru, Repeat::Weekdays) => "По будням",
        (Lang::Ru, Repeat::Weekly) => "Каждую неделю",
        (Lang::Ru, Repeat::Biweekly) => "Раз в 2 недели",
        (Lang::Ru, Repeat::Monthly) => "Каждый месяц",
        (Lang::Ru, Repeat::Yearly) => "Каждый год",
    }
}

/// Relative label for a date: Today / Tomorrow / Yesterday / weekday / short date.
pub fn fmt_relative_day(lang: Lang, d: NaiveDate, today: NaiveDate) -> String {
    let diff = (d - today).num_days();
    match (lang, diff) {
        (Lang::En, 0) => "Today".into(),
        (Lang::En, 1) => "Tomorrow".into(),
        (Lang::En, -1) => "Yesterday".into(),
        (Lang::Ru, 0) => "Сегодня".into(),
        (Lang::Ru, 1) => "Завтра".into(),
        (Lang::Ru, -1) => "Вчера".into(),
        (_, 2..=6) => wd_full(lang, d.weekday()).into(),
        _ => {
            if d.year() == today.year() {
                fmt_day_month(lang, d)
            } else {
                format!("{} {}", fmt_day_month(lang, d), d.year())
            }
        }
    }
}

/// Russian plural form: (1 событие, 2 события, 5 событий).
pub fn plural_ru<'a>(n: usize, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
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

pub fn events_word(lang: Lang, n: usize) -> &'static str {
    match lang {
        Lang::En => if n == 1 { "event" } else { "events" },
        Lang::Ru => plural_ru(n, "событие", "события", "событий"),
    }
}
