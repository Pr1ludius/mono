//! Offline public holidays for a fixed set of countries, with names in the
//! seven UI languages (en, ru, uk, de, fr, es, nl).
//!
//! Pure computation: no I/O, no network, no `crate::` imports — only `chrono`.
//!
//! Scope and conventions:
//! * Only national (country-wide / federal) public holidays are listed.
//!   Regional ones (German Länder, Swiss cantons, Spanish autonomous
//!   communities, Scotland and Northern Ireland, Canadian provinces, …) are not.
//! * Movable feasts use Gregorian Easter (anonymous Gregorian algorithm); the
//!   Ukrainian Easter and Trinity use Orthodox Easter (Meeus' Julian algorithm,
//!   converted to the Gregorian calendar).
//! * Where a substitute day off is fixed by law (UK, US federal, Russia,
//!   Kazakhstan, Ukraine before martial law, Canada Day on a Sunday), it is
//!   returned as an extra entry whose key is `<holiday key>_observed`; [`name`]
//!   translates it as e.g. "Christmas Day (substitute day)".
//! * Government decrees that move working days around (Russia, Kazakhstan,
//!   Ukraine), one-off holidays and religious dates announced each year are not
//!   modelled, except for the few listed in the code (UK royal events, the
//!   German Reformation Day of 2017, Kazakhstan's Kurban Ait dates).
//! * Supported years: 1900..=2199. Rules are the current ones, with the main
//!   changes since ~2000 applied by year; older years are approximate.

use chrono::{Datelike, NaiveDate, TimeDelta, Weekday};

/// One public holiday (or a legally fixed substitute day off for one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Holiday {
    pub date: chrono::NaiveDate,
    /// Stable snake_case id, translated by [`name`]. Shared across countries
    /// for the same holiday ("christmas", "easter_monday", …). Substitute days
    /// use `<key>_observed`.
    pub key: &'static str,
    /// `true` when the law makes it a day off for most employees. `false` for
    /// official holidays that are normally working days (e.g. Good Friday in
    /// the Netherlands, every Ukrainian holiday while martial law is in force).
    pub day_off: bool,
}

/// Supported countries (ISO 3166-1 alpha-2): Benelux, then the rest of Western
/// and Central Europe, the British Isles, North America, and the CIS.
pub const COUNTRIES: &[&str] = &[
    "BE", "NL", "LU", "DE", "AT", "CH", "FR", "ES", "IT", "PT", "PL", "IE", "GB", "US", "CA", "RU",
    "UA", "KZ",
];

const MIN_YEAR: i32 = 1900;
const MAX_YEAR: i32 = 2199;

/// Public holidays of `country` (ISO code, case-insensitive; "UK" means "GB")
/// in `year`, sorted by date. Unknown country or unsupported year: empty.
pub fn holidays(country: &str, year: i32) -> Vec<Holiday> {
    let Some(code) = canonical_country(country) else {
        return Vec::new();
    };
    if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
        return Vec::new();
    }
    let mut out: Vec<Holiday> = build(code, year);
    // A rule of next year can land in this one (US: New Year's Day on a
    // Saturday is observed on Friday 31 December).
    if year < MAX_YEAR {
        out.extend(build(code, year + 1));
    }
    out.retain(|h| h.date.year() == year);
    out.sort_by(|a, b| (a.date, a.key).cmp(&(b.date, b.key)));
    out.dedup_by(|a, b| a.date == b.date && a.key == b.key);
    out
}

/// Holiday name in `lang` ("en", "ru", "uk", "de", "fr", "es", "nl"; a full tag
/// such as "de-AT" works too). Unknown language falls back to English; an
/// unknown key gives "".
pub fn name(key: &str, lang: &str) -> &'static str {
    let names = match key.strip_suffix("_observed") {
        Some(base) => observed_names(base),
        None => base_names(key),
    };
    names.map_or("", |n| n[lang_index(lang)])
}

/// Country name in `lang` (same fallback rules as [`name`]); "" if unknown.
pub fn country_name(code: &str, lang: &str) -> &'static str {
    let Some(code) = canonical_country(code) else {
        return "";
    };
    let names: [&'static str; 7] = match code {
        "BE" => [
            "Belgium",
            "Бельгия",
            "Бельгія",
            "Belgien",
            "Belgique",
            "Bélgica",
            "België",
        ],
        "NL" => [
            "Netherlands",
            "Нидерланды",
            "Нідерланди",
            "Niederlande",
            "Pays-Bas",
            "Países Bajos",
            "Nederland",
        ],
        "LU" => [
            "Luxembourg",
            "Люксембург",
            "Люксембург",
            "Luxemburg",
            "Luxembourg",
            "Luxemburgo",
            "Luxemburg",
        ],
        "DE" => [
            "Germany",
            "Германия",
            "Німеччина",
            "Deutschland",
            "Allemagne",
            "Alemania",
            "Duitsland",
        ],
        "AT" => [
            "Austria",
            "Австрия",
            "Австрія",
            "Österreich",
            "Autriche",
            "Austria",
            "Oostenrijk",
        ],
        "CH" => [
            "Switzerland",
            "Швейцария",
            "Швейцарія",
            "Schweiz",
            "Suisse",
            "Suiza",
            "Zwitserland",
        ],
        "FR" => [
            "France",
            "Франция",
            "Франція",
            "Frankreich",
            "France",
            "Francia",
            "Frankrijk",
        ],
        "ES" => [
            "Spain",
            "Испания",
            "Іспанія",
            "Spanien",
            "Espagne",
            "España",
            "Spanje",
        ],
        "IT" => [
            "Italy",
            "Италия",
            "Італія",
            "Italien",
            "Italie",
            "Italia",
            "Italië",
        ],
        "PT" => [
            "Portugal",
            "Португалия",
            "Португалія",
            "Portugal",
            "Portugal",
            "Portugal",
            "Portugal",
        ],
        "PL" => [
            "Poland",
            "Польша",
            "Польща",
            "Polen",
            "Pologne",
            "Polonia",
            "Polen",
        ],
        "IE" => [
            "Ireland",
            "Ирландия",
            "Ірландія",
            "Irland",
            "Irlande",
            "Irlanda",
            "Ierland",
        ],
        "GB" => [
            "United Kingdom",
            "Великобритания",
            "Велика Британія",
            "Vereinigtes Königreich",
            "Royaume-Uni",
            "Reino Unido",
            "Verenigd Koninkrijk",
        ],
        "US" => [
            "United States",
            "США",
            "США",
            "Vereinigte Staaten",
            "États-Unis",
            "Estados Unidos",
            "Verenigde Staten",
        ],
        "CA" => [
            "Canada",
            "Канада",
            "Канада",
            "Kanada",
            "Canada",
            "Canadá",
            "Canada",
        ],
        "RU" => [
            "Russia",
            "Россия",
            "Росія",
            "Russland",
            "Russie",
            "Rusia",
            "Rusland",
        ],
        "UA" => [
            "Ukraine",
            "Украина",
            "Україна",
            "Ukraine",
            "Ukraine",
            "Ucrania",
            "Oekraïne",
        ],
        "KZ" => [
            "Kazakhstan",
            "Казахстан",
            "Казахстан",
            "Kasachstan",
            "Kazakhstan",
            "Kazajistán",
            "Kazachstan",
        ],
        _ => return "",
    };
    names[lang_index(lang)]
}

/// Supported country for a locale tag, if any: "ru-BE" and "ru_BE" give "BE",
/// "en_GB.UTF-8" gives "GB". A region override wins over the language's
/// region — Apple/ICU "en_US@rg=bezzzz" and BCP-47 "en-US-u-rg-bezzzz" give
/// "BE". No region ("fr"), a numeric region ("es-419") or an unsupported
/// region gives `None`.
pub fn country_from_locale(tag: &str) -> Option<&'static str> {
    let tag = tag.trim();
    let (base, keywords) = match tag.split_once('@') {
        Some((base, kw)) => (base, Some(kw)),
        None => (tag, None),
    };
    // ICU / Apple keywords: "@rg=bezzzz;calendar=gregorian".
    if let Some(kw) = keywords {
        for part in kw.split([';', ',']) {
            if let Some((k, v)) = part.split_once('=') {
                if k.trim().eq_ignore_ascii_case("rg") {
                    if let Some(region) = region_of_rg(v.trim()) {
                        return canonical_country(region);
                    }
                }
            }
        }
    }
    // POSIX codeset / modifier: "en_GB.UTF-8".
    let base = base.split('.').next().unwrap_or("");
    let mut subtags = base.split(['-', '_']).filter(|s| !s.is_empty());
    subtags.next()?; // language
    let mut region: Option<&str> = None;
    let mut extension: Option<char> = None;
    let mut rg_next = false;
    for sub in subtags {
        if sub.len() == 1 {
            let singleton = sub.chars().next().map(|c| c.to_ascii_lowercase());
            if singleton == Some('x') {
                break; // private use: nothing after it is a region
            }
            extension = singleton;
            rg_next = false;
            continue;
        }
        match extension {
            None => {
                // Script is 4 letters, variants 5+; the region is 2 letters
                // (or 3 digits, which we do not support).
                if region.is_none()
                    && sub.len() == 2
                    && sub.bytes().all(|b| b.is_ascii_alphabetic())
                {
                    region = Some(sub);
                }
            }
            Some('u') => {
                if rg_next {
                    if let Some(r) = region_of_rg(sub) {
                        return canonical_country(r);
                    }
                    rg_next = false;
                } else if sub.eq_ignore_ascii_case("rg") {
                    rg_next = true;
                }
            }
            Some(_) => {}
        }
    }
    region.and_then(canonical_country)
}

/// "bezzzz" -> "be" (Unicode `rg` value: region code + subdivision suffix).
fn region_of_rg(value: &str) -> Option<&str> {
    let region = value.get(..2)?;
    if value.len() == 6 && region.bytes().all(|b| b.is_ascii_alphabetic()) {
        Some(region)
    } else {
        None
    }
}

/// Supported code in canonical (upper-case) form, as a `'static` str.
fn canonical_country(code: &str) -> Option<&'static str> {
    let code = code.trim();
    if code.eq_ignore_ascii_case("UK") {
        return Some("GB");
    }
    COUNTRIES
        .iter()
        .copied()
        .find(|c| c.eq_ignore_ascii_case(code))
}

