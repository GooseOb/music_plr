# Providers

Read this when adding a provider, changing a backend's request shape, or
debugging a search/browse/radio/artist-page result. How results travel back is in
[architecture.md](architecture.md); playlist persistence in [data.md](data.md).

## Dispatch and capabilities

`infrastructure/providers/types.rs` re-exports the domain catalog types (`ProviderId`,
`ProviderCaps`, `SearchScope`) next to `SearchTab` and `CardData`; `infrastructure/providers/dispatch.rs` holds the free functions
(`search`, `search_more`, `browse`, `radio_song`, `radio_artist`, `download`,
`stream_url`, thumbnail); `infrastructure/providers/mod.rs` re-exports them all, and each
backend lives under `infrastructure/providers/backends/`. Capabilities are per provider, not
per call site: a provider that can't stream, search, page cards or open artist
pages simply reports so, and the UI hides the affordance. `S3` is playlist-only.

Search is scoped by `SearchTab` (`Songs`, `Videos`, `Artists`, `Albums`,
`Playlists`). Artists/Albums/Playlists return `CardData`, not fake `Track` stubs —
only song/video scopes produce playable tracks. A page is `SEARCH_PAGE_SIZE` rows;
"Load More" hides once a page comes back short, and on card tabs whose provider
can't offset (`ProviderId::pages_cards`).

A blank or whitespace query is a **browse**, not a search: each provider serves
its trending/home surface (YouTube's raw Explore, SoundCloud/MusicBrainz trending
hits), blank queries are skipped in search history, and the page is marked
exhausted (no pagination).

## YouTube

Search uses `innertube-rs` on a shared Tokio runtime. Songs/Videos hit the raw
`/search` payload so each row's hidden play-count column survives (the typed
`MusicTrackItem` drops it); Artists/Albums/Playlists use `MusicManager` cards. A
blank query serves the charts: Songs/Videos play the `Video charts` playlist from
raw `FEmusic_charts` (falling back to Explore rows when missing), Artists come
from the raw chart rows (`#rank` from `customIndexColumn`), Albums from Explore's
new releases. Home rows are parsed from raw `FEmusic_home`/`FEmusic_explore` too,
because the typed models drop play counts and durations. Pagination (`search_more`)
falls back to a `yt-dlp --dump-json` search window.

`browse()` is dispatched by `ProviderId`:

