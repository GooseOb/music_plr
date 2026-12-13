use std::fmt::Write as _;

use anyhow::{Context, Result};

use crate::{
    application::limits::SEARCH_PAGE_SIZE,
    domain::{
        catalog::{AlbumMeta, CardData, ProviderId, SearchScope, TrackAlbum},
        library::{LibraryKind, Track},
    },
    infrastructure::providers::{
        ArtistAlbumCard, ArtistHeader, ArtistPage, RelatedArtistCard, SearchTab,
    },
};

const API_URL: &str = "https://ws.audioscrobbler.com/2.0/";

const BUNDLED_API_KEY: &str = "14a3619d2a81b7cd3e2e0a9adaebeecf";

/// Last.fm's generic "no artwork" star placeholder, served identically for
/// every track/artist/album without real art. Treated as "no image" so rows
/// fall back to the music-note icon instead of showing the same star picture
/// on every row.
const DEFAULT_ART_HASH: &str = "2a96cbd8b46e442fc41c2b86b821562f";

fn get(method: &str, params: &[(&str, &str)]) -> Result<serde_json::Value> {
    let mut url = format!("{API_URL}?method={method}&api_key={BUNDLED_API_KEY}&format=json");
    for (k, v) in params {
        let _ = write!(url, "&{k}={}", crate::util::urlencode(v));
    }
    let mut body = crate::infrastructure::support::net::agent()
        .get(&url)
        .header(
            "User-Agent",
            crate::infrastructure::support::net::user_agent(),
        )
        .call()
        .with_context(|| format!("Last.fm {method} request failed"))?
        .body_mut()
        .read_to_string()
        .with_context(|| format!("Last.fm {method} response unreadable"))?;
    let value: serde_json::Value = serde_json::from_str(&body)
        .with_context(|| format!("Last.fm {method} response invalid"))?;
    body.clear();
    if let Some(message) = value.get("message").and_then(|m| m.as_str()) {
        if value.get("error").is_some() {
            anyhow::bail!("Last.fm: {message}");
        }
    }
    Ok(value)
}

fn track_key(artist: &str, title: &str) -> String {
    format!("{artist}\u{1f}{title}")
}

fn str_field(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string()
}

fn image_url(v: &serde_json::Value) -> String {
    let url = raw_image_url(v);
    if url.contains(DEFAULT_ART_HASH) {
        String::new()
    } else {
        url
    }
}

fn raw_image_url(v: &serde_json::Value) -> String {
    let empty: Vec<serde_json::Value> = Vec::new();
    let images: &[serde_json::Value] = match v {
        serde_json::Value::Array(items) => items,
        _ => v
            .get("image")
            .and_then(|i| i.as_array())
            .map_or(&empty, |a| a.as_slice()),
    };
    for want in ["extralarge", "large", "medium", "small", "mega"] {
        if let Some(url) = images.iter().find_map(|i| {
            let size_ok = i.get("size").and_then(|s| s.as_str()) == Some(want);
            let text = i.get("#text").and_then(|t| t.as_str()).unwrap_or_default();
            (size_ok && !text.is_empty()).then(|| text.to_string())
        }) {
            return url;
        }
    }
    images
        .iter()
        .filter_map(|i| i.get("#text").and_then(|t| t.as_str()))
        .find(|t| !t.is_empty())
        .unwrap_or_default()
        .to_string()
}

fn listeners(v: &serde_json::Value) -> u64 {
    v.get("listeners")
        .or_else(|| v.get("stats").and_then(|s| s.get("listeners")))
        .and_then(|l| {
            l.as_str()
                .and_then(|s| s.parse().ok())
                .or_else(|| l.as_u64())
        })
        .unwrap_or(0)
}

fn track_from_search(t: &serde_json::Value) -> Track {
    let title = str_field(t, "name");
    let artist = str_field(t, "artist");
    let artists = credited_artists(&artist);
    let play_count = listeners(t);
    Track::from_provider_artists_with_count(
        ProviderId::LastFm,
        track_key(&artist, &title),
        str_field(t, "url"),
        title,
        artists.clone(),
        0,
        image_url(t),
        None,
        artists,
        play_count,
    )
}