/// Index into the name arrays: en, ru, uk, de, fr, es, nl.
fn lang_index(lang: &str) -> usize {
    const CODES: [&str; 7] = ["en", "ru", "uk", "de", "fr", "es", "nl"];
    let primary = lang.trim().split(['-', '_', '.']).next().unwrap_or("");
    if primary.eq_ignore_ascii_case("ua") {
        return 2;
    }
    CODES
        .iter()
        .position(|c| c.eq_ignore_ascii_case(primary))
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Date helpers
// ---------------------------------------------------------------------------

fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
    // Callers only pass real calendar dates within MIN_YEAR..=MAX_YEAR + 1.
    NaiveDate::from_ymd_opt(y, m, d).expect("valid holiday date")
}

fn shift(d: NaiveDate, days: i64) -> NaiveDate {
    d + TimeDelta::days(days)
}

/// The `n`-th (1-based) `wd` of the month.
fn nth_weekday(y: i32, m: u32, wd: Weekday, n: u8) -> NaiveDate {
    NaiveDate::from_weekday_of_month_opt(y, m, wd, n).expect("valid nth weekday")
}

/// The last `wd` of the month.
fn last_weekday(y: i32, m: u32, wd: Weekday) -> NaiveDate {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let last = shift(ymd(ny, nm, 1), -1);
    let back = (7 + last.weekday().num_days_from_monday() - wd.num_days_from_monday()) % 7;
    shift(last, -i64::from(back))
}

/// The last `wd` strictly before `d` (e.g. Victoria Day: Monday before 25 May).
fn weekday_before(d: NaiveDate, wd: Weekday) -> NaiveDate {
    let back = (7 + d.weekday().num_days_from_monday() - wd.num_days_from_monday()) % 7;
    shift(d, -i64::from(if back == 0 { 7 } else { back }))
}