- YouTube: `get_artist` plus the raw `songs_playlist_id` page for popular tracks
  (50 rows with play counts; `top_songs` only has five); a raw artist-browse
  fallback for playlist shelves and for a regular channel's popular rows (its
  two-row video cards, since such pages have no "Top songs" shelf); a
  user-channel fallback (`/browse` header + two-row cards) when `get_artist`
  rejects the id; `get_album` plus the raw album rows for play counts/artwork
  (album rows borrow the header's artists and cover); raw `/browse` for
  playlists; the `/next` playlist panel for radio playlists (`VLRD…`).
- SoundCloud: `rsoundcloud` for songs/artists/albums/playlists search and
  drill-downs (artist → `get_user_tracks`, album/playlist →
  `get_playlist_tracks`). `yt-dlp` is used only for the actual stream/download,
  since the crate exposes no plain stream URL.
- Bandcamp: the `bandcamp` crate (async, shared multi-thread runtime). The Songs
  scope merges direct track hits with album expansions fetched concurrently in a
  thread scope. Keyless, with direct 128k MP3 `streaming_url`s, so it streams over
  plain HTTP and downloads without `yt-dlp`. Artwork uses `Px300` (`_4.jpg`,
  ~34KB) instead of `Full` originals (~2.4MB) that stall the thumbnail pipeline.
- Audius: hand-rolled `ureq` against `api.audius.co/v1` (keyless). Songs use
  `/tracks/search`; artist/album/playlist cards come from one
  `/full/search/full` response because `/playlists/search` doesn't index albums.
  Every track stores the stable `/tracks/{id}/stream` endpoint, which redirects to
  a signed CDN URL, so it streams and downloads over plain HTTP through
  `net::stream_agent` (no overall deadline; the shared JSON agent's 30s timeout
  aborts long tracks). Artist pages read `/users/{id}` plus `/tracks?sort=plays`,
  `/albums`, `/playlists`, `/related`; the home row is the weekly
  `/tracks/trending` chart.
- Last.fm: hand-rolled `ureq` against `ws.audioscrobbler.com` (no crate covers
  catalog search; ships a bundled app key). Its single `artist` credit line is
  split into one clickable artist per name (comma/`&`/`feat.`/`ft.`/`featuring`)
  because a Last.fm artist *name* is its id. Search-only like MusicBrainz, but
  with radio via `track.getsimilar`. All failures propagate as errors so a
  missing/invalid key shows a toast instead of an empty list. `track.search`
  serves one generic star placeholder for everything, so it is filtered out and
  Songs results are enriched with real album art via `track.getInfo` plus an
  artist top-album fallback, both in parallel `thread::scope`s. Artist responses
  carry no images at all (only the placeholder, which `image_url` blanks), so
  artist cards, related-artist shelves and the artist page header take the
  artist's top album cover through `artist_thumbnail`/`artist_thumbnails` —
  fetched per row in parallel and memoized in the process-wide art cache.
- MusicBrainz: `musicbrainz_rs` (`MbRecording::browse().by_artist()` for artist
  pages, `MbRelease::fetch().with_recordings()` for albums — the bare
  `artist/{id}/recordings` and `release/{id}/recordings` endpoints do NOT return
  recordings).
- Subsonic: `opensubsonic` (token auth) for scoped search (`search3`; blank Songs
  = random sample, blank Artists = `get_artists`, blank Albums = newest), song
  pagination, album/playlist browse, artist pages (header/popular/albums/
  playlists/related), radio via `getSimilarSongs2`, and plain-`ureq` MP3
  downloads. Stream URLs carry the token; artwork comes from `getCoverArt`. No
  yt-dlp, no browser pages.
- Jellyfin: authenticates with `/Users/AuthenticateByName` (username/password;
  token cached per provider id) and uses `Authorization: MediaBrowser Token="…"`
  for `/Items`, `/Artists/{id}/Similar`, `/Playlists/{id}/Items`,
  `/Songs/{id}/InstantMix`, `/Artists/{id}/InstantMix`,
  `/Items/{id}/Images/Primary` and `/Audio/{id}/stream`. Playback uses the static
  original stream; downloads transcode to MP3 via `stream.mp3?static=false`;
  token-bearing stream/artwork URLs carry both `ApiKey` and `api_key`. No yt-dlp,
  no browser pages.
- S3: `infrastructure/providers/backends/s3.rs` hand-signs SigV4 (`ListObjectsV2`, `GetObject`,
  `PutObject`, `DeleteObject`) over `ureq` + `sha2`, virtual-hosted or path-style,
  for app-native JSON playlists under bucket-root `playlists/`. No search,
  streaming, downloading, radio, artist pages, Home row or default-provider slot;
  the sidebar still shows its playlist group. Details in [data.md](data.md).

## Radio and downloads

`radio_song()`/`radio_artist()`: YouTube uses `get_radio_page` for song radio and
a raw `/next` playlist-panel request parsed with `parse_music_watch_response` for
artist/playlist radio (no yt-dlp fallback); Last.fm uses `track.getsimilar` or the
top tracks of similar artists; Subsonic `getSimilarSongs2`; Jellyfin
`/Songs/{id}/InstantMix` and `/Artists/{id}/InstantMix`. `download()`/
`download_audio()` produce MP3 through `yt-dlp --extract-audio` (Jellyfin
transcodes server-side; Bandcamp/Audius/Subsonic fetch the file directly).

## yt-dlp helpers

`infrastructure/providers/ytdlp.rs` is the shared invocation layer: format selector, timeouts
(downloads get minutes, metadata calls don't), `--dump-json` search windows, and
the player-client race (`PLAYER_CLIENTS`: ios/android/web/tv/mweb/web_embedded —
web-family clients need a PO token on some networks, mobile/TV usually don't, so
no single client works everywhere). Race events surface as
`BackendResult::PlayerClientEvent` and become toasts.

`deps::resolve_yt_dlp` decides which binary every helper runs: the
`GOOSEMUSIC_YT_DLP` override, else the newer of the app-managed copy and a
`PATH` install. Keep that ordering in mind when debugging "works in my shell but
not in the app" reports — the managed copy lives under the data directory.

A stream that dies with a client-dependent error (`is_client_failure`: missing
format, sign-in/bot/PO-token walls, inaccessible video) retries once after
forgetting the cached client. If that retry also fails with an extractor-shaped
error (`is_outdated_failure`, which excludes content errors like "video
unavailable"), the player raises the "yt-dlp may be out of date" hint once per
failing streak instead of only showing the raw error.

## Artist page

`ViewKind::Artist(ArtistEntry { id, name, source, page })` carries a serializable
`ArtistPageState` (`infrastructure/providers/artist_page.rs`): known per-provider artist ids, the
header, and `sections: [ArtistSection; 4]` indexed by `ArtistSectionKind` (each:
selected provider + `LoadState<SectionContent>`). Section operations
(`start_section_load`, `serve_cached_section`, `merge_kind`, `fail_section`,
`card_thumbs`) live on the type.

`spawn_artist_kinds_fetch(provider, id, kinds)` (`ArtistDataKind`:
Header/Popular/Albums/Playlists/Related) fetches only the requested pieces and
delivers them incrementally — YT/MusicBrainz/Bandcamp/Audius/Last.fm answer in one
call and split it, SoundCloud runs each endpoint as its own tokio task so sections
land (and fail) independently. `open_artist()` loads the source provider's full
page plus a Header-only companion fetch for every other header-capable provider,
in parallel; a section-picker switch serves from cache when covered, else loads
just that kind. Results arrive as `ArtistIdResolved` plus one
`ArtistSectionLoaded` per kind and merge into the section currently selecting that
provider; fetched kinds accumulate per provider in `CachedArtistPage` (page + which
kinds arrived) so switching back is request-free.

Popular tracks double as the view's track list, capped at 8 visible rows so the
list scrolls inside the page. `SectionContent` is also the fetch payload
(`ArtistKindResult`); its `Header` variant is transport-only (a section's state
only ever holds the four content kinds). `ArtistAlbumCard` carries its `Card` plus
the album `badge`/`date`; `AlbumRef` keeps the full `AlbumMeta` for the album
header.

## Custom providers

`presentation/model/custom_provider.rs` + `infrastructure/data/custom_providers.rs`. User-added servers are
`ProviderId::Custom(CustomProviderKind, id)` (`Subsonic`, `Jellyfin` or `S3`) and
live in a process-global registry because dispatch is free functions.
`MusicPlayer.custom_providers` mirrors `custom_providers.json` (monotonic ids,
never reused) and `custom_provider_form` holds the inline Settings add/edit form (a
`CustomProvider` draft plus `id: Option<u64>` while adding, a connection test
dispatched by kind through `providers::test_custom_provider(&CustomProvider)`, and
stale-test replies dropped by rid).

A saved provider's `connection` is a `CustomProviderConnection` enum tagged by
`kind` in JSON: Subsonic/Jellyfin share `HttpConnection` (server URL/username/
password), while `S3Settings` carries endpoint/region/bucket/access key/secret
key/path-style/public-bucket (keys may stay blank on a public bucket).

Saving syncs the registry; deleting falls back `config.default_provider` and pane
`search_provider` to an available provider. Unregistered or kind-mismatched ids
report no capabilities, so old tracks stop playing, downloading and generating
radio.

## Provider on/off

`infrastructure/data/config.rs` `disabled_providers`, edited by the Settings checkboxes
(`presentation/features/settings/view/mod.rs`). Every built-in remote provider and every custom one has a
checkbox. A switched-off provider is only hidden from the *offered* lists —
`providers::all`/`searchable`/`defaultable`/`header_providers` are snapshotted in
a process-global cache (`OFFERED_LISTS`) rebuilt by
`providers::refresh_provider_lists`, which both `set_disabled_providers` and the
custom-registry sync (`custom_providers::set_registry`) call, so the render path
clones a ready list instead of re-deriving it per frame. The artist page's section
pickers filter live instead (`ArtistSectionKind::providers(source)` drops
switched-off providers but keeps `source`, the page's entry provider, so an open
page still names it). `providers::known` still enumerates everything (built-ins +
`custom_servers()`) for cache/migration lookups.

Capabilities are unchanged, so tracks that carry a disabled provider's identity
keep playing; `reconcile_provider_refs` moves `config.default_provider` and pane
`search_provider` to an enabled replacement (and prunes disabled entries for
deleted/custom-edited servers).
