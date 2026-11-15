//! Calendar math: ranges, recurrence expansion, overlap layout.

use crate::model::{Data, Event, Id, Repeat};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};

pub fn midnight(d: NaiveDate) -> NaiveDateTime {
    d.and_time(NaiveTime::MIN)
}

pub fn start_of_week(d: NaiveDate, monday: bool) -> NaiveDate {
    let off = if monday {
        d.weekday().num_days_from_monday()
    } else {
        d.weekday().num_days_from_sunday()
    };
    d - Duration::days(off as i64)
}

pub fn first_of_month(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    match (NaiveDate::from_ymd_opt(ny, nm, 1), NaiveDate::from_ymd_opt(y, m, 1)) {
        (Some(a), Some(b)) => (a - b).num_days() as u32,
        _ => 30,
    }
}

/// Move by whole months, clamping the day (31 Jan + 1 month = 28/29 Feb).
pub fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let total = d.year() * 12 + d.month0() as i32 + n;
    let y = total.div_euclid(12);
    let m = total.rem_euclid(12) as u32 + 1;
    let day = d.day().min(days_in_month(y, m));
    NaiveDate::from_ymd_opt(y, m, day).unwrap_or(d)
}

/// 6×7 grid of dates that covers the month of `d`.
pub fn month_grid(d: NaiveDate, monday: bool) -> Vec<NaiveDate> {
    let start = start_of_week(first_of_month(d), monday);
    (0..42).map(|i| start + Duration::days(i)).collect()
}

/// Weekday headers in display order.
pub fn weekdays(monday: bool) -> [Weekday; 7] {
    if monday {
        [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun]
    } else {
        [Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat]
    }
}

/// One concrete occurrence of an event.
#[derive(Clone, Debug, PartialEq)]
pub struct Occ {
    pub id: Id,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    /// Start date of this occurrence (the key used for exdates).
    pub date: NaiveDate,
    pub all_day: bool,
    pub recurring: bool,
}

fn repeat_matches(e: &Event, first: NaiveDate, d: NaiveDate) -> bool {
    if d < first {
        return false;
    }
    if let Some(u) = e.repeat_until {
        if d > u {
            return false;
        }
    }
    if e.exdates.contains(&d) {
        return false;
    }
    match e.repeat {
        Repeat::None => d == first,
        Repeat::Daily => true,
        Repeat::Weekdays => !matches!(d.weekday(), Weekday::Sat | Weekday::Sun),
        Repeat::Weekly => d.weekday() == first.weekday(),
        Repeat::Biweekly => d.weekday() == first.weekday() && ((d - first).num_days() / 7) % 2 == 0,
        Repeat::Monthly => d.day() == first.day(),
        Repeat::Yearly => d.day() == first.day() && d.month() == first.month(),
    }
}

/// Every occurrence of `e` that overlaps [from, to) (dates, `to` exclusive).
pub fn occurrences_of(e: &Event, from: NaiveDate, to: NaiveDate) -> Vec<Occ> {
    let dur = e.duration();
    let first = e.start.date();
    let mut out = vec![];
    let range_start = midnight(from);
    let range_end = midnight(to);
    if e.repeat.is_none() {
        let end = e.start + dur;
        if e.start < range_end && end > range_start {
            out.push(Occ { id: e.id, start: e.start, end, date: first, all_day: e.all_day, recurring: false });
        }
        return out;
    }
    // An occurrence starting a few days before `from` may still overlap it.
    let span_days = dur.num_days() + 1;
    let mut d = (from - Duration::days(span_days)).max(first);
    while d < to {
        if repeat_matches(e, first, d) {
            let start = d.and_time(e.start.time());
            let end = start + dur;
            if start < range_end && end > range_start {
                out.push(Occ { id: e.id, start, end, date: d, all_day: e.all_day, recurring: true });
            }
        }
        d += Duration::days(1);
    }
    out
}

/// All occurrences in a date range, sorted by start.
pub fn occurrences(data: &Data, from: NaiveDate, to: NaiveDate) -> Vec<Occ> {
    let mut v: Vec<Occ> = data.events.iter().flat_map(|e| occurrences_of(e, from, to)).collect();
    v.sort_by(|a, b| a.start.cmp(&b.start).then((b.end - b.start).cmp(&(a.end - a.start))));
    v
}

/// Position of a timed block inside one day column.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub occ: Occ,
    /// Minutes from midnight, clipped to this day.
    pub top_min: i64,
    pub len_min: i64,
    pub col: usize,
    pub cols: usize,
    /// Continues from the previous day / into the next day.
    pub cont_before: bool,
    pub cont_after: bool,
}