fn is_weekend(d: NaiveDate) -> bool {
    matches!(d.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Western (Gregorian) Easter Sunday — anonymous Gregorian algorithm.
fn easter(y: i32) -> NaiveDate {
    let a = y % 19;
    let b = y / 100;
    let c = y % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    ymd(y, month as u32, day as u32)
}

/// Orthodox Easter Sunday as a Gregorian date — Meeus' Julian algorithm, then
/// the Julian→Gregorian offset (13 days in 1900–2099, 14 in 2100–2199).
fn orthodox_easter(y: i32) -> NaiveDate {
    let a = y % 4;
    let b = y % 7;
    let c = y % 19;
    let d = (19 * c + 15) % 30;
    let e = (2 * a + 4 * b - d + 34) % 7;
    let month = (d + e + 114) / 31;
    let day = (d + e + 114) % 31 + 1;
    let julian = ymd(y, month as u32, day as u32);
    shift(julian, i64::from(y / 100 - y / 400 - 2))
}

// ---------------------------------------------------------------------------
// Builders
// ---------------------------------------------------------------------------

struct List {
    year: i32,
    v: Vec<Holiday>,
}

impl List {
    fn on(&mut self, date: NaiveDate, key: &'static str) {
        self.v.push(Holiday {
            date,
            key,
            day_off: true,
        });
    }
    fn md(&mut self, m: u32, d: u32, key: &'static str) {
        self.on(ymd(self.year, m, d), key);
    }
    fn working(&mut self, date: NaiveDate, key: &'static str) {
        self.v.push(Holiday {
            date,
            key,
            day_off: false,
        });
    }
    /// A date relative to Gregorian Easter Sunday.
    fn easter(&mut self, offset: i64, key: &'static str) {
        self.on(shift(easter(self.year), offset), key);
    }
}

fn build(code: &str, year: i32) -> Vec<Holiday> {
    let mut l = List {
        year,
        v: Vec::with_capacity(20),
    };
    match code {
        "BE" => be(&mut l),
        "NL" => nl(&mut l),
        "LU" => lu(&mut l),
        "DE" => de(&mut l),
        "AT" => at(&mut l),
        "CH" => ch(&mut l),
        "FR" => fr(&mut l),
        "ES" => es(&mut l),
        "IT" => it(&mut l),
        "PT" => pt(&mut l),
        "PL" => pl(&mut l),
        "IE" => ie(&mut l),
        "GB" => gb(&mut l),
        "US" => us(&mut l),
        "CA" => ca(&mut l),
        "RU" => ru(&mut l),
        "UA" => ua(&mut l),
        "KZ" => kz(&mut l),
        _ => {}
    }
    l.v
}

/// Holidays on a Saturday or Sunday give a day off on the next working day
/// (Mon–Fri, not a holiday, not already a substitute). Used by GB, RU, KZ, UA.
fn next_workday_substitutes(v: &mut Vec<Holiday>, eligible: impl Fn(&Holiday) -> bool) {
    v.sort_by_key(|h| h.date);
    let busy: Vec<NaiveDate> = v.iter().filter(|h| h.day_off).map(|h| h.date).collect();
    let mut taken: Vec<NaiveDate> = Vec::new();
    let mut subs = Vec::new();
    for h in v
        .iter()
        .filter(|h| h.day_off && is_weekend(h.date) && eligible(h))
    {
        let mut d = shift(h.date, 1);
        while is_weekend(d) || busy.contains(&d) || taken.contains(&d) {
            d = shift(d, 1);
        }
        taken.push(d);
        match observed_key(h.key) {
            Some(key) => subs.push(Holiday {
                date: d,
                key,
                day_off: true,
            }),
            None => debug_assert!(false, "no substitute name for {}", h.key),
        }
    }
    v.extend(subs);
}

/// US federal rule (5 U.S.C. 6103, EO 11582): Saturday → Friday before,
/// Sunday → Monday after.
fn us_observed(v: &mut Vec<Holiday>, eligible: impl Fn(&str) -> bool) {
    let subs: Vec<Holiday> = v
        .iter()
        .filter(|h| eligible(h.key))
        .filter_map(|h| {
            let date = match h.date.weekday() {
                Weekday::Sat => shift(h.date, -1),
                Weekday::Sun => shift(h.date, 1),
                _ => return None,
            };
            Some(Holiday {
                date,
                key: observed_key(h.key)?,
                day_off: true,
            })
        })
        .collect();
    v.extend(subs);
}

/// Belgium: the 10 legal holidays (Royal Decree of 18 April 1974). A holiday
/// on a Sunday gives a replacement day chosen by the employer (not modelled).
fn be(l: &mut List) {
    l.md(1, 1, "new_year");
    l.easter(1, "easter_monday");
    l.md(5, 1, "labour_day");
    l.easter(39, "ascension");
    l.easter(50, "whit_monday");
    l.md(7, 21, "be_national_day");
    l.md(8, 15, "assumption");
    l.md(11, 1, "all_saints");
    l.md(11, 11, "armistice");
    l.md(12, 25, "christmas");
}

/// Netherlands: the official holidays. No law guarantees a day off; Good
/// Friday is usually worked and Liberation Day is a day off under most
/// collective agreements only every fifth year (2020, 2025, 2030, …).
fn nl(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    l.working(shift(easter(y), -2), "good_friday");
    l.easter(0, "easter_sunday");
    l.easter(1, "easter_monday");
    if y >= 2014 {
        // King's Day: 27 April, or Saturday 26 April when the 27th is a Sunday.
        let d = ymd(y, 4, 27);
        let d = if d.weekday() == Weekday::Sun {
            shift(d, -1)
        } else {
            d
        };
        l.on(d, "nl_kings_day");
    } else if y >= 1949 {
        // Queen's Day: 30 April; on a Sunday it moved to the 29th (1980–2013)
        // or to 1 May (1949–1979).
        let d = ymd(y, 4, 30);
        let d = match (d.weekday(), y >= 1980) {
            (Weekday::Sun, true) => shift(d, -1),
            (Weekday::Sun, false) => shift(d, 1),
            _ => d,
        };
        l.on(d, "nl_queens_day");
    }
    if y >= 1945 {
        let lustrum = y % 5 == 0;
        l.v.push(Holiday {
            date: ymd(y, 5, 5),
            key: "nl_liberation_day",
            day_off: lustrum,
        });
    }
    l.easter(39, "ascension");
    l.easter(49, "whit_sunday");
    l.easter(50, "whit_monday");
    l.md(12, 25, "christmas");
    l.md(12, 26, "boxing_day");
}

/// Luxembourg: the 11 legal holidays (Europe Day since 2019). A holiday on a
/// Sunday gives a compensatory day within three months (not modelled).
fn lu(l: &mut List) {
    l.md(1, 1, "new_year");
    l.easter(1, "easter_monday");
    l.md(5, 1, "labour_day");
    if l.year >= 2019 {
        l.md(5, 9, "europe_day");
    }
    l.easter(39, "ascension");
    l.easter(50, "whit_monday");
    l.md(6, 23, "lu_national_day");
    l.md(8, 15, "assumption");
    l.md(11, 1, "all_saints");
    l.md(12, 25, "christmas");
    l.md(12, 26, "st_stephens_day");
}

/// Germany: the 9 holidays observed in all 16 Länder (plus Reformation Day,
/// nationwide once, in 2017).
fn de(l: &mut List) {
    l.md(1, 1, "new_year");
    l.easter(-2, "good_friday");
    l.easter(1, "easter_monday");
    l.md(5, 1, "labour_day");
    l.easter(39, "ascension");
    l.easter(50, "whit_monday");
    if l.year >= 1990 {
        l.md(10, 3, "de_unity_day");
    }
    if l.year == 2017 {
        l.md(10, 31, "reformation_day");
    }
    l.md(12, 25, "christmas");
    l.md(12, 26, "boxing_day");
}

/// Austria: the 13 holidays of the Arbeitsruhegesetz (§ 7).
fn at(l: &mut List) {
    l.md(1, 1, "new_year");
    l.md(1, 6, "epiphany");
    l.easter(1, "easter_monday");
    l.md(5, 1, "labour_day");
    l.easter(39, "ascension");
    l.easter(50, "whit_monday");
    l.easter(60, "corpus_christi");
    l.md(8, 15, "assumption");
    l.md(10, 26, "at_national_day");
    l.md(11, 1, "all_saints");
    l.md(12, 8, "immaculate_conception");
    l.md(12, 25, "christmas");
    l.md(12, 26, "st_stephens_day");
}

/// Switzerland: 1 August is the only federal holiday; New Year, Ascension and
/// Christmas are public holidays in all 26 cantons too. Everything else
/// (Good Friday, Easter Monday, Whit Monday, St Stephen's, …) is cantonal.
fn ch(l: &mut List) {
    l.md(1, 1, "new_year");
    l.easter(39, "ascension");
    if l.year >= 1994 {
        l.md(8, 1, "ch_national_day");
    }
    l.md(12, 25, "christmas");
}

/// France: the 11 jours fériés of the Code du travail (art. L3133-1).
fn fr(l: &mut List) {
    l.md(1, 1, "new_year");
    l.easter(1, "easter_monday");
    l.md(5, 1, "labour_day");
    l.md(5, 8, "ve_day");
    l.easter(39, "ascension");
    l.easter(50, "whit_monday");
    l.md(7, 14, "fr_national_day");
    l.md(8, 15, "assumption");
    l.md(11, 1, "all_saints");
    l.md(11, 11, "armistice");
    l.md(12, 25, "christmas");
}

/// Spain: the national holidays (fiestas de ámbito nacional). Moving a
/// Sunday holiday to Monday is decided per autonomous community.
fn es(l: &mut List) {
    l.md(1, 1, "new_year");
    l.md(1, 6, "epiphany");
    l.easter(-2, "good_friday");
    l.md(5, 1, "labour_day");
    l.md(8, 15, "assumption");
    l.md(10, 12, "es_national_day");
    l.md(11, 1, "all_saints");
    l.md(12, 6, "es_constitution_day");
    l.md(12, 8, "immaculate_conception");
    l.md(12, 25, "christmas");
}

/// Italy: the national holidays (St Francis of Assisi, 4 October, again a
/// holiday from 2026). Patron saints' days of each town are local.
fn it(l: &mut List) {
    l.md(1, 1, "new_year");
    l.md(1, 6, "epiphany");
    l.easter(0, "easter_sunday");
    l.easter(1, "easter_monday");
    l.md(4, 25, "it_liberation_day");
    l.md(5, 1, "labour_day");
    l.md(6, 2, "it_republic_day");
    l.md(8, 15, "assumption");
    if l.year >= 2026 {
        l.md(10, 4, "it_st_francis_day");
    }
    l.md(11, 1, "all_saints");
    l.md(12, 8, "immaculate_conception");
    l.md(12, 25, "christmas");
    l.md(12, 26, "st_stephens_day");
}

/// Portugal: the 13 mandatory holidays (Código do Trabalho, art. 234).
/// Corpus Christi, 5 October, 1 November and 1 December were suspended in
/// 2013–2015. Carnival is optional and not included.
fn pt(l: &mut List) {
    let suspended = (2013..=2015).contains(&l.year);
    l.md(1, 1, "new_year");
    l.easter(-2, "good_friday");
    l.easter(0, "easter_sunday");
    l.md(4, 25, "pt_freedom_day");
    l.md(5, 1, "labour_day");
    if !suspended {
        l.easter(60, "corpus_christi");
    }
    l.md(6, 10, "pt_portugal_day");
    l.md(8, 15, "assumption");
    if !suspended {
        l.md(10, 5, "pt_republic_day");
        l.md(11, 1, "all_saints");
        l.md(12, 1, "pt_restoration_day");
    }
    l.md(12, 8, "immaculate_conception");
    l.md(12, 25, "christmas");
}

/// Poland: the statutory days off (Epiphany since 2011, Christmas Eve since
/// 2025). A holiday on a Saturday entitles to another day off chosen by the
/// employer (not modelled).
fn pl(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    if y >= 2011 {
        l.md(1, 6, "epiphany");
    }
    l.easter(0, "easter_sunday");
    l.easter(1, "easter_monday");
    l.md(5, 1, "labour_day");
    l.md(5, 3, "pl_constitution_day");
    l.easter(49, "whit_sunday");
    l.easter(60, "corpus_christi");
    l.md(8, 15, "assumption");
    l.md(11, 1, "all_saints");
    l.md(11, 11, "pl_independence_day");
    if y >= 2025 {
        l.md(12, 24, "christmas_eve");
    }
    l.md(12, 25, "christmas");
    l.md(12, 26, "boxing_day");
}

/// Ireland: the public holidays (St Brigid's Day since 2023: first Monday of
/// February, or 1 February when that is a Friday). There is no automatic
/// substitute day when one falls on a weekend.
fn ie(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    if y >= 2023 {
        let feb1 = ymd(y, 2, 1);
        let d = if feb1.weekday() == Weekday::Fri {
            feb1
        } else {
            nth_weekday(y, 2, Weekday::Mon, 1)
        };
        l.on(d, "ie_st_brigids_day");
    }
    l.md(3, 17, "st_patricks_day");
    l.easter(1, "easter_monday");
    l.on(nth_weekday(y, 5, Weekday::Mon, 1), "ie_may_bank_holiday");
    l.on(nth_weekday(y, 6, Weekday::Mon, 1), "ie_june_bank_holiday");
    l.on(nth_weekday(y, 8, Weekday::Mon, 1), "ie_august_bank_holiday");
    l.on(last_weekday(y, 10, Weekday::Mon), "ie_october_bank_holiday");
    l.md(12, 25, "christmas");
    l.md(12, 26, "st_stephens_day");
}

/// United Kingdom: the bank holidays of England and Wales (also those of
/// Northern Ireland minus its two extra days; Scotland differs), with the
/// substitute days of GOV.UK and the royal one-offs since 2002.
fn gb(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    l.easter(-2, "good_friday");
    l.easter(1, "easter_monday");
    let early_may = match y {
        1995 | 2020 => ymd(y, 5, 8), // moved for VE Day anniversaries
        _ => nth_weekday(y, 5, Weekday::Mon, 1),
    };
    l.on(early_may, "gb_early_may_bank_holiday");
    let spring = match y {
        2002 | 2012 => ymd(y, 6, 4), // moved for the Golden / Diamond Jubilee
        2022 => ymd(y, 6, 2),        // moved for the Platinum Jubilee
        _ => last_weekday(y, 5, Weekday::Mon),
    };
    l.on(spring, "gb_spring_bank_holiday");
    l.on(last_weekday(y, 8, Weekday::Mon), "gb_summer_bank_holiday");
    l.md(12, 25, "christmas");
    l.md(12, 26, "boxing_day");
    match y {
        2002 | 2022 => l.md(6, 3, "gb_queens_jubilee"),
        2011 => l.md(4, 29, "gb_royal_wedding"),
        2012 => l.md(6, 5, "gb_queens_jubilee"),
        2023 => l.md(5, 8, "gb_coronation"),
        _ => {}
    }
    if y == 2022 {
        l.md(9, 19, "gb_state_funeral");
    }
    next_workday_substitutes(&mut l.v, |h| {
        matches!(h.key, "new_year" | "christmas" | "boxing_day")
    });
}

/// United States: the 11 federal holidays (5 U.S.C. 6103) with the federal
/// observed days.
fn us(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    if y >= 1986 {
        l.on(nth_weekday(y, 1, Weekday::Mon, 3), "us_mlk_day");
    }
    l.on(nth_weekday(y, 2, Weekday::Mon, 3), "us_presidents_day");
    l.on(last_weekday(y, 5, Weekday::Mon), "us_memorial_day");
    if y >= 2021 {
        l.md(6, 19, "us_juneteenth");
    }
    l.md(7, 4, "us_independence_day");
    l.on(nth_weekday(y, 9, Weekday::Mon, 1), "us_labor_day");
    l.on(nth_weekday(y, 10, Weekday::Mon, 2), "us_columbus_day");
    l.md(11, 11, "us_veterans_day");
    l.on(nth_weekday(y, 11, Weekday::Thu, 4), "us_thanksgiving");
    l.md(12, 25, "christmas");
    us_observed(&mut l.v, |k| {
        matches!(
            k,
            "new_year" | "us_juneteenth" | "us_independence_day" | "us_veterans_day" | "christmas"
        )
    });
}

/// Canada: the federal general holidays (Canada Labour Code, s. 166). Canada
/// Day on a Sunday is kept on Monday 2 July (Holidays Act). Provinces have
/// their own lists.
fn ca(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    l.easter(-2, "good_friday");
    l.on(
        weekday_before(ymd(y, 5, 25), Weekday::Mon),
        "ca_victoria_day",
    );
    l.md(7, 1, "ca_canada_day");
    if ymd(y, 7, 1).weekday() == Weekday::Sun {
        l.md(7, 2, "ca_canada_day_observed");
    }
    l.on(nth_weekday(y, 9, Weekday::Mon, 1), "ca_labour_day");
    if y >= 2021 {
        l.md(9, 30, "ca_truth_reconciliation");
    }
    l.on(nth_weekday(y, 10, Weekday::Mon, 2), "ca_thanksgiving");
    l.md(11, 11, "ca_remembrance_day");
    l.md(12, 25, "christmas");
    l.md(12, 26, "boxing_day");
}

/// Russia: the non-working holidays of the Labour Code (art. 112). A holiday
/// on a weekend moves the day off to the next working day, except the
/// January ones, which the government moves by an annual decree (not
/// modelled, nor any other decree transfer).
fn ru(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    let last = if y >= 2013 { 6 } else { 5 };
    for d in 2..=last {
        l.md(1, d, "new_year_holidays");
    }
    l.md(1, 7, "orthodox_christmas");
    if y >= 2013 {
        l.md(1, 8, "new_year_holidays");
    }
    l.md(2, 23, "ru_defender_day");
    l.md(3, 8, "womens_day");
    l.md(5, 1, "ru_spring_labour_day");
    l.md(5, 9, "victory_day");
    l.md(6, 12, "ru_russia_day");
    if y >= 2005 {
        l.md(11, 4, "ru_unity_day");
    }
    next_workday_substitutes(&mut l.v, |h| h.date.month() != 1);
}

/// Martial law in Ukraine: since Law No. 2136-IX (in force 24 March 2022)
/// the art. 73 holidays are working days and nothing is moved. Martial law is
/// extended every 90 days (in force at least until 29 January 2027); set the
/// end date here once it is lifted.
const UA_MARTIAL_LAW_FROM: (i32, u32, u32) = (2022, 3, 24);
const UA_MARTIAL_LAW_UNTIL: Option<(i32, u32, u32)> = None;

fn ua_martial_law(d: NaiveDate) -> bool {
    let (y, m, dd) = UA_MARTIAL_LAW_FROM;
    d >= ymd(y, m, dd) && UA_MARTIAL_LAW_UNTIL.is_none_or(|(y, m, dd)| d <= ymd(y, m, dd))
}

/// Ukraine: the holidays of the Labour Code (art. 73), with the 2015–2024
/// changes (Christmas on 25 December since 2017 and only then since 2024;
/// 8 May instead of 9 May since 2024; Statehood Day 28 July → 15 July;
/// Defenders Day 14 October → 1 October since 2023). Before martial law a
/// holiday on a weekend moved the day off to the next working day (art. 67).
fn ua(l: &mut List) {
    let y = l.year;
    let easter = orthodox_easter(y);
    l.md(1, 1, "new_year");
    if y <= 2023 {
        l.md(1, 7, "orthodox_christmas");
    }
    l.md(3, 8, "womens_day");
    l.on(easter, "orthodox_easter");
    l.md(5, 1, "labour_day");
    if y <= 2017 {
        l.md(5, 2, "labour_day");
    }
    match y {
        ..=2014 => l.md(5, 9, "victory_day"),
        2015..=2023 => l.md(5, 9, "ua_victory_day"),
        _ => l.md(5, 8, "ua_remembrance_victory_day"),
    }
    l.on(shift(easter, 49), "orthodox_trinity");
    if y >= 1997 {
        l.md(6, 28, "ua_constitution_day");
    }
    match y {
        2022 | 2023 => l.md(7, 28, "ua_statehood_day"),
        2024.. => l.md(7, 15, "ua_statehood_day"),
        _ => {}
    }
    l.md(8, 24, "ua_independence_day");
    match y {
        2015..=2022 => l.md(10, 14, "ua_defenders_day"),
        2023.. => l.md(10, 1, "ua_defenders_day"),
        _ => {}
    }
    if y >= 2017 {
        l.md(12, 25, "christmas");
    }
    for h in &mut l.v {
        if ua_martial_law(h.date) {
            h.day_off = false;
        }
    }
    next_workday_substitutes(&mut l.v, |_| true);
    l.v.retain(|h| !(h.key.ends_with("_observed") && ua_martial_law(h.date)));
}

/// First day of Kurban Ait in Kazakhstan, as set by the Spiritual
/// Administration of Muslims (lunar, announced in advance; ±1 day possible).
const KURBAN_AIT: &[(i32, u32, u32)] = &[
    (2015, 9, 24),
    (2016, 9, 12),
    (2017, 9, 1),
    (2018, 8, 21),
    (2019, 8, 11),
    (2020, 7, 31),
    (2021, 7, 20),
    (2022, 7, 9),
    (2023, 6, 28),
    (2024, 6, 16),
    (2025, 6, 6),
    (2026, 5, 27),
    (2027, 5, 16),
];

/// Kazakhstan: national, state and religious holidays (Law "On holidays",
/// Labour Code art. 84–85), with the 2022 and 2026 changes (Republic Day back
/// since 2022; First President's Day and 17 December dropped; Constitution
/// Day 30 August → 15 March, none in 2026). A state or national holiday on a
/// weekend moves the day off to the next working day; religious ones
/// (Orthodox Christmas, Kurban Ait) are not moved.
fn kz(l: &mut List) {
    let y = l.year;
    l.md(1, 1, "new_year");
    l.md(1, 2, "new_year");
    if y >= 2007 {
        l.md(1, 7, "orthodox_christmas");
    }
    l.md(3, 8, "womens_day");
    if y >= 2027 {
        l.md(3, 15, "kz_constitution_day");
    }
    if y >= 2010 {
        for d in 21..=23 {
            l.md(3, d, "kz_nauryz");
        }
    } else {
        l.md(3, 22, "kz_nauryz");
    }
    l.md(5, 1, "kz_unity_day");
    if y >= 2013 {
        l.md(5, 7, "kz_defender_day");
    }
    l.md(5, 9, "victory_day");
    if y >= 2009 {
        l.md(7, 6, "kz_capital_day");
    }
    if let Some(&(_, m, d)) = KURBAN_AIT.iter().find(|(ky, _, _)| *ky == y) {
        l.md(m, d, "kurban_ait");
    }
    if (1996..=2025).contains(&y) {
        l.md(8, 30, "kz_constitution_day");
    }
    if (1995..=2008).contains(&y) || y >= 2022 {
        l.md(10, 25, "kz_republic_day");
    }
    if (2012..=2021).contains(&y) {
        l.md(12, 1, "kz_first_president_day");
    }
    l.md(12, 16, "kz_independence_day");
    if y <= 2021 {
        l.md(12, 17, "kz_independence_day");
    }
    next_workday_substitutes(&mut l.v, |h| {
        !matches!(h.key, "orthodox_christmas" | "kurban_ait")
    });
}

// ---------------------------------------------------------------------------
// Names: [en, ru, uk, de, fr, es, nl]
// ---------------------------------------------------------------------------

/// Builds the name lookups. Keys in `substitutable` can also appear as
/// `<key>_observed`; their names get a per-language suffix at compile time.
macro_rules! name_table {
    (
        substitutable { $($sk:literal => [$($sn:literal),+ $(,)?],)* }
        plain { $($pk:literal => [$($pn:literal),+ $(,)?],)* }
    ) => {
        /// Every base key with names.
        #[cfg(test)]
        const ALL_KEYS: &[&str] = &[$($sk,)* $($pk,)*];

        fn base_names(key: &str) -> Option<&'static [&'static str; 7]> {
            match key {
                $($sk => Some(&[$($sn),+]),)*
                $($pk => Some(&[$($pn),+]),)*
                _ => None,
            }
        }

        fn observed_names(key: &str) -> Option<&'static [&'static str; 7]> {
            match key {
                $($sk => Some(&observed!($($sn),+)),)*
                _ => None,
            }
        }

        fn observed_key(key: &str) -> Option<&'static str> {
            match key {
                $($sk => Some(concat!($sk, "_observed")),)*
                _ => None,
            }
        }
    };
}

