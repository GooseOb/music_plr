# UI: interaction, layout, overlays

Read this when touching panes, lists, drag/drop, menus, the palette, the Home
page or anything that measures geometry. State ownership is in
[architecture.md](architecture.md).

## Layout

- **Build with iterators**: widget trees are composed as
  `Iterator<Item = Element>` — `once`/`chain`, `dir.row` and `dir.column` —
  never collected into a `Vec` of elements first. A helper that contributes
  optional rows returns an iterator so callers chain it in place; this keeps
  conditional UI allocation-free and preserves reading order in RTL.
- **Sidebar** (`SIDEBAR_WIDTH = 300.0`): nav buttons (Home/Downloads/Trashbin/
  Settings), scrollable local playlist list, create-playlist input, a second
  scrollable for server playlists (per-server header with new/refresh, rows show
  the track count or a refresh glyph while a write is in flight), local import.
- **Main**: `SplitNode` tiling of panes, each with its own search bar + view
  (`ViewKind`: Home, Search, SongRadio, ArtistRadio, Artist, Album, PlaylistView,
  Playlist, Downloads, Trashbin, Settings, Stats, Lyrics). Split panes show a header; single-pane
  mode has none.
- **Queue panel** (`QUEUE_MIN_WIDTH = 240.0`; the Up Next header's shuffle button
  randomizes the upcoming tracks); **Playbar**: track info, progress, controls
  (repeat), volume; its play control is a spinner while a track loads.
- **Overlays**: exclusive `Dialog`, drop indicator, per-pane search-history
  dropdown, floating date picker and toast, stacked with `iced::widget::Stack`.

## `ViewKind` and page headers

`ViewKind` (`presentation/model/view_data.rs`) is the per-view state:
`Home`/`Search`/`SongRadio`/`ArtistRadio`/`Artist`/`Album`/`PlaylistView`/
`Playlist`/`Downloads`/`Trashbin`/`Settings`/`Stats`/`Lyrics`. Variants hold data structs; callers
destructure `kind` once and read child fields directly (no per-field accessor
methods).

Browse-backed pages (`Album`, `PlaylistView`, `ArtistRadio`, `SongRadio`) render
through the shared `view_track_page` header: `track_page_header`, whose
`LoadState`-backed pages append the conditional save-as-playlist button
themselves, while store-backed pages build the same header and list their own
buttons. `RadioData` is just a seed title plus the header thumbnail key. The local
`Playlist` page's header variant is described in [data.md](data.md#playlists).

## Statistics page

`ViewKind::Stats(StatsData)` is opened from the palette's Views group or the
Settings link. The page itself owns the selected period (presets plus a custom
range), the range drafts, the open calendar, the hover index and
the derived snapshot; only the on/off collection gate is a setting. `StatsAction`
messages carry a `PaneId`, so panes keep independent periods. Aggregation happens
in update, is cached on the page and keyed by period, history revision and hour —
`view()` only reads it.

The custom range's two date inputs and their calendar live in a dedicated UI
module. The locale's date layout supplies both the placeholder hint and the
parsing order; typing keeps raw text until submit or apply so the caret does not
move, and typing, navigation and day clicks share one channel so the page and the
handler validate the same way. The available range comes from the oldest and
newest history records (unbounded when empty). Each field's range is tightened by
the other field's date only when that date is itself available, so an inverted
range is rejected without ever producing an empty range. The calendar is a
floating layer in the root stack, anchored to the captured button rect so opening
it never reflows the page; it clamps its view to the range, disables out-of-range
days and arrow edges, and dismisses on an outside click.
The activity chart is a canvas widget; the ranked sections reuse themed progress
bars. Clicking an activity bar focuses that bucket for the rest of the page
while the chart keeps showing the full period; clicking the same bar again
restores the selected period.

## Lists are addressed by `PaneId`

