use std::borrow::Cow;

use iced::Element;

use super::{anchored_menu, main_menu_panel, menu_item, menu_row_len};
use crate::presentation::{
    icons,
    model::{
        interaction::{CardAction, CardMenuState, ContextMenuFocus},
        Message, MusicPlayer,
    },
    theme::AppTheme,
};

/// The card context menu: the flat "Open / Open in browser / Save as playlist"
/// list for the right-clicked artist, album or playlist card.
pub(crate) fn view_card_menu<'a>(
    player: &'a MusicPlayer,
    menu: &'a CardMenuState,
) -> Element<'a, Message, AppTheme> {
    let row_len = menu_row_len(player);
    let saved = menu.saved(&player.library);
    let actions = menu.actions();
    let rows = actions.iter().enumerate().map(|(i, action)| {
        let focused = menu.anchor.hovered == Some(ContextMenuFocus::Item(i));
        let (label, icon) = card_action(*action, saved, player.strings);
        menu_item(
            player.strings.direction,
            label,
            icon,
            i,
            focused,
            false,
            (*action).into(),
            row_len,
        )
    });

    anchored_menu(&menu.anchor, main_menu_panel(player, rows))
}

/// Label and icon shown for a card-menu entry. `saved` decides how the library
/// entry reads ("Add" vs "Remove").
fn card_action(
    action: CardAction,
    saved: bool,
    tr: &crate::presentation::i18n::Strings,
) -> (Cow<'static, str>, &'static [u8]) {
    let label = match action {
        CardAction::Open => Cow::Borrowed(tr.ctx_open),
        CardAction::OpenInBrowser => Cow::Borrowed(tr.ctx_open_in_browser),
        CardAction::SaveAsPlaylist => Cow::Borrowed(tr.save_as_playlist),
        CardAction::ToggleLibrary if saved => Cow::Borrowed(tr.ctx_remove_from_library),
        CardAction::ToggleLibrary => Cow::Borrowed(tr.ctx_add_to_library),
    };
    let icon = match action {
        CardAction::Open => icons::FOLDER_ICON,
        CardAction::OpenInBrowser => icons::EXTERNAL_LINK_ICON,
        CardAction::SaveAsPlaylist => icons::QUEUE_ICON,
        CardAction::ToggleLibrary if saved => icons::BOOKMARK_ICON,
        CardAction::ToggleLibrary => icons::ADD_ICON,
    };
    (label, icon)
}
