//! Provider dispatch: search, browse, playlists, radio, resolution and downloads.

use std::thread;

use anyhow::{Context, Result};

use super::{
    artist_page,
    artist_page::{ArtistDataKind, ArtistPage, SectionContent},
    audius, bandcamp,
    error::{ErrorKind, ProviderError},
    jellyfin, lastfm, musicbrainz, s3, soundcloud, subsonic,
    types::{
        AlbumMeta, ClientEvent, PlaylistWrite, ProviderId, SearchScope, SearchTab, ServerPlaylist,
    },
    youtube,
};
use crate::{domain::library::Track, infrastructure::data::custom_providers::CustomProviderKind};

/// Provider-scoped search entry point. Dispatches to the per-provider backend
/// and maps results into tracks carrying that provider's id.
pub fn search(
    provider: ProviderId,
    query: &str,
    scope: SearchScope,
    offset: usize,
) -> Result<(Vec<Track>, SearchTab)> {
    match provider {
        ProviderId::YouTube => youtube::search(query, scope, offset),
        ProviderId::SoundCloud => Ok(soundcloud::search(query, scope, offset)),
        ProviderId::MusicBrainz => Ok(musicbrainz::search(query, scope, offset)),
        ProviderId::Bandcamp => bandcamp::search(query, scope, offset),
        ProviderId::Audius => audius::search(query, scope, offset),
        ProviderId::LastFm => lastfm::search(query, scope, offset),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::search(provider, query, scope, offset)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::search(provider, query, scope, offset)
        }
        ProviderId::Custom(CustomProviderKind::S3, _) | ProviderId::Local => {
            Ok((Vec::new(), SearchTab::Songs))
        }
    }
}

/// Pagination for the active search, mirroring [`search`]. The track tabs use
/// each backend's own append path (`YouTube` goes back to yt-dlp,
/// Bandcamp/Last.fm re-run their paged track search), while a card tab is just
/// the next page of the same scope: every provider that offers artist/album/
/// playlist results already takes an offset there. `YouTube`'s card tabs come
/// from a one-shot `InnerTube` search, so it answers with an empty page and the
/// tab is marked exhausted.
pub fn search_more(
    provider: ProviderId,
    query: &str,
    scope: SearchScope,
    offset: usize,
) -> Result<(Vec<Track>, SearchTab)> {
    if !matches!(scope, SearchScope::Songs | SearchScope::Videos) {
        return match provider {
            ProviderId::YouTube | ProviderId::Local => Ok((Vec::new(), scope.into())),
            _ => search(provider, query, scope, offset),
        };
    }
    let tracks = match provider {
        ProviderId::YouTube => youtube::search_more(query, offset)?,
        ProviderId::SoundCloud => soundcloud::search_more(query, offset),
        ProviderId::MusicBrainz => musicbrainz::search_more(query, offset),
        ProviderId::Bandcamp => bandcamp::search_more(query, offset)?,
        ProviderId::Audius => audius::search_more(query, offset)?,
        ProviderId::LastFm => lastfm::search_more(query, offset)?,
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::search_more(provider, query, offset)?
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::search_more(provider, query, offset)?
        }
        ProviderId::Custom(CustomProviderKind::S3, _) | ProviderId::Local => Vec::new(),
    };
    Ok((tracks, scope.into()))
}

/// Drop the cached contents of one server playlist before a manual refresh.
/// Id-based servers always refetch, so only the snapshot backend has anything
/// cached to drop.
pub fn invalidate_server_playlist(provider: ProviderId, id: &str) {
    if let ProviderId::Custom(CustomProviderKind::S3, _) = provider {
        s3::invalidate_playlist(provider, id);
    }
}

/// The tracks a snapshot playlist currently holds locally, so an optimistic
/// add can leave out what the write will skip as already present. Empty for
/// servers whose playlists are id references.
pub fn snapshot_playlist_tracks(provider: ProviderId, id: &str) -> Vec<Track> {
    match provider {
        ProviderId::Custom(CustomProviderKind::S3, _) => s3::snapshot_tracks(provider, id),
        _ => Vec::new(),
    }
}

pub fn forget_server_playlists(provider: ProviderId) {
    if let ProviderId::Custom(CustomProviderKind::S3, _) = provider {
        s3::forget_playlists(provider);
    }
}

