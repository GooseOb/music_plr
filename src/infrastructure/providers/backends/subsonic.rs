//! Subsonic / `OpenSubsonic` backend for user-configured servers
//! (`Navidrome`, `Airsonic`, `Gonic`, …). Every custom provider is one
//! `ProviderId::Custom(CustomProviderKind::Subsonic, id)` entry backed by
//! [`custom_providers`].

use anyhow::{Context, Result};
use opensubsonic::{
    AlbumListOptions, AlbumListType, Auth, Client, RandomSongsOptions, Search3Options,
    StreamOptions, UpdatePlaylistOptions,
};

use crate::{
    domain::{
        catalog::{
            AlbumMeta, CardData, PlaylistWrite, ProviderId, SearchScope, ServerPlaylist, TrackAlbum,
        },
        library::Track,
    },
    infrastructure::{
        data::{
            custom_providers,
            custom_providers::{CustomProvider, CustomProviderKind},
            library::LibraryKind,
        },
        providers::{
            download_file_path, ArtistAlbumCard, ArtistDataKind, ArtistHeader, ArtistPage,
            ErrorKind, RelatedArtistCard, SearchTab,
        },
    },
};

const PAGE_SIZE: i32 = 10;
const THUMB_SIZE: i32 = 300;
/// Artwork size for the artist header, which is drawn as a page hero rather
/// than as a card thumbnail.
const HEADER_SIZE: i32 = 800;
const TOP_SONGS_SIZE: i32 = 50;
const RADIO_SIZE: i32 = 50;

fn configured(provider: ProviderId) -> Result<CustomProvider> {
    let ProviderId::Custom(CustomProviderKind::Subsonic, id) = provider else {
        anyhow::bail!("not a custom Subsonic provider");
    };
    custom_providers::get(id)
        .filter(|config| config.kind() == CustomProviderKind::Subsonic)
        .with_context(|| format!("Subsonic provider {id} is not configured"))
}

fn make_client(provider: &CustomProvider) -> Result<Client> {
    let http = provider.http().context("not an HTTP provider")?;
    client_for(&http.server_url, &http.username, &http.password)
}

fn client_for(server_url: &str, username: &str, password: &str) -> Result<Client> {
    Client::new(server_url, Auth::token(username, password))
        .map(|client| client.with_client_name("goosemusic"))
        .map_err(anyhow::Error::from)
}

fn block_on<T>(
    future: impl std::future::Future<Output = Result<T, opensubsonic::Error>>,
) -> Result<T> {
    crate::infrastructure::providers::block_on("Subsonic", future)
}

fn stream_url(client: &Client, id: &str) -> String {
    client
        .stream_url(id, &StreamOptions::new())
        .map(|url| url.to_string())
        .unwrap_or_default()
}

fn cover_url(client: &Client, cover_art: Option<&str>) -> String {
    cover_url_sized(client, cover_art, THUMB_SIZE)
}

fn cover_url_sized(client: &Client, cover_art: Option<&str>, size: i32) -> String {
    cover_art
        .and_then(|id| client.cover_art_url(id, Some(size)).ok())
        .map(|url| url.to_string())
        .unwrap_or_default()
}

fn child_artists(child: &opensubsonic::data::Child) -> (Vec<String>, Vec<String>) {
    if let Some(artists) = child.artists.as_ref().filter(|a| !a.is_empty()) {
        return (
            artists.iter().map(|a| a.name.clone()).collect(),
            artists.iter().map(|a| a.id.clone()).collect(),
        );
    }
    let name = child
        .artist
        .clone()
        .or_else(|| child.display_artist.clone())
        .unwrap_or_default();
    let ids = child.artist_id.iter().cloned().collect();
    (vec![name], ids)
}

fn child_identifies_artist(child: &opensubsonic::data::Child, id: &str) -> bool {
    if let Some(artists) = child.artists.as_ref().filter(|a| !a.is_empty()) {
        return artists.iter().any(|artist| artist.id == id);
    }
    child.artist_id.as_deref() == Some(id)
}

fn track_from_child(
    provider: ProviderId,
    client: &Client,
    child: &opensubsonic::data::Child,
) -> Track {
    let album = child.album.as_ref().map(|name| TrackAlbum {
        name: name.clone(),
        id: child.album_id.clone().unwrap_or_default(),
    });
    let (artists, artist_ids) = child_artists(child);
    let mut track = Track::from_provider_artists(
        provider,
        child.id.clone(),
        stream_url(client, &child.id),
        child.title.clone(),
        artists,
        child.duration.unwrap_or(0).max(0) as u32,
        cover_url(client, child.cover_art.as_deref()),
        album,
        artist_ids,
    );
    let genres = child
        .genre
        .iter()
        .cloned()
        .chain(child.genres.iter().flatten().map(|g| g.name.clone()));
    track.set_provider_genres(provider, genres);
    track
}

