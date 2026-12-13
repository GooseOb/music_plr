use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::JsonFileStore;
use crate::{
    application::ports::{JsonStore, StoreLocation},
    domain::library::Track,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrashStore {
    pub tracks: Vec<Track>,
    /// Membership index over `tracks`, rebuilt on load and on every
    /// [`replace_at`](Self::replace_at) call, and kept in sync by
    /// [`add_tracks`](Self::add_tracks)/[`remove_keys`](Self::remove_keys).
    /// Tracks may only be replaced through `replace_at`, never mutated by
    /// writing to `tracks` directly, since that would desync this.
    #[serde(skip)]
    keys: HashSet<String>,
}

impl JsonStore for TrashStore {
    const FILE: &'static str = "trashbin.json";
    const LOCATION: StoreLocation = StoreLocation::Data;

    fn after_load(&mut self) {
        self.reindex();
    }
}

impl TrashStore {
    fn reindex(&mut self) {
        self.keys = self.tracks.iter().map(Track::cache_key).collect();
    }

    pub fn contains(&self, track: &Track) -> bool {
        self.keys.contains(&track.cache_key())
    }

    /// Replace a track and refresh the membership index, since the edit may
    /// have changed the provider identity that the key is built from.
    pub fn replace_at(&mut self, index: usize, track: Track) {
        if let Some(old) = self.tracks.get_mut(index) {
            *old = track;
            self.reindex();
        }
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn add_tracks<'a, I>(&mut self, tracks: I) -> usize
    where
        I: IntoIterator<Item = &'a Track>,
    {
        let before = self.tracks.len();
        self.tracks.extend(
            tracks
                .into_iter()
                .filter(|track| self.keys.insert(track.cache_key()))
                .cloned(),
        );
        let inserted = self.tracks.len() - before;
        if inserted > 0 {
            self.save();
        }
        inserted
    }

    /// Remove every track whose cache key is in `keys`. Key-based (rather
    /// than positional) so removal works from any view showing the track,
    /// not just the trashbin view itself.
    pub fn remove_keys(&mut self, keys: &std::collections::HashSet<String>) -> usize {
        if keys.is_empty() {
            return 0;
        }
        let before = self.tracks.len();
        self.tracks.retain(|t| !keys.contains(&t.cache_key()));
        self.keys.retain(|key| !keys.contains(key));
        let removed = before - self.tracks.len();
        if removed > 0 {
            self.save();
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::catalog::{ProviderId, ProviderTrack};

    fn mk_for(provider: ProviderId, id: &str) -> Track {
        let providers = std::collections::HashMap::from([(
            provider,
            ProviderTrack {
                id: id.to_string(),
                url: id.to_string(),
                artist_ids: Vec::new(),
                duration: 0,
                thumbnail: String::new(),
                album: None,
                play_count: 0,
                genres: Vec::new(),
            },
        )]);
        Track {
            title: id.to_string(),
            artists: Vec::new(),
            genres: Vec::new(),
            source: provider,
            providers,
        }
    }

    fn mk(id: &str) -> Track {
        mk_for(ProviderId::YouTube, id)
    }

    #[test]
    fn add_dedups_by_cache_key() {
        let mut store = TrashStore::default();
        assert_eq!(store.add_tracks([mk("a")].iter()), 1);
        assert_eq!(store.add_tracks([mk("a")].iter()), 0);
        assert_eq!(store.len(), 1);
        assert!(store.contains(&mk("a")));
        assert!(!store.contains(&mk("b")));
    }

    #[test]
    fn remove_keys_drops_matching_tracks() {
        let mut store = TrashStore::default();
        store.add_tracks([mk("a"), mk("b"), mk("c")].iter());
        let keys: std::collections::HashSet<String> = ["youtube:a", "youtube:c"]
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(store.remove_keys(&keys), 2);
        assert_eq!(store.len(), 1);
        assert!(store.contains(&mk("b")));
        assert!(!store.contains(&mk("a")));
        assert_eq!(store.remove_keys(&std::collections::HashSet::new()), 0);
    }

    #[test]
    fn replacing_a_track_reindexes_its_identity() {
        let mut store = TrashStore::default();
        store.add_tracks([mk("a")].iter());
        assert!(store.contains(&mk("a")));

        store.replace_at(0, mk_for(ProviderId::SoundCloud, "b"));

        assert_eq!(store.len(), 1);
        assert!(!store.contains(&mk("a")));
        assert!(store.contains(&mk_for(ProviderId::SoundCloud, "b")));
    }

    #[test]
    fn loading_rebuilds_the_membership_index() {
        // `keys` is never persisted, so a deserialized store has to reindex.
        let json = r#"{"tracks":[{"title":"a","artist":"","source":"YouTube",
            "providers":{"YouTube":{"id":"a","url":"a","artist_id":null,
            "duration":0,"thumbnail":"","album":null,"play_count":0}}}]}"#;
        let mut store: TrashStore = serde_json::from_str(json).unwrap();
        assert!(!store.contains(&mk("a")));
        store.after_load();
        assert!(store.contains(&mk("a")));
        assert_eq!(store.tracks.len(), 1);
    }
}