/// The ids that address `tracks` on `provider`, plus how many tracks had none.
/// Playlists are written by server id, so a track that was never resolved to
/// this server cannot be added to one of its playlists.
pub(crate) fn playlist_track_ids(provider: ProviderId, tracks: &[Track]) -> (Vec<String>, usize) {
    let mut ids = Vec::with_capacity(tracks.len());
    let mut skipped = 0;
    for track in tracks {
        match track.provider_id(provider) {
            Some(id) if !id.is_empty() => ids.push(id.to_string()),
            _ => skipped += 1,
        }
    }
    (ids, skipped)
}

pub fn browse(
    provider: ProviderId,
    id: &str,
    kind: &str,
) -> Result<(Vec<Track>, Option<AlbumMeta>)> {
    match provider {
        ProviderId::YouTube => youtube::browse(id, kind),
        ProviderId::SoundCloud => Ok((soundcloud::browse(id, kind)?, None)),
        ProviderId::MusicBrainz => Ok((musicbrainz::browse(id, kind)?, None)),
        ProviderId::Bandcamp => bandcamp::browse(id, kind),
        ProviderId::Audius => audius::browse(id, kind),
        ProviderId::LastFm => lastfm::browse(id, kind),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => subsonic::browse(provider, id, kind),
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => jellyfin::browse(provider, id, kind),
        ProviderId::Custom(CustomProviderKind::S3, _) => s3::browse(provider, id, kind),
        ProviderId::Local => Ok((Vec::new(), None)),
    }
}

/// Every playlist on `provider`'s server (empty for providers without one).
pub fn list_playlists(provider: ProviderId) -> Result<Vec<ServerPlaylist>> {
    match provider {
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => subsonic::list_playlists(provider),
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => jellyfin::list_playlists(provider),
        ProviderId::Custom(CustomProviderKind::S3, _) => s3::list_playlists(provider),
        _ => Ok(Vec::new()),
    }
}

/// Append `tracks` to an id-based server playlist. Snapshot playlists keep a
/// position, so they go through [`insert_into_playlist`] instead.
pub fn add_to_playlist(
    provider: ProviderId,
    playlist_id: &str,
    tracks: &[Track],
) -> Result<PlaylistWrite> {
    match provider {
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::add_to_playlist(provider, playlist_id, tracks)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::add_to_playlist(provider, playlist_id, tracks)
        }
        _ => anyhow::bail!("provider does not support playlists"),
    }
}

/// Insert `tracks` at `index` in a snapshot playlist, which is the only kind
/// that can keep a position (an id-based server has no insertion parameter and
/// appends through [`add_to_playlist`]).
pub fn insert_into_playlist(
    provider: ProviderId,
    playlist_id: &str,
    index: usize,
    tracks: &[Track],
) -> Result<PlaylistWrite> {
    match provider {
        ProviderId::Custom(CustomProviderKind::S3, _) => {
            s3::insert_into_playlist(provider, playlist_id, index, tracks)
        }
        _ => anyhow::bail!("provider playlists cannot hold a position"),
    }
}

pub fn remove_from_playlist(
    provider: ProviderId,
    playlist_id: &str,
    positions: &[usize],
) -> Result<usize> {
    match provider {
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::remove_from_playlist(provider, playlist_id, positions)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::remove_from_playlist(provider, playlist_id, positions)
        }
        ProviderId::Custom(CustomProviderKind::S3, _) => {
            s3::remove_from_playlist(provider, playlist_id, positions)
        }
        _ => anyhow::bail!("provider does not support playlists"),
    }
}

/// Rewrite `playlist_id` so its tracks are in the order of `tracks` (which must
/// be the playlist's current contents in the wanted order).
pub fn reorder_playlist(provider: ProviderId, playlist_id: &str, tracks: &[Track]) -> Result<()> {
    match provider {
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::reorder_playlist(provider, playlist_id, tracks)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::reorder_playlist(provider, playlist_id, tracks)
        }
        ProviderId::Custom(CustomProviderKind::S3, _) => {
            s3::reorder_playlist(provider, playlist_id, tracks)
        }
        _ => anyhow::bail!("provider does not support playlists"),
    }
}

pub fn create_playlist(
    provider: ProviderId,
    name: &str,
    tracks: &[Track],
) -> Result<ServerPlaylist> {
    match provider {
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::create_playlist(provider, name, tracks)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::create_playlist(provider, name, tracks)
        }
        ProviderId::Custom(CustomProviderKind::S3, _) => {
            s3::create_playlist(provider, name, tracks)
        }
        _ => anyhow::bail!("provider does not support playlists"),
    }
}

