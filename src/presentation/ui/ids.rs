use iced::widget::Id;

use super::scroll::RailKey;
use crate::presentation::model::{pane::PaneId, DateSide};

/// Id of a pane's card-hosting scrollable: the card tab of a search view, an
/// artist page or the Home feed. A pane renders either a track list or cards,
/// never both, so one id per pane serves both card hosts; it is captured only
/// for its scroll offset (card right-clicks), never for drop hit-testing.
pub fn card_list_id(pane: PaneId) -> Id {
    Id::from(format!("card_list:{pane}"))
}

/// Id of the Edit popup's manual-search result list: a fixed id like the queue
/// panel's two, so the capture pass files its geometry without the popup's
/// virtual pane id having to be a real pane.
pub const MANUAL_SEARCH_LIST_ID: Id = Id::new("edit_manual_search_list");

/// Id of a horizontal card shelf (an artist page's section row, a Home rail).
/// Keyed by pane *and* rail: every shelf lays itself out on each pass, so one id
/// per pane would collide — and the card menu needs each shelf's own horizontal
/// offset to un-shift a right-click.
pub fn card_row_id(pane: PaneId, rail: RailKey) -> Id {
    Id::from(format!("card_row:{pane}:{}", rail.slug()))
}

/// Id of the context-menu panel and its rows. Rows all share one id;
/// `CaptureBounds` records their bounds in visit (top-to-bottom) order so a
/// submenu can be aligned with its parent row.
pub const CONTEXT_MENU_PANEL_ID: Id = Id::new("context_menu_panel");
pub const CONTEXT_MENU_ROW_ID: Id = Id::new("context_menu_row");

pub const QUEUE_LIST_ID: Id = Id::new("queue_list");
pub const QUEUE_RECENT_LIST_ID: Id = Id::new("queue_recent_list");

pub const TRACK_LIST_SEARCH_ID: Id = Id::new("track_list_search_input");

pub const SIDEBAR_LIST_ID: Id = Id::new("sidebar_playlist_list");
pub const SIDEBAR_SERVER_PLAYLISTS_LIST_ID: Id = Id::new("sidebar_server_playlist_list");
pub const LIBRARY_LIST_ID: Id = Id::new("sidebar_library_list");

pub fn track_list_id(pane: PaneId) -> Id {
    match pane {
        crate::presentation::model::pane::QUEUE_PANE_ID => QUEUE_LIST_ID,
        crate::presentation::model::pane::RECENT_PANE_ID => QUEUE_RECENT_LIST_ID,
        crate::presentation::model::pane::MANUAL_SEARCH_PANE_ID => MANUAL_SEARCH_LIST_ID,
        _ => Id::from(format!("track_list:{pane}")),
    }
}

pub fn search_input_id(pane: PaneId) -> Id {
    Id::from(format!("search_input:{pane}"))
}

pub fn search_history_list_id(pane: PaneId) -> Id {
    Id::from(format!("search_history_list:{pane}"))
}

pub fn lyrics_scroll_id(pane: PaneId) -> Id {
    Id::from(format!("lyrics_scroll:{pane}"))
}

pub fn date_picker_button_id(pane: PaneId, side: DateSide) -> Id {
    Id::from(format!("date_picker_button:{pane}:{side:?}"))
}

pub fn palette_input_id() -> Id {
    Id::new("palette_input")
}

pub fn palette_list_id() -> Id {
    Id::new("palette_list")
}

pub fn edit_manual_search_input_id() -> Id {
    Id::new("edit_manual_search_input")
}