fn artist_card(
    client: &Client,
    provider: ProviderId,
    artist: &opensubsonic::data::ArtistId3,
) -> CardData {
    CardData::new(
        LibraryKind::Artist,
        provider,
        artist.id.clone(),
        artist.name.clone(),
        artist
            .album_count
            .map(|count| format!("{count} albums"))
            .unwrap_or_default(),
        cover_url(client, artist.cover_art.as_deref()),
        "",
    )
}

fn album_card(
    client: &Client,
    provider: ProviderId,
    album: &opensubsonic::data::AlbumId3,
) -> CardData {
    CardData::new(
        LibraryKind::Album,
        provider,
        album.id.clone(),
        album.name.clone(),
        album.artist.clone().unwrap_or_default(),
        cover_url(client, album.cover_art.as_deref()),
        "",
    )
}

fn album_list(client: &Client, list_type: AlbumListType) -> Vec<opensubsonic::data::AlbumId3> {
    let options = AlbumListOptions::new().size(20);
    block_on(client.get_album_list2(list_type, &options)).unwrap_or_default()
}

fn album_cards(
    client: &Client,
    provider: ProviderId,
    albums: &[opensubsonic::data::AlbumId3],
) -> Vec<CardData> {
    albums
        .iter()
        .map(|album| album_card(client, provider, album))
        .collect()
}

/// A time-seeded shuffle, so a large library's artist row shows a different
/// slice on every refresh without pulling in an RNG dependency.
fn shuffle<T>(items: &mut [T]) {
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |elapsed| elapsed.as_nanos() as u64)
        | 1;
    for index in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let swap_with = (state % (index as u64 + 1)) as usize;
        items.swap(index, swap_with);
    }
}

/// Artist cards from the server's artist index, in a shuffled order so the row
/// isn't permanently stuck on the first page of an alphabetical list.
fn artist_cards(client: &Client, provider: ProviderId) -> Vec<CardData> {
    let Ok(artists) = block_on(client.get_artists(None)) else {
        return Vec::new();
    };
    let mut artists: Vec<opensubsonic::data::ArtistId3> = artists
        .index
        .into_iter()
        .flat_map(|index| index.artist)
        .collect();
    shuffle(&mut artists);
    artists
        .iter()
        .take(20)
        .map(|artist| artist_card(client, provider, artist))
        .collect()
}

/// Home rows: the server's newest, recently played, most played and starred
/// album lists, a random album sample and its artist index. One failing list
/// just drops that row.
pub fn home_sections(provider: ProviderId) -> Result<Vec<crate::domain::catalog::HomeSection>> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let mut rows = Vec::new();
    for (kind, list_type) in [
        (
            crate::domain::catalog::HomeSectionKind::RecentlyAdded,
            AlbumListType::Newest,
        ),
        (
            crate::domain::catalog::HomeSectionKind::RecentlyPlayed,
            AlbumListType::Recent,
        ),
        (
            crate::domain::catalog::HomeSectionKind::MostPlayed,
            AlbumListType::Frequent,
        ),
        (
            crate::domain::catalog::HomeSectionKind::Starred,
            AlbumListType::Starred,
        ),
    ] {
        let albums = album_list(&client, list_type);
        rows.push((
            kind,
            crate::domain::catalog::HomeSectionData::Cards(album_cards(&client, provider, &albums)),
        ));
    }

    let random = album_list(&client, AlbumListType::Random);
    rows.push((
        crate::domain::catalog::HomeSectionKind::Discover,
        crate::domain::catalog::HomeSectionData::Cards(album_cards(&client, provider, &random)),
    ));
    rows.push((
        crate::domain::catalog::HomeSectionKind::Artists,
        crate::domain::catalog::HomeSectionData::Cards(artist_cards(&client, provider)),
    ));
    Ok(crate::infrastructure::providers::home::provider_sections(
        provider, rows,
    ))
}

fn playlist_card(
    client: &Client,
    provider: ProviderId,
    playlist: &opensubsonic::data::Playlist,
) -> CardData {
    CardData::new(
        LibraryKind::Playlist,
        provider,
        playlist.id.clone(),
        playlist.name.clone(),
        playlist
            .song_count
            .map(|count| format!("{count} songs"))
            .unwrap_or_default(),
        cover_url(client, playlist.cover_art.as_deref()),
        "",
    )
}

