use iced::{widget::scrollable, Vector};

use crate::presentation::model::{pane::PaneId, Message};

/// Which scrollable a scroll belongs to. The inverse of `CaptureBounds`'s
/// id classification, so every scrollable reports its offset against the same
/// key the capture pass files it under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollTarget {
    /// A track list: a pane's own, or the global queue/recent panel (whose
    /// virtual `PaneId` is not a real pane).
    Tracks(PaneId),
    /// A pane's card host: its search card tab or artist page.
    Cards(PaneId),
    /// One card shelf, scrolled sideways: an artist-page section or a Home
    /// rail. Only the horizontal offset matters.
    CardRow(PaneId, RailKey),
    /// The sidebar's local playlist list.
    Sidebar,
    /// The sidebar's server-playlist rows (one list, grouped by provider).
    ServerPlaylists,
    /// The sidebar's saved-library list.
    Library,
}

/// Which sideways-scrolling shelf a card sits in. Home rails are addressed by
/// their stable [`HomeRailId`], so a refresh that reorders the page cannot hand
/// one rail's offset to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RailKey {
    Artist(crate::infrastructure::providers::ArtistSectionKind),
    Home(crate::presentation::model::home::HomeRailId),
}

impl RailKey {
    /// Stable fragment of the shelf's scrollable id (see [`super::ids::card_row_id`]).
    pub fn slug(self) -> String {
        match self {
            RailKey::Artist(section) => format!("artist:{}", section as usize),
            RailKey::Home(rail) => format!("home:{}", rail.slug()),
        }
    }
}

pub(crate) fn scrolled(target: ScrollTarget, offset: scrollable::AbsoluteOffset) -> Message {
    Message::Scrolled(target, Vector::new(offset.x, offset.y))
}