pub fn rename_playlist(provider: ProviderId, playlist_id: &str, name: &str) -> Result<()> {
    match provider {
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::rename_playlist(provider, playlist_id, name)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::rename_playlist(provider, playlist_id, name)
        }
        ProviderId::Custom(CustomProviderKind::S3, _) => {
            s3::rename_playlist(provider, playlist_id, name)
        }
        _ => anyhow::bail!("provider does not support playlists"),
    }
}

pub fn delete_playlist(provider: ProviderId, playlist_id: &str) -> Result<()> {
    match provider {
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::delete_playlist(provider, playlist_id)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::delete_playlist(provider, playlist_id)
        }
        ProviderId::Custom(CustomProviderKind::S3, _) => s3::delete_playlist(provider, playlist_id),
        _ => anyhow::bail!("provider does not support playlists"),
    }
}

/// One artist-page section fetch result: the kind and its data (or error).
/// See [`spawn_artist_kinds_fetch`].
pub struct ArtistKindResult(
    pub ArtistDataKind,
    pub Result<SectionContent, ProviderError>,
);

/// Fetch each requested kind of `provider`'s artist page on a background
/// thread, delivering one [`ArtistKindResult`] per kind as soon as its data
/// is available (via the returned channel). Providers that get everything in
/// one call (`YouTube`, `MusicBrainz`) send all kinds after that call;
/// `SoundCloud`'s independent endpoints deliver incrementally, so a failing
/// section does not blank the others.
pub fn spawn_artist_kinds_fetch(
    provider: ProviderId,
    id: &str,
    kinds: &'static [ArtistDataKind],
) -> std::sync::mpsc::Receiver<ArtistKindResult> {
    let (tx, rx) = std::sync::mpsc::channel();
    let id = id.to_string();
    thread::spawn(move || {
        if provider == ProviderId::SoundCloud {
            soundcloud::fetch_artist_kinds(&id, kinds, &tx);
        } else {
            // One-shot providers: a single request answers every kind; split
            // it into per-kind payloads and send them all at once. When
            // YouTube's popular tracks still lack durations/view counts (e.g.
            // the fallback top-songs rows), a yt-dlp enrichment pass runs AFTER
            // the fan-out (it takes seconds) and resends Popular so the page
            // never waits on it.
            let result = match provider {
                ProviderId::YouTube => youtube::fetch_artist_page(&id, kinds),
                ProviderId::MusicBrainz => musicbrainz::fetch_artist_page(&id, kinds),
                ProviderId::Bandcamp => bandcamp::fetch_artist_page(&id, kinds),
                ProviderId::Audius => audius::fetch_artist_page(&id, kinds),
                ProviderId::LastFm => lastfm::fetch_artist_page(&id, kinds),
                ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
                    subsonic::fetch_artist_page(provider, &id, kinds)
                }
                ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
                    jellyfin::fetch_artist_page(provider, &id, kinds)
                }
                _ => Ok(artist_page::ArtistPage::default()),
            }
            .map_err(ProviderError::from);
            for &kind in kinds {
                let data = match &result {
                    Ok(page) => single_kind_data(page, kind).map_or_else(
                        || {
                            Err(ProviderError::new(
                                ErrorKind::Other,
                                format!("No {kind:?} data"),
                            ))
                        },
                        Ok,
                    ),
                    Err(e) => Err(e.clone()),
                };
                let _ = tx.send(ArtistKindResult(kind, data));
            }
            if provider == ProviderId::YouTube {
                if let Ok(page) = &result {
                    if ArtistDataKind::Popular.wanted(kinds)
                        && youtube::needs_enrichment(&page.popular)
                    {
                        let mut page = page.clone();
                        youtube::enrich_track_metadata(&mut page.popular);
                        let _ = tx.send(ArtistKindResult(
                            ArtistDataKind::Popular,
                            Ok(SectionContent::Tracks(page.popular)),
                        ));
                    }
                }
            }
        }
    });
    rx
}

/// Project `page` down to just `kind`'s data. `None` means the page has no
/// data for that kind (e.g. no header) — the kind is skipped rather than
/// cached as covered with empty content.
fn single_kind_data(page: &ArtistPage, kind: ArtistDataKind) -> Option<SectionContent> {
    use artist_page::SectionContent as C;
    match kind {
        ArtistDataKind::Header => page
            .header
            .clone()
            .map(|header| C::Header(Box::new(header))),
        ArtistDataKind::Popular => Some(C::Tracks(page.popular.clone())),
        ArtistDataKind::Albums => Some(C::Albums(page.albums.clone())),
        ArtistDataKind::Playlists => Some(C::Playlists(page.playlists.clone())),
        ArtistDataKind::Related => Some(C::Related(page.related.clone())),
    }
}

