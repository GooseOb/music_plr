//! The logical track and its genre metadata.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::providers::{ProviderId, ProviderMap, ProviderTrack};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackAlbum {
    pub name: String,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GenreSource {
    Manual,
    Provider(ProviderId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenreInfo {
    pub name: String,
    pub sources: Vec<GenreSource>,
}

/// Separators and case are folded away so `hip-hop`, `Hip Hop` and `hiphop`
/// become one genre. The compact key drops separators entirely, which also
/// merges no-space compound forms without needing a synonym table.
fn normalize_genre(name: &str) -> Option<String> {
    let folded: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '-' | '\u{2010}'..='\u{2015}' | '/' | '_' => ' ',
            _ => c,
        })
        .collect();
    let words: Vec<&str> = folded.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn genre_key(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, ' ' | '&' | '.' | '\''))
        .collect()
}

fn collect_genres(names: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let Some(name) = normalize_genre(name.as_ref()) else {
            continue;
        };
        let key = genre_key(&name);
        if !out.iter().any(|existing| genre_key(existing) == key) {
            out.push(name);
        }
    }
    out
}

fn insert_genre(by_key: &mut BTreeMap<String, GenreInfo>, name: &str, source: GenreSource) {
    let entry = by_key.entry(genre_key(name)).or_insert_with(|| GenreInfo {
        name: name.to_string(),
        sources: Vec::new(),
    });
    if !entry.sources.contains(&source) {
        entry.sources.push(source);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    /// Every artist credited on the track, in display order. Provider artist
    /// ids live alongside them on [`ProviderTrack::artist_ids`].
    #[serde(
        default,
        alias = "artist",
        deserialize_with = "crate::util::deserialize_string_list"
    )]
    pub artists: Vec<String>,
    /// Genres assigned by the user. Provider genres live on
    /// [`ProviderTrack::genres`]; [`Track::all_genres`] merges both.
    #[serde(default)]
    pub genres: Vec<String>,
    pub source: ProviderId,
    pub providers: ProviderMap,
}

impl Track {
    /// Source-provider metadata, used for display. Falls back to the first
    /// carrier when the source entry is missing (e.g. a `Local` track).
    fn source_provider(&self) -> Option<&ProviderTrack> {
        if let Some(pt) = self.providers.get(&self.source) {
            return Some(pt);
        }
        self.providers.values().next()
    }

    fn source_or_any<'a, T>(&'a self, f: impl Fn(&'a ProviderTrack) -> Option<T>) -> Option<T> {
        self.source_provider()
            .and_then(&f)
            .or_else(|| self.providers.values().find_map(f))
    }

    /// The track duration in seconds, taken from the source provider's data.
    pub fn duration(&self) -> u32 {
        self.source_or_any(|p| (p.duration > 0).then_some(p.duration))
            .unwrap_or(0)
    }

    /// The thumbnail URL, taken from the source provider's data.
    pub fn thumbnail(&self) -> &str {
        self.source_or_any(|p| (!p.thumbnail.is_empty()).then_some(p.thumbnail.as_str()))
            .unwrap_or("")
    }

    /// The play count, taken from the source provider's data when nonzero,
    /// falling back to any carrier that reports one.
    pub fn play_count(&self) -> u64 {
        self.source_provider().map_or(0, |p| p.play_count).max(
            self.providers
                .values()
                .map(|p| p.play_count)
                .max()
                .unwrap_or(0),
        )
    }

    /// The album metadata, taken from the source provider's data.
    pub fn album(&self) -> Option<&TrackAlbum> {
        self.source_or_any(|p| p.album.as_ref())
    }

    /// Replace the user-assigned genres, normalizing and de-duplicating them.
    pub fn set_genres(&mut self, names: impl IntoIterator<Item = impl AsRef<str>>) {
        self.genres = collect_genres(names);
    }

    /// Replace one provider's genres on this track.
    pub fn set_provider_genres(
        &mut self,
        provider: ProviderId,
        names: impl IntoIterator<Item = impl AsRef<str>>,
    ) {
        if let Some(pt) = self.providers.get_mut(&provider) {
            pt.genres = collect_genres(names);
        }
    }

    /// All genres with the sources that asserted them, manual first.
    pub fn all_genres(&self) -> Vec<GenreInfo> {
        let mut by_key = BTreeMap::new();
        for name in &self.genres {
            insert_genre(&mut by_key, name, GenreSource::Manual);
        }
        let mut providers: Vec<_> = self.providers.iter().collect();
        providers.sort_by_key(|(id, _)| **id);
        for (id, pt) in providers {
            for name in &pt.genres {
                insert_genre(&mut by_key, name, GenreSource::Provider(*id));
            }
        }
        let mut genres: Vec<_> = by_key.into_values().collect();
        for genre in &mut genres {
            genre.sources.sort();
        }
        genres.sort_by(|a, b| a.name.cmp(&b.name));
        genres
    }
}

