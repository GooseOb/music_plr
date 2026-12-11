# Architecture: modules, state, data flow

Read this when adding a module, changing where state lives, or wiring a new
background result. UI-level interaction (menus, drag, palette, scroll) is in
[ui.md](ui.md); provider backends in [providers.md](providers.md).

## Module map

```
src/
├── main.rs                 # entry point
├── app.rs                  # module index: declares submodules, re-exports MusicPlayer/Message/…
├── app/state.rs            # MusicPlayer (all state) + new()/Default + pane/view accessors + view()
├── app/pane.rs             # Pane (nav history + search bar + lyrics) + SplitNode + virtual pane ids
├── app/view_data.rs        # ViewData / ViewKind (per-view state)
├── app/message.rs          # Message + BackendResult
├── app/dialog.rs           # Dialog (exclusive overlay) + accessors
├── app/interaction.rs      # TrackPos, DragState, ContextMenuState, CardMenuState
├── app/palette.rs          # Palette + PaletteItem/Row/Group/Mode
├── app/command.rs          # Command registry: label, keywords, key hint per runnable action
├── app/shortcut.rs         # Shortcut enum, key chords decoded at event level
├── app/home.rs             # HomeData, HomeRailId, HomeTrackSource
├── app/edit_track.rs       # EditTrackState + EditManualSearch
├── app/import.rs           # ImportPlaylistDialog + filename-pattern/conflict engine
├── app/custom_provider.rs  # CustomProviderForm (Settings add/edit form)
├── app/translate_dialog.rs # TranslateDialog (AI-translate popup)
├── app/dependency_dialog.rs# DependencyDialog + DepOpState (startup + Settings installs)
├── app/lyrics_state.rs     # LyricsState + LyricsViewMode
├── app/stats.rs            # StatsPeriod, snapshot aggregation, pending-listen state
├── app/ui/                 # pure view: mod, styles, direction, content, home, artist, lyrics,
│                           #   playlist, playbar, progress_bar, queue, search, settings, sidebar,
│                           #   stats, stats_chart (canvas bars), shared_components, spinner, split,
│                           #   track_list, track_list_search, right_click (RightClickArea)
├── app/ui/overlays/        # mod (dispatch + shared chrome) + edit, menus, palette, playlist,
│                           #   import, translate, deps — one file per dialog
├── app/update/             # per-domain handlers: actions, artist, dispatch, drag, edit_track, home,
│                           #   input, navigation, operation, palette, playback, playlists, search,
│                           #   selection, server_playlists, session, settings, stats, tick, translate,
│                           #   updates/ (version check + self-update; updater.sh/.bat)
│                           #   dispatch.rs holds update()/subscription()
├── audio/                  # mod (AudioPlayer: rodio + yt-dlp process), growing, decoder,
│                           #   symphonia_source, normalization — see audio.md
├── data/                   # JsonStore trait + one store per file: cache, config, custom_providers,
│                           #   downloads, home_cache, library, listening_history, lyrics_cache,
│                           #   playlists, s3_playlists, search_history, server_playlists, session, thumbnails,
│                           #   trashbin — see data.md
├── deps.rs                 # runtime dependency detection + verified yt-dlp self-install
├── net.rs                  # shared HTTP agents, User-Agent, throttled body reader, SHA-256
├── providers/              # types + dispatch (mod.rs), Home rows (home.rs), artist page
│                           #   (artist_page.rs), errors (error.rs), yt-dlp helpers (ytdlp.rs) and
│                           #   backends: audius, bandcamp, jellyfin, lastfm, musicbrainz, s3,
│                           #   soundcloud, subsonic, youtube/{mod,raw,innertube}
├── lyrics/                 # LyricsProvider + types (mod.rs), lrc, lrclib, lyrics_ovh, genius,
│                           #   netease, matcher, http — see lyrics.md
├── i18n/                   # Strings + one module per locale — see i18n.md
├── theme/                  # AppTheme+Palette (mod.rs), layout constants (layout.rs), Catalog impls
├── media_controls.rs       # souvlaki MPRIS/SMTC/Now Playing
├── types.rs                # Track, TrackSource, PlayQueue
├── translate.rs            # AI translation via OpenAI-compatible chat completions
├── icons.rs                # SVG embedding via include_bytes! + icon()
├── load_state.rs           # LoadState<T, E>: Ready/Failed/Loading
└── util.rs                 # format_duration, FuzzyQuery, deserialize_string_list,
                            #   split_artist_names, try_probe_duration, remove_at, reorder_tracks
```

## State model

- `MusicPlayer` (`app/state.rs`) is the single source of truth; `view()` is pure
  over `&MusicPlayer`. No `Rc<RefCell<Backend>>`, no sync methods. `MusicPlayer`
  is not `Clone` (channels).
- `MusicPlayer.session: SessionState` (`data/session.rs`) is the *live* persisted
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
- `Pane` (`app/pane.rs`) owns `nav_history: Vec<Arc<ViewData>>` (capped at 20;
  shared so Back/Forward and the now-playing snapshot are refcount moves),
  `nav_history_pos`, search-bar state and `lyrics: Option<LyricsState>`.
  In-place updates go through `view_data_mut()`/`history_entry_mut()`, which
  `Arc::make_mut` only when an entry is shared.
- `SplitNode` is an equally-weighted `Leaf`/`Row`/`Column` tree, max `MAX_PANES`
  (4); `SplitDir::Horizontal` is side-by-side. Splitting forks the pane (lyrics
  included, dropdowns reset). `session.focused` receives sidebar clicks, pane
  hover and keyboard nav.
- **Virtual panes** (`app/pane.rs`): `QUEUE_PANE_ID` / `RECENT_PANE_ID` /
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
stream caches. No result is ever delivered by polling.

Results carry a request id (`rid`) and are routed to the requesting pane's slot
by `slot_for_request`, which scans all panes. `SearchResultsAppend(rid, tracks,
tab)` syncs in place (track tabs extend their list, card tabs extend theirs via
`SearchTab::append_cards`); "Load More" disappears once a page returns fewer than
`SEARCH_PAGE_SIZE` rows, and on card tabs whose provider can't offset
(`ProviderId::pages_cards`).

`BackendResult` (`app/message.rs`) is the enum itself; the groups are:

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
- `app/dependency_dialog.rs` is the startup "missing dependencies" dialog
  (`Dialog::Dependencies`); the same install/delete actions live in Settings.
- `app/update/updates/` checks crates.io for the latest 1.x release, downloads the
  matching GitHub asset, verifies the published SHA-256, stages it, and spawns the
  detached `updater.sh`/`updater.bat` that swaps the binary after exit. Package-
  manager installs are skipped. Status is `UpdateStatus`, surfaced by Settings and
  the update toast.