fn search_artists(
    client: &Client,
    query: &str,
    offset: i32,
) -> Result<Vec<opensubsonic::data::ArtistId3>> {
    if query.is_empty() {
        return Ok(block_on(client.get_artists(None))?
            .index
            .into_iter()
            .flat_map(|index| index.artist)
            .skip(offset.max(0) as usize)
            .take(PAGE_SIZE as usize)
            .collect());
    }
    Ok(block_on(
        client.search3(
            query,
            &Search3Options::new()
                .artist_count(PAGE_SIZE)
                .artist_offset(offset),
        ),
    )?
    .artist)
}

/// Search songs, artists, albums or playlists. A blank query browses a random
/// sample of the server's library instead.
pub fn search(
    provider: ProviderId,
    query: &str,
    scope: SearchScope,
    offset: usize,
) -> Result<(Vec<Track>, SearchTab)> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let query = query.trim();
    let offset = i32::try_from(offset).unwrap_or(i32::MAX);
    let blank = query.is_empty();

    match scope {
        SearchScope::Songs => {
            let songs = if blank {
                block_on(client.get_random_songs(&RandomSongsOptions::new().size(PAGE_SIZE)))?
            } else {
                block_on(
                    client.search3(
                        query,
                        &Search3Options::new()
                            .song_count(PAGE_SIZE)
                            .song_offset(offset),
                    ),
                )?
                .song
            };
            Ok((
                songs
                    .iter()
                    .map(|song| track_from_child(provider, &client, song))
                    .collect(),
                SearchTab::Songs,
            ))
        }
        SearchScope::Artists => {
            let artists = search_artists(&client, query, offset)?;
            Ok((
                Vec::new(),
                SearchTab::Artists(
                    artists
                        .iter()
                        .map(|artist| artist_card(&client, provider, artist))
                        .collect(),
                ),
            ))
        }
        SearchScope::Albums => {
            let albums = if blank {
                block_on(client.get_album_list2(
                    AlbumListType::Newest,
                    &AlbumListOptions::new().size(PAGE_SIZE).offset(offset),
                ))?
            } else {
                block_on(
                    client.search3(
                        query,
                        &Search3Options::new()
                            .album_count(PAGE_SIZE)
                            .album_offset(offset),
                    ),
                )?
                .album
            };
            Ok((
                Vec::new(),
                SearchTab::Albums(
                    albums
                        .iter()
                        .map(|album| album_card(&client, provider, album))
                        .collect(),
                ),
            ))
        }
        SearchScope::Playlists => {
            let playlists = block_on(client.get_playlists(None))?;
            let needle = query.to_lowercase();
            Ok((
                Vec::new(),
                SearchTab::Playlists(
                    playlists
                        .iter()
                        .filter(|playlist| blank || playlist.name.to_lowercase().contains(&needle))
                        .skip(offset.max(0) as usize)
                        .take(PAGE_SIZE as usize)
                        .map(|playlist| playlist_card(&client, provider, playlist))
                        .collect(),
                ),
            ))
        }
        SearchScope::Videos => Ok((Vec::new(), SearchTab::Videos)),
    }
}

/// Next page of song results ("Load More").
pub fn search_more(provider: ProviderId, query: &str, offset: usize) -> Result<Vec<Track>> {
    // A blank query is a browse and never paginates.
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    Ok(search(provider, query, SearchScope::Songs, offset)?.0)
}

/// Drill into an album (`kind == "album"`) or a playlist.
pub fn browse(
    provider: ProviderId,
    id: &str,
    kind: &str,
) -> Result<(Vec<Track>, Option<AlbumMeta>)> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    match kind {
        "album" => {
            let album = block_on(client.get_album(id))?;
            let meta = AlbumMeta {
                badge: "Album".to_string(),
                date: album.year.map(|year| year.to_string()).unwrap_or_default(),
                thumbnail: cover_url(&client, album.cover_art.as_deref()),
            };
            let tracks = album
                .song
                .iter()
                .map(|song| track_from_child(provider, &client, song))
                .collect();
            Ok((tracks, Some(meta)))
        }
        "playlist" => {
            let playlist = block_on(client.get_playlist(id))?;
            let tracks = playlist
                .entry
                .iter()
                .map(|song| track_from_child(provider, &client, song))
                .collect();
            Ok((tracks, None))
        }
        _ => Ok((Vec::new(), None)),
    }
}

