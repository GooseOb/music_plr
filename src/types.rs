#[cfg(test)]
use std::collections::HashMap;
use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

/// Per-provider identifier/url for a track. Re-exported from the provider
/// module for convenience.
pub use crate::providers::ProviderTrack;
use crate::providers::{ProviderId, ProviderMap};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum QueueTab {
    #[default]
    Queue,
    RecentlyPlayed,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlayQueue {
    pub tracks: Vec<Track>,
    pub recently_played: VecDeque<Track>,
    pub queue_tab: QueueTab,
}

impl PlayQueue {
    pub const fn new() -> Self {
        Self {
            tracks: Vec::new(),
            recently_played: VecDeque::new(),
            queue_tab: QueueTab::Queue,
        }
    }

    pub fn current(&self) -> Option<&Track> {
        self.tracks.first()
    }

    /// Pop the current (first) track off the front of the queue after it has
    /// finished playing, making the next track the new current.
    pub fn advance(&mut self) -> bool {
        if self.tracks.is_empty() {
            false
        } else {
            self.tracks.remove(0);
            true
        }
    }

    /// Shuffle the tracks after the current one, leaving the current track at
    /// the front so shuffling the queue never interrupts playback. `seed`
    /// keeps the result reproducible for tests.
    pub fn shuffle_upcoming(&mut self, seed: u64) {
        if let Some(upcoming) = self.tracks.get_mut(1..) {
            crate::util::shuffle(upcoming, seed);
        }
    }

    /// Record a track as just-played and push it onto `recently_played`.
    /// Deduplicates by dedup key, keeping most-recent-first. Trims to `max_len`.
    pub fn record_played(&mut self, track: &Track, max_len: usize) {
        let key = track.dedup_key();
        self.recently_played.retain(|t| t.dedup_key() != key);
        self.recently_played.push_front(track.clone());
        while self.recently_played.len() > max_len {
            self.recently_played.pop_back();
        }
    }

    pub fn previous_pos_filtered(&self, filter: impl Fn(&Track) -> bool) -> Option<usize> {
        self.recently_played.iter().position(filter)
    }

    /// Restore the track at `pos` in `recently_played` to the front of the
    /// queue (becomes the new current track), dropping everything before it.
    /// `pos` comes from [`Self::previous_pos_filtered`] and must be in bounds.
    pub fn restore_previous(&mut self, pos: usize) {
        debug_assert!(pos < self.recently_played.len());
        if let Some(track) = self.recently_played.drain(..=pos).next_back() {
            self.tracks.insert(0, track);
        }
    }

    pub fn remove_recent_at(&mut self, indices: &[usize]) -> usize {
        if indices.is_empty() {
            return 0;
        }
        let mut targets = crate::util::sorted_targets(indices);
        let original = self.recently_played.len();
        let mut i = 0usize;
        self.recently_played.retain(|_| {
            let drop_it = matches!(targets.peek(), Some(&r) if r == i);
            if drop_it {
                targets.next();
            }
            i += 1;
            !drop_it
        });
        original - self.recently_played.len()
    }

    pub fn set_queue(&mut self, tracks: Vec<Track>, max_len: usize) {
        let old = self.current().cloned();
        let new_key = tracks.first().map(Track::cache_key);
        if let (Some(old), Some(new_key)) = (old, new_key) {
            if old.cache_key() != new_key {
                self.record_played(&old, max_len);
            }
        }
        self.tracks = tracks;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_track(id: &str, url: &str) -> Track {
        let mut t = Track {
            title: format!("Track {id}"),
            artists: vec!["Artist".into()],
            genres: Vec::new(),
            source: ProviderId::YouTube,
            providers: HashMap::new(),
        };
        t.set_provider(
            ProviderId::YouTube,
            ProviderTrack {
                id: id.into(),
                url: url.into(),
                artist_ids: Vec::new(),
                duration: 10,
                thumbnail: String::new(),
                album: None,
                play_count: 0,
                genres: Vec::new(),
            },
        );
        t
    }

    #[test]
    fn multiple_artists_keep_ids_aligned_and_clickable() {
        let track = Track::from_provider_artists(
            ProviderId::YouTube,
            "id".into(),
            "url".into(),
            "Title",
            vec!["A".into(), "A".into(), String::new(), "B".into()],
            0,
            String::new(),
            None,
            vec![
                "yt-a".into(),
                "duplicate".into(),
                "unnamed".into(),
                "yt-b".into(),
            ],
        );

        assert_eq!(track.artists, ["A", "B"]);
        assert_eq!(
            track.provider_artist_ids(ProviderId::YouTube),
            ["yt-a", "yt-b"]
        );
        assert_eq!(track.artist_target(1), Some(("yt-b", ProviderId::YouTube)));
        assert_eq!(track.primary_artist(), "A");
        assert_eq!(track.artist_text(), "A, B");
    }

    #[test]
    fn legacy_single_artist_fields_migrate_to_lists() {
        let legacy = r#"{"title":"T","artist":"A, B","source":"YouTube",
            "providers":{"YouTube":{"id":"x","url":"u","artist_id":"yt-a",
            "duration":0,"thumbnail":"","album":null}}}"#;
        let track: Track = serde_json::from_str(legacy).unwrap();
        assert_eq!(track.artists, ["A, B"]);
        assert_eq!(track.provider_artist_ids(ProviderId::YouTube), ["yt-a"]);

        let saved = serde_json::to_value(&track).unwrap();
        assert!(saved.get("artist").is_none());
        assert_eq!(saved["artists"][0], "A, B");
        assert!(saved["providers"]["YouTube"].get("artist_id").is_none());
        assert_eq!(saved["providers"]["YouTube"]["artist_ids"][0], "yt-a");
    }

    #[test]
    fn play_queue_advance_and_restore_previous() {
        let mut q = PlayQueue::new();
        q.tracks = vec![
            make_track("1", "url1"),
            make_track("2", "url2"),
            make_track("3", "url3"),
        ];
        assert_eq!(
            q.current().map(|t| t.provider_id(ProviderId::YouTube)),
            Some(Some("1"))
        );

        assert!(q.advance());
        assert_eq!(
            q.current().map(|t| t.provider_id(ProviderId::YouTube)),
            Some(Some("2"))
        );

        let t1 = make_track("1", "url1");
        q.record_played(&t1, 50);
        q.restore_previous(0);
        assert_eq!(
            q.current().map(|t| t.provider_id(ProviderId::YouTube)),
            Some(Some("1"))
        );

        assert!(q.advance());
        assert_eq!(
            q.current().map(|t| t.provider_id(ProviderId::YouTube)),
            Some(Some("2"))
        );
        assert!(q.advance());
        assert_eq!(
            q.current().map(|t| t.provider_id(ProviderId::YouTube)),
            Some(Some("3"))
        );
        assert!(q.advance());
        assert!(q.current().is_none());
        assert!(!q.advance());
    }

    #[test]
    fn shuffle_upcoming_keeps_the_current_track_first() {
        let mut q = PlayQueue::new();
        q.tracks = (0..12)
            .map(|i| make_track(&i.to_string(), &format!("url{i}")))
            .collect();
        q.shuffle_upcoming(7);

        assert_eq!(
            q.current().and_then(|t| t.provider_id(ProviderId::YouTube)),
            Some("0")
        );
        let mut ids: Vec<&str> = q
            .tracks
            .iter()
            .filter_map(|t| t.provider_id(ProviderId::YouTube))
            .collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            ["0", "1", "10", "11", "2", "3", "4", "5", "6", "7", "8", "9"]
        );
    }

    #[test]
    fn play_queue_empty() {
        let mut q = PlayQueue::new();
        assert!(q.current().is_none());
        assert!(!q.advance());
        assert!(q.current().is_none());
    }

    #[test]
    fn restore_previous_drains_through_pos() {
        let mut q = PlayQueue::new();
        q.tracks = vec![make_track("9", "url9")];
        for id in ["1", "2", "3"] {
            q.record_played(&make_track(id, &format!("url{id}")), 50);
        }
        // Most-recent-first: [3, 2, 1]. Restoring index 1 drops "3" and
        // brings back "2", leaving "1" in history.
        q.restore_previous(1);
        assert_eq!(
            q.current().map(|t| t.provider_id(ProviderId::YouTube)),
            Some(Some("2"))
        );
        let recent: Vec<_> = q
            .recently_played
            .iter()
            .map(|t| t.provider_id(ProviderId::YouTube).unwrap_or(""))
            .collect();
        assert_eq!(recent, vec!["1"]);
    }

    #[test]
    fn record_played_order_and_dedup() {
        let mut q = PlayQueue::new();
        let t1 = make_track("1", "url1");
        let t2 = make_track("2", "url2");
        let t3 = make_track("3", "url3");

        q.record_played(&t1, 50);
        q.record_played(&t2, 50);
        q.record_played(&t3, 50);

        assert_eq!(q.recently_played.len(), 3);
        assert_eq!(
            q.recently_played[0].provider_id(ProviderId::YouTube),
            Some("3")
        );
        assert_eq!(
            q.recently_played[2].provider_id(ProviderId::YouTube),
            Some("1")
        );

        q.record_played(&t2, 50);
        assert_eq!(q.recently_played.len(), 3);
        assert_eq!(
            q.recently_played[0].provider_id(ProviderId::YouTube),
            Some("2")
        );
        assert_eq!(
            q.recently_played[1].provider_id(ProviderId::YouTube),
            Some("3")
        );
        assert_eq!(
            q.recently_played[2].provider_id(ProviderId::YouTube),
            Some("1")
        );
    }

    #[test]
    fn remove_recent_at_unsorted_and_dedup() {
        let mut q = PlayQueue::new();
        for i in 1..=5 {
            q.recently_played
                .push_back(make_track(&i.to_string(), &format!("url{i}")));
        }
        assert_eq!(q.remove_recent_at(&[3, 0, 3, 99]), 2);
        let ids: Vec<_> = q
            .recently_played
            .iter()
            .map(|t| t.provider_id(ProviderId::YouTube).unwrap_or(""))
            .collect();
        assert_eq!(ids, vec!["2", "3", "5"]);
    }

    #[test]
    fn record_played_truncates_to_max() {
        let mut q = PlayQueue::new();
        for i in 1..=60 {
            q.record_played(&make_track(&i.to_string(), &format!("url{i}")), 50);
        }
        assert_eq!(q.recently_played.len(), 50);
        assert_eq!(
            q.recently_played[0].provider_id(ProviderId::YouTube),
            Some("60")
        );
        assert_eq!(
            q.recently_played[49].provider_id(ProviderId::YouTube),
            Some("11")
        );
    }

    #[test]
    fn cache_key_uses_slug_prefix() {
        let track = make_track("abc123", "url");
        assert_eq!(track.cache_key(), "youtube:abc123");
        assert_eq!(
            ProviderId::SoundCloud.cache_key("abc123"),
            "soundcloud:abc123"
        );
        assert_eq!(ProviderId::LastFm.cache_key("x"), "lastfm:x");
    }

    #[test]
    fn same_identity_matches_cache_key_equality() {
        let a = make_track("abc123", "url");
        let b = make_track("abc123", "other-url");
        assert!(a.same_identity(&b));

        let mut same_id_other_source = a.clone();
        same_id_other_source.source = ProviderId::SoundCloud;
        assert!(!a.same_identity(&same_id_other_source));

        let other_id = make_track("def456", "url");
        assert!(!a.same_identity(&other_id));
    }

    #[test]
    fn web_url_prefers_the_source_provider_then_any_carrier() {
        let mut t = make_track("abc123", "https://youtube.com/watch?v=abc123");
        assert_eq!(
            t.web_url().as_deref(),
            Some("https://youtube.com/watch?v=abc123")
        );

        // MusicBrainz carries no url, so the page is built from the MBID.
        t.set_provider(
            ProviderId::MusicBrainz,
            ProviderTrack {
                id: "mbid-1".into(),
                ..Default::default()
            },
        );
        assert_eq!(
            t.web_url().as_deref(),
            Some("https://youtube.com/watch?v=abc123")
        );
        t.source = ProviderId::MusicBrainz;
        assert_eq!(
            t.web_url().as_deref(),
            Some("https://musicbrainz.org/track/mbid-1")
        );

        // No page anywhere: a Bandcamp source with a direct MP3 url.
        let mut bc = Track {
            title: "T".into(),
            artists: vec!["A".into()],
            genres: Vec::new(),
            source: ProviderId::Bandcamp,
            providers: HashMap::new(),
        };
        bc.set_provider(
            ProviderId::Bandcamp,
            ProviderTrack {
                id: "12345".into(),
                url: "https://t4.bcbits.com/stream/abc/file.mp3".into(),
                ..Default::default()
            },
        );
        assert_eq!(bc.web_url(), None);
    }

    #[test]
    fn queue_tab_serde() {
        let json = r#"{"tracks":[],"recently_played":[],"queue_tab":"RecentlyPlayed"}"#;
        let q: PlayQueue = serde_json::from_str(json).unwrap();
        assert_eq!(q.queue_tab, QueueTab::RecentlyPlayed);

        let serialized = serde_json::to_string(&q).unwrap();
        let restored: PlayQueue = serde_json::from_str(&serialized).unwrap();
        assert_eq!(restored.queue_tab, QueueTab::RecentlyPlayed);
    }

    #[test]
    fn genres_normalize_and_merge_sources() {
        let mut track = make_track("genres", "");
        track.set_genres(["Hip-Hop", "hip hop", " Indie Rock "]);
        assert_eq!(track.genres, ["hip hop", "indie rock"]);

        track.set_provider_genres(ProviderId::YouTube, ["HIP HOP", "Ambient", "hip-hop"]);
        track.set_provider(ProviderId::MusicBrainz, ProviderTrack::default());
        track.set_provider_genres(ProviderId::MusicBrainz, ["HipHop", "Trip-Hop"]);

        let genres = track.all_genres();
        assert_eq!(
            genres.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            ["ambient", "hip hop", "indie rock", "trip hop"]
        );
        let hip_hop = genres.iter().find(|g| g.name == "hip hop").unwrap();
        assert_eq!(
            hip_hop.sources,
            [
                GenreSource::Manual,
                GenreSource::Provider(ProviderId::YouTube),
                GenreSource::Provider(ProviderId::MusicBrainz),
            ]
        );
    }

    #[test]
    fn genres_default_when_missing_from_saved_json() {
        let track: Track = serde_json::from_str(
            r#"{"title":"T","artists":["A"],"source":"youtube","providers":{}}"#,
        )
        .unwrap();
        assert!(track.genres.is_empty());
        assert!(track.all_genres().is_empty());
    }
}
