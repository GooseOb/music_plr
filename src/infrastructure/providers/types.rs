//! Provider identities, capabilities and the result types shared by backends.

use serde::{Deserialize, Serialize};

pub use crate::domain::catalog::{
    AlbumMeta, CardData, PlaylistWrite, ProviderId, SearchScope, ServerPlaylist,
};

/// Progress events from the player-client race that precedes streaming or
/// downloading. Emitted on the caller's channel and surfaced as toasts.
#[derive(Debug, Clone)]
pub enum ClientEvent {
    Resolving,
    Resolved(String),
    Unavailable,
}

/// Provider-agnostic search result: the playable tracks plus the active tab
/// describing which scopes produced card lists. Only `YouTube` currently
/// produces card tabs; other providers return a flat track list under
/// `SearchTab::Songs`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchTab {
    #[default]
    Songs,
    Videos,
    Artists(Vec<CardData>),
    Albums(Vec<CardData>),
    Playlists(Vec<CardData>),
}

impl From<SearchScope> for SearchTab {
    fn from(scope: SearchScope) -> Self {
        match scope {
            SearchScope::Songs => SearchTab::Songs,
            SearchScope::Videos => SearchTab::Videos,
            SearchScope::Artists => SearchTab::Artists(Vec::new()),
            SearchScope::Albums => SearchTab::Albums(Vec::new()),
            SearchScope::Playlists => SearchTab::Playlists(Vec::new()),
        }
    }
}

impl From<&SearchTab> for SearchScope {
    fn from(tab: &SearchTab) -> Self {
        match tab {
            SearchTab::Songs => SearchScope::Songs,
            SearchTab::Videos => SearchScope::Videos,
            SearchTab::Artists(_) => SearchScope::Artists,
            SearchTab::Albums(_) => SearchScope::Albums,
            SearchTab::Playlists(_) => SearchScope::Playlists,
        }
    }
}

impl SearchTab {
    /// Whether this tab shows the playable track list (vs. card results).
    pub fn is_track_tab(&self) -> bool {
        matches!(self, SearchTab::Songs | SearchTab::Videos)
    }

    /// Number of card results shown by this tab (artists/albums/playlists).
    /// Returns `None` for the track tabs (`Songs`/`Videos`), whose result
    /// count lives in the sibling `Vec<Track>` returned alongside the tab.
    pub fn card_count(&self) -> Option<usize> {
        match self {
            SearchTab::Songs | SearchTab::Videos => None,
            SearchTab::Artists(items) | SearchTab::Albums(items) | SearchTab::Playlists(items) => {
                Some(items.len())
            }
        }
    }

    /// Append the next page of card results. A page of a different kind (a
    /// provider that answered a card query with tracks) is dropped, so the
    /// visible tab always stays a single coherent list.
    pub fn append_cards(&mut self, page: Self) {
        match (self, page) {
            (SearchTab::Artists(items), SearchTab::Artists(more))
            | (SearchTab::Albums(items), SearchTab::Albums(more))
            | (SearchTab::Playlists(items), SearchTab::Playlists(more)) => items.extend(more),
            _ => {}
        }
    }
}
