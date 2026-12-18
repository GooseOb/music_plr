# Changelog

All notable user-facing changes to goosemusic are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This file is the source of truth for GitHub release notes: the `Release`
workflow extracts the section matching the tag and prepends it to the release
body. `generate_release_notes` stays on, so GitHub still appends the
auto-generated compare link below it.

## [Unreleased]

### Fixed

- Reduced latency between playback start, end, error and the UI reflecting it.

## [1.8.3] - 2026-12-16

### Fixed

- When starting a new song: progress is reset, loader is shown instead of the pause button (that had no effect).

## [1.8.2] - 2026-12-14

### Added

- Date picker for date inputs.

### Changed

- Lyrics is now not an overlay but a separate view, so it's part of the nav history.

### Fixed

- Drop indicator line is now visible in track lists (v[1.7.1] regression)
- Selectable mode in lyrics not allowing to select another mode or provider.

## [1.8.1] - 2026-12-12

### Removed

- Palette query history: ArrowUp no longer recalls the previous query.

## [1.8.0] - 2026-12-11

### Added

- Statistics (off by default): listening time, plays, top tracks/albums/artists/genres, activity charts by selected period of time.

## [1.7.4] - 2026-12-07

### Added

- Text selected in inputs, text editors and lyric rows is published to the system primary selection, so other apps can read it. Selection lyric lines is also recognized as text selection.

## [1.7.3] - 2026-12-06

### Added

- Swedish translation.
- Command palette: `=` mode for setting any value, mode markers and `Tab` cycling, fuzzy ranking, recent commands, and saved query history.
- Like/unlike in the track context menu.
- Seven more palette commands: shuffle queue, reveal now playing, create playlist, refresh Home and server playlists, next provider and next scope.

### Changed

- Theme names in Settings are localized; palette theme values stay `dark` / `light` in every language.

## [1.7.2] - 2026-12-06

### Fixed

- Crash when focusing or navigating the queue with only one track.
- Editing a trashed track could drop it from the trash bin's internal index, making it playable again.
- Cached audio size and cache-limit accounting when a cached file changes or is truncated.
- Results could land in the wrong pane after splitting a pane.
- Saving a card as a playlist could fill an unrelated playlist if playlists changed while it was loading.
- "Load More" could append results for text typed but not submitted in the search bar.
- Search in Recently Played missed entries after the list wrapped around.
- Saving a card from a different provider with the same id could unsave the existing library entry instead.

## [1.7.1] - 2026-11-29

### Added

- Shuffle button in the Up Next queue header that randomly reorders the queue.
- "Check for dependency updates on startup" checkbox in Settings.

### Changed

- Number of tracks is displayed in local playlist header instead of "Local files", which might've been misleading - tracks are not stored locally.
- App-managed `yt-dlp` installs the latest version by default rather than a specific one.

## [1.7.0] - 2026-11-23

### Added

- Support storing playlists in S3-compatible storages.

### Fixed

- Genius requests failing.

## [1.6.1] - 2026-11-20

### Fixed

- Lyrics AI translation race condition. Now "Cancel" cancels the request and "Hide" only hides the window.

## [1.6.0] - 2026-11-15

### Added

- Audius provider.
- NetEase Lyrics provider.
- Configurable default lyrics provider.
- Disabling lyrics providers in settings.
- Lyrics refresh button in lyrics view.

### Fixed

- Lag between clicking a lyric and it becoming active.
- No more loading for cached lyrics, only non-cached lyrics are fetched.

## [1.5.6] - 2026-11-10

### Fixed

- If opened regular youtube channel as artist page, "Most popular songs" section is populated with music videos instead of being empty.

### Changed

- "Clear cache" works for all selected tracks.
- "Most popular songs" section is of fixed height and scrollable.

## [1.5.5] - 2026-11-09

### Fixed

- Long thumbnails loading for long lists on startup.

## [1.5.4] - 2026-11-08

### Changed

- Migrated from ytmusicapi to innertube-rs.

### Removed

- Python and ytmusicapi dependencies.

## [1.5.3] - 2026-11-07

### Changed

- Queue icon size increased.
- Set build options for better size reduction.

### Fixed

- Removed gap in track row trailing items before the trash icon if not downloaded or cached.

## [1.5.2] - 2026-11-06

### Added

- Support for multiple track authors.

### Fixed

- App crashing when dragging from queue.
- Disabled providers are no longer shown on artist page unless provider is the source.
- Some strings in Belarusian translation.

## [1.5.1] - 2026-11-05

### Added

- Now playing track source is persisted across app restarts.

### Fixed

- Home page is supported as now playing source.
- Translations.

## [1.5.0] - 2026-11-05

