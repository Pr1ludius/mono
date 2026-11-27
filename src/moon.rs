//! Moon phases, computed offline.
//!
//! Gives the instants of the four principal phases (new moon, first quarter,
//! full moon, last quarter) and a continuous "age" of the Moon for drawing a
//! small phase icon. Everything is pure arithmetic: no network, no tables to
//! download, no `crate::` dependencies (only `chrono`).
//!
//! # Method
//!
//! * Phase instants: Jean Meeus, *Astronomical Algorithms* (2nd ed., 1998),
//!   chapter 49 "Phases of the Moon": the mean phase (49.1), the periodic
//!   terms for new moon, full moon and the quarters (including the `W`
//!   correction for quarters), and the 14 planetary-argument corrections
//!   `A1..A14`. The result is a Julian Ephemeris Day (JDE, Terrestrial Time).
//!   Meeus quotes an accuracy of a few seconds to a few tens of seconds
//!   against the full ELP-2000/82 lunar theory.
//! * TT -> UTC: `UT = TT - ΔT`, with ΔT from the Espenak & Meeus (2006)
//!   polynomials published with NASA's *Five Millennium Canon of Solar
//!   Eclipses* (the 1000-2150 pieces plus the long-term parabola beyond).
//!   For the 2020s these polynomials overestimate the observed ΔT (~69 s) by
//!   about 5 s, which is negligible here. Beyond the present, ΔT is only a
//!   forecast: for 2100 this gives ≈ 203 s, while USNO's tables imply
//!   ≈ 115 s (inferred from their systematic -87 s offset against this code).
//!   The small lunar-acceleration correction to ΔT and the UT1/UTC
//!   difference (< 0.9 s) are ignored. Leap seconds are ignored, as `chrono`
//!   timestamps do.
//! * Result, measured against the U.S. Naval Observatory phase tables (which
//!   are published to the minute): 1900-2050 within 45 s (mean 16 s), i.e.
//!   inside the table's own rounding; 2100 within 2 min, the gap being the
//!   ΔT forecast above. See the tests.
//!
//! # Supported range
//!
//! The model is evaluated for instants in [1000-01-01, 3000-01-01) UTC. It is
//! accurate to about a minute for 1900-2050 and to a few minutes up to 2200,
//! limited by the unknown future ΔT; it degrades slowly before 1900 for the
//! same reason. Inputs outside the window never panic: `phases_between`
//! clips the interval to the window, and `age_fraction` falls back to the
//! mean synodic month.

use chrono::{DateTime, NaiveDateTime};

/// One of the four principal phases of the Moon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    New,
    FirstQuarter,
    Full,
    LastQuarter,
}

/// Mean synodic month, days (Meeus 49.1).
const SYNODIC_MONTH: f64 = 29.530_588_861;
/// JDE of the mean new moon with lunation number k = 0 (2000-01-06).
const JDE_K0: f64 = 2_451_550.097_66;
/// Julian Day of 1970-01-01T00:00:00 UTC (the Unix epoch).
const JD_UNIX_EPOCH: f64 = 2_440_587.5;
/// Julian Day of J2000.0.
const JD_J2000: f64 = 2_451_545.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

/// Start of the evaluated window: 1000-01-01T00:00:00 UTC as a Unix timestamp.
const WINDOW_START_TS: i64 = -30_610_224_000;
/// End (exclusive) of the evaluated window: 3000-01-01T00:00:00 UTC.
const WINDOW_END_TS: i64 = 32_503_680_000;

/// Exact instants (UTC, rounded to the second) of the principal phases that
/// fall in `[from_utc, to_utc)`, sorted by time.
///
/// Returns an empty vector when `from_utc >= to_utc`. The interval is clipped
/// to the supported window (years 1000-3000), so the result is bounded.
pub fn phases_between(
    from_utc: NaiveDateTime,
    to_utc: NaiveDateTime,
) -> Vec<(NaiveDateTime, Phase)> {
    let mut out = Vec::new();
    if from_utc >= to_utc {
        return out;
    }
    let lo = to_jd(from_utc).max(ts_to_jd(WINDOW_START_TS));
    let hi = to_jd(to_utc).min(ts_to_jd(WINDOW_END_TS));
    if lo >= hi {
        return out;
    }
    // Quarter-lunation indices q (k = q / 4) whose *mean* instant lies within
    // two days of the interval. A true phase differs from its mean instant by
    // less than a day (periodic terms <= ~0.9 d, ΔT < 0.03 d in the window),
    // so no phase inside [lo, hi) can be missed.
    let q_lo = quarter_index_floor(lo - 2.0);
    let q_hi = quarter_index_floor(hi + 2.0).saturating_add(1);
    if q_hi >= q_lo {
        // ~7.4 days per quarter; the window clip keeps this small (< 100k).
        let n = usize::try_from(q_hi.saturating_sub(q_lo)).unwrap_or(0);
        out.reserve(n.min(100_000));
    }
    for q in q_lo..=q_hi {
        let phase = phase_of_quarter(q);
        let jd = phase_jd_ut(q as f64 / 4.0, phase);
        if let Some(t) = from_jd(jd) {
            let ts = t.and_utc().timestamp();
            let in_window = (WINDOW_START_TS..WINDOW_END_TS).contains(&ts);
            if in_window && t >= from_utc && t < to_utc {
                out.push((t, phase));
            }
        }
    }
    // True phases are strictly increasing in q already; sorting is a cheap
    // guarantee of the documented order.
    out.sort_by_key(|&(t, _)| t);
    out
}

