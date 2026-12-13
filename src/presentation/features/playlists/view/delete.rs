use iced::{
    alignment,
    widget::{text, Column},
    Element,
};

use crate::presentation::{
    model::Message,
    theme,
    theme::AppTheme,
    ui::{
        overlay::view_dialog,
        styles::{button_style_danger, fg_secondary},
        widgets::dialog_button,
    },
};

pub(crate) fn view_delete_confirm(
    tr: &crate::presentation::i18n::Strings,
) -> Element<'_, Message, AppTheme> {
    let cancel_btn = dialog_button(tr.cancel).on_press(Message::CloseDialog);

    let delete_btn = dialog_button(tr.delete)
        .style(button_style_danger())
        .on_press(Message::ConfirmDeletePlaylist);

    view_dialog(
        Column::with_children([
            text(tr.delete_playlist_q).size(theme::TEXT_SIZE_LG).into(),
            text(tr.tracks_wont_be_deleted).style(fg_secondary()).into(),
            tr.direction
                .row([cancel_btn.into(), delete_btn.into()].into_iter())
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