/// Every playlist on the server, for the sidebar index. `songCount` is the
/// server's own count, so the row needs no contents fetch.
pub fn list_playlists(provider: ProviderId) -> Result<Vec<ServerPlaylist>> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    Ok(block_on(client.get_playlists(None))?
        .into_iter()
        .map(|playlist| ServerPlaylist {
            id: playlist.id,
            name: playlist.name,
            track_count: playlist.song_count.unwrap_or(0).max(0) as usize,
            thumbnail: cover_url(&client, playlist.cover_art.as_deref()),
        })
        .collect())
}

/// Append tracks to an existing playlist. Tracks that carry no id on this
/// server are reported as skipped rather than silently dropped.
pub fn add_to_playlist(
    provider: ProviderId,
    playlist_id: &str,
    tracks: &[Track],
) -> Result<PlaylistWrite> {
    let (ids, skipped) = crate::infrastructure::providers::playlist_track_ids(provider, tracks);
    if ids.is_empty() {
        return Ok(PlaylistWrite { added: 0, skipped });
    }
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let options = UpdatePlaylistOptions::new().add_songs(ids.clone());
    block_on(client.update_playlist(playlist_id, &options))?;
    Ok(PlaylistWrite {
        added: ids.len(),
        skipped,
    })
}

/// Remove the entries at `positions` (0-based, as the caller last saw them).
/// The playlist is refetched first so the indexes match the server's current
/// order, and they are sent descending so each removal cannot shift a lower
/// one that has not been applied yet.
pub fn remove_from_playlist(
    provider: ProviderId,
    playlist_id: &str,
    positions: &[usize],
) -> Result<usize> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let playlist = block_on(client.get_playlist(playlist_id))?;
    let mut indexes: Vec<i32> = positions
        .iter()
        .filter(|&&position| position < playlist.entry.len())
        .filter_map(|&position| i32::try_from(position).ok())
        .collect();
    indexes.sort_unstable_by(|a, b| b.cmp(a));
    indexes.dedup();
    if indexes.is_empty() {
        return Ok(0);
    }
    let removed = indexes.len();
    let options = UpdatePlaylistOptions::new().remove_indexes(indexes);
    block_on(client.update_playlist(playlist_id, &options))?;
    Ok(removed)
}

/// Rewrite the playlist's song order. Subsonic has no move endpoint: passing
/// the wanted song ids to `createPlaylist` alongside the playlist id replaces
/// the whole song list, which is its only ordering primitive.
pub fn reorder_playlist(provider: ProviderId, playlist_id: &str, tracks: &[Track]) -> Result<()> {
    let (ids, skipped) = crate::infrastructure::providers::playlist_track_ids(provider, tracks);
    if skipped > 0 {
        anyhow::bail!("the playlist has tracks that are not on this server");
    }
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let song_ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    block_on(client.create_playlist(Some(playlist_id), None, &song_ids))?;
    Ok(())
}

pub fn create_playlist(
    provider: ProviderId,
    name: &str,
    tracks: &[Track],
) -> Result<ServerPlaylist> {
    let (ids, _skipped) = crate::infrastructure::providers::playlist_track_ids(provider, tracks);
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let song_ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let created = block_on(client.create_playlist(None, Some(name), &song_ids))?;
    Ok(ServerPlaylist {
        id: created.id,
        name: created.name,
        track_count: created.entry.len(),
        // A fresh cover is only assured after the server indexes the songs.
        thumbnail: cover_url(&client, created.cover_art.as_deref()),
    })
}

pub fn rename_playlist(provider: ProviderId, playlist_id: &str, name: &str) -> Result<()> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let options = UpdatePlaylistOptions::new().name(name);
    block_on(client.update_playlist(playlist_id, &options))
}

pub fn delete_playlist(provider: ProviderId, playlist_id: &str) -> Result<()> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    block_on(client.delete_playlist(playlist_id))
}

pub fn resolve_artist_id(provider: ProviderId, name: &str) -> Result<Option<String>> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let result = block_on(client.search3(name, &Search3Options::new().artist_count(1)))?;
    Ok(result.artist.first().map(|artist| artist.id.clone()))
}

pub fn resolve_id(provider: ProviderId, track: &Track) -> Result<Option<Track>> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let result =
        block_on(client.search3(&track.search_query(), &Search3Options::new().song_count(5)))?;
    Ok(result
        .song
        .first()
        .map(|song| track_from_child(provider, &client, song)))
}

