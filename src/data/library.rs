use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{JsonStore, StoreLocation};
use crate::providers::ProviderId;

/// What kind of thing a [`LibraryItem`] represents. Distinguishes the three
/// saveable entity types so the saved list and lookups can be grouped/filtered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LibraryKind {
    #[default]
    Album,
    Artist,
    Playlist,
}

impl LibraryKind {
    /// The kind string the provider's `browse` path takes for this card.
    pub fn browse_kind(self) -> &'static str {
        match self {
            LibraryKind::Album => "album",
            LibraryKind::Artist => "artist",
            LibraryKind::Playlist => "playlist",
        }
    }
}

/// A single saved library entry and the shared identity every card carries.
/// A saved item can be dragged (onto the playlist list or library) or opened
/// via the card-press mechanism. `provider` records which provider supplied
/// `id`, so reopening the item hits the right backend. `url` is the public page
/// the provider advertised, empty for providers that expose no page address
/// (the entry is then not offered "Open in browser").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LibraryItem {
    pub kind: LibraryKind,
    pub id: String,
    pub title: String,
    pub thumbnail: String,
    #[serde(default)]
    pub provider: ProviderId,
    #[serde(default)]
    pub url: String,
}

impl LibraryItem {
    /// The borrowed card identity of this item.
    pub fn card_ref(&self) -> CardRef<'_> {
        CardRef {
            kind: self.kind,
            provider: self.provider,
            id: &self.id,
            title: &self.title,
            thumbnail: &self.thumbnail,
            url: &self.url,
        }
    }

    /// The public web page for this card, when the provider advertised one.
    pub fn web_url(&self) -> Option<&str> {
        (!self.url.is_empty()).then_some(self.url.as_str())
    }
}

/// A card's identity in borrowed form — the same fields a [`LibraryItem`]
/// carries, without cloning. Cards describe themselves once (see
/// `ViewKind::card_ref`) and everything that reads a card's kind, provider, id,
/// title, artwork or public page goes through this.
#[derive(Debug, Clone, Copy)]
pub struct CardRef<'a> {
    pub kind: LibraryKind,
    pub provider: ProviderId,
    pub id: &'a str,
    pub title: &'a str,
    pub thumbnail: &'a str,
    /// Public page, empty when the provider advertised none.
    pub url: &'a str,
}

impl<'a> CardRef<'a> {
    /// The public web page for this card, when one was advertised.
    pub fn web_url(&self) -> Option<&'a str> {
        (!self.url.is_empty()).then_some(self.url)
    }
}

impl From<CardRef<'_>> for LibraryItem {
    fn from(card: CardRef<'_>) -> Self {
        Self {
            kind: card.kind,
            id: card.id.to_string(),
            title: card.title.to_string(),
            thumbnail: card.thumbnail.to_string(),
            provider: card.provider,
            url: card.url.to_string(),
        }
    }
}

/// A card handed around by the UI: the view and every message it emits for one
/// card row share a single [`LibraryItem`], so cloning the handle never copies
/// the strings inside it. `Arc` (not `Rc`) because [`Message`](crate::app::Message)
/// has to stay `Send`.
pub type Card = Arc<LibraryItem>;

/// The flat fields a v1.5.4 card carried, before cards grew a shared identity.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct LegacyCardFields {
    pub id: String,
    #[serde(alias = "name")]
    pub title: String,
    pub thumbnail: String,
    pub url: String,
}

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

    /// Whether an item with the given identity is already saved.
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
        JsonStore::save(self);
    }
}

#[cfg(test)]
mod tests {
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

        // Insert at an explicit position.
        s.insert(item(LibraryKind::Artist, "d"), 1);
        assert_eq!(s.items.len(), 4);
        assert_eq!(s.items[1].id, "d");

        // Duplicate insert is a no-op.
        s.insert(item(LibraryKind::Artist, "a"), 0);
        assert_eq!(s.items.len(), 4);

        // Move the last item up to position 1.
        s.move_item(3, 1);
        assert_eq!(s.items.len(), 4);
        assert_eq!(s.items[1].id, "c");
    }
}
