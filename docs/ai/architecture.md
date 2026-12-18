# Architecture: modules, state, data flow

Read this when adding a module, changing where state lives, or wiring a new
background result. UI-level interaction (menus, drag, palette, scroll) is in
[ui.md](ui.md); provider backends in [providers.md](providers.md); the layered
structure and feature slices in [layers.md](layers.md), whose import rules are
enforced by `scripts/check-layers.sh` (run by `scripts/verify.sh`).

## Module map

```
src/
├── main.rs                 # thin binary: logging setup + iced::application
├── lib.rs                  # library root: public modules + APP_NAME
├── domain/                 # pure model: catalog, library, listening, playback, playlists
├── application/            # layer root: ports.rs, settings.rs, language.rs, limits.rs
├── infrastructure/         # layer root: adapters for providers, audio, stores, OS
├── presentation/           # layer root: iced views, panes, theme, locales
├── presentation/model/     # state and value types (re-exported at the crate root)
│   ├── state.rs            # MusicPlayer (all state) + new()/Default + pane/view accessors
│   ├── session.rs          # SessionState: panes, split tree, queue, settings; JsonStore impl
│   ├── pane.rs             # Pane + SplitNode + virtual pane ids
│   ├── view_data.rs        # ViewData / ViewKind (per-view state)
│   ├── message/            # index + backend.rs (BackendResult) + ui.rs (Message)
│   └── dialog, interaction, palette, command, shortcut, home, edit_track, import,
│       custom_provider, translate_dialog, dependency_dialog, lyrics_state, stats,
│       date, set_field — one file per type or form
├── presentation/ui/        # shared view vocabulary and root composition: mod (root view),
│                           #   ids (widget ids + scroll keys), scroll, styles, direction,
│                           #   overlay (dialog dispatch + shared chrome)
│   └── widgets/            # track list, track page, cards, buttons, inputs, feedback, rows,
│                           #   progress bar, spinner, right-click area, PRIMARY selection
├── presentation/features/  # feature slices: handlers, views and tests per feature
│   ├── session/            # session handlers + view/ (split tree, pane content, sidebar)
│   ├── playback/           # playback handlers + view/ (playbar, queue)
│   ├── home, artist, lyrics, search, settings, stats, palette, context_menu,
│   │                       #   edit_track, dependencies, translate: handler + view.rs
│   ├── playlists/          # crud, import, selection, view/, tests
│   ├── server_playlists/   # index, writes, dialogs, results, view/, tests
│   └── updates/            # self-update
├── presentation/update/    # dispatch core shared by every feature: dispatch.rs (update()),
│                           #   results.rs (backend results), subscriptions.rs (tick + raw
│                           #   events), tick.rs (1Hz heartbeat) and the shared vocabulary
│                           #   re-exported for the feature slices
├── infrastructure/audio/   # AudioPlayer + PlayerState: rodio + yt-dlp process, growing,
│                           #   decoder, symphonia_source, normalization, probe — see audio.md
├── infrastructure/data/    # one store per file: cache, config, custom_providers,
│                           #   downloads, home_cache, library, listening_history, lyrics_cache,
│                           #   playlists, s3_playlists, search_history, server_playlists, thumbnails,
│                           #   trashbin — see data.md
├── infrastructure/providers/ # index + re-exports, types.rs (capabilities, SearchTab, CardData),
│                           #   dispatch.rs (search/browse/radio/resolve/download), process.rs
│                           #   (child processes + shared runtime), registry.rs (policy install),
│                           #   home.rs, artist_page.rs, error.rs, ytdlp.rs and backends/{audius,
│                           #   bandcamp, jellyfin, lastfm, musicbrainz, s3, soundcloud, subsonic,
│                           #   youtube/{mod,raw,innertube}}
├── infrastructure/support/ # deps (yt-dlp install), net (HTTP agents), media_controls,
│                           #   load_state
├── infrastructure/lyrics/  # LyricsProvider + types, lrc, lrclib, lyrics_ovh, genius,
│                           #   netease, matcher, http — see lyrics.md
├── presentation/i18n/      # Strings + one module per locale — see i18n.md
├── presentation/theme/     # AppTheme+Palette (mod.rs), layout constants (layout.rs), Catalog impls
├── infrastructure/translate.rs # AI translation via OpenAI-compatible chat completions
└── util/                   # index + text.rs, fuzzy.rs, collection.rs + tests (pure)
```

## State model

- `MusicPlayer` (`presentation/model/state.rs`) is the single source of truth; `view()` is pure
  over `&MusicPlayer`. No `Rc<RefCell<Backend>>`, no sync methods. `MusicPlayer`
  is not `Clone` (channels).
- `MusicPlayer.session: SessionState` (`presentation/model/session.rs`) is the *live* persisted
  session, not a save-time copy: `panes: HashMap<PaneId, Pane>`, `root: SplitNode`,
  `focused: PaneId`, queue, `show_queue`, volume, repeat, `library_expanded`,
  `now_playing_from`. `flush_session` therefore only has to save it. The pane map
  serializes as a sorted array so `session.json` stays stable.
- Everything else on `MusicPlayer` is process state: stores (config, playlists,
  library, trashbin, caches), channels (`result_tx`/`result_rx`,
  `media_event_*`, `media_update_tx`), `dialog: Option<Dialog>` (one overlay at a
  time), `drag`, `bounds`, `track_list_search`, playback anchor
  (`progress` + `progress_at` + `duration`), `selection_anchor`, `clipboard`,
  `dep_ops`, `translation_requests`, `server_playlist_writes`,
  `pending_server_renames`, the in-flight listening event and the throttled
  history writes.