`TrackPos { index, pane }` (`presentation/model/interaction.rs`) travels as one value — an index
is only meaningful against its list. It is carried by row messages
(`TrackRightClicked`, `PlayTrackAt`, `ContextMenuPlayTrack`), `DragState`'s
`pressed` (`Pressed::Track`), `last_click`, `selection_anchor`, and the
`get_track_at`/`toggle_selection` accessors. Navigation messages for virtual rows
resolve `session.focused`. Pass `TrackPos`, never a loose `(usize, PaneId)`.

Selection and list access (`presentation/features/selection.rs`) are keyed by pane alone:
`selection_in`, `toggle_selection`, `clear_selection`, `view_tracks_in`,
`get_track_at`, `track_count_in`, plus per-list selection vectors for the queue
and recently-played. Virtual ids hit those stores, `MANUAL_SEARCH_PANE_ID` the
popup's results. `selection_mut_in` returns `Option` because a virtual list can
vanish under a stale row message.

## Text selection and PRIMARY

Selecting text in an input or editor mirrors it to the Wayland PRIMARY
selection (the middle-click buffer). Inputs are wrapped by a thin widget that
reads iced's cursor selection after each mouse/keyboard event; editors publish
their own selected text from their action handlers, and clicking a lyric row
publishes that line. Secure inputs are excluded, and the track clipboard and
Copy Lyrics are separate: they never touch PRIMARY. The last published text is
kept in memory so a drag over the same range doesn't re-own the selection on
every event.