/// Last.fm packs every credit into one `artist` string (`"Lady Gaga, Bruno
/// Mars"`, `"Queen & David Bowie"`, `"A feat. B"`), so split it into the
/// individual names. Each name doubles as that artist's Last.fm id.
fn credited_artists(artist: &str) -> Vec<String> {
    let separated = artist
        .replace(" feat. ", ", ")
        .replace(" ft. ", ", ")
        .replace(" featuring ", ", ")
        .replace(" & ", ", ");
    crate::util::split_artist_names(&separated)
}

/// The artist name the API returned for `track`, recovered from its
/// `artist\u{1f}title` id so artwork lookups still see the original credit
/// line rather than only its first artist.
fn credited_artist(track: &Track) -> String {
    split_album_id(track.primary_id())
        .map(|(artist, _)| artist)
        .filter(|artist| !artist.is_empty())
        .unwrap_or_else(|| track.primary_artist().to_string())
}

fn art_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, Option<String>>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Option<String>>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

type TrackInfo = (Option<String>, Vec<String>);
type TrackInfoCache = std::sync::Mutex<std::collections::HashMap<String, TrackInfo>>;

fn track_info_cache() -> &'static TrackInfoCache {
    static CACHE: std::sync::OnceLock<TrackInfoCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| TrackInfoCache::new(std::collections::HashMap::new()))
}

/// Real artwork for a track lives on its album, which `track.search` does
/// not return; the same call carries the track's top tags. Cached per
/// `(artist, title)` so repeated searches don't re-hit the API.
fn track_info(artist: &str, title: &str) -> TrackInfo {
    let key = format!("t{artist}\u{1f}{title}");
    if let Ok(cache) = track_info_cache().lock() {
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }
    let result = get(
        "track.getInfo",
        &[("artist", artist), ("track", title), ("autocorrect", "1")],
    )
    .ok()
    .and_then(|info| {
        let track = info.get("track")?;
        let art = track
            .get("album")
            .map(image_url)
            .filter(|url| !url.is_empty());
        let genres = collect(&["toptags", "tag"], track)
            .iter()
            .map(|tag| str_field(tag, "name"))
            .filter(|name| !name.is_empty())
            .collect();
        Some((art, genres))
    })
    .unwrap_or_default();
    if let Ok(mut cache) = track_info_cache().lock() {
        cache.insert(key, result.clone());
    }
    result
}