/// Probe a candidate custom-provider configuration without saving it. Used by
/// the Settings form's "Test connection" button.
pub fn test_custom_provider(
    provider: &crate::infrastructure::data::custom_providers::CustomProvider,
) -> Result<String> {
    match provider.kind() {
        CustomProviderKind::Subsonic => {
            let http = provider.http().context("not an HTTP provider")?;
            subsonic::test_connection(&http.server_url, &http.username, &http.password)
        }
        CustomProviderKind::Jellyfin => {
            let http = provider.http().context("not an HTTP provider")?;
            jellyfin::test_connection(&http.server_url, &http.username, &http.password)
        }
        CustomProviderKind::S3 => s3::test_connection(provider),
    }
}

/// Resolve an artist name to that provider's artist id (used to lazily open
/// a page section on a provider whose id isn't known yet). Returns
/// `Ok(None)` when no match was found.
pub fn resolve_artist_id(provider: ProviderId, name: &str) -> Result<Option<String>> {
    match provider {
        ProviderId::YouTube => youtube::resolve_artist_id(name),
        ProviderId::SoundCloud => soundcloud::resolve_artist_id(name),
        ProviderId::MusicBrainz => musicbrainz::resolve_artist_id(name),
        ProviderId::Bandcamp => bandcamp::resolve_artist_id(name),
        ProviderId::Audius => audius::resolve_artist_id(name),
        ProviderId::LastFm => lastfm::resolve_artist_id(name),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::resolve_artist_id(provider, name)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::resolve_artist_id(provider, name)
        }
        _ => Ok(None),
    }
}

/// Build a song radio from a provider id.
pub fn radio_song(provider: ProviderId, id: &str) -> Result<Vec<Track>> {
    match provider {
        ProviderId::YouTube => youtube::radio_song(id),
        ProviderId::LastFm => lastfm::radio_song(id),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => subsonic::radio_song(provider, id),
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => jellyfin::radio_song(provider, id),
        _ => Ok(Vec::new()),
    }
}

/// Build an artist radio from a provider browse id.
pub fn radio_artist(provider: ProviderId, id: &str) -> Result<Vec<Track>> {
    match provider {
        ProviderId::YouTube => youtube::radio_artist(id),
        ProviderId::LastFm => lastfm::radio_artist(id),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => subsonic::radio_artist(provider, id),
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => jellyfin::radio_artist(provider, id),
        _ => Ok(Vec::new()),
    }
}

/// Resolve a logical track (title/artist) to this provider's track by
/// searching. Returns the full resolved `Track` (carrying that provider's
/// id/url plus its duration/thumbnail/album) so the rich metadata survives
/// the resolution; returns `Ok(None)` if no match was found or the provider
/// cannot resolve (e.g. `Local`), and `Err` only on a genuine provider
/// failure. Drives the "play via / download from [provider]" flow.
pub fn resolve_id(provider: ProviderId, track: &Track) -> Result<Option<Track>> {
    match provider {
        ProviderId::YouTube => youtube::resolve_id(track),
        ProviderId::SoundCloud => soundcloud::resolve_id(track),
        ProviderId::MusicBrainz => musicbrainz::resolve_id(track),
        ProviderId::Bandcamp => bandcamp::resolve_id(track),
        ProviderId::Audius => audius::resolve_id(track),
        ProviderId::LastFm => lastfm::resolve_id(track),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::resolve_id(provider, track)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::resolve_id(provider, track)
        }
        _ => Ok(None),
    }
}

/// Download a track's audio for `provider` into `download_dir`. The track must
/// already carry that provider's id/url. `emit` receives the player-client
/// race events (`YouTube` only; other providers ignore it).
pub fn download(
    provider: ProviderId,
    track: &Track,
    download_dir: &std::path::Path,
    emit: &dyn Fn(ClientEvent),
) -> Result<String> {
    match provider {
        ProviderId::YouTube => {
            let url = track
                .provider_url(provider)
                .unwrap_or_else(|| track.primary_url());
            youtube::download(url, download_dir, emit)
        }
        ProviderId::SoundCloud => soundcloud::download(track, download_dir),
        ProviderId::Bandcamp => bandcamp::download(track, download_dir),
        ProviderId::Audius => audius::download(track, download_dir),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            subsonic::download(provider, track, download_dir)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            jellyfin::download(provider, track, download_dir)
        }
        _ => anyhow::bail!("provider does not support downloading"),
    }
}