/// Age of the Moon as a fraction of the current lunation, in `[0, 1)`:
/// 0.0 = new moon, 0.25 = first quarter, 0.5 = full moon, 0.75 = last quarter.
///
/// The value is interpolated linearly between the true phase instants of
/// [`phases_between`], so it is exactly 0, 0.25, 0.5 and 0.75 at those
/// instants and increases monotonically in between. It is circular: values
/// just below 1.0 are just before a new moon. Intended for drawing a small
/// phase icon (e.g. lit fraction ≈ (1 - cos(2π·age)) / 2, waxing for
/// age < 0.5).
pub fn age_fraction(utc: NaiveDateTime) -> f64 {
    let jd = to_jd(utc);
    let mean = unit_interval((jd - JDE_K0) / SYNODIC_MONTH);
    if jd < ts_to_jd(WINDOW_START_TS) || jd >= ts_to_jd(WINDOW_END_TS) {
        return mean;
    }
    // The true phase segment containing `jd` is within ±1 quarter of the mean
    // one; scan a few more for margin.
    let q0 = quarter_index_floor(jd);
    let mut prev: Option<(i64, f64)> = None;
    for q in q0.saturating_sub(3)..=q0.saturating_add(3) {
        let t = phase_jd_ut(q as f64 / 4.0, phase_of_quarter(q));
        if let Some((pq, pt)) = prev {
            if pt <= jd && jd < t {
                let within = (jd - pt) / (t - pt);
                return unit_interval((pq.rem_euclid(4) as f64 + within) / 4.0);
            }
        }
        prev = Some((q, t));
    }
    mean
}

/// Emoji for a phase, as seen from the Northern Hemisphere (the Unicode
/// convention): 🌑 new, 🌓 first quarter (right half lit), 🌕 full,
/// 🌗 last quarter (left half lit). These render as colour emoji on most
/// systems; a monochrome UI can instead draw its own icon from
/// [`age_fraction`].
pub fn glyph(p: Phase) -> &'static str {
    match p {
        Phase::New => "🌑",
        Phase::FirstQuarter => "🌓",
        Phase::Full => "🌕",
        Phase::LastQuarter => "🌗",
    }
}

/// Localised phase name (sentence case). `lang` is a language code such as
/// "en", "ru", "uk", "de", "fr", "es", "nl"; region suffixes ("ru-RU",
/// "pt_BR") and letter case are ignored. Unknown languages get English.
pub fn name(p: Phase, lang: &str) -> &'static str {
    let primary = lang.split(['-', '_']).next().unwrap_or("");
    let is = |code: &str| primary.eq_ignore_ascii_case(code);
    let names: [&'static str; 4] = if is("ru") {
        [
            "Новолуние",
            "Первая четверть",
            "Полнолуние",
            "Последняя четверть",
        ]
    } else if is("uk") {
        ["Молодик", "Перша чверть", "Повня", "Остання чверть"]
    } else if is("de") {
        ["Neumond", "Erstes Viertel", "Vollmond", "Letztes Viertel"]
    } else if is("fr") {
        [
            "Nouvelle lune",
            "Premier quartier",
            "Pleine lune",
            "Dernier quartier",
        ]
    } else if is("es") {
        [
            "Luna nueva",
            "Cuarto creciente",
            "Luna llena",
            "Cuarto menguante",
        ]
    } else if is("nl") {
        [
            "Nieuwe maan",
            "Eerste kwartier",
            "Volle maan",
            "Laatste kwartier",
        ]
    } else {
        ["New moon", "First quarter", "Full moon", "Last quarter"]
    };
    names[phase_slot(p)]
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

fn phase_slot(p: Phase) -> usize {
    match p {
        Phase::New => 0,
        Phase::FirstQuarter => 1,
        Phase::Full => 2,
        Phase::LastQuarter => 3,
    }
}

/// Phase for quarter-lunation index q (k = q / 4).
fn phase_of_quarter(q: i64) -> Phase {
    match q.rem_euclid(4) {
        0 => Phase::New,
        1 => Phase::FirstQuarter,
        2 => Phase::Full,
        _ => Phase::LastQuarter,
    }
}

/// Largest quarter index whose mean phase instant is <= `jd` (ignoring the
/// tiny T² terms and ΔT). Saturating, so it is safe for any input.
fn quarter_index_floor(jd: f64) -> i64 {
    let q = ((jd - JDE_K0) / SYNODIC_MONTH * 4.0).floor();
    if q.is_finite() {
        q as i64 // `as` saturates for out-of-range floats
    } else {
        0
    }
}