impl Track {
    pub fn provider_id(&self, provider: ProviderId) -> Option<&str> {
        self.providers.get(&provider).map(|t| t.id.as_str())
    }

    pub fn provider_url(&self, provider: ProviderId) -> Option<&str> {
        self.providers.get(&provider).map(|t| t.url.as_str())
    }

    /// The provider artist ids for `provider`, in the same order as the
    /// artists they identify. An empty entry is an artist the provider could
    /// not identify.
    pub fn provider_artist_ids(&self, provider: ProviderId) -> &[String] {
        self.providers
            .get(&provider)
            .map_or(&[], |t| t.artist_ids.as_slice())
    }

    /// The primary artist's id on `provider`, if it identifies that artist.
    pub fn provider_artist_id(&self, provider: ProviderId) -> Option<&str> {
        let id = self.provider_artist_ids(provider).first()?;
        (!id.is_empty()).then_some(id.as_str())
    }

    /// The primary artist, or `""` when the track names none.
    pub fn primary_artist(&self) -> &str {
        self.artists.first().map_or("", String::as_str)
    }

    /// All credited artists as one display line, e.g. `"A, B"`.
    pub fn artist_text(&self) -> String {
        self.artists.join(", ")
    }

    /// The clickable target for the artist at `index`: its id on the source
    /// provider. `None` when that artist has no id there.
    pub fn artist_target(&self, index: usize) -> Option<(&str, ProviderId)> {
        let id = self.provider_artist_ids(self.source).get(index)?;
        (!id.is_empty()).then_some((id.as_str(), self.source))
    }

    pub fn has_provider(&self, provider: ProviderId) -> bool {
        self.providers.contains_key(&provider)
    }

    /// The on-disk path of this track's local audio file, if it has been
    /// imported or downloaded. For the `Local` provider the file path lives
    /// in `url` (a local file has no remote URL).
    pub fn local_path(&self) -> Option<String> {
        let local = self.providers.get(&ProviderId::Local)?;
        (!local.url.is_empty()).then(|| local.url.clone())
    }

    /// Record the on-disk path of this track's local audio file. Adds/updates
    /// the `Local` provider entry's `url`; does not change `source`.
    pub fn set_download_path(&mut self, path: String) {
        self.providers.entry(ProviderId::Local).or_default().url = path;
    }

    /// Insert or replace the provider-specific data on this track. Updates
    /// `source` to the first non-`Local` provider seen.
    pub fn set_provider(&mut self, provider: ProviderId, pt: ProviderTrack) {
        self.providers.insert(provider, pt);
        if self.source == ProviderId::Local && provider != ProviderId::Local {
            self.source = provider;
        }
    }

    pub fn can_download_from(&self, provider: ProviderId) -> bool {
        provider.capabilities().download && self.providers.contains_key(&provider)
    }

    /// Pick the best stream+download provider for playback, preferring
    /// `preferred` (e.g. the default provider) then the source, then any
    /// stream-capable provider.
    pub fn best_stream_provider(&self, preferred: ProviderId) -> Option<ProviderId> {
        let candidates: Vec<ProviderId> = self
            .providers
            .keys()
            .copied()
            .filter(|p| p.capabilities().stream && p.capabilities().download)
            .collect();
        if candidates.contains(&preferred) {
            return Some(preferred);
        }
        if candidates.contains(&self.source) {
            return Some(self.source);
        }
        candidates.first().copied()
    }

    /// A stable identity key used to de-duplicate recently-played entries and
    /// Media-control metadata. Built from title + artist so the same song played from
    /// different providers collapses to one history entry.
    pub fn dedup_key(&self) -> String {
        format!("{}|{}", self.title, self.artist_text())
    }

