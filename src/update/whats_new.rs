//! Round 19 — "What's new": the first time a newer version of Mono starts, a card says it was
//! updated and what changed, once. Settings → About can show it again.
//!
//! Where the notes come from, first found wins:
//! * Desktop: the downloaded update's own notes (all languages), saved to the data folder just
//!   before "Restart to update" swaps the new version in (`save_downloaded`) — the old version
//!   knows them, the new one reads them.
//! * Both apps: `release-notes/<version>.json` from the repository, built into this version by
//!   build.rs when it exists (the same file the release workflow puts in the update manifest).
//!   This is how the web app knows its notes, and the desktop app after a manual install.
//!
//! No notes: the desktop app says "Mono was updated to X" in a toast; the web app says nothing
//! (its own "Mono was updated" toast came before the reload).
//!
//! "Updated" means: another, older version ran here before (desktop: last-version.txt in the
//! data folder; web: `localStorage["mono.last-version"]`). A first run, or an older version
//! started after a newer one, shows nothing. The card is due until it is shown
//! (`mono.whats-new-due` / whats-new-due.txt), so a Mono that starts hidden in the menu bar
//! shows it the first time its window is seen.

use std::collections::BTreeMap;

use super::VERSION;

/// The notes built into this version (`release-notes/<VERSION>.json`, or empty).
const BUILT_IN: &str = include_str!(concat!(env!("OUT_DIR"), "/release-notes.json"));

/// Side files (platform::save_side): the downloaded update's notes, the version whose card is
/// still to be shown, and (web) the version that last ran.
const SAVED: &str = "whats-new";
const DUE: &str = "whats-new-due";
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const LAST: &str = "last-version";

/// A notes file is small; anything bigger is not a notes file.
const MAX_BYTES: usize = 64 * 1024;

/// Release notes by language code ("en", "ru", …).
pub type Notes = BTreeMap<String, String>;

/// `{"en": "…", "ru": "…"}`, read leniently: anything that isn't text (or is empty) is left out.
pub fn parse_notes(json: &str) -> Notes {
    if json.len() > MAX_BYTES {
        return Notes::new();
    }
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(json) else { return Notes::new() };
    map.into_iter().filter_map(|(k, v)| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| (k, s.to_string()))).collect()
}

/// The notes in `lang`, else English, else none.
pub fn notes_in<'a>(notes: &'a Notes, lang: &str) -> Option<&'a str> {
    notes.get(lang).or_else(|| notes.get("en")).map(String::as_str)
}

/// What the card shows, one entry per line: bullets ("- ", "* ", "• ") lose their mark and
/// count as list items (`true`); other lines are plain sentences.
pub fn lines(text: &str) -> Vec<(bool, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| match l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).or_else(|| l.strip_prefix("• ")) {
            Some(rest) => (true, rest.trim().to_string()),
            None => (false, l.to_string()),
        })
        .collect()
}

/// "0.2.0-beta.1" → [0, 2, 0]: the numbers only.
fn numbers(v: &str) -> Vec<u64> {
    v.split(['-', '+']).next().unwrap_or("").split('.').map(|n| n.trim().parse().unwrap_or(0)).collect()
}

/// Did Mono just go from `prev` (the version that ran here last, if any) to `now`? Not on a
/// first run, not for the same version, not when an older version was started afterwards.
pub fn updated(prev: Option<&str>, now: &str) -> bool {
    let Some(prev) = prev.map(str::trim).filter(|p| !p.is_empty()) else { return false };
    prev != now && numbers(now) >= numbers(prev)
}

/// The downloaded update's notes, as saved for the new version.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Saved {
    version: String,
    #[serde(default)]
    notes: Notes,
}

/// Where the small state lives: `platform`'s side files in the app, a map in the tests (which
/// must never write into the real data folder).
trait Side {
    fn load(&self, name: &str) -> Option<String>;
    fn save(&self, name: &str, value: &str);
    fn remove(&self, name: &str);
}

struct Platform;

impl Side for Platform {
    fn load(&self, name: &str) -> Option<String> {
        crate::platform::load_side(name)
    }
    fn save(&self, name: &str, value: &str) {
        crate::platform::save_side(name, value);
    }
    fn remove(&self, name: &str) {
        crate::platform::remove_side(name);
    }
}

/// Desktop, right before "Restart to update": keep `version`'s notes for when it starts.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn save_downloaded(version: &str, notes: &Notes) {
    save_downloaded_in(&Platform, version, notes);
}

fn save_downloaded_in(side: &dyn Side, version: &str, notes: &Notes) {
    let s = Saved { version: version.to_string(), notes: notes.clone() };
    if let Ok(json) = serde_json::to_string(&s) {
        side.save(SAVED, &json);
    }
}

/// The notes for the running version: the downloaded ones if they are this version's, else
/// the built-in ones. None when there are none (in any language).
pub fn current() -> Option<Notes> {
    current_in(&Platform, BUILT_IN)
}

fn current_in(side: &dyn Side, built_in: &str) -> Option<Notes> {
    let saved = side
        .load(SAVED)
        .filter(|s| s.len() <= MAX_BYTES)
        .and_then(|s| serde_json::from_str::<Saved>(&s).ok())
        .filter(|s| s.version == VERSION)
        .map(|s| s.notes.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect::<Notes>())
        .filter(|n| !n.is_empty());
    saved.or_else(|| Some(parse_notes(built_in)).filter(|n| !n.is_empty()))
}