/// Fills in real artwork and top tags for Last.fm tracks, then for anything
/// still without a cover, the top album of the track's artist. Each pass runs
/// its requests together, and one artist lookup serves every track credited
/// to it.
fn enrich_tracks(tracks: &mut [Track]) {
    let credited: Vec<String> = tracks.iter().map(credited_artist).collect();
    let infos: Vec<TrackInfo> = std::thread::scope(|s| {
        tracks
            .iter()
            .zip(&credited)
            .map(|(track, artist)| s.spawn(move || track_info(artist, &track.title)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    for (track, (art, genres)) in tracks.iter_mut().zip(infos) {
        if let Some(art) = art.filter(|_| missing_lastfm_thumbnail(track)) {
            set_lastfm_thumbnail(track, art);
        }
        track.set_provider_genres(ProviderId::LastFm, genres);
    }

    let mut artists: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (track, artist) in tracks.iter().zip(&credited) {
        if missing_lastfm_thumbnail(track) {
            artists.insert(artist.as_str());
        }
    }
    if artists.is_empty() {
        return;
    }
    let arts: Vec<Option<String>> = std::thread::scope(|s| {
        artists
            .iter()
            .map(|artist| s.spawn(move || artist_art(artist)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    });
    let by_artist: std::collections::HashMap<&str, &str> = artists
        .iter()
        .copied()
        .zip(arts.iter())
        .filter_map(|(artist, art)| art.as_deref().map(|url| (artist, url)))
        .collect();
    for (track, artist) in tracks.iter_mut().zip(&credited) {
        if missing_lastfm_thumbnail(track) {
            if let Some(art) = by_artist.get(artist.as_str()) {
                set_lastfm_thumbnail(track, (*art).to_string());
            }
        }
    }
}

fn set_lastfm_thumbnail(track: &mut Track, art: String) {
    if let Some(pt) = track.providers.get_mut(&ProviderId::LastFm) {
        pt.thumbnail = art;
    }
}

fn missing_lastfm_thumbnail(track: &Track) -> bool {
    track
        .providers
        .get(&ProviderId::LastFm)
        .is_none_or(|pt| pt.thumbnail.is_empty())
}

/// Artist-level fallback for tracks with no album art (covers, remixes):
/// the top album's artwork. Still the right artist, far better than the
/// generic icon, and fetched once per unique artist (cached process-wide).
fn artist_art(artist: &str) -> Option<String> {
    let key = format!("a{artist}");
    if let Ok(cache) = art_cache().lock() {
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }
    let top = get(
        "artist.gettopalbums",
        &[("artist", artist), ("limit", "5"), ("autocorrect", "1")],
    )
    .ok()?;
    let result = collect(&["topalbums", "album"], &top)
        .iter()
        .map(image_url)
        .find(|url| !url.is_empty());
    if let Ok(mut cache) = art_cache().lock() {
        cache.insert(key, result.clone());
    }
    result
}

/// The artwork an artist is shown with: the API's own image when it has one,
/// else its top album's cover. Last.fm serves the same star placeholder for
/// every artist (its API carries no artist images at all), so without the
/// fallback every artist card and header would draw the music-note icon.
fn artist_thumbnail(artist: &serde_json::Value) -> String {
    let image = image_url(artist);
    if !image.is_empty() {
        return image;
    }
    let name = str_field(artist, "name");
    if name.is_empty() {
        return String::new();
    }
    artist_art(&name).unwrap_or_default()
}

/// `artist_thumbnail` for a whole row (a chart, a search page, a related-artist
/// shelf). Each fallback is its own request, so they run together instead of
/// one after another.
fn artist_thumbnails(artists: &[serde_json::Value]) -> Vec<String> {
    std::thread::scope(|scope| {
        // Spawn every fallback before joining any: `spawn` plus `join` in one
        // iterator would run the requests one after another.
        artists
            .iter()
            .map(|artist| scope.spawn(move || artist_thumbnail(artist)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

fn collect<'a>(path: &'a [&'a str], value: &'a serde_json::Value) -> &'a [serde_json::Value] {
    let mut node = value;
    for key in path {
        match node.get(key) {
            Some(next) => node = next,
            None => return &[],
        }
    }
    match node {
        serde_json::Value::Array(items) => items.as_slice(),
        single if single.is_object() => std::slice::from_ref(single),
        _ => &[],
    }
}

pub fn search(query: &str, scope: SearchScope, offset: usize) -> Result<(Vec<Track>, SearchTab)> {
    let query = query.trim();
    if query.is_empty() {
        return Ok((Vec::new(), scope.into()));
    }
    let page = (offset / SEARCH_PAGE_SIZE + 1).to_string();
    let limit = SEARCH_PAGE_SIZE.to_string();
    match scope {
        SearchScope::Artists => {
            let v = get(
                "artist.search",
                &[("artist", query), ("limit", &limit), ("page", &page)],
            )?;
            let artists = collect(&["results", "artistmatches", "artist"], &v);
            let cards = artists
                .iter()
                .zip(artist_thumbnails(artists))
                .map(|(a, thumbnail)| {
                    CardData::new(
                        LibraryKind::Artist,
                        ProviderId::LastFm,
                        str_field(a, "name"),
                        str_field(a, "name"),
                        "",
                        thumbnail,
                        str_field(a, "url"),
                    )
                })
                .collect();
            Ok((Vec::new(), SearchTab::Artists(cards)))
        }
        SearchScope::Albums => {
            let v = get(
                "album.search",
                &[("album", query), ("limit", &limit), ("page", &page)],
            )?;
            let cards = collect(&["results", "albummatches", "album"], &v)
                .iter()
                .map(|a| {
                    CardData::new(
                        LibraryKind::Album,
                        ProviderId::LastFm,
                        format!("{}\u{1f}{}", str_field(a, "artist"), str_field(a, "name")),
                        str_field(a, "name"),
                        str_field(a, "artist"),
                        image_url(a),
                        str_field(a, "url"),
                    )
                })
                .collect();
            Ok((Vec::new(), SearchTab::Albums(cards)))
        }
        _ => {
            let v = get(
                "track.search",
                &[("track", query), ("limit", &limit), ("page", &page)],
            )?;
            let mut tracks: Vec<Track> = collect(&["results", "trackmatches", "track"], &v)
                .iter()
                .map(track_from_search)
                .collect();
            enrich_tracks(&mut tracks);
            Ok((tracks, SearchTab::Songs))
        }
    }
}

pub fn search_more(query: &str, offset: usize) -> Result<Vec<Track>> {
    Ok(search(query, SearchScope::Songs, offset)?.0)
}

fn split_album_id(id: &str) -> Option<(String, String)> {
    let mut parts = id.splitn(2, '\u{1f}');
    Some((parts.next()?.to_string(), parts.next()?.to_string()))
}

fn album_tracks(artist: &str, album: &str, thumbnail: &str) -> Result<Vec<Track>> {
    let info = get(
        "album.getinfo",
        &[("artist", artist), ("album", album), ("autocorrect", "1")],
    )?;
    let tracks = collect(&["album", "tracks", "track"], &info);
    let cover = info
        .pointer("/album/image")
        .map(image_url)
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| thumbnail.to_string());
    Ok(tracks
        .iter()
        .map(|t| {
            let title = str_field(t, "name");
            let track_artist = t
                .get("artist")
                .and_then(|a| a.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or(artist)
                .to_string();
            let duration = t
                .get("duration")
                .and_then(|d| {
                    d.as_str()
                        .and_then(|s| s.parse().ok())
                        .or_else(|| d.as_u64())
                })
                .unwrap_or(0) as u32;
            let page = format!(
                "https://www.last.fm/music/{}/_/{}",
                crate::util::urlencode(&track_artist),
                crate::util::urlencode(&title)
            );
            let artists = credited_artists(&track_artist);
            Track::from_provider_artists(
                ProviderId::LastFm,
                track_key(&track_artist, &title),
                page,
                title,
                artists.clone(),
                duration,
                cover.clone(),
                Some(TrackAlbum {
                    name: album.to_string(),
                    id: format!("{artist}\u{1f}{album}"),
                }),
                artists,
            )
        })
        .collect())
}

pub fn browse(id: &str, kind: &str) -> Result<(Vec<Track>, Option<AlbumMeta>)> {
    if kind == "artist" {
        let top = get(
            "artist.gettoptracks",
            &[("artist", id), ("limit", "30"), ("autocorrect", "1")],
        )?;
        let tracks = collect(&["toptracks", "track"], &top)
            .iter()
            .map(|t| {
                let title = str_field(t, "name");
                let page = t
                    .get("url")
                    .and_then(|u| u.as_str())
                    .unwrap_or_default()
                    .to_string();
                let page = if page.is_empty() {
                    format!(
                        "https://www.last.fm/music/{}/_/{}",
                        crate::util::urlencode(id),
                        crate::util::urlencode(&title)
                    )
                } else {
                    page
                };
                let mut track = Track::from_provider(
                    ProviderId::LastFm,
                    track_key(id, &title),
                    page,
                    title,
                    id.to_string(),
                    0,
                    image_url(t),
                    None,
                    Some(id.to_string()),
                );
                if let Some(pt) = track.providers.get_mut(&ProviderId::LastFm) {
                    pt.play_count = t
                        .get("playcount")
                        .and_then(|p| {
                            p.as_str()
                                .and_then(|s| s.parse().ok())
                                .or_else(|| p.as_u64())
                        })
                        .unwrap_or(0);
                }
                track
            })
            .collect();
        return Ok((tracks, None));
    }
    let (artist, album) = split_album_id(id).context("bad Last.fm album id")?;
    let tracks = album_tracks(&artist, &album, "")?;
    Ok((tracks, None))
}

fn header_from_info(artist: &serde_json::Value) -> ArtistHeader {
    let mut stats = Vec::new();
    let listener_count = listeners(artist);
    if listener_count > 0 {
        stats.push((
            "Last.fm Listeners".to_string(),
            crate::util::format_count(listener_count),
        ));
    }
    if let Some(plays) = artist
        .get("stats")
        .and_then(|s| s.get("playcount"))
        .and_then(|p| p.as_str())
    {
        if let Ok(plays) = plays.parse::<u64>() {
            stats.push((
                "Last.fm Plays".to_string(),
                crate::util::format_count(plays),
            ));
        }
    }
    if let Some(tags) = artist
        .get("tags")
        .and_then(|t| t.get("tag"))
        .and_then(|t| t.as_array())
    {
        let names: Vec<String> = tags
            .iter()
            .take(5)
            .map(|t| str_field(t, "name"))
            .filter(|n| !n.is_empty())
            .collect();
        if !names.is_empty() {
            stats.push(("Last.fm Tags".to_string(), names.join(", ")));
        }
    }
    let bio = artist
        .get("bio")
        .and_then(|b| b.get("summary"))
        .and_then(|s| s.as_str())
        .unwrap_or_default()
        .to_string();
    ArtistHeader {
        image: artist_thumbnail(artist),
        stats,
        description: bio,
    }
}

fn popular_from_top(id: &str) -> Vec<Track> {
    let Ok(top) = get(
        "artist.gettoptracks",
        &[("artist", id), ("limit", "10"), ("autocorrect", "1")],
    ) else {
        return Vec::new();
    };
    collect(&["toptracks", "track"], &top)
        .iter()
        .map(|t| {
            let title = str_field(t, "name");
            let page_url = t
                .get("url")
                .and_then(|u| u.as_str())
                .unwrap_or_default()
                .to_string();
            Track::from_provider(
                ProviderId::LastFm,
                track_key(id, &title),
                page_url,
                title,
                id.to_string(),
                0,
                image_url(t),
                None,
                Some(id.to_string()),
            )
        })
        .collect()
}

/// Home row: the chart's top artists as artist cards. Last.fm tracks are
/// metadata-only, so a track row here would be a dead end on play; artists
/// open a real page (and play through whichever provider streams them). The
/// chart carries no artist images (only the shared placeholder), so each card
/// takes the artist's top album cover — the same stand-in Last.fm tracks use.
pub fn home_sections() -> Result<Vec<crate::domain::catalog::HomeSection>> {
    let value = get("chart.getTopArtists", &[("limit", "24")])?;
    let artists = collect(&["artists", "artist"], &value);
    let cards = artists
        .iter()
        .zip(artist_thumbnails(artists))
        .filter(|(artist, _)| !str_field(artist, "name").is_empty())
        .take(24)
        .map(|(artist, thumbnail)| {
            let name = str_field(artist, "name");
            CardData::new(
                LibraryKind::Artist,
                ProviderId::LastFm,
                name.clone(),
                name,
                "",
                thumbnail,
                str_field(artist, "url"),
            )
        })
        .collect();
    Ok(crate::infrastructure::providers::home::provider_sections(
        ProviderId::LastFm,
        [(
            crate::infrastructure::providers::home::HomeSectionKind::TopArtists,
            crate::infrastructure::providers::home::HomeSectionData::Cards(cards),
        )],
    ))
}

pub fn fetch_artist_page(
    id: &str,
    kinds: &[crate::infrastructure::providers::ArtistDataKind],
) -> Result<ArtistPage> {
    use crate::infrastructure::providers::ArtistDataKind as K;

    let mut page = ArtistPage::default();
    if K::Header.wanted(kinds) || K::Related.wanted(kinds) {
        let info = get("artist.getinfo", &[("artist", id), ("autocorrect", "1")])?;
        let artist = info
            .get("artist")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        if K::Header.wanted(kinds) {
            page.header = Some(header_from_info(&artist));
        }
        if K::Related.wanted(kinds) {
            let related = collect(&["similar", "artist"], &artist);
            let related = &related[..related.len().min(10)];
            page.related = related
                .iter()
                .zip(artist_thumbnails(related))
                .map(|(a, thumbnail)| {
                    RelatedArtistCard::new(
                        ProviderId::LastFm,
                        str_field(a, "name"),
                        str_field(a, "name"),
                        "",
                        thumbnail,
                        str_field(a, "url"),
                    )
                })
                .collect();
        }
    }
    let (popular, albums) = std::thread::scope(|s| {
        let popular = K::Popular
            .wanted(kinds)
            .then(|| s.spawn(|| popular_from_top(id)))
            .map(|h| h.join().unwrap_or_default());
        let albums = K::Albums
            .wanted(kinds)
            .then(|| {
                s.spawn(|| {
                    get(
                        "artist.gettopalbums",
                        &[("artist", id), ("limit", "10"), ("autocorrect", "1")],
                    )
                    .map(|top| {
                        collect(&["topalbums", "album"], &top)
                            .iter()
                            .map(|a| {
                                ArtistAlbumCard::new(
                                    ProviderId::LastFm,
                                    format!("{}\u{1f}{}", id, str_field(a, "name")),
                                    str_field(a, "name"),
                                    "Album",
                                    "",
                                    image_url(a),
                                    str_field(a, "url"),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
                })
            })
            .map(|h| h.join().unwrap_or_default());
        (popular, albums)
    });
    if let Some(popular) = popular {
        page.popular = popular;
    }
    if let Some(albums) = albums {
        page.albums = albums;
    }
    Ok(page)
}

#[allow(clippy::unnecessary_wraps)]
pub fn resolve_artist_id(name: &str) -> Result<Option<String>> {
    let found = get("artist.search", &[("artist", name), ("limit", "1")])
        .map(|v| {
            collect(&["results", "artistmatches", "artist"], &v)
                .iter()
                .next()
                .map(|a| str_field(a, "name"))
        })
        .unwrap_or_default()
        .filter(|n| !n.is_empty());
    Ok(found)
}

#[allow(clippy::unnecessary_wraps)]
pub fn resolve_id(track: &Track) -> Result<Option<Track>> {
    let found = get(
        "track.search",
        &[("track", &track.search_query()), ("limit", "1")],
    )
    .map(|v| {
        collect(&["results", "trackmatches", "track"], &v)
            .iter()
            .next()
            .map(track_from_search)
    })
    .unwrap_or_default();
    Ok(found.map(|mut track| {
        enrich_tracks(std::slice::from_mut(&mut track));
        track
    }))
}

pub fn radio_song(id: &str) -> Result<Vec<Track>> {
    let (artist, title) = split_album_id(id).context("bad Last.fm track id")?;
    let similar = get(
        "track.getsimilar",
        &[
            ("artist", &artist),
            ("track", &title),
            ("limit", "20"),
            ("autocorrect", "1"),
        ],
    )?;
    Ok(collect(&["similartracks", "track"], &similar)
        .iter()
        .map(|t| {
            let name = str_field(t, "name");
            let track_artist = t
                .get("artist")
                .and_then(|a| a.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or_default()
                .to_string();
            let page = t
                .get("url")
                .and_then(|u| u.as_str())
                .unwrap_or_default()
                .to_string();
            let artists = credited_artists(&track_artist);
            Track::from_provider_artists(
                ProviderId::LastFm,
                track_key(&track_artist, &name),
                page,
                name,
                artists.clone(),
                0,
                image_url(t),
                None,
                artists,
            )
        })
        .collect())
}

pub fn radio_artist(id: &str) -> Result<Vec<Track>> {
    let info = get("artist.getinfo", &[("artist", id), ("autocorrect", "1")])?;
    let similar: Vec<String> = info
        .get("artist")
        .map(|a| collect(&["similar", "artist"], a))
        .unwrap_or_default()
        .iter()
        .take(3)
        .map(|a| str_field(a, "name"))
        .filter(|n| !n.is_empty())
        .collect();
    let tracks: Vec<Track> = std::thread::scope(|s| {
        similar
            .iter()
            .map(|name| {
                s.spawn(move || {
                    get(
                        "artist.gettoptracks",
                        &[("artist", name), ("limit", "7"), ("autocorrect", "1")],
                    )
                    .map(|top| {
                        collect(&["toptracks", "track"], &top)
                            .iter()
                            .take(7)
                            .map(|t| {
                                let title = str_field(t, "name");
                                let page = t
                                    .get("url")
                                    .and_then(|u| u.as_str())
                                    .unwrap_or_default()
                                    .to_string();
                                Track::from_provider(
                                    ProviderId::LastFm,
                                    track_key(name, &title),
                                    page,
                                    title,
                                    name.clone(),
                                    0,
                                    image_url(t),
                                    None,
                                    Some(name.clone()),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    Ok(tracks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_key_splits_back() {
        let key = track_key("Cher", "Believe");
        let (artist, title) = split_album_id(&key).unwrap();
        assert_eq!((artist.as_str(), title.as_str()), ("Cher", "Believe"));
    }

    #[test]
    fn credited_artists_split_lastfm_credit_lines() {
        assert_eq!(
            credited_artists("Lady Gaga, Bruno Mars"),
            ["Lady Gaga", "Bruno Mars"]
        );
        assert_eq!(
            credited_artists("Queen & David Bowie"),
            ["Queen", "David Bowie"]
        );
        assert_eq!(credited_artists("A feat. B"), ["A", "B"]);
        assert_eq!(credited_artists("Radiohead"), ["Radiohead"]);
        assert!(credited_artists("").is_empty());
    }

    #[test]
    fn a_composite_credit_yields_one_clickable_artist_per_name() {
        let track = track_from_search(&serde_json::json!({
            "name": "Under Pressure",
            "artist": "Queen & David Bowie",
            "url": "https://www.last.fm/music/Queen/_/Under+Pressure",
        }));
        assert_eq!(track.artists, ["Queen", "David Bowie"]);
        assert_eq!(
            track.provider_artist_ids(ProviderId::LastFm),
            ["Queen", "David Bowie"]
        );
        assert_eq!(
            track.artist_target(1),
            Some(("David Bowie", ProviderId::LastFm))
        );
        assert_eq!(credited_artist(&track), "Queen & David Bowie");
    }

    #[test]
    fn image_url_prefers_large_sizes() {
        let v = serde_json::json!({
            "image": [
                {"#text": "small.jpg", "size": "small"},
                {"#text": "", "size": "large"},
                {"#text": "xl.jpg", "size": "extralarge"},
            ]
        });
        assert_eq!(image_url(&v), "xl.jpg");
        let bare = serde_json::json!([{"#text": "a.jpg", "size": "medium"}]);
        assert_eq!(image_url(&bare), "a.jpg");
    }

    #[test]
    fn image_url_filters_default_placeholder() {
        let v = serde_json::json!({
            "image": [
                {"#text": "https://lastfm-img.freetls.fastly.net/i/u/300x300/2a96cbd8b46e442fc41c2b86b821562f.png", "size": "extralarge"},
            ]
        });
        assert_eq!(image_url(&v), "");
    }

    #[test]
    fn artist_thumbnail_prefers_the_api_image() {
        let v = serde_json::json!({
            "name": "Radiohead",
            "image": [
                {"#text": "https://lastfm-img.freetls.fastly.net/i/u/34s/a.png", "size": "small"},
                {"#text": "https://lastfm-img.freetls.fastly.net/i/u/300x300/a.png", "size": "extralarge"},
            ],
        });
        assert_eq!(
            artist_thumbnail(&v),
            "https://lastfm-img.freetls.fastly.net/i/u/300x300/a.png"
        );
    }

    #[test]
    fn a_nameless_placeholder_artist_has_no_thumbnail() {
        let v = serde_json::json!({
            "name": "",
            "image": [
                {"#text": "https://lastfm-img.freetls.fastly.net/i/u/300x300/2a96cbd8b46e442fc41c2b86b821562f.png", "size": "extralarge"},
            ],
        });
        assert_eq!(artist_thumbnail(&v), "");
    }

    #[test]
    fn artist_thumbnails_keep_the_row_order() {
        let artists = [
            serde_json::json!({"name": "A", "image": [{"#text": "a.png", "size": "large"}]}),
            serde_json::json!({"name": "", "image": []}),
            serde_json::json!({"name": "C", "image": [{"#text": "c.png", "size": "large"}]}),
        ];
        assert_eq!(artist_thumbnails(&artists), ["a.png", "", "c.png"]);
    }

    #[test]
    fn collect_unwraps_single_objects() {
        let v = serde_json::json!({"results": {"trackmatches": {"track": {"name": "x"}}}});
        assert_eq!(collect(&["results", "trackmatches", "track"], &v).len(), 1);
        let missing = serde_json::json!({});
        assert!(collect(&["results", "trackmatches", "track"], &missing).is_empty());
    }

    #[test]
    fn listeners_reads_both_shapes() {
        assert_eq!(listeners(&serde_json::json!({"listeners": "123"})), 123);
        assert_eq!(
            listeners(&serde_json::json!({"stats": {"listeners": "456"}})),
            456
        );
        assert_eq!(listeners(&serde_json::json!({})), 0);
    }
}