/// The artist's most-played songs. `getTopSongs` matches on the artist *name*,
/// so two artists sharing one get their plays mixed together; keep only the
/// songs the server attributes to this artist id. When the server reports no
/// artist id on songs, all of them are kept.
fn top_songs(provider: ProviderId, client: &Client, id: &str, name: &str) -> Result<Vec<Track>> {
    let songs = block_on(client.get_top_songs(name, Some(TOP_SONGS_SIZE)))?;
    let identifies_artists = songs.iter().any(|song| {
        song.artists.as_ref().is_some_and(|a| !a.is_empty()) || song.artist_id.is_some()
    });
    let chosen: Vec<&opensubsonic::data::Child> = if identifies_artists {
        songs
            .iter()
            .filter(|song| child_identifies_artist(song, id))
            .collect()
    } else {
        songs.iter().collect()
    };
    Ok(chosen
        .into_iter()
        .map(|song| track_from_child(provider, client, song))
        .collect())
}

fn similar_songs(provider: ProviderId, id: &str) -> Result<Vec<Track>> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    Ok(block_on(client.get_similar_songs2(id, Some(RADIO_SIZE)))?
        .iter()
        .map(|song| track_from_child(provider, &client, song))
        .collect())
}

pub fn radio_song(provider: ProviderId, id: &str) -> Result<Vec<Track>> {
    similar_songs(provider, id)
}

pub fn radio_artist(provider: ProviderId, id: &str) -> Result<Vec<Track>> {
    similar_songs(provider, id)
}

pub fn download(
    provider: ProviderId,
    track: &Track,
    download_dir: &std::path::Path,
) -> Result<String> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let id = track
        .provider_id(provider)
        .context("Subsonic track has no server id")?;
    // The saved file is named `.mp3`, so ask the server to transcode instead
    // of storing the original (possibly FLAC/Opus) bytes under that name.
    let url = client
        .stream_url(id, &StreamOptions::new().format("mp3"))
        .map(|url| url.to_string())
        .context("Subsonic track has no stream URL")?;
    let output_path = download_file_path(download_dir, id);
    crate::infrastructure::providers::download_to_file(
        crate::infrastructure::support::net::stream_agent().get(&url),
        &output_path,
        "Subsonic",
    )?;
    Ok(output_path.to_string_lossy().into_owned())
}

/// Fetch the requested artist-page sections from one Subsonic server.
pub fn fetch_artist_page(
    provider: ProviderId,
    id: &str,
    kinds: &[ArtistDataKind],
) -> Result<ArtistPage> {
    let config = configured(provider)?;
    let client = make_client(&config)?;
    let mut page = ArtistPage::default();

    let needs_artist = ArtistDataKind::Header.wanted(kinds)
        || ArtistDataKind::Popular.wanted(kinds)
        || ArtistDataKind::Albums.wanted(kinds);
    let artist = if needs_artist {
        Some(block_on(client.get_artist(id))?)
    } else {
        None
    };
    let info = (ArtistDataKind::Header.wanted(kinds) || ArtistDataKind::Related.wanted(kinds))
        .then(|| block_on(client.get_artist_info2(id, None, Some(false))).ok())
        .flatten();

    if let Some(artist) = &artist {
        if ArtistDataKind::Header.wanted(kinds) {
            let image = if artist.cover_art.is_some() {
                cover_url_sized(&client, artist.cover_art.as_deref(), HEADER_SIZE)
            } else {
                info.as_ref()
                    .and_then(|info| {
                        info.large_image_url
                            .clone()
                            .or_else(|| info.medium_image_url.clone())
                            .or_else(|| info.small_image_url.clone())
                    })
                    .unwrap_or_default()
            };
            page.header = Some(ArtistHeader {
                image,
                stats: Vec::new(),
                description: info
                    .as_ref()
                    .and_then(|info| info.biography.clone())
                    .unwrap_or_default(),
            });
        }
        if ArtistDataKind::Popular.wanted(kinds) {
            page.popular = top_songs(provider, &client, id, &artist.name)?;
        }
        if ArtistDataKind::Albums.wanted(kinds) {
            page.albums = artist
                .album
                .iter()
                .map(|album| {
                    ArtistAlbumCard::new(
                        provider,
                        album.id.clone(),
                        album.name.clone(),
                        "Album",
                        album.year.map(|year| year.to_string()).unwrap_or_default(),
                        cover_url(&client, album.cover_art.as_deref()),
                        "",
                    )
                })
                .collect();
        }
    }

    if ArtistDataKind::Playlists.wanted(kinds) {
        page.playlists = block_on(client.get_playlists(None))?
            .iter()
            .map(|playlist| playlist_card(&client, provider, playlist))
            .collect();
    }
    if ArtistDataKind::Related.wanted(kinds) {
        page.related = info
            .as_ref()
            .map_or(&[][..], |info| info.similar_artist.as_slice())
            .iter()
            .take(10)
            .map(|artist| {
                RelatedArtistCard::new(
                    provider,
                    artist.id.clone(),
                    artist.name.clone(),
                    "",
                    cover_url(&client, artist.cover_art.as_deref()),
                    "",
                )
            })
            .collect();
    }

    Ok(page)
}

