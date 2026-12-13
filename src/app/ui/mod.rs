use iced::{
    widget::{self, scrollable, Column, Id, Stack},
    Element,
};

use super::{Dialog, Message, MusicPlayer};
use crate::{
    app::pane::PaneId,
    theme::{self, AppTheme},
};

pub(crate) mod artist;
mod content;
mod date;
mod direction;
mod home;
pub(crate) mod lyrics;
mod overlays;
mod playbar;
mod playlist;
pub(crate) mod primary_selection;
pub(crate) mod progress_bar;
mod queue;
pub(crate) mod right_click;
mod search;
mod settings;
mod shared_components;
mod sidebar;
pub(crate) mod spinner;
mod split;
mod stats;
mod stats_chart;
mod styles;
mod track_list;
pub(super) mod track_list_search;
pub(crate) use date::date_picker_button_id;
pub use lyrics::lyrics_scroll_id;
pub use overlays::{edit_manual_search_input_id, palette_input_id, palette_list_id};
pub use queue::{QUEUE_LIST_ID, QUEUE_RECENT_LIST_ID};
pub use search::{search_history_list_id, search_input_id};
pub use track_list::track_list_id;
use track_list::view_track_list;

/// Id of a pane's card-hosting scrollable: the card tab of a search view, an
/// artist page or the Home feed. A pane renders either a track list or cards,
/// never both, so
/// one id per pane serves both card hosts; it is captured only for its scroll
/// offset (card right-clicks), never for drop hit-testing.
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
pub fn card_row_id(pane: PaneId, rail: crate::app::update::operation::RailKey) -> Id {
    Id::from(format!("card_row:{pane}:{}", rail.slug()))
}

pub(crate) fn scrolled(
    target: crate::app::update::operation::ScrollTarget,
    offset: iced::widget::scrollable::AbsoluteOffset,
) -> Message {
    Message::Scrolled(target, iced::Vector::new(offset.x, offset.y))
}

/// The pane's card host (see [`card_list_id`]): the scrollable itself, so a
/// host can't forget the id its offset is captured under or the message that
/// keeps it fresh.
pub(crate) fn card_scrollable<'a>(
    pane: PaneId,
    content: impl Into<Element<'a, Message, AppTheme>>,
) -> iced::widget::Scrollable<'a, Message, AppTheme> {
    use crate::app::update::operation::ScrollTarget;

    scrollable(content)
        .id(card_list_id(pane))
        .on_scroll(move |vp| scrolled(ScrollTarget::Cards(pane), vp.absolute_offset()))
}

/// Id of the context-menu panel and its rows. Rows all share one id;
/// `CaptureBounds` records their bounds in visit (top-to-bottom) order so a
/// submenu can be aligned with its parent row.
pub const CONTEXT_MENU_PANEL_ID: Id = Id::new("context_menu_panel");
pub const CONTEXT_MENU_ROW_ID: Id = Id::new("context_menu_row");

pub fn view(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let body = [
        sidebar::view_sidebar(player),
        split::view_split_tree(player, &player.session.root),
    ]
    .into_iter()
    .chain(
        player
            .session
            .show_queue
            .then(|| queue::view_queue_panel(player)),
    );

    let layout = Column::with_children([
        player.strings.direction.row(body).into(),
        playbar::view_playbar(player),
    ]);

    let mut stack = Stack::new().push(layout);

    match &player.dialog {
        // A menu opened from inside a dialog (the Edit popup's manual search)
        // keeps that dialog alive in `return_to`: render it underneath, so the
        // menu reads as a popover of the popup rather than of nothing.
        Some(Dialog::ContextMenu(context_menu)) => {
            if let Some(covered) = context_menu.return_to.as_deref() {
                stack = stack.push(overlays::view_dialog_overlay(player, covered));
            }
            stack = stack.push(overlays::view_context_menu(player, context_menu));
        }
        Some(dialog) => {
            stack = stack.push(overlays::view_dialog_overlay(player, dialog));
        }
        None => {
            if let Some(rect) = player.drop_indicator_rect() {
                stack = stack.push(overlays::view_drop_indicator(rect));
            }
        }
    }
    for pane in player.pane_ids() {
        if player.pane(pane).show_search_history {
            if let Some(input_rect) = player.bounds.search_inputs.get(&pane).copied() {
                stack = stack.push(search::view_search_history(player, pane, input_rect));
            }
        }
        if let Some(open) = player
            .view_data_in(pane)
            .stats()
            .and_then(|data| data.date_picker)
        {
            if let Some(anchor) = player
                .bounds
                .date_picker_buttons
                .get(&(pane, open.side))
                .copied()
            {
                stack = stack.push(date::view_date_picker_overlay(player, pane, open, anchor));
            }
        }
    }
    if let Some(notification) = &player.notification {
        stack = stack.push(overlays::view_notification(notification));
    }

    let cursor = player
        .drag
        .cursor_interaction()
        .unwrap_or(iced::mouse::Interaction::None);
    widget::MouseArea::new(stack).interaction(cursor).into()
}