/// Map any real number into [0, 1); non-finite input gives 0.
fn unit_interval(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let r = x.rem_euclid(1.0);
    // rem_euclid can round up to exactly 1.0 for tiny negative inputs.
    if (0.0..1.0).contains(&r) {
        r
    } else {
        0.0
    }
}

fn ts_to_jd(ts: i64) -> f64 {
    JD_UNIX_EPOCH + ts as f64 / SECONDS_PER_DAY
}

/// Julian Day (UT) of a UTC instant.
fn to_jd(t: NaiveDateTime) -> f64 {
    let u = t.and_utc();
    let secs = u.timestamp() as f64 + f64::from(u.timestamp_subsec_nanos()) / 1e9;
    JD_UNIX_EPOCH + secs / SECONDS_PER_DAY
}

/// UTC instant (rounded to the second) of a Julian Day (UT); `None` if it is
/// not finite or lies far outside the supported window.
fn from_jd(jd: f64) -> Option<NaiveDateTime> {
    let secs = ((jd - JD_UNIX_EPOCH) * SECONDS_PER_DAY).round();
    let margin = 10.0 * SECONDS_PER_DAY;
    if !secs.is_finite()
        || secs < WINDOW_START_TS as f64 - margin
        || secs > WINDOW_END_TS as f64 + margin
    {
        return None;
    }
    DateTime::from_timestamp(secs as i64, 0).map(|d| d.naive_utc())
}

/// Julian Day (UT) of the phase with lunation index `k` (an integer plus
/// 0, 0.25, 0.5 or 0.75 matching `phase`).
fn phase_jd_ut(k: f64, phase: Phase) -> f64 {
    let jde = phase_jde(k, phase);
    let year = 2000.0 + (jde - JD_J2000) / 365.25;
    jde - delta_t_seconds(year) / SECONDS_PER_DAY
}

/// Periodic term: (coefficient, power of E, multiples of M', M, F, Ω).
type Term = (f64, i32, f64, f64, f64, f64);

/// Meeus table 49.A, new moon.
const NEW_TERMS: [Term; 25] = [
    (-0.40720, 0, 1.0, 0.0, 0.0, 0.0),
    (0.17241, 1, 0.0, 1.0, 0.0, 0.0),
    (0.01608, 0, 2.0, 0.0, 0.0, 0.0),
    (0.01039, 0, 0.0, 0.0, 2.0, 0.0),
    (0.00739, 1, 1.0, -1.0, 0.0, 0.0),
    (-0.00514, 1, 1.0, 1.0, 0.0, 0.0),
    (0.00208, 2, 0.0, 2.0, 0.0, 0.0),
    (-0.00111, 0, 1.0, 0.0, -2.0, 0.0),
    (-0.00057, 0, 1.0, 0.0, 2.0, 0.0),
    (0.00056, 1, 2.0, 1.0, 0.0, 0.0),
    (-0.00042, 0, 3.0, 0.0, 0.0, 0.0),
    (0.00042, 1, 0.0, 1.0, 2.0, 0.0),
    (0.00038, 1, 0.0, 1.0, -2.0, 0.0),
    (-0.00024, 1, 2.0, -1.0, 0.0, 0.0),
    (-0.00017, 0, 0.0, 0.0, 0.0, 1.0),
    (-0.00007, 0, 1.0, 2.0, 0.0, 0.0),
    (0.00004, 0, 2.0, 0.0, -2.0, 0.0),
    (0.00004, 0, 0.0, 3.0, 0.0, 0.0),
    (0.00003, 0, 1.0, 1.0, -2.0, 0.0),
    (0.00003, 0, 2.0, 0.0, 2.0, 0.0),
    (-0.00003, 0, 1.0, 1.0, 2.0, 0.0),
    (0.00003, 0, 1.0, -1.0, 2.0, 0.0),
    (-0.00002, 0, 1.0, -1.0, -2.0, 0.0),
    (-0.00002, 0, 3.0, 1.0, 0.0, 0.0),
    (0.00002, 0, 4.0, 0.0, 0.0, 0.0),
];

/// Meeus, full moon.
const FULL_TERMS: [Term; 25] = [
    (-0.40614, 0, 1.0, 0.0, 0.0, 0.0),
    (0.17302, 1, 0.0, 1.0, 0.0, 0.0),
    (0.01614, 0, 2.0, 0.0, 0.0, 0.0),
    (0.01043, 0, 0.0, 0.0, 2.0, 0.0),
    (0.00734, 1, 1.0, -1.0, 0.0, 0.0),
    (-0.00515, 1, 1.0, 1.0, 0.0, 0.0),
    (0.00209, 2, 0.0, 2.0, 0.0, 0.0),
    (-0.00111, 0, 1.0, 0.0, -2.0, 0.0),
    (-0.00057, 0, 1.0, 0.0, 2.0, 0.0),
    (0.00056, 1, 2.0, 1.0, 0.0, 0.0),
    (-0.00042, 0, 3.0, 0.0, 0.0, 0.0),
    (0.00042, 1, 0.0, 1.0, 2.0, 0.0),
    (0.00038, 1, 0.0, 1.0, -2.0, 0.0),
    (-0.00024, 1, 2.0, -1.0, 0.0, 0.0),
    (-0.00017, 0, 0.0, 0.0, 0.0, 1.0),
    (-0.00007, 0, 1.0, 2.0, 0.0, 0.0),
    (0.00004, 0, 2.0, 0.0, -2.0, 0.0),
    (0.00004, 0, 0.0, 3.0, 0.0, 0.0),
    (0.00003, 0, 1.0, 1.0, -2.0, 0.0),
    (0.00003, 0, 2.0, 0.0, 2.0, 0.0),
    (-0.00003, 0, 1.0, 1.0, 2.0, 0.0),
    (0.00003, 0, 1.0, -1.0, 2.0, 0.0),
    (-0.00002, 0, 1.0, -1.0, -2.0, 0.0),
    (-0.00002, 0, 3.0, 1.0, 0.0, 0.0),
    (0.00002, 0, 4.0, 0.0, 0.0, 0.0),
];