Navigation: `nav_history` + `nav_history_pos` per pane; Back if `pos > 0`,
Forward if `pos + 1 < len`. `\` splits side-by-side, `Shift+\` stacks, `Ctrl+W`
(or the header `X`) closes, `Ctrl`+Arrows move focus between adjacent panes with
wraparound holding row/column (`SplitNode::neighbor`, `wrap_edge`). Sidebar
clicks, `/` and keyboard nav target the focused pane; `push_new_view` focuses its
pane. `handle_navigate_to(pane, data)` truncates at `pos + 1`, installs the target
(no-op self-nav skipped via `ViewData::same_kind`), pushes, advances `pos`. The
active entry is also the `now_playing_from` snapshot, so starting a track only
bumps a refcount.

## Drag and drop

`DragState` holds `pressed` (the dragged thing), `hovered` (cursor target;
`Track` doubles as keyboard focus) and `dragged` (indices resolved at press time).
`drop_target` variants: `Track`/`Playlist`/`Library` (insertion line),
`PlaylistReorder`, `PlaylistAdd`/`ServerPlaylist` (row highlight),
`ServerPlaylistCreate` (server-group header highlight).

A card dropped on a playlist list becomes a playlist there — locally at the
insertion line, or on the server of the group it lands in. A server-playlist row
is card-shaped, so dropping it on the local list copies it into a new local
playlist. Same-pane drops reorder; cross-list/pane drops copy all selected rows.
Accessors `hovered_track()`/`set_hovered*`, cleanup via `cleanup()`.

## Menus

`ContextMenuState` (`Dialog::ContextMenu`) is `pos: TrackPos` plus selection-aware
`target_indices`: operations apply to the whole selection when the right-clicked
track is selected, otherwise to that track only, while "Play"/radio target only
it. `Recent` rows come from the recently-played store. Right-click focuses the
source pane. A menu opened from inside a dialog (the Edit popup's manual search)
stashes the dialog in `return_to`; `view_dialog_overlay` draws it *underneath* the
menu, and `close_context_menu`/`take_context_menu` hand it back, so the
single-overlay `Dialog` slot survives. That list also drops the `Edit` entry (it
would replace the editor it came from).

`CardMenuState` + `CardAction` (`Dialog::CardMenu`) covers right-clicks on
artist/album/playlist cards (search card tabs, artist-page sections, sidebar
library rows): `Open` (the exact `ViewKind` the card's click opens, so albums keep
badge/date), `Open in browser` (only when the provider advertised a page),
`Save as playlist` (albums/playlists; reuses `create_playlist_from_card`) and one
`ToggleLibrary` entry whose label flips on `LibraryStore::contains`. The menu
stores a `CardMenuTarget` (the shared `Card` plus album badge/date) and builds the
`ViewKind` only when an entry runs, so no page state is materialised per redraw.
Both menus share `MenuAnchor` (cursor anchor, window-edge flip, hover focus) and
the `CaptureContextMenu` geometry; only the entry list differs.

Card rows share one card between the row and the messages it emits:
`domain::library::Card` (`Arc<LibraryItem>`, so `Message` stays `Send`) is what
`HoverTarget::Card`, `Pressed::Card`, `ToggleLibrarySave` and
`LibraryStore::items` carry, so a row clones a handle instead of strings.
`CardData`/`ArtistAlbumCard`/`RelatedArtistCard` store that `Card` as their
identity and keep only display extras (`subtitle`, `badge`/`date`, `stat`).

"Open in browser" funnels through `open_in_browser()` from every entry (track
menu, card menu, browse/artist header buttons — each rendered only when the view
has a page). The address comes from the `Card` carried on the view data, or from
`ProviderId::artist_page_url(id)` / `album_page_url(id)` when it can be rebuilt
from the id alone. SoundCloud/Bandcamp/Audius identify by opaque ids, so those
pages simply have none; `ArtistIdResolved` fills one in again for pages opened by
name.

## Scroll offsets and geometry

`presentation/features/operation.rs` keeps one `ScrollTarget`
(`Tracks`/`Cards`/`CardRow`/`Library`/`Sidebar`/`ServerPlaylists`) naming both
directions of a scrollable: `CaptureBounds::slot()` classifies an id during the
capture pass, `Message::Scrolled(ScrollTarget, Vector)` refreshes it live between
passes, `scroll_offset()` reads it back for click anchoring, and `forget_pane()`
drops a closed pane's captures.

`CardRow(PaneId, RailKey)` is the sideways half. A `RailKey` is an artist-page
section or a `HomeRailId` (provider + kind, never the row's position); its id
comes from `card_row_id` and its offset lives in `card_rows` — filled by
`on_scroll` for every rail and by the capture pass only for the artist page's
enumerable sections. Installing a Home view runs `forget_home_rails(pane)` because
the rebuilt rails start at the top.

The capture pass is a *snapshot*, never a precondition for drawing:
`virtual_scrollable` renders a screenful from the top when a list has no geometry
yet (the window height overestimates the list viewport for that one frame) and
clamps a stale offset to current content. `MusicPlayer::update` schedules one
recapture whenever `list_shape()` (the rendered row counts of the pane and virtual
track lists) changes, so no mutation site has to remember a capture call. The
sidebar's lists are outside `list_shape()`, so a loaded server-playlist index
recaptures when `ServerPlaylistStore::replace_provider` reports that its rows
moved.

Right-clicks are reported by `RightClickArea<P>` (payload + a fn building the
message) rather than a global cursor subscription, and search-input clicks report
their pane, so idle mouse movement emits nothing; cursor tracking subscribes only
while a press is down (drag). A card's payload is a `CardTarget`, which names the
`ScrollTarget` it sits in so the click can undo that scrollable's offset (iced
shifts a scrolled child by the whole translation vector), plus the artist-page
shelf it rides in, if any.

## Palette

`presentation/model/palette.rs` + `presentation/model/command.rs`, `Dialog::Palette`. `F1` / `?` / `Ctrl+P`
(or `Cmd+P`) opens the full surface; `Ctrl+K` opens the same overlay in
`PaletteMode::Playlists`, and `PaletteMode::AddToPlaylist(PendingAdd)` is the
context-menu add target. The full surface has fixed groups — Recent, Commands,
Views, Library, Playlists — plus the set-value groups; the pickers only offer
playlists and ignore filter markers.

`Palette::rows` filters with `FuzzyQuery` against the localized label *and* the
command's untranslated `keywords`, so a command stays findable by a word its
locale words differently. Rows are plain data (`PaletteItem` =
`Command`/`View`/`Library(usize)`/`Playlist(usize)`/`ServerPlaylist(usize)`, the
last indexing `server_playlist_rows()` and sharing the Playlists group with the
local ones). `run_palette_row` closes the overlay and re-enters `update` with the
row's `Message` (`Task::done`), so the palette is an input method rather than a
second action path. `COMMANDS` carries every runnable shortcut (playback, seek,
navigation, search, selection/clipboard, panes, context menu); only pure list
navigation (arrows, page, gg/G, extend) stays out. The view and the keyboard
handlers both go through `palette_rows()`, so the selection index cannot drift
from what is drawn.

Rows and group headers are pinned to `theme::PALETTE_ROW_HEIGHT`/
`PALETTE_HEADER_HEIGHT` (long labels are clipped, never wrapped), so
`Palette::scroll_target` computes the selected row's offset without measuring; the
scrollable reports its viewport height (`PaletteViewport`) and
`scroll_palette_to_selected` centers the row on every keyboard move and query
change. Opening, typing and keyboard stepping claim the hover
(`DragState::claim_keyboard_hover`), so the scroll that follows can't hand the
selection to the row under a stationary cursor; a mouse enter reclaims it once the
hover guard expires.

Extend the action list in `presentation/model/command.rs` (label fn, keywords, key hint), never
in the view.

- `FuzzyQuery::score` ranks matches by exact/prefix/substring/word-boundary hits
  and gaps; `Palette::rows` sorts within each fixed group by that score.
- The empty-query home shows a `Recent` group of the last commands run, deduped
  from the full Commands group. Command tokens live in `PaletteState` (newest
  first), held on `MusicPlayer` and saved on change. Queries are not saved:
  arrow keys always wrap the selection, so a key press never rewrites the input.
- A leading `=` opens `PaletteSurface::Set`, backed by the registry in
  `presentation/model/set_field.rs` — one entry per `SettingsChange` plus volume and seek-to,
  each with its own token. With no field committed the rows are fields;
  committing one (typing its id, Enter on a row, or Tab) rewrites the input to
  `= <id> ` and shows that field's options, or a hint under the input for
  free-form text. Tab completes the selected field or option value; Escape
  backs out one level before closing. Numeric fields declare bounds: the hint
  shows the range (or minimum), a value outside it shows a clamp warning and is
  clamped on apply. Options apply through `Message::SettingsChanged`, volume and
  seek through their playback messages; an invalid value keeps the palette open
  with a toast.
- In the full palette Tab cycles All → Commands → Views → Library → Playlists →
  Set, and `>`/`^`/`#`/`@` at the start jump straight to
  Commands/Views/Playlists/Library. Each stop writes its marker into the input
  (`=` for Set, empty for All), and only marked queries have the prefix stripped
  before fuzzy matching. `PaletteFilter::split` owns that parsing for both the
  input handler and row filtering. The empty-query hint line lists these
  shortcuts and appears only in the full palette, never in the playlist pickers.

