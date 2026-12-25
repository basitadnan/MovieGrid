# MovieGrid

A local movie library for Windows. Scans a folder, pulls posters/metadata from TMDb,
plays everything in-app, falls back to mpv for formats WebView2 can't decode.

A local, single-machine take on Jellyfin: no server, no accounts, no streaming setup —
point it at a folder and it just plays what's on your disk.

## Run

```
cd src-tauri
cargo run
```

Release build (no console, standalone exe):

```
cd src-tauri
cargo build --release
```

Exe: `src-tauri\target\release\moviegrid.exe`

## First run

Defaults to `Y:\Movies`. Change it in **⚙ Settings** (folder, mpv path, TMDb key).

Config lives at `%APPDATA%\MovieGrid\config.json`.
Poster/metadata cache lives at `%APPDATA%\MovieGrid\cache\`.

## Features

- Recursive folder scan, `Title (Year)` parsing from folder or file name
- **Series support**: `SxxExx` episodes group under one show card, episode list in the detail page
- TMDb posters, backdrops, plot, rating, genres (cached on disk)
- Built-in player: play/pause, seek, volume, resume, keyboard
  (`Space`, `←/→`, `Esc`), auto fullscreen (no title bar)
- **mpv fallback** for MKV/HEVC/unsupported codecs (`mpv` button on the detail page)
- Watchlist stored in localStorage
- Live search (`/` to focus)

## Limits

- The built-in player uses WebView2: H.264/AAC MP4 plays, MKV/HEVC often doesn't.
  Use the `mpv` button for those.
- Subtitles: mpv picks up a matching `.srt` automatically; the built-in player does not.
- Filenames that don't contain a year may match the wrong TMDb entry.

## Later: series page (designed, not built)

Replaces the episode buttons in the detail modal with a full-screen show page.

- `<section id="series-page">` with backdrop hero (title, chips, rating, year, plot),
  season pill tabs, and an episode list of cards (16:9 still + `SxxExx` + title + 2-line overview).
- Seasons derived from the local episodes: `[...new Set(eps.map(e => e.season))].sort()`.
- Episode stills/titles from TMDb `/tv/{id}/season/{n}`, cached per season in
  `%APPDATA%\MovieGrid\cache\` (key `season:{tmdb_id}:{season}`).
- Rust: `tmdb::season(tmdb_id, season, api_key) -> Vec<EpisodeInfo>` + a `fetch_season`
  Tauri command; frontend calls it lazily per tab and matches by `episode_number`.
- Routing: series cards/hero open `openSeries()`, movies keep the modal; `Esc` closes the page.
- Verified working (Blue Lock, S1/S2) before being reverted; code is recoverable from the
  session history if needed.