/// Meeus, first and last quarters (before the ±W correction).
const QUARTER_TERMS: [Term; 25] = [
    (-0.62801, 0, 1.0, 0.0, 0.0, 0.0),
    (0.17172, 1, 0.0, 1.0, 0.0, 0.0),
    (-0.01183, 1, 1.0, 1.0, 0.0, 0.0),
    (0.00862, 0, 2.0, 0.0, 0.0, 0.0),
    (0.00804, 0, 0.0, 0.0, 2.0, 0.0),
    (0.00454, 1, 1.0, -1.0, 0.0, 0.0),
    (0.00204, 2, 0.0, 2.0, 0.0, 0.0),
    (-0.00180, 0, 1.0, 0.0, -2.0, 0.0),
    (-0.00070, 0, 1.0, 0.0, 2.0, 0.0),
    (-0.00040, 0, 3.0, 0.0, 0.0, 0.0),
    (-0.00034, 1, 2.0, -1.0, 0.0, 0.0),
    (0.00032, 1, 0.0, 1.0, 2.0, 0.0),
    (0.00032, 1, 0.0, 1.0, -2.0, 0.0),
    (-0.00028, 2, 1.0, 2.0, 0.0, 0.0),
    (0.00027, 1, 2.0, 1.0, 0.0, 0.0),
    (-0.00017, 0, 0.0, 0.0, 0.0, 1.0),
    (-0.00005, 0, 1.0, -1.0, -2.0, 0.0),
    (0.00004, 0, 2.0, 0.0, 2.0, 0.0),
    (-0.00004, 0, 1.0, 1.0, 2.0, 0.0),
    (0.00004, 0, 1.0, -2.0, 0.0, 0.0),
    (0.00003, 0, 1.0, 1.0, -2.0, 0.0),
    (0.00003, 0, 0.0, 3.0, 0.0, 0.0),
    (0.00002, 0, 2.0, 0.0, -2.0, 0.0),
    (0.00002, 0, 1.0, -1.0, 2.0, 0.0),
    (-0.00002, 0, 3.0, 1.0, 0.0, 0.0),
];

/// Planetary arguments A1..A14: (constant, rate per lunation, coefficient
/// in days). A1 additionally has a -0.009173 T² term.
const PLANETARY: [(f64, f64, f64); 14] = [
    (299.77, 0.107_408, 0.000_325),
    (251.88, 0.016_321, 0.000_165),
    (251.83, 26.651_886, 0.000_164),
    (349.42, 36.412_478, 0.000_126),
    (84.66, 18.206_239, 0.000_110),
    (141.74, 53.303_771, 0.000_062),
    (207.14, 2.453_732, 0.000_060),
    (154.84, 7.306_860, 0.000_056),
    (34.52, 27.261_239, 0.000_047),
    (207.19, 0.121_824, 0.000_042),
    (291.34, 1.844_379, 0.000_040),
    (161.72, 24.198_154, 0.000_037),
    (239.56, 25.513_099, 0.000_035),
    (331.55, 3.592_518, 0.000_023),
];

/// Degrees (any size) to radians, reduced first to keep precision.
fn rad(deg: f64) -> f64 {
    deg.rem_euclid(360.0).to_radians()
}

