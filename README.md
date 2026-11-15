# Mono

A calm, monochrome calendar and to-do app written in **Rust** ([Dioxus 0.7](https://dioxuslabs.com)).
Black & white, liquid-glass panels, spring animations. English and Russian.

## Run in the browser

```bash
./build.sh            # debug build → dist/
python3 serve.py      # http://localhost:8080
```

`./build.sh release` makes a small optimized build.

## Run as a macOS app

```bash
./build-desktop.sh    # builds Mono.app in dist-desktop/
open dist-desktop/Mono.app
```

## Features

- **Views**: Day (with agenda panel), Week, Month, Year (density heat-map).
- **Drag & drop**: drag on the grid to create, drag events to move, drag the bottom edge to resize,
  drag events between days in Month view.
- **Tasks**: sidebar to-do list grouped by Overdue / Today / Upcoming / Someday.
  Drag a task onto the calendar to time-block it; tick it off from the calendar or the list.
- **Quick add (⌘K)**: natural language in English and Russian —
  `Lunch with Alex tomorrow 1pm`, `завтра в 15 созвон 1ч #работа`, `every monday 9 standup`,
  `task buy milk fri`. Also searches events and runs commands.
- **Repeating events**: daily, weekdays, weekly, every 2 weeks, monthly, yearly, with an end date.
  Moving or deleting one occurrence asks *this event* or *all events*.
- **Monochrome categories**: Work (solid), Personal (grey), Focus (bar), Health (outline),
  Social (striped), Other (dashed). Names are editable.
- **Undo / redo** for everything (⌘Z / ⇧⌘Z) plus an undo button in every toast.
- **Import / export .ics** (Google Calendar, Apple Calendar), JSON backup & restore.
- **Themes**: Dark (pure black), Light, System. 24h / 12h, week starts Monday / Sunday.
- Data is stored locally (browser `localStorage`; the desktop app uses
  `~/Library/Application Support/Mono/data.json`).

## Keyboard

| Key | Action |
| --- | --- |
| ⌘K, N, / | Quick add & search |
| D W M Y (1–4) | Day / Week / Month / Year |
| ← → (J K) | Previous / next |
| T | Today |
| S, ⌘\ | Toggle sidebar |
| ⌫ | Delete selected event |
| ⌘Z, ⇧⌘Z | Undo / redo |
| ⌘, | Settings |
| ? | Shortcuts |
| Esc | Close |

## Code map

| File | What |
| --- | --- |
| `src/model.rs` | Persisted data: events, tasks, settings |
| `src/cal.rs` | Recurrence expansion, overlap layout, month grids |
| `src/parse.rs` | Natural-language quick-add parser (EN + RU) |
| `src/ics.rs` | iCalendar import / export |
| `src/state.rs` | Signals, undo/redo, navigation, drag & drop |
| `src/ui/` | Components: toolbar, sidebar, time grid, month, year, inspector, palette, settings |
| `assets/style.css` | The whole look: tokens, glass, categories, animations |

Tests: `cargo test --no-default-features --features desktop` (native) runs the calendar, parser and ICS tests.