### Added

- Home page: the launch view with a continue-listening strip, recently played tracks, playlists, saved library items and downloads, and per-provider shelves of picks and new releases; it opens from its cache and refreshes in the background.
- Custom providers for Subsonic-compatible servers (Navidrome, Airsonic, Gonic) and Jellyfin: add, edit, test, and delete them in Settings, then use them for search, playback, downloads, radio, album and playlist browsing, and artist pages.
- Playlists on those servers can be managed from the sidebar: each server's playlists are listed under its own header with new-playlist and refresh buttons. Create, rename and delete playlists, add and remove tracks, and reorder them by drag. Writes apply on the server right away, a failed write rolls the view back, and open pages always refetch their contents so they follow the server's state. Playlist pages and the Home rail show the playlist's cover art. Dropping a playlist or album card on its server's playlist list creates it there, and a server playlist dropped on the local list is copied into a local playlist.
- Providers can be disabled in Settings. Switched-off providers disappear from the search bar, context menus and the other pickers, while tracks that already use them keep playing and downloading.
- Load More also pages artist, album and playlist search results like it does songs.

### Changed

- Escape no longer redirects to the search page.
- Local playlist view looks more like browse view.

### Removed

- The Search button from the sidebar; every pane keeps its own search bar, focused with `/`.

### Fixed

- The first play of an uncached stream now starts even when its download finishes before playback is initialized.
- Last.fm artist pages, related artists and artist search results load the artist's real artwork (its top album's cover when none exists) instead of the placeholder image everywhere.

## [1.4.1] - 2026-11-01

### Fixed

Context menu position in "Most popular songs" in artist view.

## [1.4.0] - 2026-10-31

### Added

- Amount of space used by cache in settings.
- Checkbox for checking for updates on startup.

### Changed

- Replaced "Keyboard shortcuts" dialog with fuzzy-searched action palette.

## [1.3.20] - 2026-10-30

### Fixed

Track row padding

## [1.3.19] - 2026-10-29

### Fixed

#### Localization

- "{n} plays" on tracks is count-aware (e.g. "1 play" instead of "1 plays").
- Destination in notification text e.g. "Queue: added 5 tracks" instead of "Added 5 tracks to Queue" for languages where case is not nominative.
- The local provider is translated ("Local files" in English) instead of a hardcoded "Local" in toasts, menus, the Edit popup and the default-provider picker.
- Failures from search, downloads, artist pages, resolve and Edit Track say what went wrong in your language — network trouble, rate limiting, a sign-in wall, missing content, a missing yt-dlp/Python install, or an unreadable response — instead of showing the provider's raw English message. Unrecognized failures still show that message.
- Arabic reads right to left: the sidebar moves to the right, every row mirrors (icons lead on the right), text and text inputs align right, chips and labels start from the right edge, list content still clears the scrollbar on the right, page actions hug the block's outer edge, and back/forward, skip and chevron arrows point along the reading direction. Context menus mirror with them — labels sit beside their icon at the reading edge and a submenu opens to the left.

### Changed

- In-list search, the playlist jumper, search history and the AI model filter ignore accents, case and script: "bjork" finds "Björk", "zolc" finds "Żółć", "strasse" finds "Straße", and Latin input finds Cyrillic titles ("kino", "korolev", "kyiv") while Cyrillic input finds Latin ones.

## [1.3.18] - 2026-10-29

### Fixed

- "Translate with AI" works with non-synced lyrics.
- Jump playlist dialog closes when Escape is pressed.
- "Add to queue" on empty queue does not crash the app anymore.
- Track list no longer looks empty in some cases.

## [1.3.17] - 2026-10-28

### Fixed

- No longer uses 100% CPU on ALSA worker issues.
- A little performance and size improvement due to removing unused iced features.

## [1.3.16] - 2026-10-19

### Added

- On artist page, section list items are now draggable (into library or playlists).
- Changing the source track in edit track dialog via "Manual search" button.
- Context menu for albums, artists, and playlists.
- "Open in browser" context menu item for tracks, albums, artists, and playlists.

### Changed

- Adjusted position of navigation buttons and queue panel tab buttons to be aligned with search bar.

## [1.3.15] - 2026-10-16

### Fixed

Context menu position in scrolled lists is now correct.

## [1.3.14] - 2026-10-15

### Changed

- Playback progress bar is now more smooth.
- Reduced amount of rerenders, potentially reducing CPU usage.

## [1.3.13] - 2026-10-11

### Fixed

Plain lyrics are now displayed correctly when synced lyrics are not available.

## [1.3.12] - 2026-10-10

### Fixed

- Clicking artist on track rows in queue panel now redirects to the artist page.