    /// The search query used to resolve this track on a provider: the title
    /// alone when there is no artist, otherwise `title artist`.
    pub fn search_query(&self) -> String {
        let artist = self.artist_text();
        if artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} {artist}", self.title)
        }
    }

    /// The id for this track's source provider (display/identity key).
    pub fn primary_id(&self) -> &str {
        self.provider_id(self.source).unwrap_or("")
    }

    /// The url for this track's source provider.
    pub fn primary_url(&self) -> &str {
        self.provider_url(self.source).unwrap_or("")
    }

    /// The public page for this track's album, when the album id addresses one
    /// (see [`ProviderId::album_page_url`](crate::providers::ProviderId::album_page_url)).
    pub fn album_page_url(&self) -> Option<String> {
        self.album()
            .and_then(|album| self.source.album_page_url(&album.id))
    }

    /// The public web page for this track, preferring the source provider and
    /// falling back to any other carrier that has one. `None` when no provider
    /// identity this track carries addresses a page.
    pub fn web_url(&self) -> Option<String> {
        let source = self.source;
        std::iter::once(source)
            .chain(self.providers.keys().copied().filter(|p| *p != source))
            .find_map(|p| self.providers.get(&p).and_then(|pt| p.track_page_url(pt)))
    }

    /// A stable cache key namespacing the source provider with its id, used to
    /// key the download registry, lyrics cache, and normalization gains. See
    /// [`cache_key`](ProviderId::cache_key), which owns the `slug:id` format
    /// shared with the stream cache index (`streams/cache_index.json`).
    pub fn cache_key(&self) -> String {
        self.source.cache_key(self.primary_id())
    }

    /// Whether `other` addresses the same track, i.e. whether both yield the
    /// same [`cache_key`](Self::cache_key) — without building the key.
    pub fn same_identity(&self, other: &Track) -> bool {
        self.source == other.source && self.primary_id() == other.primary_id()
    }

    /// Build a `Track` owned by `provider`, carrying that provider's id/url in
    /// `providers` and set as `source`. Centralizes the invariant that the
    /// `source` provider is always present in `providers`. Provider-specific
    /// display metadata (`duration`/`thumbnail`/`album`) lives on the
    /// `ProviderTrack`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_provider(
        provider: ProviderId,
        id: String,
        url: String,
        title: impl Into<String>,
        artist_name: impl Into<String>,
        duration: u32,
        thumbnail: impl Into<String>,
        album: Option<TrackAlbum>,
        artist_id: Option<String>,
    ) -> Self {
        Self::from_provider_artists(
            provider,
            id,
            url,
            title,
            vec![artist_name.into()],
            duration,
            thumbnail,
            album,
            artist_id,
        )
    }

    /// Build a `Track` credited to several artists. `artists` and `artist_ids`
    /// are index-aligned: an empty id marks an artist the provider cannot
    /// identify. Empty names are dropped together with their id so the two
    /// lists stay in step.
    #[allow(clippy::too_many_arguments)]
    pub fn from_provider_artists(
        provider: ProviderId,
        id: String,
        url: String,
        title: impl Into<String>,
        artists: Vec<String>,
        duration: u32,
        thumbnail: impl Into<String>,
        album: Option<TrackAlbum>,
        artist_ids: impl IntoIterator<Item = String>,
    ) -> Self {
        let artist_ids: Vec<String> = artist_ids.into_iter().collect();
        let mut names = Vec::with_capacity(artists.len());
        let mut ids = Vec::with_capacity(artists.len());
        for (index, name) in artists.into_iter().enumerate() {
            let name = name.trim();
            if name.is_empty() || names.iter().any(|seen| seen == name) {
                continue;
            }
            names.push(name.to_string());
            ids.push(
                artist_ids
                    .get(index)
                    .map_or_else(String::new, |id| id.trim().to_string()),
            );
        }
        let mut providers = ProviderMap::new();
        providers.insert(
            provider,
            ProviderTrack {
                id,
                url,
                artist_ids: ids,
                duration,
                thumbnail: thumbnail.into(),
                album,
                play_count: 0,
                genres: Vec::new(),
            },
        );
        Self {
            title: title.into(),
            artists: names,
            genres: Vec::new(),
            source: provider,
            providers,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_provider_with_count(
        provider: ProviderId,
        id: String,
        url: String,
        title: impl Into<String>,
        artist_name: impl Into<String>,
        duration: u32,
        thumbnail: impl Into<String>,
        album: Option<TrackAlbum>,
        artist_id: Option<String>,
        play_count: u64,
    ) -> Self {
        let mut track = Self::from_provider(
            provider,
            id,
            url,
            title,
            artist_name,
            duration,
            thumbnail,
            album,
            artist_id,
        );
        if let Some(pt) = track.providers.get_mut(&provider) {
            pt.play_count = play_count;
        }
        track
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_provider_artists_with_count(
        provider: ProviderId,
        id: String,
        url: String,
        title: impl Into<String>,
        artists: Vec<String>,
        duration: u32,
        thumbnail: impl Into<String>,
        album: Option<TrackAlbum>,
        artist_ids: Vec<String>,
        play_count: u64,
    ) -> Self {
        let mut track = Self::from_provider_artists(
            provider, id, url, title, artists, duration, thumbnail, album, artist_ids,
        );
        if let Some(pt) = track.providers.get_mut(&provider) {
            pt.play_count = play_count;
        }
        track
    }
}
