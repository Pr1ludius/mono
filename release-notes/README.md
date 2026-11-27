# Release notes

One file per version, named after it: `release-notes/0.2.0.json` for Mono 0.2.0. Optional —
without one, nothing changes except that no "What's new" card is shown.

```json
{
  "en": "- The week view opens faster\n- Undo after deleting a calendar\n- Small fixes",
  "ru": "- Неделя открывается быстрее\n- Удалённый календарь можно вернуть\n- Мелкие исправления",
  "uk": "- Тиждень відкривається швидше\n- Видалений календар можна повернути\n- Дрібні виправлення",
  "de": "…",
  "fr": "…",
  "es": "…",
  "nl": "…"
}
```

- Keys are language codes: `en`, `ru`, `uk`, `de`, `fr`, `es`, `nl`. Mono shows the user's
  language, else English, so `en` should always be there.
- Each value is one piece of text. A line that starts with `- ` (or `* `, `• `) is shown as a
  bullet point; other lines as plain sentences. Three to five short lines read best.
- At most 64 KB.

Where the file goes:

- **The update manifest.** The Release workflow (`.github/workflows/release.yml`) passes it to
  `mono-update publish --notes`, so Settings → About shows the notes as soon as an update is
  downloaded, and the desktop app keeps them for the new version's first start.
- **The app itself.** `build.rs` builds the file of the version being built into the app (the
  web app and both desktop apps). After an update — through the updater, a new download, or a
  new build of the website — the first start of the new version shows a "What's new" card once;
  Settings → About → "What's new" shows it again. The web app also needs a new version number in
  `Cargo.toml` for this: a new build of the same version shows nothing.

Write the file before tagging the release (`docs/RELEASING.md`, "Each update"), and check
it with a JSON validator: a broken file makes the release tool stop.
