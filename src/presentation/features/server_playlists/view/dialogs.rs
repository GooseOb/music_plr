use iced::{
    alignment,
    widget::{text, text_input, Column},
    Element, Length,
};

use crate::presentation::{
    model::{Message, ServerPlaylistDeleteDialog, ServerPlaylistNameDialog},
    theme,
    theme::AppTheme,
    ui::{
        overlay::view_dialog,
        styles::{button_style_danger, button_style_primary, fg_secondary},
        widgets::{dialog_button, selectable_input},
    },
};

/// The create-playlist dialog's name field (renames happen inline on the
/// playlist pages).
pub(crate) fn view_server_playlist_name<'a>(
    tr: &crate::presentation::i18n::Strings,
    dialog: &'a ServerPlaylistNameDialog,
) -> Element<'a, Message, AppTheme> {
    let dir = tr.direction;

    let input = selectable_input(
        &dialog.name,
        text_input(tr.new_playlist_name, &dialog.name)
            .on_input(Message::ServerPlaylistNameChanged)
            .on_submit(Message::SubmitServerPlaylistName)
            .align_x(dir.align())
            .padding(theme::SPACING_SM)
            .width(Length::Fill),
    );

    let cancel_btn = dialog_button(tr.cancel).on_press(Message::CloseDialog);
    let save_btn = dialog_button(tr.save)
        .style(button_style_primary())
        .on_press_maybe(
            (!dialog.name.trim().is_empty()).then_some(Message::SubmitServerPlaylistName),
        );

    view_dialog(
        Column::with_children([
            text(tr.playlists).size(theme::TEXT_SIZE_LG).into(),
            text(tr.provider(dialog.provider))
                .style(fg_secondary())
                .into(),
            input,
            dir.row([cancel_btn.into(), save_btn.into()].into_iter())
                .spacing(theme::SPACING_XL)
                .align_y(alignment::Vertical::Center)
                .into(),
        ])
        .width(theme::DIALOG_WIDTH)
        .align_x(alignment::Horizontal::Center)
        .spacing(theme::SPACING_LG)
        .padding(theme::SPACING_XL)
        .into(),
        Message::CloseDialog,
    )
}

/// Confirmation for deleting a playlist on its server.
pub(crate) fn view_server_playlist_delete<'a>(
    tr: &crate::presentation::i18n::Strings,
    dialog: &'a ServerPlaylistDeleteDialog,
) -> Element<'a, Message, AppTheme> {
    let dir = tr.direction;

    let cancel_btn = dialog_button(tr.cancel).on_press(Message::CloseDialog);
    let delete_btn = dialog_button(tr.delete)
        .style(button_style_danger())
        .on_press(Message::ConfirmDeleteServerPlaylist);

    view_dialog(
        Column::with_children([
            text(tr.delete_playlist_q).size(theme::TEXT_SIZE_LG).into(),
            text(dialog.name.as_str()).style(fg_secondary()).into(),
            text(format!(
                "{} \u{00b7} {}",
                tr.provider(dialog.target.provider),
                tr.tracks_wont_be_deleted
            ))
            .style(fg_secondary())
            .into(),
            dir.row([cancel_btn.into(), delete_btn.into()].into_iter())
                .spacing(theme::SPACING_XL)
                .align_y(alignment::Vertical::Center)
                .into(),
        ])
        .width(theme::DIALOG_WIDTH)
        .align_x(alignment::Horizontal::Center)
        .spacing(theme::SPACING_LG)
        .padding(theme::SPACING_XL)
        .into(),
        Message::CloseDialog,
    )
}