## [1.3.11] - 2026-10-08

### Added

- Trashbin for tracks to be autoskipped: Separate tab in navigation with trashed tracklist and items in context menu to add/remove tracks from the trashbin.

### Fixed

- Right-clicking a track in the Queue or Recently Played panel no longer crashes the app.

## [1.3.10] - 2026-10-06

### Fixed

- "Go to artist" on a regular youtube channel now opens the artist page with channel data instead of showing errors.
- "Most popular songs" on YouTube artist pages now shows play counts and durations instead of hiding them.

## [1.3.9] - 2026-10-01

### Added

- Like button in playbar and track rows.
- "Save to playlist" button in browse view.

### Changed

- Radio view now matches the browse view layout.
- Adding and jumping to a playlist now use the same dialog.

## [1.3.8] - 2026-09-30

### Changed

- Python dependencies are now installed into a venv instead of globally.
- Streaming is quality-aware.

## [1.3.7] - 2026-09-27

### Fixed

- Clearing non-main list selection on navigation.
- Selection ordering; Ctrl+C / Ctrl+V now respect the hovered list.

[Unreleased]: https://github.com/GooseOb/music_plr/compare/v1.8.3...HEAD
[1.8.3]: https://github.com/GooseOb/music_plr/compare/v1.8.2...v1.8.3
[1.8.2]: https://github.com/GooseOb/music_plr/compare/v1.8.1...v1.8.2
[1.8.1]: https://github.com/GooseOb/music_plr/compare/v1.8.0...v1.8.1
[1.8.0]: https://github.com/GooseOb/music_plr/compare/v1.7.4...v1.8.0
[1.7.4]: https://github.com/GooseOb/music_plr/compare/v1.7.3...v1.7.4
[1.7.3]: https://github.com/GooseOb/music_plr/compare/v1.7.2...v1.7.3
[1.7.2]: https://github.com/GooseOb/music_plr/compare/v1.7.1...v1.7.2
[1.7.1]: https://github.com/GooseOb/music_plr/compare/v1.7.0...v1.7.1
[1.7.0]: https://github.com/GooseOb/music_plr/compare/v1.6.1...v1.7.0
[1.6.1]: https://github.com/GooseOb/music_plr/compare/v1.6.0...v1.6.1
[1.6.0]: https://github.com/GooseOb/music_plr/compare/v1.5.6...v1.6.0
[1.5.6]: https://github.com/GooseOb/music_plr/compare/v1.5.5...v1.5.6
[1.5.5]: https://github.com/GooseOb/music_plr/compare/v1.5.4...v1.5.5
[1.5.4]: https://github.com/GooseOb/music_plr/compare/v1.5.3...v1.5.4
[1.5.3]: https://github.com/GooseOb/music_plr/compare/v1.5.2...v1.5.3
[1.5.2]: https://github.com/GooseOb/music_plr/compare/v1.5.1...v1.5.2
[1.5.1]: https://github.com/GooseOb/music_plr/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/GooseOb/music_plr/compare/v1.4.1...v1.5.0
[1.4.1]: https://github.com/GooseOb/music_plr/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/GooseOb/music_plr/compare/v1.3.20...v1.4.0
[1.3.20]: https://github.com/GooseOb/music_plr/compare/v1.3.19...v1.3.20
[1.3.19]: https://github.com/GooseOb/music_plr/compare/v1.3.18...v1.3.19
[1.3.18]: https://github.com/GooseOb/music_plr/compare/v1.3.17...v1.3.18
[1.3.17]: https://github.com/GooseOb/music_plr/compare/v1.3.16...v1.3.17
[1.3.16]: https://github.com/GooseOb/music_plr/compare/v1.3.15...v1.3.16
[1.3.15]: https://github.com/GooseOb/music_plr/compare/v1.3.14...v1.3.15
[1.3.14]: https://github.com/GooseOb/music_plr/compare/v1.3.13...v1.3.14
[1.3.13]: https://github.com/GooseOb/music_plr/compare/v1.3.12...v1.3.13
[1.3.12]: https://github.com/GooseOb/music_plr/compare/v1.3.11...v1.3.12
[1.3.11]: https://github.com/GooseOb/music_plr/compare/v1.3.10...v1.3.11
[1.3.10]: https://github.com/GooseOb/music_plr/compare/v1.3.9...v1.3.10
[1.3.9]: https://github.com/GooseOb/music_plr/compare/v1.3.8...v1.3.9
[1.3.8]: https://github.com/GooseOb/music_plr/compare/v1.3.7...v1.3.8
[1.3.7]: https://github.com/GooseOb/music_plr/compare/v1.3.6...v1.3.7
