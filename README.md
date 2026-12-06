# GooseOb's Music Player

![Screenshot](./docs/plr_screen.png)

A YouTube/SoundCloud/Bandcamp/Audius search music player with local playback, downloads, and OS media controls, built with [iced](https://iced.rs).

## Features

- **Search** — YouTube Music (Songs / Videos / Artists / Albums / Playlists) via the InnerTube API with yt-dlp fallback, plus SoundCloud, Bandcamp, Audius, Last.fm, and MusicBrainz search. Drill
  into artists, albums, and playlists.
- **Custom providers** — Add your own Subsonic-compatible server (Navidrome, Airsonic, Gonic) or Jellyfin server in Settings, test the connection, and use it for search, playback, downloads, radio, browsing, and artist pages.
- **Streaming & caching** — Stream audio via yt-dlp (YouTube/SoundCloud) or direct HTTP (Bandcamp, Audius), with fully native decoding, cached to disk for instant replay.
- **Downloads** — Download tracks to MP3 via yt-dlp, with a Downloads view and on-row indicators.
- **Local music & playlists** — Add local files (MP3, FLAC, WAV, OGG, M4A, AAC, OPUS, WMA) and create, rename, delete, and organize playlists.
- **Library** — Save albums, artists, and playlists; browse them from the sidebar.
- **Artist pages** — Header with stats plus Most popular, Albums, Playlists, and Fans-also-like sections, each with its own provider picker.
- **Radio** — Song radio and artist radio from search results.
- **Queue** — Queue panel with Up Next and Recently Played tabs, plus a shuffle button that randomizes the upcoming tracks.
- **Trashbin** — Trash tracks from the context menu; trashed tracks are skipped at track-change time, marked with an icon, and listed in the sidebar Trashbin view.
- **Split panes** — Split the main view.
- **Drag & drop** — Drag tracks between views, into the queue, onto playlists (reorder or turn a card into a local playlist), and into the
  Library.
- **Lyrics** — Free lyrics with synced lines that seek on click if available, plus Genius with per-line annotations and NetEase Cloud Music for CJK catalogs (Chinese translation and romanization in the language picker row); cached per track. Add your own named custom lyrics per track (plain or `[mm:ss.xx]`-synced) — they appear as tabs next to the providers, editable and deletable from the lyrics view. Attach multi-line notes to any custom line with `#` comment lines. **Translate with AI** — translate the active lyrics (with learner notes) via any OpenAI-compatible server or local Ollama; the API key, server URL, and model live in Settings, and the result opens in the lyrics editor for review.
- **Media controls** — OS media keys / MPRIS (Linux) / SMTC (Windows) / Now Playing (macOS) via souvlaki.
- **More** — Search history, volume normalization, navigation history, session restore, right-click context menus (tracks, and artist/album/playlist cards for open / open in browser / save as playlist), dark/light theme.

## Installation

### Quick install (Linux / macOS)

```sh
curl -fsSL https://raw.githubusercontent.com/GooseOb/music_plr/master/scripts/install.sh | bash
```

Detects your platform, downloads the latest release, and installs everything. On Linux it also sets up the desktop entry and icon.

### Windows

Download the [latest release](https://github.com/GooseOb/music_plr/releases/latest/download/goosemusic-x86_64-pc-windows-msvc.zip) and extract to a folder. Run `goosemusic.exe`.

### Manual install

Download from [GitHub releases](https://github.com/GooseOb/music_plr/releases) or compile from source:

```sh
cargo install goosemusic
```

#### Linux desktop integration

The release tarball includes a `.desktop` file and icon. After extracting:

```sh
cp goosemusic ~/.local/bin/
cp goosemusic.desktop ~/.local/share/applications/
cp icons/logo.svg ~/.local/share/icons/goosemusic.svg
```

#### macOS

Extract the `.app.tar.gz` and drag `Goosemusic.app` to your Applications folder. On first open, right-click → Open if macOS blocks it (unsigned app).

## Supported languages

English (`en`), Polski (`pl`), Español (`es`), Português (Brasil) (`pt_br`), 简体中文 (`zh_cn`), العربية (`ar`), Беларуская (`be`), Français (`fr`), Deutsch (`de`), 日本語 (`ja`), Русский (`ru`), हिन्दी (`hi`), Українська (`uk`), Svenska (`sv`).

Pick a language from the in-app **Settings** view. To add one, copy `src/i18n/en.rs` to a new module, translate the strings, and append one entry to the `languages!` macro in `src/i18n/mod.rs` — the `Language` enum and picker are generated from that list.

## Development

**Prerequisites**

- **Rust** (stable, edition 2021)
- **yt-dlp** — YouTube audio streaming, downloads, and search pagination
- **D-Bus** session bus (Linux) — for MPRIS
- Network access — streaming/downloading non-cached tracks and lyrics from [LRCLib](https://lrclib.net), [Genius](https://genius.com), and [NetEase Cloud Music](https://music.163.com) (no keys)

```sh
cargo build
cargo run
```

Contributor docs: `AGENTS.md` maps the codebase, `docs/ai/` holds the per-area invariants and traps, and
`scripts/verify.sh` runs formatting, clippy, tests and the docs check in one go. Run `scripts/install-hooks.sh`
once per clone to get the same checks as a pre-commit hook.

## Keyboard shortcuts

Every runnable action is listed in the command palette (`?`, `F1` or `Ctrl+P`), with its key chord; `Ctrl+K` opens the playlist-only picker.

## Configuration

Everything is configured from the in-app **Settings** view, which saves changes immediately.

- **Linux** — config `~/.config/goosemusic`, data `~/.local/share/goosemusic`, cache `~/.cache/goosemusic`
- **macOS** — config and data `~/Library/Application Support/goosemusic`, cache `~/Library/Caches/goosemusic`
- **Windows** — config `%APPDATA%\goosemusic\config`, data `%LOCALAPPDATA%\goosemusic\data`, cache `%LOCALAPPDATA%\goosemusic\cache`

`config.json` and `custom_providers.json` live in the config directory; playlists, library, downloads, trashbin, search history, and server playlists in the data directory; session, home feed, streamed audio, thumbnails, and lyrics in the cache directory. Quit the app before hand-editing JSON — settings and data are rewritten as you use the app.

## Technical notes

**State** — All state lives in one `MusicPlayer`; `view()` is a pure function of `&MusicPlayer`. Background work (search, download, thumbnails)
pushes its result into a channel the moment it finishes, and the update loop applies it on arrival; the 1Hz tick only does periodic work
(audio sync, end-of-track detection, media-control updates). Stores implement a `JsonStore` trait and degrade to defaults on failure.

**Audio** — A dedicated output thread runs the rodio sink. yt-dlp streams AAC-in-M4A into a still-growing cache file; a custom
`SymphoniaStreamingSource` over a non-seekable `GrowingMediaSource` decodes sequentially so playback starts within a few KB.
Cached/downloaded/local files use the same source in seekable mode. Per-track normalization gain is computed once (symphonia) and applied on
replay.

## License

MIT
