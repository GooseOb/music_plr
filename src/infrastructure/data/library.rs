//! Persistence for saved library items.
use serde::{Deserialize, Serialize};

use super::JsonFileStore;
pub use crate::domain::library::{Card, CardRef, LibraryItem, LibraryKind};
use crate::{
    application::ports::{JsonStore, StoreLocation},
    domain::catalog::ProviderId,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LibraryStore {
    pub items: Vec<Card>,
}

impl JsonStore for LibraryStore {
    const FILE: &'static str = "library.json";
    const LOCATION: StoreLocation = StoreLocation::Data;
}

impl LibraryStore {
    /// Position of the item with the given identity, if saved.
    pub fn position(&self, kind: LibraryKind, provider: ProviderId, id: &str) -> Option<usize> {
        self.items
            .iter()
            .position(|it| it.kind == kind && it.provider == provider && it.id == id)
    }

    pub fn contains(&self, kind: LibraryKind, provider: ProviderId, id: &str) -> bool {
        self.position(kind, provider, id).is_some()
    }

    /// Save an item. No-op if it is already present (so repeated saves are
    /// idempotent).
    pub fn add(&mut self, item: Card) {
        if !self.contains(item.kind, item.provider, &item.id) {
            self.items.push(item);
            self.save_to_disk();
        }
    }

    /// Remove the item with the given identity. Returns true if something was
    /// removed.
    pub fn remove(&mut self, kind: LibraryKind, provider: ProviderId, id: &str) -> bool {
        let before = self.items.len();
        self.items
            .retain(|it| !(it.kind == kind && it.provider == provider && it.id == id));
        let removed = self.items.len() != before;
        if removed {
            self.save_to_disk();
        }
        removed
    }

    /// Insert an item at `pos` (clamped), skipping it if the same identity
    /// already exists. Persists to disk.
    pub fn insert(&mut self, item: Card, pos: usize) {
        if self.contains(item.kind, item.provider, &item.id) {
            return;
        }
        let pos = pos.min(self.items.len());
        self.items.insert(pos, item);
        self.save_to_disk();
    }

    /// Move the item at `from` to `to` (clamped), persisting the result.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.items.len() {
            return;
        }
        let item = self.items.remove(from);
        let to = to.min(self.items.len());
        self.items.insert(to, item);
        self.save_to_disk();
    }

    fn save_to_disk(&self) {
        JsonFileStore::save(self);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn item_for(kind: LibraryKind, provider: ProviderId, id: &str) -> Card {
        Arc::new(LibraryItem {
            kind,
            id: id.to_string(),
            title: format!("Title {id}"),
            thumbnail: String::new(),
            provider,
            url: String::new(),
        })
    }

    fn item(kind: LibraryKind, id: &str) -> Card {
        item_for(kind, ProviderId::default(), id)
    }

    #[test]
    fn web_url_needs_an_advertised_page() {
        assert_eq!(item(LibraryKind::Album, "a").web_url(), None);
        let mut with_url = item(LibraryKind::Album, "a");
        Arc::make_mut(&mut with_url).url = "https://example.test/a".into();
        assert_eq!(with_url.web_url(), Some("https://example.test/a"));
    }

    #[test]
    fn items_saved_without_a_url_still_load() {
        // Pre-url library.json entries deserialize with an empty page.
        let json = r#"{"items":[{"kind":"Album","id":"x","title":"X","thumbnail":""}]}"#;
        let store: LibraryStore = serde_json::from_str(json).unwrap();
        assert_eq!(store.items[0].url, "");
        assert_eq!(store.items[0].provider, ProviderId::YouTube);
    }

    #[test]
    fn save_is_idempotent() {
        let mut s = LibraryStore::default();
        s.add(item(LibraryKind::Album, "a1"));
        s.add(item(LibraryKind::Album, "a1"));
        assert_eq!(s.items.len(), 1);
    }

    #[test]
    fn save_keeps_distinct_kinds_same_id() {
        let mut s = LibraryStore::default();
        s.add(item(LibraryKind::Album, "x"));
        s.add(item(LibraryKind::Artist, "x"));
        assert_eq!(s.items.len(), 2);
    }

    #[test]
    fn remove_uses_identity() {
        let mut s = LibraryStore::default();
        s.add(item(LibraryKind::Album, "x"));
        s.add(item(LibraryKind::Artist, "x"));
        assert!(s.remove(LibraryKind::Album, ProviderId::YouTube, "x"));
        assert!(!s.remove(LibraryKind::Album, ProviderId::YouTube, "x"));
        assert_eq!(s.items.len(), 1);
    }

    #[test]
    fn the_same_id_on_two_providers_keeps_both_entries() {
        let mut s = LibraryStore::default();
        let yt = item_for(LibraryKind::Album, ProviderId::YouTube, "123");
        let sc = item_for(LibraryKind::Album, ProviderId::SoundCloud, "123");
        s.add(yt);
        s.add(sc);

        assert_eq!(s.items.len(), 2);
        assert!(s.contains(LibraryKind::Album, ProviderId::YouTube, "123"));
        assert!(s.contains(LibraryKind::Album, ProviderId::SoundCloud, "123"));

        assert!(s.remove(LibraryKind::Album, ProviderId::SoundCloud, "123"));
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.items[0].provider, ProviderId::YouTube);
    }

    #[test]
    fn insert_and_move_items() {
        let mut s = LibraryStore::default();
        s.add(item(LibraryKind::Artist, "a"));
        s.add(item(LibraryKind::Album, "b"));
        s.add(item(LibraryKind::Playlist, "c"));

        s.insert(item(LibraryKind::Artist, "d"), 1);
        assert_eq!(s.items.len(), 4);
        assert_eq!(s.items[1].id, "d");

        s.insert(item(LibraryKind::Artist, "a"), 0);
        assert_eq!(s.items.len(), 4);

        s.move_item(3, 1);
        assert_eq!(s.items.len(), 4);
        assert_eq!(s.items[1].id, "c");
    }
}