## Home

`presentation/features/home/mod.rs` + `presentation/features/home/view/mod.rs` +
`presentation/features/home/view/rails.rs` + `presentation/model/home.rs` +
`infrastructure/providers/home.rs`, `ViewKind::Home`. One vertical page scrollable holds:

- a continue strip and local rails (recently played, playlists, library,
  downloads) — read straight from their stores in the view, never stored;
- the pane's single real track list (Quick picks, in `ViewData.content`, capped at
  8 visible rows so the page scrolls around it);
- one horizontal rail per provider row (`HomeData.sections`, whose
  `HomeSection.data` is an `Arc<HomeSectionData>` shared with the `home_cache.json`
  in-memory store, so installing or replacing a row never copies its cards or
  tracks; the cache stores the same `HomeSection`, rebuilding its runtime `key`
  from the map key on load).

Rails are grouped under a settings-style provider header
(`shared_components::section_label`, accent + `TEXT_SIZE_LG`, `strings.provider`)
placed wherever the provider changes (rows are sorted per provider block, so this
is stable). Row titles therefore stay short — the provider's own shelf title or
the localized kind — and only Quick picks, which renders outside its provider's
block, appends ` · provider` through `presentation::home_titles::titled`. Inside a custom
server's block the view also draws that server's indexed playlists
(`server_playlists.for_provider` → `Message::Browse` into `ViewKind::PlaylistView`),
read straight from the store like the local rails.

