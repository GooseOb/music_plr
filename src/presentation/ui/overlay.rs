//! Window overlays: the exclusive dialogs (`view_dialog_overlay`) plus the
//! chrome they share (backdrop, absolute positioning, drop line, toast). Each
//! dialog's view lives in its feature; `ui::view` dispatches through here.

use iced::{
    widget::{column, container, opaque, text, Column, Container, MouseArea, Row, Space},
    Element, Length, Rectangle,
};

use super::{
    styles::{bg_overlay, bg_popup, bg_toast},
    theme, Message, MusicPlayer,
};
use crate::presentation::{
    features::{
        context_menu::view::{view_card_menu, view_context_menu},
        dependencies::view::view_dependency_dialog,
        edit_track::view::view_edit_track,
        palette::view::view_palette,
        playlists::view::{delete::view_delete_confirm, import::view_import_playlist},
        server_playlists::view::dialogs::{view_server_playlist_delete, view_server_playlist_name},
        translate::view::view_translate_dialog,
    },
    model::dialog::Dialog,
    theme::AppTheme,
};

pub(super) fn view_drop_indicator(rect: Rectangle) -> Element<'static, Message, AppTheme> {
    pos_absolute(
        Container::new(
            Space::new()
                .width(rect.width)
                .height(crate::presentation::theme::DROP_LINE_HEIGHT),
        )
        .style(|theme: &AppTheme| container::Style {
            background: Some(theme.palette.accent.into()),
            ..Default::default()
        })
        .into(),
        rect.x,
        rect.y,
    )
    .into()
}

pub fn pos_absolute(
    content: Element<'_, Message, AppTheme>,
    pos_x: impl Into<Length>,
    pos_y: impl Into<Length>,
) -> Column<'_, Message, AppTheme> {
    column![
        Space::new().height(pos_y),
        Row::with_children([Space::new().width(pos_x).into(), content])
    ]
}

pub fn view_overlay(
    element: Element<'_, Message, AppTheme>,
    (x, y): (impl Into<Length>, impl Into<Length>),
    on_press_outside: Message,
) -> Element<'_, Message, AppTheme> {
    let overlay = pos_absolute(opaque(element), x, y)
        .width(Length::Fill)
        .height(Length::Fill);

    opaque(MouseArea::new(overlay).on_press(on_press_outside))
}

pub(super) fn view_notification(
    toast: &crate::presentation::model::Toast,
) -> Element<'_, Message, AppTheme> {
    pos_absolute(
        Container::new(opaque(
            Container::new(text(toast.message.as_ref()).size(theme::TEXT_SIZE_LG))
                .padding([theme::SPACING_MD, theme::SPACING_LG])
                .style(bg_toast(toast.is_error))
                .max_width(theme::DIALOG_WIDTH_LG),
        ))
        .padding(theme::SPACING_2XL)
        .into(),
        Length::Fill,
        Length::Fill,
    )
    .into()
}

/// The overlay element for one dialog. Shared by the top-level `Dialog` slot
/// and by a context menu's `return_to`, which renders the dialog it covered
/// underneath itself.
pub(super) fn view_dialog_overlay<'a>(
    player: &'a MusicPlayer,
    dialog: &'a Dialog,
) -> Element<'a, Message, AppTheme> {
    match dialog {
        Dialog::Dependencies(dialog) => view_dependency_dialog(player, dialog),
        Dialog::Palette(palette) => view_palette(player, palette),
        Dialog::DeleteConfirm(_) => view_delete_confirm(player.strings),
        Dialog::ServerPlaylistName(dialog) => view_server_playlist_name(player.strings, dialog),
        Dialog::ServerPlaylistDelete(dialog) => view_server_playlist_delete(player.strings, dialog),
        Dialog::Edit(edit) => view_edit_track(player, edit),
        Dialog::Import(dialog) => view_import_playlist(player.strings, dialog),
        Dialog::Translate(dialog) => view_translate_dialog(player, dialog),
        // A menu's own `return_to` is rendered by its caller, so a menu inside
        // one renders just its panel.
        Dialog::ContextMenu(menu) => view_context_menu(player, menu),
        Dialog::CardMenu(menu) => view_card_menu(player, menu),
    }
}

pub(crate) fn view_dialog(
    dialog: Element<'_, Message, AppTheme>,
    close_msg: Message,
) -> Element<'_, Message, AppTheme> {
    let dialog = opaque(Container::new(dialog).style(bg_popup()));

    let backdrop = MouseArea::new(Container::new(dialog).center(Length::Fill)).on_press(close_msg);

    Container::new(opaque(backdrop)).style(bg_overlay()).into()
}