/// Lay out timed occurrences for a single day so overlapping events sit side by side.
pub fn layout_day(occs: &[Occ], day: NaiveDate) -> Vec<Placed> {
    let ds = midnight(day);
    let de = ds + Duration::days(1);
    let mut items: Vec<Placed> = occs
        .iter()
        .filter(|o| !o.all_day && o.start < de && o.end > ds)
        .map(|o| {
            let s = o.start.max(ds);
            let e = o.end.min(de);
            Placed {
                occ: o.clone(),
                top_min: (s - ds).num_minutes(),
                len_min: (e - s).num_minutes().max(15),
                col: 0,
                cols: 1,
                cont_before: o.start < ds,
                cont_after: o.end > de,
            }
        })
        .collect();
    items.sort_by(|a, b| a.top_min.cmp(&b.top_min).then(b.len_min.cmp(&a.len_min)));

    // Sweep clusters of transitively-overlapping events.
    let mut i = 0;
    while i < items.len() {
        let mut cluster_end = items[i].top_min + items[i].len_min;
        let mut j = i + 1;
        while j < items.len() && items[j].top_min < cluster_end {
            cluster_end = cluster_end.max(items[j].top_min + items[j].len_min);
            j += 1;
        }
        // Greedy column assignment within [i, j).
        let mut col_ends: Vec<i64> = vec![];
        for k in i..j {
            let top = items[k].top_min;
            let slot = col_ends.iter().position(|&end| end <= top);
            let c = match slot {
                Some(c) => c,
                None => {
                    col_ends.push(0);
                    col_ends.len() - 1
                }
            };
            col_ends[c] = top + items[k].len_min;
            items[k].col = c;
        }
        let n = col_ends.len().max(1);
        for it in items[i..j].iter_mut() {
            it.cols = n;
        }
        i = j;
    }
    items
}

/// All-day (and multi-day) occurrences touching `day`.
pub fn all_day_on(occs: &[Occ], day: NaiveDate) -> Vec<Occ> {
    let ds = midnight(day);
    let de = ds + Duration::days(1);
    occs.iter().filter(|o| o.all_day && o.start < de && o.end > ds).cloned().collect()
}

/// Everything (timed + all-day) that touches `day`, all-day first.
pub fn on_day(occs: &[Occ], day: NaiveDate) -> Vec<Occ> {
    let ds = midnight(day);
    let de = ds + Duration::days(1);
    let mut v: Vec<Occ> = occs.iter().filter(|o| o.start < de && o.end > ds).cloned().collect();
    v.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.cmp(&b.start)));
    v
}

pub fn iso_week(d: NaiveDate) -> u32 {
    d.iso_week().week()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Category, Event};

    fn ev(id: Id, s: NaiveDateTime, mins: i64, rep: Repeat) -> Event {
        Event {
            id,
            title: format!("e{id}"),
            notes: String::new(),
            location: String::new(),
            start: s,
            end: s + Duration::minutes(mins),
            all_day: false,
            category: Category::Work,
            repeat: rep,
            repeat_until: None,
            exdates: vec![],
            task: None,
        }
    }
    fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }
    fn dt(y: i32, m: u32, dd: u32, h: u32, mi: u32) -> NaiveDateTime {
        d(y, m, dd).and_hms_opt(h, mi, 0).unwrap()
    }

    #[test]
    fn weekdays_repeat_skips_weekend() {
        let e = ev(1, dt(2026, 11, 16, 9, 0), 30, Repeat::Weekdays);
        let o = occurrences_of(&e, d(2026, 11, 16), d(2026, 11, 23));
        assert_eq!(o.len(), 5);
    }

    #[test]
    fn biweekly_and_exdates_and_until() {
        let mut e = ev(1, dt(2026, 11, 2, 9, 0), 30, Repeat::Biweekly);
        e.exdates.push(d(2026, 11, 16));
        e.repeat_until = Some(d(2026, 12, 20));
        let o = occurrences_of(&e, d(2026, 11, 1), d(2027, 1, 31));
        let dates: Vec<_> = o.iter().map(|x| x.date).collect();
        assert_eq!(dates, vec![d(2026, 11, 2), d(2026, 11, 30), d(2026, 12, 14)]);
    }

    #[test]
    fn monthly_skips_short_months() {
        let e = ev(1, dt(2026, 1, 31, 9, 0), 30, Repeat::Monthly);
        let o = occurrences_of(&e, d(2026, 1, 1), d(2026, 6, 1));
        assert_eq!(o.len(), 3); // Jan, Mar, May
    }

    #[test]
    fn overnight_occurrence_overlaps_next_day() {
        let e = ev(1, dt(2026, 11, 15, 23, 0), 120, Repeat::Daily);
        let o = occurrences_of(&e, d(2026, 11, 20), d(2026, 11, 21));
        assert_eq!(o.len(), 2); // the one from the 19th spills into the 20th
    }

    #[test]
    fn overlap_layout() {
        let a = ev(1, dt(2026, 11, 16, 9, 0), 60, Repeat::None);
        let b = ev(2, dt(2026, 11, 16, 9, 30), 60, Repeat::None);
        let c = ev(3, dt(2026, 11, 16, 11, 0), 30, Repeat::None);
        let data = Data { events: vec![a, b, c], ..Data::default() };
        let occ = occurrences(&data, d(2026, 11, 16), d(2026, 11, 17));
        let p = layout_day(&occ, d(2026, 11, 16));
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].col, p[0].cols), (0, 2));
        assert_eq!((p[1].col, p[1].cols), (1, 2));
        assert_eq!((p[2].col, p[2].cols), (0, 1));
    }

    #[test]
    fn month_math() {
        assert_eq!(add_months(d(2026, 1, 31), 1), d(2026, 2, 28));
        assert_eq!(add_months(d(2026, 12, 15), 1), d(2027, 1, 15));
        assert_eq!(add_months(d(2026, 1, 15), -1), d(2025, 12, 15));
        assert_eq!(month_grid(d(2026, 11, 15), true)[0], d(2026, 10, 26));
        assert_eq!(days_in_month(2028, 2), 29);
    }
}
