use iced::{
    widget::{self, scrollable, Column, Stack},
    Element,
};

use super::model::{Dialog, Message, MusicPlayer};
use crate::presentation::{
    features::{
        context_menu::view::view_context_menu,
        playback::view::{view_playbar, view_queue_panel},
        search::view::view_search_history,
        session::view::{view_sidebar, view_split_tree},
        stats::date_picker::view_date_picker_overlay,
    },
    model::pane::PaneId,
    theme::{self, AppTheme},
};

pub(crate) mod direction;
pub(crate) mod ids;
pub(crate) mod overlay;
pub(crate) mod scroll;
pub(crate) mod styles;
pub(crate) mod widgets;

/// The pane's card host (see [`ids::card_list_id`]): the scrollable itself, so
/// a host can't forget the id its offset is captured under or the message that
/// keeps it fresh.
pub(crate) fn card_scrollable<'a>(
    pane: PaneId,
    content: impl Into<Element<'a, Message, AppTheme>>,
) -> iced::widget::Scrollable<'a, Message, AppTheme> {
    scrollable(content)
        .id(ids::card_list_id(pane))
        .on_scroll(move |vp| {
            scroll::scrolled(scroll::ScrollTarget::Cards(pane), vp.absolute_offset())
        })
}

pub fn view(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let body = [
        view_sidebar(player),
        view_split_tree(player, &player.session.root),
    ]
    .into_iter()
    .chain(player.session.show_queue.then(|| view_queue_panel(player)));

    let layout = Column::with_children([
        player.strings.direction.row(body).into(),
        view_playbar(player),
    ]);

    let mut stack = Stack::new().push(layout);

    match &player.dialog {
        // A menu opened from inside a dialog (the Edit popup's manual search)
        // keeps that dialog alive in `return_to`: render it underneath, so the
        // menu reads as a popover of the popup rather than of nothing.
        Some(Dialog::ContextMenu(context_menu)) => {
            if let Some(covered) = context_menu.return_to.as_deref() {
                stack = stack.push(overlay::view_dialog_overlay(player, covered));
            }
            stack = stack.push(view_context_menu(player, context_menu));
        }
        Some(dialog) => {
            stack = stack.push(overlay::view_dialog_overlay(player, dialog));
        }
        None => {
            if let Some(rect) = player.drop_indicator_rect() {
                stack = stack.push(overlay::view_drop_indicator(rect));
            }
        }
    }
    for pane in player.pane_ids() {
        if player.pane(pane).show_search_history {
            if let Some(input_rect) = player.bounds.search_inputs.get(&pane).copied() {
                stack = stack.push(view_search_history(player, pane, input_rect));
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
                stack = stack.push(view_date_picker_overlay(player, pane, open, anchor));
            }
        }
    }
    if let Some(notification) = &player.notification {
        stack = stack.push(overlay::view_notification(notification));
    }

    let cursor = player
        .drag
        .cursor_interaction()
        .unwrap_or(iced::mouse::Interaction::None);
    widget::MouseArea::new(stack).interaction(cursor).into()
}