/// Probe a candidate server configuration (used by the Settings form before
/// saving).
pub fn test_connection(server_url: &str, username: &str, password: &str) -> Result<String> {
    let client = client_for(server_url, username, password)?;
    let info = block_on(client.server_info())?;
    let name = match (info.server_type.as_deref(), info.server_version.as_deref()) {
        (Some(kind), Some(version)) => format!("{kind} {version}"),
        (Some(kind), None) => kind.to_string(),
        (None, _) => "Subsonic".to_string(),
    };
    if info.open_subsonic {
        Ok(format!("{name} (OpenSubsonic)"))
    } else {
        Ok(name)
    }
}

/// Classify a Subsonic client failure for the localized error sentence.
pub fn error_kind(error: &opensubsonic::Error) -> ErrorKind {
    match error {
        opensubsonic::Error::Http(_) => ErrorKind::Network,
        opensubsonic::Error::Parse(_) => ErrorKind::Parse,
        opensubsonic::Error::Api(api) => match api.error_code() {
            Some(opensubsonic::SubsonicErrorCode::NotFound) => ErrorKind::Unavailable,
            Some(
                opensubsonic::SubsonicErrorCode::WrongCredentials
                | opensubsonic::SubsonicErrorCode::TokenAuthNotSupported
                | opensubsonic::SubsonicErrorCode::AuthMechanismNotSupported
                | opensubsonic::SubsonicErrorCode::ConflictingAuthentication
                | opensubsonic::SubsonicErrorCode::InvalidApiKey
                | opensubsonic::SubsonicErrorCode::NotAuthorized
                | opensubsonic::SubsonicErrorCode::TrialExpired,
            ) => ErrorKind::Denied,
            _ => ErrorKind::Other,
        },
        _ => ErrorKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_tracks_keep_the_subsonic_identity() {
        // The conversion itself is exercised by the server-facing paths; this
        // pins the provider ids that make cache keys unique per server.
        let provider = ProviderId::Custom(CustomProviderKind::Subsonic, 9);
        assert_eq!(provider.slug().as_ref(), "subsonic-9");
        assert_eq!(ProviderId::from_slug("subsonic-9"), Some(provider));
    }

    #[test]
    fn provider_ids_round_trip_through_their_serde_keys() {
        for &provider in ProviderId::builtin_all() {
            let json = serde_json::to_string(&provider).unwrap();
            assert_eq!(serde_json::from_str::<ProviderId>(&json).unwrap(), provider);
        }
        let provider = ProviderId::Custom(CustomProviderKind::Subsonic, 42);
        assert_eq!(serde_json::to_string(&provider).unwrap(), "\"subsonic-42\"");
        assert_eq!(
            serde_json::from_str::<ProviderId>("\"subsonic-42\"").unwrap(),
            provider
        );
        // Built-ins keep their historical names so existing files parse.
        for (key, provider) in [
            ("\"YouTube\"", ProviderId::YouTube),
            ("\"LastFm\"", ProviderId::LastFm),
            ("\"Local\"", ProviderId::Local),
        ] {
            assert_eq!(serde_json::from_str::<ProviderId>(key).unwrap(), provider);
        }
    }

    #[test]
    fn timeout_is_built_inside_the_provider_runtime() {
        let value = block_on(async { Ok::<_, opensubsonic::Error>(42) }).unwrap();
        assert_eq!(value, 42);
    }

    #[test]
    fn api_error_codes_map_to_user_facing_kinds() {
        let error = opensubsonic::Error::Api(opensubsonic::SubsonicApiError {
            code: 40,
            message: "Wrong username or password".into(),
            help_url: None,
        });
        assert_eq!(error_kind(&error), ErrorKind::Denied);
    }
}