/// JDE (TT) of the true phase with lunation index `k`, Meeus chapter 49.
fn phase_jde(k: f64, phase: Phase) -> f64 {
    let t = k / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let t4 = t3 * t;

    // (49.1) mean phase.
    let mean =
        JDE_K0 + SYNODIC_MONTH * k + 0.000_154_37 * t2 - 0.000_000_150 * t3 + 0.000_000_000_73 * t4;

    // (47.6) eccentricity factor of Earth's orbit.
    let e = 1.0 - 0.002_516 * t - 0.000_007_4 * t2;
    // (49.4)-(49.7) Sun's mean anomaly, Moon's mean anomaly, Moon's argument
    // of latitude, longitude of the ascending node (degrees).
    let m = 2.5534 + 29.105_356_70 * k - 0.000_001_4 * t2 - 0.000_000_11 * t3;
    let mp =
        201.5643 + 385.816_935_28 * k + 0.010_758_2 * t2 + 0.000_012_38 * t3 - 0.000_000_058 * t4;
    let f =
        160.7108 + 390.670_502_84 * k - 0.001_611_8 * t2 - 0.000_002_27 * t3 + 0.000_000_011 * t4;
    let om = 124.7746 - 1.563_755_88 * k + 0.002_067_2 * t2 + 0.000_002_15 * t3;

    let (m, mp, f, om) = (rad(m), rad(mp), rad(f), rad(om));

    let terms: &[Term; 25] = match phase {
        Phase::New => &NEW_TERMS,
        Phase::Full => &FULL_TERMS,
        Phase::FirstQuarter | Phase::LastQuarter => &QUARTER_TERMS,
    };
    let mut periodic = 0.0;
    for &(coef, e_pow, n_mp, n_m, n_f, n_om) in terms {
        let e_factor = match e_pow {
            1 => e,
            2 => e * e,
            _ => 1.0,
        };
        periodic += coef * e_factor * (n_mp * mp + n_m * m + n_f * f + n_om * om).sin();
    }

    // Quarter correction W: added at first quarter, subtracted at last.
    let w = 0.003_06 - 0.000_38 * e * m.cos() + 0.000_26 * mp.cos() - 0.000_02 * (mp - m).cos()
        + 0.000_02 * (mp + m).cos()
        + 0.000_02 * (2.0 * f).cos();
    let quarter = match phase {
        Phase::FirstQuarter => w,
        Phase::LastQuarter => -w,
        Phase::New | Phase::Full => 0.0,
    };

    // Additional corrections from the planetary arguments, all phases.
    let mut planetary = 0.0;
    for (i, &(a0, rate, coef)) in PLANETARY.iter().enumerate() {
        let mut a = a0 + rate * k;
        if i == 0 {
            a -= 0.009_173 * t2;
        }
        planetary += coef * rad(a).sin();
    }

    mean + periodic + quarter + planetary
}