macro_rules! observed {
    ($en:literal, $ru:literal, $uk:literal, $de:literal, $fr:literal, $es:literal, $nl:literal) => {
        [
            concat!($en, " (substitute day)"),
            concat!($ru, " (перенос выходного)"),
            concat!($uk, " (перенесення вихідного)"),
            concat!($de, " (Ersatzfeiertag)"),
            concat!($fr, " (jour férié reporté)"),
            concat!($es, " (festivo trasladado)"),
            concat!($nl, " (vervangende vrije dag)"),
        ]
    };
}

name_table! {
    substitutable {
        "new_year" => [
            "New Year’s Day", "Новый год", "Новий рік", "Neujahr",
            "Jour de l’An", "Año Nuevo", "Nieuwjaarsdag",
        ],
        "christmas" => [
            "Christmas Day", "Рождество", "Різдво Христове", "Weihnachten",
            "Noël", "Navidad", "Kerstmis",
        ],
        "boxing_day" => [
            "Boxing Day", "Второй день Рождества", "Другий день Різдва",
            "Zweiter Weihnachtsfeiertag", "Lendemain de Noël", "Segundo día de Navidad",
            "Tweede kerstdag",
        ],
        "womens_day" => [
            "International Women’s Day", "Международный женский день",
            "Міжнародний жіночий день", "Internationaler Frauentag",
            "Journée internationale des droits des femmes", "Día Internacional de la Mujer",
            "Internationale Vrouwendag",
        ],
        "labour_day" => [
            "Labour Day", "День труда", "День праці", "Tag der Arbeit",
            "Fête du Travail", "Fiesta del Trabajo", "Dag van de Arbeid",
        ],
        "victory_day" => [
            "Victory Day", "День Победы", "День Перемоги", "Tag des Sieges",
            "Jour de la Victoire", "Día de la Victoria", "Dag van de Overwinning",
        ],
        "orthodox_christmas" => [
            "Orthodox Christmas", "Рождество Христово",
            "Різдво Христове (за юліанським календарем)", "Orthodoxes Weihnachten",
            "Noël orthodoxe", "Navidad ortodoxa", "Orthodox kerstfeest",
        ],
        "orthodox_easter" => [
            "Orthodox Easter", "Пасха", "Великдень", "Orthodoxes Osterfest",
            "Pâques orthodoxe", "Pascua ortodoxa", "Orthodox Pasen",
        ],
        "orthodox_trinity" => [
            "Orthodox Pentecost (Trinity)", "Троица", "Трійця", "Orthodoxes Pfingsten",
            "Pentecôte orthodoxe", "Pentecostés ortodoxo", "Orthodox Pinksteren",
        ],
        "us_juneteenth" => [
            "Juneteenth", "День освобождения от рабства", "День звільнення від рабства",
            "Juneteenth", "Juneteenth", "Juneteenth", "Juneteenth",
        ],
        "us_independence_day" => [
            "Independence Day", "День независимости США", "День незалежності США",
            "Unabhängigkeitstag", "Fête de l’Indépendance", "Día de la Independencia",
            "Onafhankelijkheidsdag",
        ],
        "us_veterans_day" => [
            "Veterans Day", "День ветеранов", "День ветеранів", "Veterans Day",
            "Journée des anciens combattants", "Día de los Veteranos", "Veteranendag",
        ],
        "ca_canada_day" => [
            "Canada Day", "День Канады", "День Канади", "Kanadatag",
            "Fête du Canada", "Día de Canadá", "Canadadag",
        ],
        "ru_defender_day" => [
            "Defender of the Fatherland Day", "День защитника Отечества",
            "День захисника Вітчизни", "Tag des Verteidigers des Vaterlandes",
            "Journée du défenseur de la patrie", "Día del Defensor de la Patria",
            "Dag van de Verdediger van het Vaderland",
        ],
        "ru_spring_labour_day" => [
            "Spring and Labour Day", "Праздник Весны и Труда", "Свято Весни і Праці",
            "Fest des Frühlings und der Arbeit", "Fête du Printemps et du Travail",
            "Fiesta de la Primavera y del Trabajo", "Feest van de Lente en de Arbeid",
        ],
        "ru_russia_day" => [
            "Russia Day", "День России", "День Росії", "Tag Russlands",
            "Jour de la Russie", "Día de Rusia", "Dag van Rusland",
        ],
        "ru_unity_day" => [
            "Unity Day", "День народного единства", "День народної єдності",
            "Tag der Einheit des Volkes", "Jour de l’unité nationale",
            "Día de la Unidad Nacional", "Dag van de Nationale Eenheid",
        ],
        "ua_victory_day" => [
            "Victory Day over Nazism", "День победы над нацизмом",
            "День перемоги над нацизмом у Другій світовій війні",
            "Tag des Sieges über den Nationalsozialismus", "Jour de la victoire sur le nazisme",
            "Día de la Victoria sobre el Nazismo", "Dag van de Overwinning op het nazisme",
        ],
        "ua_remembrance_victory_day" => [
            "Day of Remembrance and Victory over Nazism",
            "День памяти и победы над нацизмом",
            "День пам’яті та перемоги над нацизмом",
            "Tag der Erinnerung und des Sieges über den Nationalsozialismus",
            "Jour du souvenir et de la victoire sur le nazisme",
            "Día del Recuerdo y de la Victoria sobre el Nazismo",
            "Dag van Herdenking en Overwinning op het nazisme",
        ],
        "ua_constitution_day" => [
            "Constitution Day", "День Конституции Украины", "День Конституції України",
            "Verfassungstag", "Jour de la Constitution", "Día de la Constitución",
            "Dag van de Grondwet",
        ],
        "ua_statehood_day" => [
            "Statehood Day", "День украинской государственности",
            "День Української Державності", "Tag der ukrainischen Staatlichkeit",
            "Jour de l’État ukrainien", "Día de la Estatalidad Ucraniana",
            "Dag van de Oekraïense Staat",
        ],
        "ua_independence_day" => [
            "Independence Day", "День независимости Украины", "День Незалежності України",
            "Unabhängigkeitstag", "Fête de l’Indépendance", "Día de la Independencia",
            "Onafhankelijkheidsdag",
        ],
        "ua_defenders_day" => [
            "Defenders of Ukraine Day", "День защитников и защитниц Украины",
            "День захисників і захисниць України", "Tag der Verteidiger der Ukraine",
            "Journée des défenseurs de l’Ukraine", "Día de los Defensores de Ucrania",
            "Dag van de Verdedigers van Oekraïne",
        ],
        "kz_nauryz" => [
            "Nauryz", "Наурыз мейрамы", "Науриз", "Nouruz", "Norouz", "Nouruz", "Nowruz",
        ],
        "kz_unity_day" => [
            "Unity Day of the People of Kazakhstan", "Праздник единства народа Казахстана",
            "Свято єдності народу Казахстану", "Tag der Einheit des Volkes Kasachstans",
            "Fête de l’unité du peuple du Kazakhstan",
            "Día de la Unidad del Pueblo de Kazajistán",
            "Dag van de Eenheid van het Volk van Kazachstan",
        ],
        "kz_defender_day" => [
            "Defender of the Fatherland Day", "День защитника Отечества",
            "День захисника Вітчизни", "Tag des Verteidigers des Vaterlandes",
            "Journée du défenseur de la patrie", "Día del Defensor de la Patria",
            "Dag van de Verdediger van het Vaderland",
        ],
        "kz_capital_day" => [
            "Capital City Day", "День столицы", "День столиці", "Tag der Hauptstadt",
            "Jour de la capitale", "Día de la Capital", "Dag van de Hoofdstad",
        ],
        "kz_constitution_day" => [
            "Constitution Day", "День Конституции", "День Конституції", "Verfassungstag",
            "Jour de la Constitution", "Día de la Constitución", "Dag van de Grondwet",
        ],
        "kz_republic_day" => [
            "Republic Day", "День Республики", "День Республіки", "Tag der Republik",
            "Jour de la République", "Día de la República", "Dag van de Republiek",
        ],
        "kz_first_president_day" => [
            "First President’s Day", "День Первого Президента", "День Першого Президента",
            "Tag des Ersten Präsidenten", "Jour du Premier Président",
            "Día del Primer Presidente", "Dag van de Eerste President",
        ],
        "kz_independence_day" => [
            "Independence Day", "День Независимости", "День Незалежності",
            "Unabhängigkeitstag", "Fête de l’Indépendance", "Día de la Independencia",
            "Onafhankelijkheidsdag",
        ],
    }
    plain {
        "new_year_holidays" => [
            "New Year holidays", "Новогодние каникулы", "Новорічні канікули",
            "Neujahrsferien", "Congés du Nouvel An", "Vacaciones de Año Nuevo",
            "Nieuwjaarsvakantie",
        ],
        "epiphany" => [
            "Epiphany", "Богоявление", "Богоявлення", "Heilige Drei Könige",
            "Épiphanie", "Epifanía del Señor", "Driekoningen",
        ],
        "good_friday" => [
            "Good Friday", "Страстная пятница", "Страсна п’ятниця", "Karfreitag",
            "Vendredi saint", "Viernes Santo", "Goede Vrijdag",
        ],
        "easter_sunday" => [
            "Easter Sunday", "Пасха", "Великдень", "Ostersonntag",
            "Pâques", "Domingo de Pascua", "Pasen",
        ],
        "easter_monday" => [
            "Easter Monday", "Пасхальный понедельник", "Великодній понеділок", "Ostermontag",
            "Lundi de Pâques", "Lunes de Pascua", "Paasmaandag",
        ],
        "ascension" => [
            "Ascension Day", "Вознесение Господне", "Вознесіння Господнє",
            "Christi Himmelfahrt", "Ascension", "Ascensión del Señor", "Hemelvaartsdag",
        ],
        "whit_sunday" => [
            "Whit Sunday", "Пятидесятница", "П’ятидесятниця", "Pfingstsonntag",
            "Pentecôte", "Domingo de Pentecostés", "Pinksteren",
        ],
        "whit_monday" => [
            "Whit Monday", "Духов день", "Духів день", "Pfingstmontag",
            "Lundi de Pentecôte", "Lunes de Pentecostés", "Pinkstermaandag",
        ],
        "corpus_christi" => [
            "Corpus Christi", "Праздник Тела и Крови Христовых",
            "Свято Тіла і Крові Христових", "Fronleichnam", "Fête-Dieu",
            "Corpus Christi", "Sacramentsdag",
        ],
        "assumption" => [
            "Assumption Day", "Успение Богородицы", "Успіння Богородиці",
            "Mariä Himmelfahrt", "Assomption", "Asunción de la Virgen",
            "Onze-Lieve-Vrouw-Hemelvaart",
        ],
        "all_saints" => [
            "All Saints’ Day", "День всех святых", "День усіх святих", "Allerheiligen",
            "Toussaint", "Todos los Santos", "Allerheiligen",
        ],
        "immaculate_conception" => [
            "Immaculate Conception", "Непорочное зачатие Девы Марии",
            "Непорочне зачаття Діви Марії", "Mariä Empfängnis",
            "Immaculée Conception", "Inmaculada Concepción", "Onbevlekte Ontvangenis",
        ],
        "christmas_eve" => [
            "Christmas Eve", "Сочельник", "Святвечір", "Heiligabend",
            "Veille de Noël", "Nochebuena", "Kerstavond",
        ],
        "st_stephens_day" => [
            "St Stephen’s Day", "День святого Стефана", "День святого Стефана",
            "Stephanstag", "Saint-Étienne", "San Esteban", "Sint-Stefanusdag",
        ],
        "armistice" => [
            "Armistice Day", "День перемирия", "День перемир’я", "Waffenstillstandstag",
            "Armistice", "Día del Armisticio", "Wapenstilstand",
        ],
        "ve_day" => [
            "Victory in Europe Day", "День победы в Европе", "День перемоги в Європі",
            "Tag des Sieges 1945", "Victoire 1945", "Día de la Victoria de 1945",
            "Dag van de Overwinning 1945",
        ],
        "europe_day" => [
            "Europe Day", "День Европы", "День Європи", "Europatag",
            "Journée de l’Europe", "Día de Europa", "Dag van Europa",
        ],
        "reformation_day" => [
            "Reformation Day", "День Реформации", "День Реформації", "Reformationstag",
            "Fête de la Réformation", "Día de la Reforma", "Hervormingsdag",
        ],
        "be_national_day" => [
            "Belgian National Day", "Национальный праздник Бельгии",
            "Національне свято Бельгії", "Belgischer Nationalfeiertag",
            "Fête nationale belge", "Fiesta Nacional de Bélgica", "Nationale feestdag",
        ],
        "nl_kings_day" => [
            "King’s Day", "День короля", "День короля", "Königstag",
            "Fête du Roi", "Día del Rey", "Koningsdag",
        ],
        "nl_queens_day" => [
            "Queen’s Day", "День королевы", "День королеви", "Königinnentag",
            "Fête de la Reine", "Día de la Reina", "Koninginnedag",
        ],
        "nl_liberation_day" => [
            "Liberation Day", "День освобождения", "День визволення", "Befreiungstag",
            "Fête de la Libération", "Día de la Liberación", "Bevrijdingsdag",
        ],
        "lu_national_day" => [
            "Luxembourg National Day", "Национальный праздник Люксембурга",
            "Національне свято Люксембургу", "Luxemburger Nationalfeiertag",
            "Fête nationale luxembourgeoise", "Fiesta Nacional de Luxemburgo",
            "Luxemburgse nationale feestdag",
        ],
        "de_unity_day" => [
            "German Unity Day", "День германского единства", "День німецької єдності",
            "Tag der Deutschen Einheit", "Jour de l’Unité allemande",
            "Día de la Unidad Alemana", "Dag van de Duitse Eenheid",
        ],
        "at_national_day" => [
            "Austrian National Day", "Национальный праздник Австрии",
            "Національне свято Австрії", "Nationalfeiertag", "Fête nationale autrichienne",
            "Fiesta Nacional de Austria", "Oostenrijkse nationale feestdag",
        ],
        "ch_national_day" => [
            "Swiss National Day", "Национальный праздник Швейцарии",
            "Національне свято Швейцарії", "Bundesfeiertag", "Fête nationale suisse",
            "Fiesta Nacional de Suiza", "Zwitserse nationale feestdag",
        ],
        "fr_national_day" => [
            "Bastille Day", "День взятия Бастилии", "День взяття Бастилії",
            "Französischer Nationalfeiertag", "Fête nationale", "Fiesta Nacional de Francia",
            "Franse nationale feestdag",
        ],
        "es_national_day" => [
            "National Day of Spain", "Национальный праздник Испании",
            "Національне свято Іспанії", "Spanischer Nationalfeiertag",
            "Fête nationale espagnole", "Fiesta Nacional de España",
            "Spaanse nationale feestdag",
        ],
        "es_constitution_day" => [
            "Constitution Day", "День Конституции Испании", "День Конституції Іспанії",
            "Tag der Verfassung", "Jour de la Constitution",
            "Día de la Constitución Española", "Dag van de Grondwet",
        ],
        "it_liberation_day" => [
            "Liberation Day", "День освобождения Италии", "День визволення Італії",
            "Tag der Befreiung", "Fête de la Libération", "Día de la Liberación",
            "Bevrijdingsdag",
        ],
        "it_republic_day" => [
            "Republic Day", "День Республики", "День Республіки", "Tag der Republik",
            "Fête de la République", "Fiesta de la República", "Dag van de Republiek",
        ],
        "it_st_francis_day" => [
            "St Francis of Assisi Day", "День святого Франциска Ассизского",
            "День святого Франциска Ассізького", "Tag des heiligen Franz von Assisi",
            "Saint-François-d’Assise", "San Francisco de Asís",
            "Feest van Franciscus van Assisi",
        ],
        "pt_freedom_day" => [
            "Freedom Day", "День свободы", "День свободи", "Tag der Freiheit",
            "Jour de la Liberté", "Día de la Libertad", "Dag van de Vrijheid",
        ],
        "pt_portugal_day" => [
            "Portugal Day", "День Португалии", "День Португалії", "Tag Portugals",
            "Jour du Portugal", "Día de Portugal", "Dag van Portugal",
        ],
        "pt_republic_day" => [
            "Republic Day", "День провозглашения Республики", "День проголошення Республіки",
            "Tag der Republik", "Proclamation de la République",
            "Proclamación de la República", "Dag van de Republiek",
        ],
        "pt_restoration_day" => [
            "Restoration of Independence", "День восстановления независимости",
            "День відновлення незалежності", "Wiederherstellung der Unabhängigkeit",
            "Restauration de l’indépendance", "Restauración de la Independencia",
            "Herstel van de Onafhankelijkheid",
        ],
        "pl_constitution_day" => [
            "Constitution Day", "День Конституции 3 мая", "День Конституції 3 травня",
            "Tag der Verfassung vom 3. Mai", "Fête de la Constitution du 3 mai",
            "Día de la Constitución del 3 de Mayo", "Dag van de Grondwet van 3 mei",
        ],
        "pl_independence_day" => [
            "Independence Day", "День независимости", "День незалежності",
            "Unabhängigkeitstag", "Fête de l’Indépendance", "Día de la Independencia",
            "Onafhankelijkheidsdag",
        ],
        "ie_st_brigids_day" => [
            "St Brigid’s Day", "День святой Бригитты", "День святої Бригіди",
            "Tag der heiligen Brigida", "Sainte-Brigitte", "Día de Santa Brígida",
            "Sint-Brigidadag",
        ],
        "st_patricks_day" => [
            "St Patrick’s Day", "День святого Патрика", "День святого Патрика",
            "St. Patrick’s Day", "Saint-Patrick", "Día de San Patricio", "Sint-Patricksdag",
        ],
        "ie_may_bank_holiday" => [
            "May Bank Holiday", "Майский банковский выходной",
            "Травневий банківський вихідний", "Bankfeiertag im Mai", "Jour férié de mai",
            "Festivo de mayo", "Bank holiday in mei",
        ],
        "ie_june_bank_holiday" => [
            "June Bank Holiday", "Июньский банковский выходной",
            "Червневий банківський вихідний", "Bankfeiertag im Juni", "Jour férié de juin",
            "Festivo de junio", "Bank holiday in juni",
        ],
        "ie_august_bank_holiday" => [
            "August Bank Holiday", "Августовский банковский выходной",
            "Серпневий банківський вихідний", "Bankfeiertag im August", "Jour férié d’août",
            "Festivo de agosto", "Bank holiday in augustus",
        ],
        "ie_october_bank_holiday" => [
            "October Bank Holiday", "Октябрьский банковский выходной",
            "Жовтневий банківський вихідний", "Bankfeiertag im Oktober",
            "Jour férié d’octobre", "Festivo de octubre", "Bank holiday in oktober",
        ],
        "gb_early_may_bank_holiday" => [
            "Early May Bank Holiday", "Банковский выходной в начале мая",
            "Банківський вихідний на початку травня", "Bankfeiertag Anfang Mai",
            "Jour férié de début mai", "Festivo de principios de mayo", "Bank holiday begin mei",
        ],
        "gb_spring_bank_holiday" => [
            "Spring Bank Holiday", "Весенний банковский выходной",
            "Весняний банківський вихідний", "Frühjahrs-Bankfeiertag",
            "Jour férié de printemps", "Festivo de primavera", "Bank holiday in het voorjaar",
        ],
        "gb_summer_bank_holiday" => [
            "Summer Bank Holiday", "Летний банковский выходной", "Літній банківський вихідний",
            "Sommer-Bankfeiertag", "Jour férié d’été", "Festivo de verano",
            "Bank holiday in de zomer",
        ],
        "gb_queens_jubilee" => [
            "Queen’s Jubilee Bank Holiday", "Юбилей королевы", "Ювілей королеви",
            "Thronjubiläum der Königin", "Jubilé de la reine", "Jubileo de la Reina",
            "Jubileum van de koningin",
        ],
        "gb_royal_wedding" => [
            "Royal Wedding", "Королевская свадьба", "Королівське весілля",
            "Königliche Hochzeit", "Mariage royal", "Boda real", "Koninklijke bruiloft",
        ],
        "gb_state_funeral" => [
            "State Funeral of Queen Elizabeth II", "Похороны королевы Елизаветы II",
            "Похорон королеви Єлизавети II", "Staatsbegräbnis von Königin Elisabeth II.",
            "Funérailles d’État d’Élisabeth II", "Funeral de Estado de Isabel II",
            "Staatsbegrafenis van koningin Elizabeth II",
        ],
        "gb_coronation" => [
            "Coronation of King Charles III", "Коронация Карла III", "Коронація Карла III",
            "Krönung von König Charles III.", "Couronnement du roi Charles III",
            "Coronación del rey Carlos III", "Kroning van koning Charles III",
        ],
        "us_mlk_day" => [
            "Martin Luther King Jr. Day", "День Мартина Лютера Кинга",
            "День Мартіна Лютера Кінга", "Martin Luther King Day",
            "Journée Martin Luther King", "Día de Martin Luther King", "Martin Luther Kingdag",
        ],
        "us_presidents_day" => [
            "Presidents’ Day", "День президентов", "День президентів", "Presidents’ Day",
            "Jour des Présidents", "Día de los Presidentes", "Presidentendag",
        ],
        "us_memorial_day" => [
            "Memorial Day", "День памяти павших", "День пам’яті загиблих", "Memorial Day",
            "Memorial Day", "Día de los Caídos", "Memorial Day",
        ],
        "us_labor_day" => [
            "Labor Day", "День труда", "День праці", "Labor Day",
            "Fête du Travail", "Día del Trabajo", "Dag van de Arbeid",
        ],
        "us_columbus_day" => [
            "Columbus Day", "День Колумба", "День Колумба", "Columbus Day",
            "Jour de Christophe Colomb", "Día de Colón", "Columbusdag",
        ],
        "us_thanksgiving" => [
            "Thanksgiving Day", "День благодарения", "День подяки", "Thanksgiving",
            "Thanksgiving", "Día de Acción de Gracias", "Thanksgiving",
        ],
        "ca_victoria_day" => [
            "Victoria Day", "День Виктории", "День Вікторії", "Victoria Day",
            "Fête de Victoria", "Día de Victoria", "Victoria Day",
        ],
        "ca_labour_day" => [
            "Labour Day", "День труда", "День праці", "Labour Day",
            "Fête du Travail", "Día del Trabajo", "Dag van de Arbeid",
        ],
        "ca_truth_reconciliation" => [
            "National Day for Truth and Reconciliation",
            "Национальный день истины и примирения",
            "Національний день правди і примирення",
            "Nationaler Tag der Wahrheit und Versöhnung",
            "Journée nationale de la vérité et de la réconciliation",
            "Día Nacional de la Verdad y la Reconciliación",
            "Nationale Dag van Waarheid en Verzoening",
        ],
        "ca_thanksgiving" => [
            "Thanksgiving", "День благодарения", "День подяки", "Thanksgiving",
            "Action de grâce", "Día de Acción de Gracias", "Thanksgiving",
        ],
        "ca_remembrance_day" => [
            "Remembrance Day", "День памяти", "День пам’яті", "Remembrance Day",
            "Jour du Souvenir", "Día del Recuerdo", "Remembrance Day",
        ],
        "kurban_ait" => [
            "Kurban Ait", "Курбан айт", "Курбан-айт", "Opferfest",
            "Aïd el-Kébir", "Fiesta del Sacrificio", "Offerfeest",
        ],
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }

    /// (month, day, key) triples of a country's holidays in a year.
    fn mdk(country: &str, year: i32) -> Vec<(u32, u32, &'static str)> {
        holidays(country, year)
            .iter()
            .map(|h| (h.date.month(), h.date.day(), h.key))
            .collect()
    }

    fn has(country: &str, year: i32, m: u32, dd: u32, key: &str) -> bool {
        holidays(country, year)
            .iter()
            .any(|h| h.date == d(year, m, dd) && h.key == key)
    }

    fn get(country: &str, year: i32, key: &str) -> Vec<NaiveDate> {
        holidays(country, year)
            .iter()
            .filter(|h| h.key == key)
            .map(|h| h.date)
            .collect()
    }

    fn day_off(country: &str, year: i32, m: u32, dd: u32) -> Option<bool> {
        holidays(country, year)
            .iter()
            .find(|h| h.date == d(year, m, dd))
            .map(|h| h.day_off)
    }

    #[test]
    fn gregorian_easter() {
        for (y, m, dd) in [
            (1961, 4, 2),
            (2000, 4, 23),
            (2008, 3, 23),
            (2011, 4, 24),
            (2019, 4, 21),
            (2024, 3, 31),
            (2025, 4, 20),
            (2026, 4, 5),
            (2027, 3, 28),
            (2038, 4, 25),
            (2100, 3, 28),
        ] {
            assert_eq!(easter(y), d(y, m, dd), "easter {y}");
        }
    }

    #[test]
    fn orthodox_easter_dates() {
        for (y, m, dd) in [
            (2000, 4, 30),
            (2010, 4, 4),
            (2021, 5, 2),
            (2023, 4, 16),
            (2024, 5, 5),
            (2025, 4, 20),
            (2026, 4, 12),
            (2027, 5, 2),
            (2030, 4, 28),
        ] {
            assert_eq!(orthodox_easter(y), d(y, m, dd), "orthodox easter {y}");
        }
    }

    #[test]
    fn belgium_2026_exact() {
        assert_eq!(
            mdk("BE", 2026),
            vec![
                (1, 1, "new_year"),
                (4, 6, "easter_monday"),
                (5, 1, "labour_day"),
                (5, 14, "ascension"),
                (5, 25, "whit_monday"),
                (7, 21, "be_national_day"),
                (8, 15, "assumption"),
                (11, 1, "all_saints"),
                (11, 11, "armistice"),
                (12, 25, "christmas"),
            ]
        );
        assert!(holidays("BE", 2026).iter().all(|h| h.day_off));
    }

    #[test]
    fn netherlands() {
        assert_eq!(get("NL", 2026, "nl_kings_day"), vec![d(2026, 4, 27)]);
        assert_eq!(get("NL", 2025, "nl_kings_day"), vec![d(2025, 4, 26)]); // 27th = Sunday
        assert_eq!(get("NL", 2014, "nl_kings_day"), vec![d(2014, 4, 26)]);
        assert_eq!(get("NL", 2006, "nl_queens_day"), vec![d(2006, 4, 29)]);
        assert_eq!(day_off("NL", 2026, 4, 3), Some(false)); // Good Friday
        assert_eq!(day_off("NL", 2025, 5, 5), Some(true)); // lustrum year
        assert_eq!(day_off("NL", 2026, 5, 5), Some(false));
        assert!(has("NL", 2026, 5, 24, "whit_sunday"));
        assert!(has("NL", 2026, 12, 26, "boxing_day"));
        assert_eq!(holidays("NL", 2026).len(), 11);
    }

    #[test]
    fn luxembourg() {
        assert!(has("LU", 2026, 5, 9, "europe_day"));
        assert!(!has("LU", 2018, 5, 9, "europe_day"));
        assert!(has("LU", 2026, 6, 23, "lu_national_day"));
        assert_eq!(holidays("LU", 2026).len(), 11);
    }

    #[test]
    fn germany_austria_switzerland() {
        assert_eq!(holidays("DE", 2026).len(), 9);
        assert!(has("DE", 2026, 4, 3, "good_friday"));
        assert!(has("DE", 2026, 10, 3, "de_unity_day"));
        assert!(has("DE", 2017, 10, 31, "reformation_day"));
        assert!(!has("DE", 2018, 10, 31, "reformation_day"));

        assert_eq!(holidays("AT", 2026).len(), 13);
        assert!(has("AT", 2026, 6, 4, "corpus_christi"));
        assert!(has("AT", 2026, 10, 26, "at_national_day"));
        assert!(has("AT", 2026, 12, 8, "immaculate_conception"));

        assert_eq!(
            mdk("CH", 2026),
            vec![
                (1, 1, "new_year"),
                (5, 14, "ascension"),
                (8, 1, "ch_national_day"),
                (12, 25, "christmas"),
            ]
        );
    }

    #[test]
    fn france_spain_italy_portugal() {
        assert_eq!(holidays("FR", 2026).len(), 11);
        assert!(has("FR", 2026, 5, 8, "ve_day"));
        assert!(has("FR", 2026, 7, 14, "fr_national_day"));
        assert!(has("FR", 2026, 5, 25, "whit_monday"));

        assert_eq!(holidays("ES", 2026).len(), 10);
        assert!(has("ES", 2026, 1, 6, "epiphany"));
        assert!(has("ES", 2026, 4, 3, "good_friday"));
        assert!(has("ES", 2026, 10, 12, "es_national_day"));
        assert!(has("ES", 2026, 12, 6, "es_constitution_day"));

        assert_eq!(holidays("IT", 2026).len(), 13);
        assert!(has("IT", 2026, 4, 6, "easter_monday"));
        assert!(has("IT", 2026, 4, 25, "it_liberation_day"));
        assert!(has("IT", 2026, 6, 2, "it_republic_day"));
        assert!(has("IT", 2026, 10, 4, "it_st_francis_day"));
        assert!(!has("IT", 2025, 10, 4, "it_st_francis_day"));

        assert_eq!(holidays("PT", 2026).len(), 13);
        assert!(has("PT", 2026, 6, 4, "corpus_christi"));
        assert!(has("PT", 2026, 6, 10, "pt_portugal_day"));
        assert!(has("PT", 2026, 12, 1, "pt_restoration_day"));
        assert!(!has("PT", 2014, 12, 1, "pt_restoration_day"));
        assert!(!has("PT", 2014, 10, 5, "pt_republic_day"));
        assert_eq!(holidays("PT", 2014).len(), 9);
    }

    #[test]
    fn poland() {
        assert_eq!(holidays("PL", 2026).len(), 14);
        assert!(has("PL", 2026, 5, 3, "pl_constitution_day"));
        assert!(has("PL", 2026, 5, 24, "whit_sunday"));
        assert!(has("PL", 2026, 6, 4, "corpus_christi"));
        assert!(has("PL", 2026, 11, 11, "pl_independence_day"));
        assert!(has("PL", 2026, 12, 24, "christmas_eve"));
        assert!(!has("PL", 2024, 12, 24, "christmas_eve"));
        assert!(!has("PL", 2010, 1, 6, "epiphany"));
    }

    #[test]
    fn ireland() {
        assert_eq!(
            mdk("IE", 2026),
            vec![
                (1, 1, "new_year"),
                (2, 2, "ie_st_brigids_day"),
                (3, 17, "st_patricks_day"),
                (4, 6, "easter_monday"),
                (5, 4, "ie_may_bank_holiday"),
                (6, 1, "ie_june_bank_holiday"),
                (8, 3, "ie_august_bank_holiday"),
                (10, 26, "ie_october_bank_holiday"),
                (12, 25, "christmas"),
                (12, 26, "st_stephens_day"),
            ]
        );
        assert_eq!(get("IE", 2027, "ie_st_brigids_day"), vec![d(2027, 2, 1)]); // Monday
        assert_eq!(get("IE", 2030, "ie_st_brigids_day"), vec![d(2030, 2, 1)]); // Friday
        assert_eq!(get("IE", 2025, "ie_st_brigids_day"), vec![d(2025, 2, 3)]);
        assert!(get("IE", 2022, "ie_st_brigids_day").is_empty());
    }

    #[test]
    fn united_kingdom() {
        // GOV.UK, England and Wales 2026.
        assert_eq!(
            mdk("GB", 2026),
            vec![
                (1, 1, "new_year"),
                (4, 3, "good_friday"),
                (4, 6, "easter_monday"),
                (5, 4, "gb_early_may_bank_holiday"),
                (5, 25, "gb_spring_bank_holiday"),
                (8, 31, "gb_summer_bank_holiday"),
                (12, 25, "christmas"),
                (12, 26, "boxing_day"),
                (12, 28, "boxing_day_observed"),
            ]
        );
        assert_eq!(mdk("UK", 2026), mdk("GB", 2026));
        // 2022: Christmas on Sunday, jubilee, funeral, New Year on Saturday.
        assert!(has("GB", 2022, 1, 3, "new_year_observed"));
        assert!(has("GB", 2022, 6, 2, "gb_spring_bank_holiday"));
        assert!(has("GB", 2022, 6, 3, "gb_queens_jubilee"));
        assert!(has("GB", 2022, 9, 19, "gb_state_funeral"));
        assert!(has("GB", 2022, 12, 27, "christmas_observed"));
        assert!(!has("GB", 2022, 12, 27, "boxing_day_observed"));
        // 2021 and 2027: Christmas on Saturday, Boxing Day on Sunday.
        for y in [2021, 2027] {
            assert!(has("GB", y, 12, 27, "christmas_observed"));
            assert!(has("GB", y, 12, 28, "boxing_day_observed"));
        }
        assert!(has("GB", 2020, 5, 8, "gb_early_may_bank_holiday"));
        assert!(has("GB", 2023, 5, 8, "gb_coronation"));
        assert!(has("GB", 2023, 5, 1, "gb_early_may_bank_holiday"));
    }

    #[test]
    fn united_states() {
        assert_eq!(
            mdk("US", 2026),
            vec![
                (1, 1, "new_year"),
                (1, 19, "us_mlk_day"),
                (2, 16, "us_presidents_day"),
                (5, 25, "us_memorial_day"),
                (6, 19, "us_juneteenth"),
                (7, 3, "us_independence_day_observed"),
                (7, 4, "us_independence_day"),
                (9, 7, "us_labor_day"),
                (10, 12, "us_columbus_day"),
                (11, 11, "us_veterans_day"),
                (11, 26, "us_thanksgiving"),
                (12, 25, "christmas"),
            ]
        );
        // 1 January 2022 was a Saturday: observed on Friday 31 December 2021.
        assert!(has("US", 2021, 12, 31, "new_year_observed"));
        assert!(has("US", 2021, 6, 18, "us_juneteenth_observed"));
        assert!(has("US", 2021, 12, 24, "christmas_observed"));
        assert!(!holidays("US", 2022)
            .iter()
            .any(|h| h.key == "new_year_observed"));
        assert!(has("US", 2022, 12, 26, "christmas_observed"));
        assert!(get("US", 2020, "us_juneteenth").is_empty());
        for y in 1990..=2060 {
            let t = get("US", y, "us_thanksgiving")[0];
            assert_eq!(t.weekday(), Weekday::Thu);
            assert!((22..=28).contains(&t.day()));
        }
        assert_eq!(get("US", 2025, "us_thanksgiving"), vec![d(2025, 11, 27)]);
    }

    #[test]
    fn canada() {
        assert_eq!(
            mdk("CA", 2026),
            vec![
                (1, 1, "new_year"),
                (4, 3, "good_friday"),
                (5, 18, "ca_victoria_day"),
                (7, 1, "ca_canada_day"),
                (9, 7, "ca_labour_day"),
                (9, 30, "ca_truth_reconciliation"),
                (10, 12, "ca_thanksgiving"),
                (11, 11, "ca_remembrance_day"),
                (12, 25, "christmas"),
                (12, 26, "boxing_day"),
            ]
        );
        assert_eq!(get("CA", 2025, "ca_victoria_day"), vec![d(2025, 5, 19)]);
        assert_eq!(get("CA", 2027, "ca_victoria_day"), vec![d(2027, 5, 24)]);
        assert!(has("CA", 2018, 7, 2, "ca_canada_day_observed")); // 1 July = Sunday
        for y in 1990..=2060 {
            let v = get("CA", y, "ca_victoria_day")[0];
            assert_eq!(v.weekday(), Weekday::Mon);
            assert!((18..=24).contains(&v.day()));
        }
    }

    #[test]
    fn russia() {
        let keys = mdk("RU", 2026);
        for dd in 1..=8 {
            assert!(
                keys.iter().any(|&(m, day, _)| m == 1 && day == dd),
                "1 Jan {dd}"
            );
        }
        assert!(has("RU", 2026, 1, 7, "orthodox_christmas"));
        assert!(has("RU", 2026, 2, 23, "ru_defender_day"));
        assert!(has("RU", 2026, 3, 9, "womens_day_observed")); // 8 March = Sunday
        assert!(has("RU", 2026, 5, 11, "victory_day_observed")); // 9 May = Saturday
        assert!(has("RU", 2026, 6, 12, "ru_russia_day"));
        assert!(has("RU", 2026, 11, 4, "ru_unity_day"));
        assert_eq!(keys.len(), 16);
        // 2027 (art. 112): 1 May Sat → 3 May, 9 May Sun → 10 May, 12 June Sat → 14 June.
        assert!(has("RU", 2027, 5, 3, "ru_spring_labour_day_observed"));
        assert!(has("RU", 2027, 5, 10, "victory_day_observed"));
        assert!(has("RU", 2027, 6, 14, "ru_russia_day_observed"));
        // January holidays are never moved automatically.
        assert!(holidays("RU", 2027)
            .iter()
            .all(|h| h.date.month() != 1 || !h.key.ends_with("_observed")));
    }

    #[test]
    fn ukraine() {
        assert_eq!(
            mdk("UA", 2026),
            vec![
                (1, 1, "new_year"),
                (3, 8, "womens_day"),
                (4, 12, "orthodox_easter"),
                (5, 1, "labour_day"),
                (5, 8, "ua_remembrance_victory_day"),
                (5, 31, "orthodox_trinity"),
                (6, 28, "ua_constitution_day"),
                (7, 15, "ua_statehood_day"),
                (8, 24, "ua_independence_day"),
                (10, 1, "ua_defenders_day"),
                (12, 25, "christmas"),
            ]
        );
        // Martial law: listed, but working days.
        assert!(holidays("UA", 2026).iter().all(|h| !h.day_off));
        // 2022: before martial law still days off (and moved).
        assert!(has("UA", 2022, 1, 3, "new_year_observed"));
        assert_eq!(day_off("UA", 2022, 1, 7), Some(true));
        assert_eq!(day_off("UA", 2022, 3, 8), Some(true));
        assert_eq!(day_off("UA", 2022, 4, 24), Some(false));
        // 2021: 1 May Sat + Easter 2 May Sun → 3 and 4 May off.
        assert!(has("UA", 2021, 5, 3, "labour_day_observed"));
        assert!(has("UA", 2021, 5, 4, "orthodox_easter_observed"));
        assert!(has("UA", 2021, 6, 21, "orthodox_trinity_observed"));
        assert!(has("UA", 2021, 12, 27, "christmas_observed"));
        // Date changes.
        assert!(has("UA", 2023, 1, 7, "orthodox_christmas"));
        assert!(get("UA", 2024, "orthodox_christmas").is_empty());
        assert!(has("UA", 2023, 5, 9, "ua_victory_day"));
        assert!(has("UA", 2023, 7, 28, "ua_statehood_day"));
        assert!(has("UA", 2023, 10, 1, "ua_defenders_day"));
        assert!(has("UA", 2022, 10, 14, "ua_defenders_day"));
        assert!(has("UA", 2017, 5, 2, "labour_day"));
        assert!(!has("UA", 2018, 5, 2, "labour_day"));
    }

    #[test]
    fn kazakhstan() {
        assert_eq!(
            mdk("KZ", 2026),
            vec![
                (1, 1, "new_year"),
                (1, 2, "new_year"),
                (1, 7, "orthodox_christmas"),
                (3, 8, "womens_day"),
                (3, 9, "womens_day_observed"),
                (3, 21, "kz_nauryz"),
                (3, 22, "kz_nauryz"),
                (3, 23, "kz_nauryz"),
                (3, 24, "kz_nauryz_observed"),
                (3, 25, "kz_nauryz_observed"),
                (5, 1, "kz_unity_day"),
                (5, 7, "kz_defender_day"),
                (5, 9, "victory_day"),
                (5, 11, "victory_day_observed"),
                (5, 27, "kurban_ait"),
                (7, 6, "kz_capital_day"),
                (10, 25, "kz_republic_day"),
                (10, 26, "kz_republic_day_observed"),
                (12, 16, "kz_independence_day"),
            ]
        );
        assert!(has("KZ", 2027, 3, 15, "kz_constitution_day"));
        assert!(has("KZ", 2025, 8, 30, "kz_constitution_day"));
        assert!(has("KZ", 2025, 9, 1, "kz_constitution_day_observed"));
        // Kurban Ait on Sunday 16 May 2027 is not moved.
        assert!(has("KZ", 2027, 5, 16, "kurban_ait"));
        assert!(!holidays("KZ", 2027)
            .iter()
            .any(|h| h.key == "kurban_ait_observed"));
        assert!(has("KZ", 2021, 12, 17, "kz_independence_day"));
        assert!(has("KZ", 2021, 12, 1, "kz_first_president_day"));
        assert!(!has("KZ", 2022, 12, 1, "kz_first_president_day"));
    }

    #[test]
    fn sorted_unique_and_named_everywhere() {
        let langs = ["en", "ru", "uk", "de", "fr", "es", "nl"];
        for &c in COUNTRIES {
            for y in MIN_YEAR..=MAX_YEAR {
                let hs = holidays(c, y);
                assert!(!hs.is_empty(), "{c} {y}");
                for w in hs.windows(2) {
                    assert!(w[0].date <= w[1].date, "{c} {y} not sorted");
                    assert!(
                        !(w[0].date == w[1].date && w[0].key == w[1].key),
                        "{c} {y} duplicate {:?}",
                        w[0]
                    );
                }
                for h in &hs {
                    assert_eq!(h.date.year(), y);
                    for l in langs {
                        assert!(!name(h.key, l).is_empty(), "{c} {y} {} {l}", h.key);
                    }
                }
            }
        }
    }

    #[test]
    fn substitutes_are_free_weekdays() {
        for &c in COUNTRIES {
            for y in 1990..=2060 {
                let hs = holidays(c, y);
                for h in hs.iter().filter(|h| h.key.ends_with("_observed")) {
                    assert!(h.day_off);
                    assert!(!is_weekend(h.date), "{c} {y} {:?}", h);
                    let base = h.key.trim_end_matches("_observed");
                    assert!(base_names(base).is_some());
                    let clash = hs
                        .iter()
                        .any(|o| o.date == h.date && o.key != h.key && o.day_off);
                    assert!(!clash, "{c} {y} {:?} clashes", h);
                }
            }
        }
    }

    #[test]
    fn every_key_has_all_names() {
        assert!(ALL_KEYS.len() > 80);
        for (i, k) in ALL_KEYS.iter().enumerate() {
            assert!(!ALL_KEYS[..i].contains(k), "duplicate key {k}");
            assert!(
                k.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{k}"
            );
            let names = base_names(k).unwrap();
            for (j, n) in names.iter().enumerate() {
                assert!(!n.trim().is_empty(), "{k} lang #{j}");
            }
            if let Some(obs) = observed_key(k) {
                let names = observed_names(k).unwrap();
                assert!(names.iter().all(|n| n.len() > 3));
                assert_eq!(name(obs, "de"), names[3]);
            }
        }
    }

    #[test]
    fn names_and_fallbacks() {
        assert_eq!(name("christmas", "en"), "Christmas Day");
        assert_eq!(name("christmas", "nl"), "Kerstmis");
        assert_eq!(name("christmas", "it"), "Christmas Day");
        assert_eq!(name("christmas", "de-AT"), "Weihnachten");
        assert_eq!(name("orthodox_easter", "uk"), "Великдень");
        assert_eq!(name("orthodox_easter", "ua"), "Великдень");
        assert_eq!(name("orthodox_christmas", "ru"), "Рождество Христово");
        assert_eq!(
            name("christmas_observed", "de"),
            "Weihnachten (Ersatzfeiertag)"
        );
        assert_eq!(
            name("boxing_day_observed", "en"),
            "Boxing Day (substitute day)"
        );
        assert_eq!(
            name("victory_day_observed", "ru"),
            "День Победы (перенос выходного)"
        );
        assert_eq!(name("be_national_day", "fr"), "Fête nationale belge");
        assert_eq!(name("no_such_holiday", "en"), "");
        assert_eq!(name("easter_monday_observed", "en"), "");
    }

    #[test]
    fn country_names() {
        for &c in COUNTRIES {
            for l in ["en", "ru", "uk", "de", "fr", "es", "nl"] {
                assert!(!country_name(c, l).is_empty(), "{c} {l}");
            }
        }
        assert_eq!(country_name("BE", "ru"), "Бельгия");
        assert_eq!(country_name("be", "nl"), "België");
        assert_eq!(country_name("UA", "uk"), "Україна");
        assert_eq!(country_name("GB", "xx"), "United Kingdom");
        assert_eq!(country_name("JP", "en"), "");
    }

    #[test]
    fn locales() {
        let cases: &[(&str, Option<&str>)] = &[
            ("ru-BE", Some("BE")),
            ("ru_BE", Some("BE")),
            ("en_US@rg=bezzzz", Some("BE")),
            ("en_US@calendar=gregorian;rg=nlzzzz", Some("NL")),
            ("en-US-u-rg-bezzzz", Some("BE")),
            ("en-US-u-ca-gregory-rg-dezzzz", Some("DE")),
            ("en_US@rg=jpzzzz", None),
            ("de-DE", Some("DE")),
            ("de-AT", Some("AT")),
            ("fr", None),
            ("fr-CA", Some("CA")),
            ("en_GB.UTF-8", Some("GB")),
            ("en-UK", Some("GB")),
            ("uk-UA", Some("UA")),
            ("kk-KZ", Some("KZ")),
            ("zh-Hant-TW", None),
            ("sr-Latn-RS", None),
            ("nl-Latn-NL", Some("NL")),
            ("es-419", None),
            ("en-US-x-be", Some("US")),
            ("en-us", Some("US")),
            ("", None),
            ("C", None),
            // Windows' bare "Country or region" code, read as a locale (holiday_cal.rs).
            ("und-BE", Some("BE")),
        ];
        for &(tag, want) in cases {
            assert_eq!(country_from_locale(tag), want, "{tag}");
        }
    }

    #[test]
    fn unknown_input() {
        assert!(holidays("XX", 2026).is_empty());
        assert!(holidays("", 2026).is_empty());
        assert!(holidays("BE", 1800).is_empty());
        assert!(holidays("BE", 3000).is_empty());
        assert_eq!(holidays("be", 2026), holidays("BE", 2026));
        assert!(!holidays("US", MAX_YEAR).is_empty());
    }
}
