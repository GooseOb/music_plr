# Data: stores, on-disk layout, playlists

Read this when adding a persisted store, changing a JSON shape, or touching
playlist/server-playlist writes. Provider HTTP details are in
[providers.md](providers.md).

## `JsonStore`

Persistence goes through the `JsonStore` trait (`application/ports.rs`). An implementor
declares `FILE` (and `LOCATION`, when it isn't the default) and may override
`after_load()` to rebuild derived in-memory state. The `JsonFileStore` extension
in `infrastructure/data/mod.rs` supplies the platform path and the file I/O.
Stores are held in memory and loaded once; a failed load degrades to defaults
rather than aborting.

`store_path()` in `infrastructure/data/mod.rs` resolves the platform directories. Where each file
lives:

| Directory | Files |
|---|---|
| config | `config.json`, `custom_providers.json` |
| data | `playlists.json`, `library.json`, `downloads.json`, `trashbin.json`, `search_history.json`, `palette.json`, `server_playlists.json`, `s3_playlists.json`, `listening_history.json` |
| cache | `session.json`, `home_cache.json`, `lyrics_cache.json`, streamed audio, thumbnails |

Settings and data are rewritten as the app runs, so JSON must not be hand-edited
while it is open.

`ListeningHistory` stores one compact snapshot per play session (identity keys,
title/artists/album/genres, provider, start/end time, audible seconds and how the
play ended). It grows without trimming; writes are throttled from the tick and
forced on close or clear. No stream URLs, thumbnails, provider maps or credentials
are copied into it.

## `Track`

`domain/library.rs`. `Track.artists: Vec<String>` holds every credited name in display
order — there is no single `artist` field — and each `ProviderTrack.artist_ids` is
index-aligned with that provider's own artists (`""` = unidentified), so ids
survive without a second copy of the names.

`from_provider_artists`/`from_provider_artists_with_count` build both in step and
de-duplicate names (the single-artist `from_provider*` wrappers delegate to them).
`artist_text()`/`primary_artist()` feed one-line text and the context menu/radio;
`artist_target(index)` resolves an artist to the source provider's id. Names
render one `link_button` per artist through
`shared_components::subtitle_artists` (track rows, playbar, Home continue strip)
into `Message::OpenArtist`. Old `artist`/`artist_id` JSON still loads through
`serde(alias = …)` + `util::deserialize_string_list`, which wraps a single value
into a list.

Genres follow the same split: `Track.genres` holds user-assigned names from the
Edit Track popup, `ProviderTrack.genres` holds each provider's own assertions,
and `all_genres()` merges them into `GenreInfo` values carrying `GenreSource`
provenance. Both lists are normalized (case, separators, no-space compounds)
and de-duplicated by the `Track` setters — write through `set_genres` and
`set_provider_genres`, never into the fields directly.

## Playlists

Local playlists live in `PlaylistStore` (`infrastructure/data/playlists.rs`) and are read by the
view through `view_tracks_in`. Creating one from a card goes through
`create_playlist_from_card`; the tracks arrive asynchronously as
`BackendResult::CardPlaylistReady`. The page header is shared with browse pages
(`track_page_header`) but the local Playlist page builds its own variant: the name
as an inline `text_input` (`PageTitle::Rename`), provider name as the meta line,
add-local-music and delete buttons, and a `PageThumbnail::Mosaic`
(`shared_components::thumbnail_mosaic`) over the first four tracks' thumbnails —
per-tile outward-corner rounding, and image tiles pipe the radius through
`reflected` in `shared_components.rs` because iced_wgpu's image shader applies it
point-reflected. No refresh button: local contents are ours.

## Server playlists

`presentation/features/server_playlists/` + `infrastructure/data/server_playlists.rs`,
`ViewKind::PlaylistView`.

A custom server's playlists are indexed in `server_playlists.json`
(`ServerPlaylistEntry`: provider/id/name/thumbnail/track_count), but their tracks
always come from `browse(provider, id, "playlist")`, so a playlist edited
elsewhere shows the server's state. The thumbnail is the playlist's cover-art URL
(Subsonic `getCoverArt`, Jellyfin `Images/Primary`); the shared thumbnail pipeline
keys it by playlist id, so the page header and the Home rail card show the same
art. A loaded index whose rows moved triggers one recapture, because the sidebar
lists sit outside `list_shape()`.

The sidebar adds a second scrollable (`sidebar_server_playlist_list`) whose
captured row index maps 1:1 onto `server_playlist_rows()` — provider headers are
un-id'd containers, only rows get ids, and `server_playlist_row(index)` resolves a
single row without building the list (drop hit-testing runs per pointer move).

Writes (add/remove/reorder/rename/create/delete) run on a background thread and
return `ServerPlaylistWritten`:

- **Optimistic**: add, remove, reorder and rename change the open pages (and the
  cached count) in place and never pass through `LoadState::Loading`. The write
  carries the `ServerPlaylistUndo` that reverses exactly that change
  (`Added`/`Removed`/`Reordered`/`Renamed`) plus a write id, kept in
  `server_playlist_writes`. Success only reports (and re-syncs the count from the
  page); failure applies its own inverse (`undo_playlist_write`), so a write that
  overlapped it keeps its rows.
- **Server-confirmed**: create and delete wait, because a new id only exists
  afterwards and closing a page cannot be undone. A create that outlives its
  server (provider deleted mid-write) is dropped instead of landing an
  unrenderable index entry; boot prunes the index of unregistered servers
  (`drop_unregistered_server_playlists`).
- **Rename** is typed into the page header's name input
  (`Message::RenameServerPlaylist`): each keystroke renames the open pages and the
  index at once, while the server write is debounced (`pending_server_renames`,
  flushed by the tick once typing pauses). Only creating uses the
  `ServerPlaylistNameDialog` popup.
- **Removals** fetch the playlist first, because Subsonic addresses 0-based
  `songIndexToRemove` (sent descending) and Jellyfin addresses `PlaylistItemId`
  entry ids; selection remaps through `util::remap_removed_indices`. Tracks with no
  id on that server are skipped and reported.
- **Reorder** applies to a `PlaylistView` whose provider supports playlists:
  `handle_reorder_tracks_selected` reorders the view's tracks and hands the new
  order to `providers::reorder_playlist` (Subsonic rewrites the song list through
  `createPlaylist` with the playlist id; Jellyfin fetches the entries and issues one
  `POST /Playlists/{id}/Items/{entry}/Move/{index}` per out-of-place entry —
  `move_plan` keeps a greedy increasing run in place).

Cross-list drags follow the card rule — a dropped card becomes a playlist on the
list it lands on: a server playlist row dropped on the local list becomes a local
playlist (`server_playlist_card` feeds `create_playlist_from_card`, so its tracks
arrive through `CardPlaylistReady`), and a card dropped on a server's playlist list
becomes a playlist on that server (`create_server_playlist_from_card` browses it,
creates it with those ids, and reports `ServerPlaylistChange::Created` with the
server's track count) — offered only over the group of the card's own provider,
since a server needs its own ids. Cross-provider resolution is not implemented.

## S3 playlists

Contents are app-native JSON snapshots at bucket-root `playlists/<opaque-id>.json`
(name inside the file, so a rename rewrites content only) and may reference tracks
from any provider. They are cached with etag/dirty state in `s3_playlists.json`
(5-minute TTL, refreshed at boot and on page refresh, offline edits flushed later,
`If-Match` conflicts reported).

## Other stores

- `Trashbin`: `TrashStore` keeps deleted tracks out of the queue but skips them at
  track-change time and refuses to play them in place. It is an order-free
  `Vec<Track>` plus a serde-skipped `HashSet` cache-key index (rebuilt by
  `after_load`) so membership is O(1).
- `Downloads`: `DownloadRegistry` is synced into the Downloads view's
  `ViewData.tracks` by the tick.
- `HomeCache`: the persisted Home feed, painted immediately and refreshed per
  provider; see [ui.md](ui.md#home).
- `Session`: the live session (panes, split tree, queue, volume, repeat, library
  expansion, now-playing snapshot); `flush_session` only persists it.
- `SearchHistory`, `LibraryStore` (with `Card` as the shared row identity),
  `ThumbnailIndex`, `LyricsCache` — see [lyrics.md](lyrics.md) for the last one.