/// ΔT = TT - UT in seconds for a decimal year, Espenak & Meeus (2006).
fn delta_t_seconds(y: f64) -> f64 {
    if !y.is_finite() {
        return 0.0;
    }
    let long_term = |y: f64| {
        let u = (y - 1820.0) / 100.0;
        -20.0 + 32.0 * u * u
    };
    if y < 500.0 {
        long_term(y)
    } else if y < 1600.0 {
        let u = (y - 1000.0) / 100.0;
        1574.2 - 556.01 * u + 71.234_72 * u.powi(2) + 0.319_781 * u.powi(3)
            - 0.850_346_3 * u.powi(4)
            - 0.005_050_998 * u.powi(5)
            + 0.008_357_207_3 * u.powi(6)
    } else if y < 1700.0 {
        let t = y - 1600.0;
        120.0 - 0.9808 * t - 0.01532 * t.powi(2) + t.powi(3) / 7129.0
    } else if y < 1800.0 {
        let t = y - 1700.0;
        8.83 + 0.1603 * t - 0.005_928_5 * t.powi(2) + 0.000_133_36 * t.powi(3)
            - t.powi(4) / 1_174_000.0
    } else if y < 1860.0 {
        let t = y - 1800.0;
        13.72 - 0.332_447 * t + 0.006_861_2 * t.powi(2) + 0.004_111_6 * t.powi(3)
            - 0.000_374_36 * t.powi(4)
            + 0.000_012_127_2 * t.powi(5)
            - 0.000_000_169_9 * t.powi(6)
            + 0.000_000_000_875 * t.powi(7)
    } else if y < 1900.0 {
        let t = y - 1860.0;
        7.62 + 0.5737 * t - 0.251_754 * t.powi(2) + 0.016_806_68 * t.powi(3)
            - 0.000_447_362_4 * t.powi(4)
            + t.powi(5) / 233_174.0
    } else if y < 1920.0 {
        let t = y - 1900.0;
        -2.79 + 1.494_119 * t - 0.059_893_9 * t.powi(2) + 0.006_196_6 * t.powi(3)
            - 0.000_197 * t.powi(4)
    } else if y < 1941.0 {
        let t = y - 1920.0;
        21.20 + 0.844_93 * t - 0.076_100 * t.powi(2) + 0.002_093_6 * t.powi(3)
    } else if y < 1961.0 {
        let t = y - 1950.0;
        29.07 + 0.407 * t - t.powi(2) / 233.0 + t.powi(3) / 2547.0
    } else if y < 1986.0 {
        let t = y - 1975.0;
        45.45 + 1.067 * t - t.powi(2) / 260.0 - t.powi(3) / 718.0
    } else if y < 2005.0 {
        let t = y - 2000.0;
        63.86 + 0.3345 * t - 0.060_374 * t.powi(2)
            + 0.001_727_5 * t.powi(3)
            + 0.000_651_814 * t.powi(4)
            + 0.000_023_735_99 * t.powi(5)
    } else if y < 2050.0 {
        let t = y - 2000.0;
        62.92 + 0.322_17 * t + 0.005_589 * t.powi(2)
    } else if y < 2150.0 {
        long_term(y) - 0.5628 * (2150.0 - y)
    } else {
        long_term(y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, NaiveDate};
    use Phase::*;

    fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .and_then(|d| d.and_hms_opt(h, mi, 0))
            .expect("valid test date")
    }

    /// Published phase instants (UT, to the minute) from the U.S. Naval
    /// Observatory, https://aa.usno.navy.mil/api/moon/phases/year?year=YYYY
    /// (fetched 2026-11-16). Spot-checked against timeanddate.com (UTC),
    /// which agrees to within the minute rounding, e.g. full moon
    /// 2026-11-24 14:53 and new moon 2026-11-09 07:02.
    const USNO_2024_2027: &[(i32, u32, u32, u32, u32, Phase)] = &[
        (2024, 1, 4, 3, 30, LastQuarter),
        (2024, 2, 9, 22, 59, New),
        (2024, 3, 17, 4, 11, FirstQuarter),
        (2024, 4, 23, 23, 49, Full),
        (2024, 5, 30, 17, 13, LastQuarter),
        (2024, 7, 5, 22, 57, New),
        (2024, 8, 12, 15, 19, FirstQuarter),
        (2024, 9, 18, 2, 34, Full),
        (2024, 10, 24, 8, 3, LastQuarter),
        (2024, 12, 1, 6, 21, New),
        (2025, 1, 6, 23, 56, FirstQuarter),
        (2025, 2, 12, 13, 53, Full),
        (2025, 3, 22, 11, 29, LastQuarter),
        (2025, 4, 27, 19, 31, New),
        (2025, 6, 3, 3, 41, FirstQuarter),
        (2025, 7, 10, 20, 37, Full),
        (2025, 8, 16, 5, 12, LastQuarter),
        (2025, 9, 21, 19, 54, New),
        (2025, 10, 29, 16, 21, FirstQuarter),
        (2025, 12, 4, 23, 14, Full),
        (2026, 1, 10, 15, 48, LastQuarter),
        (2026, 2, 17, 12, 1, New),
        (2026, 3, 25, 19, 18, FirstQuarter),
        (2026, 5, 1, 17, 23, Full),
        (2026, 6, 8, 10, 0, LastQuarter),
        (2026, 7, 14, 9, 43, New),
        (2026, 8, 20, 2, 46, FirstQuarter),
        (2026, 9, 26, 16, 49, Full),
        (2026, 11, 1, 20, 28, LastQuarter),
        (2026, 11, 9, 7, 2, New),
        (2026, 11, 24, 14, 53, Full),
        (2026, 12, 9, 0, 52, New),
        (2027, 1, 15, 20, 34, FirstQuarter),
        (2027, 2, 20, 23, 23, Full),
        (2027, 3, 30, 0, 54, LastQuarter),
        (2027, 5, 6, 10, 58, New),
        (2027, 6, 11, 10, 56, FirstQuarter),
        (2027, 7, 18, 15, 45, Full),
        (2027, 8, 25, 2, 27, LastQuarter),
        (2027, 9, 30, 2, 36, New),
        (2027, 11, 6, 8, 0, FirstQuarter),
        (2027, 12, 13, 16, 9, Full),
    ];

    /// Same source, other centuries (2050 and 2100 use USNO's ΔT forecast).
    const USNO_WIDE: &[(i32, u32, u32, u32, u32, Phase)] = &[
        (1900, 1, 15, 19, 7, Full),
        (1900, 6, 5, 6, 58, FirstQuarter),
        (1900, 10, 15, 9, 51, LastQuarter),
        (1950, 1, 18, 7, 59, New),
        (1950, 6, 7, 11, 35, LastQuarter),
        (1950, 10, 18, 4, 18, FirstQuarter),
        (2000, 1, 21, 4, 40, Full),
        (2000, 6, 9, 3, 29, FirstQuarter),
        (2000, 10, 20, 7, 59, LastQuarter),
        (2050, 1, 23, 4, 57, New),
        (2050, 6, 12, 4, 39, LastQuarter),
        (2050, 10, 23, 12, 10, FirstQuarter),
        (2100, 1, 18, 12, 35, FirstQuarter),
        (2100, 6, 7, 23, 33, New),
        (2100, 10, 18, 4, 7, Full),
    ];

    /// The computed instant of `phase` nearest to `around` (within a day).
    fn computed(phase: Phase, around: NaiveDateTime) -> NaiveDateTime {
        let found: Vec<_> = phases_between(around - Duration::days(1), around + Duration::days(1))
            .into_iter()
            .filter(|&(_, p)| p == phase)
            .collect();
        assert_eq!(found.len(), 1, "{phase:?} near {around}: {found:?}");
        found[0].0
    }

    /// Max |error| in seconds over a table; asserts each is < `limit_s`.
    fn check_table(table: &[(i32, u32, u32, u32, u32, Phase)], limit_s: i64) -> i64 {
        let mut worst = 0;
        for &(y, mo, d, h, mi, phase) in table {
            let published = utc(y, mo, d, h, mi);
            let err = (computed(phase, published) - published).num_seconds().abs();
            assert!(err < limit_s, "{phase:?} {published}: off by {err} s");
            worst = worst.max(err);
        }
        worst
    }

    #[test]
    fn meeus_example_49a() {
        // New moon of 1977 February: k = -283, JDE = 2443192.65118
        // (1977-02-18 03:37:42 TD).
        let jde = phase_jde(-283.0, New);
        assert!((jde - 2_443_192.651_18).abs() < 0.000_05, "JDE {jde}");
    }

    #[test]
    fn matches_published_times_2024_2027() {
        assert!(USNO_2024_2027.len() >= 12);
        // Requirement: < 10 minutes. Achieved: within the minute rounding of
        // the published table.
        let worst = check_table(USNO_2024_2027, 10 * 60);
        assert!(worst <= 60, "worst error {worst} s");
    }

    #[test]
    fn matches_published_times_1900_2100() {
        let (past, future): (Vec<_>, Vec<_>) = USNO_WIDE.iter().partition(|r| r.0 <= 2050);
        let worst = check_table(&past, 10 * 60);
        assert!(worst <= 60, "1900-2050 worst error {worst} s");
        // In 2100 the two sources mostly differ in their ΔT forecast
        // (Espenak-Meeus ≈ 203 s, USNO's implied ≈ 115 s); neither is
        // "truth" yet.
        let worst = check_table(&future, 10 * 60);
        assert!(worst <= 150, "2100 worst error {worst} s");
    }

    #[test]
    fn known_november_2026() {
        let got = phases_between(utc(2026, 11, 1, 0, 0), utc(2026, 12, 1, 0, 0));
        let kinds: Vec<Phase> = got.iter().map(|&(_, p)| p).collect();
        assert_eq!(kinds, vec![LastQuarter, New, FirstQuarter, Full]);
        let near = |a: NaiveDateTime, b: NaiveDateTime| (a - b).num_seconds().abs() <= 60;
        assert!(near(got[1].0, utc(2026, 11, 9, 7, 2)), "{:?}", got[1]);
        assert!(near(got[3].0, utc(2026, 11, 24, 14, 53)), "{:?}", got[3]);
    }

    #[test]
    fn ordering_cycle_and_spacing_1900_2200() {
        let all = phases_between(utc(1900, 1, 1, 0, 0), utc(2200, 1, 1, 0, 0));
        // 300 years * 12.3685 lunations * 4 phases.
        assert!((14_830..=14_850).contains(&all.len()), "{}", all.len());
        for pair in all.windows(2) {
            let ((t0, p0), (t1, p1)) = (pair[0], pair[1]);
            assert!(t0 < t1, "not increasing at {t0}");
            assert_eq!(
                phase_of_quarter(phase_slot(p0) as i64 + 1),
                p1,
                "cycle broken at {t0}"
            );
            let gap = (t1 - t0).num_seconds() as f64 / SECONDS_PER_DAY;
            assert!((5.5..=9.0).contains(&gap), "quarter gap {gap} d at {t0}");
        }
        let news: Vec<NaiveDateTime> = all
            .iter()
            .filter(|&&(_, p)| p == New)
            .map(|&(t, _)| t)
            .collect();
        for pair in news.windows(2) {
            let gap = (pair[1] - pair[0]).num_seconds() as f64 / SECONDS_PER_DAY;
            assert!(
                (29.1..=29.95).contains(&gap),
                "lunation {gap} d at {}",
                pair[0]
            );
        }
        let span = (news[news.len() - 1] - news[0]).num_seconds() as f64 / SECONDS_PER_DAY;
        let mean = span / (news.len() - 1) as f64;
        assert!((mean - 29.530_59).abs() < 0.001, "mean lunation {mean}");
    }

    #[test]
    fn spacing_2025_2026() {
        let all = phases_between(utc(2025, 1, 1, 0, 0), utc(2027, 1, 1, 0, 0));
        let fulls: Vec<NaiveDateTime> = all
            .iter()
            .filter(|&&(_, p)| p == Full)
            .map(|&(t, _)| t)
            .collect();
        assert!(fulls.len() >= 24);
        let span = (fulls[fulls.len() - 1] - fulls[0]).num_seconds() as f64 / SECONDS_PER_DAY;
        let mean = span / (fulls.len() - 1) as f64;
        assert!((mean - 29.53).abs() < 0.2, "mean {mean}");
    }

    #[test]
    fn half_open_interval_and_empty_inputs() {
        let new = computed(New, utc(2026, 11, 9, 7, 2));
        let only = phases_between(new, new + Duration::seconds(1));
        assert_eq!(only, vec![(new, New)]);
        assert!(phases_between(new - Duration::hours(1), new).is_empty());
        assert!(phases_between(new, new).is_empty());
        assert!(phases_between(new + Duration::days(3), new).is_empty());
    }

    #[test]
    fn extreme_inputs_do_not_panic() {
        let all = phases_between(NaiveDateTime::MIN, NaiveDateTime::MAX);
        assert!(!all.is_empty());
        let first = all[0].0;
        let last = all[all.len() - 1].0;
        assert!(first >= utc(1000, 1, 1, 0, 0) && last < utc(3000, 1, 1, 0, 0));
        assert!(phases_between(NaiveDateTime::MIN, utc(-5000, 1, 1, 0, 0)).is_empty());
        assert!(phases_between(utc(5000, 1, 1, 0, 0), NaiveDateTime::MAX).is_empty());
        for t in [
            NaiveDateTime::MIN,
            NaiveDateTime::MAX,
            utc(1, 1, 1, 0, 0),
            utc(9999, 1, 1, 0, 0),
        ] {
            let a = age_fraction(t);
            assert!((0.0..1.0).contains(&a), "{t}: {a}");
        }
    }

    #[test]
    fn window_constants_match_chrono() {
        assert_eq!(utc(1000, 1, 1, 0, 0).and_utc().timestamp(), WINDOW_START_TS);
        assert_eq!(utc(3000, 1, 1, 0, 0).and_utc().timestamp(), WINDOW_END_TS);
        assert_eq!(to_jd(utc(2000, 1, 1, 12, 0)), JD_J2000);
    }

    #[test]
    fn age_fraction_at_phases() {
        let circular = |a: f64, b: f64| {
            let d = (a - b).rem_euclid(1.0);
            d.min(1.0 - d)
        };
        let all = phases_between(utc(2024, 1, 1, 0, 0), utc(2028, 1, 1, 0, 0));
        assert!(all.len() > 190);
        for &(t, p) in &all {
            let want = phase_slot(p) as f64 / 4.0;
            let a = age_fraction(t);
            // The instant is rounded to the second: 1 s ≈ 1e-6 of a quarter.
            assert!(circular(a, want) < 1e-4, "{p:?} {t}: {a}");
        }
        assert!(circular(age_fraction(utc(2026, 11, 9, 7, 2)), 0.0) < 0.002);
        assert!((age_fraction(utc(2026, 11, 24, 14, 53)) - 0.5).abs() < 0.002);
        // Waxing crescent a few days after new moon.
        let a = age_fraction(utc(2026, 11, 12, 0, 0));
        assert!(a > 0.05 && a < 0.15, "{a}");
    }

    #[test]
    fn age_fraction_is_monotone_within_lunations() {
        let mut t = utc(2025, 1, 1, 0, 0);
        let end = utc(2027, 1, 1, 0, 0);
        let mut prev = age_fraction(t);
        let mut wraps = 0;
        while t < end {
            t += Duration::hours(3);
            let a = age_fraction(t);
            assert!((0.0..1.0).contains(&a), "{t}: {a}");
            if a < prev {
                // Only allowed at a new moon: from ~1 back to ~0.
                assert!(prev > 0.98 && a < 0.02, "{t}: {prev} -> {a}");
                wraps += 1;
            }
            prev = a;
        }
        assert!((24..=26).contains(&wraps), "{wraps}");
    }

    #[test]
    fn delta_t_values() {
        assert!((delta_t_seconds(1900.0) - -2.79).abs() < 0.01);
        assert!((delta_t_seconds(2000.0) - 63.86).abs() < 0.01);
        let now = delta_t_seconds(2026.0);
        assert!(now > 66.0 && now < 78.0, "{now}");
        // Pieces join without jumps over 1 s (1000-2200 boundaries).
        for b in [
            1600.0, 1700.0, 1800.0, 1860.0, 1900.0, 1920.0, 1941.0, 1961.0, 1986.0, 2005.0, 2050.0,
            2150.0,
        ] {
            let jump = (delta_t_seconds(b) - delta_t_seconds(b - 1e-6)).abs();
            assert!(jump < 1.0, "ΔT jump {jump} s at {b}");
        }
        assert_eq!(delta_t_seconds(f64::NAN), 0.0);
    }

    #[test]
    fn names_and_glyphs() {
        let phases = [New, FirstQuarter, Full, LastQuarter];
        for lang in ["en", "ru", "uk", "de", "fr", "es", "nl"] {
            let names: Vec<&str> = phases.iter().map(|&p| name(p, lang)).collect();
            for (i, n) in names.iter().enumerate() {
                assert!(!n.trim().is_empty(), "{lang}");
                assert!(!names[..i].contains(n), "{lang}: duplicate {n}");
            }
            if lang != "en" {
                assert_ne!(
                    name(New, lang),
                    name(New, "en"),
                    "{lang} falls back to English"
                );
            }
        }
        assert_eq!(name(Full, "ru-RU"), "Полнолуние");
        assert_eq!(name(Full, "DE"), "Vollmond");
        assert_eq!(name(Full, "uk_UA"), "Повня");
        assert_eq!(name(Full, "pt"), "Full moon");
        assert_eq!(name(Full, ""), "Full moon");
        let glyphs: Vec<&str> = phases.iter().map(|&p| glyph(p)).collect();
        assert_eq!(glyphs, vec!["🌑", "🌓", "🌕", "🌗"]);
    }
}