/// At start, with the version that ran here before: remember that the card is due.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn started(prev: Option<&str>) {
    started_in(&Platform, prev);
}

fn started_in(side: &dyn Side, prev: Option<&str>) {
    if updated(prev, VERSION) {
        side.save(DUE, VERSION);
    }
}

/// Web, at start: the version that ran in this browser before, then this one.
#[cfg(target_arch = "wasm32")]
pub fn web_started() {
    let prev = crate::platform::load_side(LAST);
    if prev.as_deref() != Some(VERSION) {
        crate::platform::save_side(LAST, VERSION);
    }
    started(prev.as_deref());
}

/// Is this version's card still to be shown?
pub fn due() -> bool {
    due_in(&Platform)
}

fn due_in(side: &dyn Side) -> bool {
    side.load(DUE).is_some_and(|v| v.trim() == VERSION)
}

/// The card was shown (or there was nothing to show): never again for this version.
pub fn shown() {
    Platform.remove(DUE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updated_only_from_an_older_version() {
        assert!(!updated(None, "0.2.0"), "a first run");
        assert!(!updated(Some(""), "0.2.0"));
        assert!(!updated(Some("0.2.0"), "0.2.0"), "the same version again");
        assert!(updated(Some("0.1.0"), "0.2.0"));
        assert!(updated(Some("0.9.3"), "0.10.0"), "numbers, not letters");
        assert!(updated(Some("0.2.0-beta.1"), "0.2.0"), "a beta, then the release");
        assert!(!updated(Some("0.3.0"), "0.2.0"), "an older copy started after a newer one");
        assert!(updated(Some(" 0.1.0\n"), "0.2.0"), "the file's own spaces");
    }

    #[test]
    fn notes_are_read_leniently_and_fall_back_to_english() {
        let n = parse_notes(r#"{"en": "- Faster\n- Calmer", "ru": "  ", "de": 3, "uk": "Швидше"}"#);
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(notes_in(&n, "uk"), Some("Швидше"));
        assert_eq!(notes_in(&n, "ru"), Some("- Faster\n- Calmer"), "empty Russian → English");
        assert_eq!(notes_in(&n, "fr"), Some("- Faster\n- Calmer"));
        assert!(parse_notes("").is_empty());
        assert!(parse_notes("[1, 2]").is_empty());
        assert!(parse_notes("not json").is_empty());
        assert!(notes_in(&parse_notes(r#"{"ru": "Только по-русски"}"#), "de").is_none());
    }

    #[test]
    fn bullets_and_sentences() {
        let l = lines("Mono is calmer now.\n\n- Faster week view\n* Undo for deletes\n•  A new look \n");
        assert_eq!(
            l,
            vec![(false, "Mono is calmer now.".into()), (true, "Faster week view".into()), (true, "Undo for deletes".into()), (true, "A new look".into())]
        );
        assert_eq!(lines("-not a bullet"), vec![(false, "-not a bullet".into())]);
    }

    /// Side files in memory.
    #[derive(Default)]
    struct Mem(std::cell::RefCell<BTreeMap<String, String>>);

    impl Side for Mem {
        fn load(&self, name: &str) -> Option<String> {
            self.0.borrow().get(name).cloned()
        }
        fn save(&self, name: &str, value: &str) {
            self.0.borrow_mut().insert(name.into(), value.into());
        }
        fn remove(&self, name: &str) {
            self.0.borrow_mut().remove(name);
        }
    }

    /// The whole once-only flow.
    #[test]
    fn the_card_is_due_once_after_an_update() {
        let side = Mem::default();
        // A first run: nothing.
        started_in(&side, None);
        assert!(!due_in(&side));
        // The same version again: nothing.
        started_in(&side, Some(VERSION));
        assert!(!due_in(&side));
        // From an older version: due until shown, then never again.
        started_in(&side, Some("0.0.1"));
        assert!(due_in(&side));
        assert!(due_in(&side), "still due (the window was hidden)");
        side.remove(DUE);
        assert!(!due_in(&side));
        // Due for another version (left over): not this one's.
        side.save(DUE, "999.0.0");
        assert!(!due_in(&side));
    }

    #[test]
    fn downloaded_notes_count_only_for_their_own_version() {
        let side = Mem::default();
        let built_in = r#"{"en": "Built in"}"#;
        assert_eq!(current_in(&side, ""), None, "no notes at all: nothing to show");
        assert_eq!(current_in(&side, built_in).as_ref().and_then(|n| notes_in(n, "en")), Some("Built in"));
        let mut n = Notes::new();
        n.insert("en".into(), "- Faster".into());
        n.insert("ru".into(), "- Быстрее".into());
        save_downloaded_in(&side, "999.0.0", &n);
        assert_eq!(current_in(&side, "").as_ref(), None, "another version's notes");
        save_downloaded_in(&side, VERSION, &n);
        assert_eq!(current_in(&side, built_in).as_ref().and_then(|c| notes_in(c, "ru")), Some("- Быстрее"), "downloaded first");
        save_downloaded_in(&side, VERSION, &Notes::new());
        assert_eq!(current_in(&side, built_in).as_ref().and_then(|c| notes_in(c, "ru")), Some("Built in"), "empty: the built-in ones");
        side.save(SAVED, "{broken");
        assert_eq!(current_in(&side, ""), None);
    }
}
