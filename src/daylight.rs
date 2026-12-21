//! Round 48 — "Day and night" (Settings → Appearance → Theme): light while the sun is up, dark
//! after it sets, and the background's own light (the glow in two corners) moving from its blue
//! in the morning to its violet in the evening, both low in the night.
//!
//! Mono never asks where you are: sunrise and sunset are worked out from the date and from how
//! far north or south the time zone's part of the world is, so they are near, not exact.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Offset, TimeZone, Timelike};

const DAY: f64 = 1440.0;

/// A typical latitude for a time zone: the middle north unless its name says otherwise.
fn latitude(zone: &str) -> f64 {
    const SOUTH: [&str; 14] = [
        "Australia/", "Antarctica/", "Pacific/Auckland", "Pacific/Chatham", "America/Argentina/", "America/Buenos_Aires",
        "America/Santiago", "America/Montevideo", "America/Sao_Paulo", "America/Asuncion", "Africa/Johannesburg",
        "Africa/Maputo", "Africa/Harare", "Africa/Windhoek",
    ];
    const TROPICS: [&str; 24] = [
        "Asia/Singapore", "Asia/Kolkata", "Asia/Calcutta", "Asia/Bangkok", "Asia/Jakarta", "Asia/Manila", "Asia/Ho_Chi_Minh",
        "Asia/Saigon", "Asia/Kuala_Lumpur", "Asia/Colombo", "Asia/Dhaka", "America/Bogota", "America/Lima", "America/Caracas",
        "America/Panama", "America/Costa_Rica", "America/Guayaquil", "America/Manaus", "Africa/Lagos", "Africa/Nairobi",
        "Africa/Accra", "Africa/Kinshasa", "Africa/Luanda", "Pacific/Honolulu",
    ];
    if SOUTH.iter().any(|z| zone.starts_with(z)) {
        -32.0
    } else if TROPICS.iter().any(|z| zone.starts_with(z)) {
        8.0
    } else {
        47.0
    }
}

/// Sunrise and sunset on `day`, in minutes after midnight on the clock.
fn sun(day: NaiveDate, lat: f64, summer_time: bool) -> (f64, f64) {
    let n = day.ordinal() as f64;
    let decl = (-23.44f64).to_radians() * ((n + 10.0) * std::f64::consts::TAU / 365.25).cos();
    let half = (-lat.to_radians().tan() * decl.tan()).clamp(-1.0, 1.0).acos() / std::f64::consts::PI * 12.0 * 60.0;
    // (Most places have the sun at its highest a little after twelve.)
    let noon = 740.0 + if summer_time { 60.0 } else { 0.0 };
    (noon - half, noon + half)
}

/// Today's sunrise and sunset for this computer.
pub fn today(now: NaiveDateTime) -> (f64, f64) {
    thread_local! { static LAT: std::cell::OnceCell<f64> = const { std::cell::OnceCell::new() }; }
    let lat = LAT.with(|l| *l.get_or_init(|| latitude(&crate::platform::system_time_zone().unwrap_or_default())));
    let off = |d: NaiveDate| chrono::Local.offset_from_utc_datetime(&d.and_hms_opt(12, 0, 0).unwrap_or(now)).fix().local_minus_utc();
    let y = now.year();
    let std = [1, 7].iter().filter_map(|m| NaiveDate::from_ymd_opt(y, *m, 1)).map(off).min().unwrap_or(0);
    sun(now.date(), lat, off(now.date()) > std)
}

fn minutes(now: NaiveDateTime) -> f64 {
    now.hour() as f64 * 60.0 + now.minute() as f64
}

pub fn is_day(now: NaiveDateTime) -> bool {
    let (rise, set) = today(now);
    (rise..set).contains(&minutes(now))
}

/// How bright the two corners of light are now, in percent: (the blue one, the violet one).
pub fn corners(now: NaiveDateTime) -> (u8, u8) {
    let (rise, set) = today(now);
    glow(minutes(now), rise, set)
}

fn glow(m: f64, rise: f64, set: f64) -> (u8, u8) {
    let ease = |x: f64| x * x * (3.0 - 2.0 * x);
    let mix = |a: f64, b: f64, x: f64| a + (b - a) * ease(x.clamp(0.0, 1.0));
    let (a, b) = if (rise..set).contains(&m) {
        let u = (m - rise) / (set - rise);
        (mix(100.0, 55.0, u), mix(45.0, 100.0, u))
    } else {
        let len = DAY - (set - rise);
        let u = (m - set).rem_euclid(DAY) / len;
        if u < 0.5 {
            (mix(55.0, 45.0, u * 2.0), mix(100.0, 45.0, u * 2.0))
        } else {
            (mix(45.0, 100.0, u * 2.0 - 1.0), 45.0)
        }
    };
    (a.round() as u8, b.round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, day).unwrap()
    }

    #[test]
    fn the_day_is_long_in_summer_and_short_in_winter() {
        let (r, s) = sun(d(12, 21), latitude("Europe/Brussels"), false);
        assert!((450.0..530.0).contains(&r) && (960.0..1030.0).contains(&s), "{r} {s}");
        let (r, s) = sun(d(6, 21), latitude("Europe/Kyiv"), true);
        assert!((300.0..360.0).contains(&r) && (1240.0..1320.0).contains(&s), "{r} {s}");
        // The other way round in the south; about twelve hours near the equator.
        let (r, s) = sun(d(12, 21), latitude("Australia/Sydney"), true);
        assert!(s - r > 800.0);
        let (r, s) = sun(d(12, 21), latitude("Asia/Singapore"), false);
        assert!((s - r - 720.0).abs() < 40.0);
    }

    #[test]
    fn the_light_moves_from_blue_to_violet_without_a_jump() {
        let (rise, set) = (480.0, 1000.0);
        assert_eq!(glow(480.0, rise, set), (100, 45));
        assert!(glow(990.0, rise, set).1 > 95 && glow(990.0, rise, set).0 < 60);
        let mut last = glow(0.0, rise, set);
        for m in 1..=1440 {
            let g = glow((m % 1440) as f64, rise, set);
            assert!(g.0.abs_diff(last.0) <= 1 && g.1.abs_diff(last.1) <= 1, "minute {m}: {last:?} → {g:?}");
            last = g;
        }
    }
}
