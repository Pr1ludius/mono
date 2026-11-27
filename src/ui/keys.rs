//! Keyboard hints in the platform's own words: "⌘K" and "⇧⌘ Z" on a Mac, "Ctrl+K" and
//! "Ctrl+Shift+Z" on Windows, Linux and Android. Hints are written the Mac way (in the UI
//! and in the translations) and turned into PC wording where needed.

use std::borrow::Cow;

/// `s` with its key hints as this platform names them.
pub fn keys(s: &str) -> Cow<'_, str> {
    if crate::platform::is_mac() || !s.contains(['⌘', '⇧', '⌥', '⌃', '⌫']) {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(pc_keys(s))
    }
}

/// "⇧⌘ Z" → "Ctrl+Shift+Z", "⌘K" → "Ctrl+K", "⌫" → "Del"; other text stays as it is.
fn pc_keys(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if !matches!(c, '⌘' | '⇧' | '⌥' | '⌃') {
            if c == '⌫' {
                out.push_str("Del");
            } else {
                out.push(c);
            }
            continue;
        }
        // A run of modifier glyphs, written in the Windows order: Ctrl, Alt, Shift.
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        let mut m = Some(c);
        while let Some(g) = m {
            match g {
                '⌘' | '⌃' => ctrl = true,
                '⌥' => alt = true,
                _ => shift = true,
            }
            m = chars.next_if(|n| matches!(n, '⌘' | '⇧' | '⌥' | '⌃'));
        }
        for (on, name) in [(ctrl, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+")] {
            if on {
                out.push_str(name);
            }
        }
        // "⌘ K" (spaced for a keycap look) → "Ctrl+K".
        if chars.peek() == Some(&' ') {
            chars.next();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::pc_keys;

    #[test]
    fn mac_hints_in_pc_words() {
        assert_eq!(pc_keys("⌘K"), "Ctrl+K");
        assert_eq!(pc_keys("⌘ K"), "Ctrl+K");
        assert_eq!(pc_keys("⌘,"), "Ctrl+,");
        assert_eq!(pc_keys("⌘ Z"), "Ctrl+Z");
        assert_eq!(pc_keys("⇧⌘ Z"), "Ctrl+Shift+Z");
        assert_eq!(pc_keys("⌥⌘\\"), "Ctrl+Alt+\\");
        assert_eq!(pc_keys("⌫"), "Del");
        assert_eq!(pc_keys("Press ⌘K and type “lunch”"), "Press Ctrl+K and type “lunch”");
        assert_eq!(pc_keys("Mono (⌘K) — or"), "Mono (Ctrl+K) — or");
        assert_eq!(pc_keys("Нажмите ⌘K и напишите"), "Нажмите Ctrl+K и напишите");
        assert_eq!(pc_keys("D  X  W"), "D  X  W");
    }
}