- `Pane` (`presentation/model/pane.rs`) owns `nav_history: Vec<Arc<ViewData>>` (capped at 20;
  shared so Back/Forward and the now-playing snapshot are refcount moves),
  `nav_history_pos` and search-bar state.
  In-place updates go through `view_data_mut()`/`history_entry_mut()`, which
  `Arc::make_mut` only when an entry is shared.
- `SplitNode` is an equally-weighted `Leaf`/`Row`/`Column` tree, max `MAX_PANES`
  (4); `SplitDir::Horizontal` is side-by-side. Splitting forks the pane (lyrics
  included, dropdowns reset). `session.focused` receives sidebar clicks, pane
  hover and keyboard nav.
- **Virtual panes** (`presentation/model/pane.rs`): `QUEUE_PANE_ID` / `RECENT_PANE_ID` /
  `MANUAL_SEARCH_PANE_ID` (`u64::MAX` / `MAX-1` / `MAX-2`, never in `panes`)
  address the queue, recently-played and Edit-popup-manual-search lists, so every
  list is just a `PaneId` — no separate list tag. Helpers: `pane_first_index()`
  (1 for the queue, whose now-playing row renders outside the scrollable),
  `pane_slot()`, `is_main_pane()`. Scroll widget ids fold through
  `track_list_id(pane)` and geometry comes back through
  `CaptureBounds::list_geo(pane)`, so scroll ops can't hit the wrong list.

## Data flow

`Message` → `update()` → handler (mutate state, spawn a thread, or return a
`Task`). Background work never touches `MusicPlayer`; it pushes a
`BackendResult` into `result_tx`, and a boot `Task::stream` bridge re-emits it as
`Message::BackendResult` the moment it arrives → `process_result`. Media-control
events use the same push bridge (`Message::MediaEvent`).

The 1Hz tick (`tick_subscription`) is unconditional and does only periodic work:
sync audio state, detect stream end → auto-advance, send media-control updates,
re-anchor progress, expire timers, flush debounced renames, register finished
stream caches. Audio state changes (a source starting or ending, a stream cache
completing, an error being recorded) arrive as pushed
`BackendResult::AudioChanged`, which runs the same reconciliation at once.
Results are delivered by push.

Results carry a request id (`rid`) and are routed to the requesting pane's slot
by `slot_for_request`, which scans all panes. `SearchResultsAppend(rid, tracks,
tab)` syncs in place (track tabs extend their list, card tabs extend theirs via
`SearchTab::append_cards`); "Load More" disappears once a page returns fewer than
`SEARCH_PAGE_SIZE` rows, and on card tabs whose provider can't offset
(`ProviderId::pages_cards`).

`BackendResult` (`presentation/model/message/backend.rs`) is the enum itself; the groups are:

- search/browse/radio payloads and their errors (`provider` is carried so the
  failure toast can name the backend);
- downloads (`DownloadComplete`, `DownloadError`) and player-client race events;
- thumbnails, normalization gains, card→playlist materialization;
- artist pages: `ArtistIdResolved` + one `ArtistSectionLoaded` per kind;
- lyrics (`LyricsFetched`, `LyricsTranslationFetched`) and translation
  (`TranslationDone`/`Error`);
- server playlists (`ServerPlaylists`, `ServerPlaylistWritten` with the write id
  whose inverse is applied on failure);
- runtime deps (`DependencyInstalled/Progress/Deleted/Probed`) and app updates;
- local files, playlist import picks, provider/edit-track resolution.

## Media controls

A souvlaki thread receives `MediaUpdate` over `media_update_tx` and reports back
through `media_event_tx` → push bridge → `Message::MediaEvent`. Media state is
recomputed from the player when `media_controls_dirty` is set, and
`media_controls_started` guards the one-time init (the Windows HWND resolves
after the window opens).

## Runtime dependencies and self-update

- `deps.rs` detects external tools (`DepKind`, currently yt-dlp) and installs
  the latest upstream release into the data directory, verifying the binary
  against that release's `SHA2-256SUMS`; the release tag is sanitized into a
  directory name before use. Resolution runs whichever of the managed copy and
  a `PATH` install is newer, so a system yt-dlp is never shadowed by a stale
  managed one; copies in the old cache location are migrated at startup.
  `installed_version` reports the version of that resolved binary, not of the
  managed copy alone.
- Startup never spawns `yt-dlp --version` on the main thread: `dep_ops` starts
  from cheap local checks (is a managed copy present?), and one background
  `deps::probe(remote)` resolves versions and, when `remote`, looks up the
  newest release. The network half is gated by
  `check_dep_updates_on_startup`, separate from the app-update toggle, so
  package-managed installs (which can't self-update) still get yt-dlp updates.
  Results arrive as `BackendResult::DependencyProbed` and mirror into
  `MusicPlayer.dep_ops`, which also caches the managed flag so rendering the
  Settings row never touches the filesystem.
- `net.rs` is the only place that builds `ureq` agents: a shared 15s connect
  timeout plus profiles for API calls (30s), downloads (60s), no-redirect release
  lookups, whole-track streaming (no overall deadline) and chat completions
  (3min, non-2xx returned as `Ok`). It also owns the `User-Agent`, the throttled
  body reader and SHA-256, so providers, lyrics, thumbnails and both installers
  verify and identify themselves the same way.
- `presentation/model/dependency_dialog.rs` is the startup "missing dependencies" dialog
  (`Dialog::Dependencies`); the same install/delete actions live in Settings.
- `presentation/features/updates/` checks crates.io for the latest 1.x release, downloads the
  matching GitHub asset, verifies the published SHA-256, stages it, and spawns the
  detached `updater.sh`/`updater.bat` that swaps the binary after exit. Package-
  manager installs are skipped. Status is `UpdateStatus`, surfaced by Settings and
  the update toast.