`infrastructure::providers::home::home_providers` orders the blocks (custom servers, the default
provider, then YouTube/SoundCloud/Bandcamp/Audius/LastFm). Each provider is
fetched on its own thread (`fetch_home` → `BackendResult::HomeLoaded { rid,
provider, .. }`) and only its own rows are replaced, so a failing source keeps
whatever `home_cache.json` painted (`HomeData.sections` is `serde(skip)`; the
cache file is the only persisted copy, repainted by `start_home`). `start_home`
installs that cache (stale after `HOME_CACHE_TTL_SECS`) and refreshes; it runs on
navigation, Back/Forward, `Message::HomeRefresh` and boot (`MusicPlayer::new`
only, so tests don't spawn fetches).

Every rail is the same `shared_components::card_rail` shelf the artist page uses
(id + `on_scroll` offset per `HomeRailId`), and its tiles are
`shared_components::art_card` wherever the item has a card identity (library
entries, provider cards, server playlists), so they drag onto
playlists/the library/queue and right-click into the card menu exactly like
artist-page cards. Local playlists and track tiles use `click_card` (a click and
nothing else). Quick picks are the only row whose items are `Track`s; provider
rows are `CardData`s that open through `open_card`'s `ViewKind`, and rail playback
goes through `Message::PlayHomeTrack { source: HomeTrackSource, index }` because
those tiles aren't in the pane's track list. `SessionState::default()` lands on
Home; `ViewKind::default()` stays `Search`.

## Edit Track popup

`presentation/features/edit_track/mod.rs`. `EditTrackState` is the working copy (title/artist
line/source + the original track at its `TrackPos`); the automatic "Find" merges a
resolved identity via `EditTrackProviderResolved`/`EditTrackProviderError`.

"Manual search" opens `EditManualSearch` (provider, scope, query,
`LoadState<Vec<Track>>`, one-entry selection, request id) as a nested step that
takes over the popup body: opening runs the seeded query, a scope chip change
re-runs it (as the search bar's chips do), Escape backs out instead of closing the
popup, and results arrive as `ManualSearchResults { rid, results }` (dropped if
the query was superseded; also re-captures the geometry the rows are virtualized
off). The results are an ordinary track list under `MANUAL_SEARCH_PANE_ID`, so
hover, now-playing highlight, keyboard nav, right-click and play all come from the
shared machinery — picking is just that list's selection, capped at one entry in
`toggle_selection`.

Confirm assigns the picked identity for that provider (making it the source) and
fills title/artist line only while blank. The single artist input holds
`artist_text()`; saving splits it on `,`/`;` through `util::split_artist_names`,
keeping the source provider's `artist_ids` while the names are unchanged.

## Direction (RTL)

`presentation/ui/direction.rs` gives the locale's `Direction` the layout helpers as methods:
`dir.row` mirrors the children, `dir.column` aligns a stack to the reading start,
`leading`/`trailing` push to the reading start/end, `align`/`end_align` give the
reading-start/end alignment, `mirror` picks a mirrored arrow. A right-to-left
locale mirrors the tree; left-to-right locales render exactly the tree they had.

Bind the value once (`let dir = player.strings.direction;`) instead of chaining
off `player.strings.direction`, which rustfmt explodes into one `.`-per-line
receiver.

Horizontally scrolled rows, absolutely positioned overlays and the padding that
clears a scrollable's scrollbar keep their physical side on purpose: iced's scroll
origin and overlay offsets are left-fixed and its scrollbars are right-fixed.

Never right-align a `Text` that has `width(Length::Fill)`: iced draws a
right-to-left paragraph at the box's right edge *plus* its own width, so the
glyphs land outside the widget. Wrap it in `direction::leading`/`trailing` (a
`Fill` container that aligns its child) instead.
