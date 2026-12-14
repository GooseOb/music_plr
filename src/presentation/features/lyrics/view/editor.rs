use iced::{
    alignment,
    widget::{text, text_editor::Binding, Container},
    Color, Element, Length,
};

use crate::presentation::{
    model::{pane::PaneId, LyricsData, Message, MusicPlayer},
    theme,
    theme::AppTheme,
    ui::{
        styles::{button_style_danger, button_style_primary, fg_secondary},
        widgets::{dialog_button, selectable_input},
    },
};

pub(super) fn view_custom_editor<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    data: &'a LyricsData,
) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let editor = iced::widget::text_editor(&data.state.edit_content)
        .on_action(move |a| Message::CustomLyricsEditorAction(pane, a))
        .style(|theme: &AppTheme, _| {
            let p = &theme.palette;
            iced::widget::text_editor::Style {
                background: Color::TRANSPARENT.into(),
                border: iced::Border::default(),
                placeholder: Color::TRANSPARENT,
                value: p.fg_secondary,
                selection: p.accent.scale_alpha(0.4),
            }
        })
        .padding(theme::SPACING_LG)
        .height(Length::Fill);

    let save_btn = dialog_button(player.strings.save)
        .style(button_style_primary())
        .on_press(Message::SaveCustomLyrics(pane));

    let cancel_btn =
        dialog_button(player.strings.cancel).on_press(Message::CancelCustomLyricsEdit(pane));

    let buttons = [cancel_btn.into(), save_btn.into()].into_iter().chain(
        data.state.editing_custom_name.is_some().then(|| {
            dialog_button(player.strings.delete)
                .style(button_style_danger())
                .on_press(Message::DeleteCustomLyrics(pane))
                .into()
        }),
    );

    dir.column([
        Container::new(selectable_input(
            &data.state.edit_name,
            iced::widget::text_input(player.strings.lyrics_name, &data.state.edit_name)
                .on_input(move |s| Message::CustomLyricsNameChanged(pane, s))
                .align_x(dir.align())
                .padding([theme::SPACING_SM, theme::SPACING_MD]),
        ))
        .padding([0.0, theme::SPACING_XS])
        .into(),
        text(player.strings.lyrics_editor_hint)
            .size(theme::TEXT_SIZE_SM)
            .style(fg_secondary())
            .into(),
        Container::new(editor).height(Length::Fill).into(),
        dir.row(buttons)
            .spacing(theme::SPACING_SM)
            .align_y(alignment::Vertical::Center)
            .into(),
    ])
    .spacing(theme::SPACING_MD)
    .padding(theme::SPACING_MD)
    .into()
}

/// Language picker shown below the lyrics when the provider ships
/// translations for this track. Translations lazy-load on selection; the
/// in-flight language is disabled until its fetch settles.
pub(super) fn view_select_editor(
    pane: PaneId,
    editor_content: &iced::widget::text_editor::Content,
) -> Element<'_, Message, AppTheme> {
    iced::widget::text_editor(editor_content)
        .on_action(move |a| Message::LyricsEditorAction(pane, a))
        .key_binding(|press| {
            let binding = Binding::from_key_press(press)?;
            match binding {
                Binding::Copy
                | Binding::Move(_)
                | Binding::Select(_)
                | Binding::SelectWord
                | Binding::SelectLine
                | Binding::SelectAll
                | Binding::Unfocus => Some(binding),
                _ => None,
            }
        })
        .style(|theme: &AppTheme, _| {
            let p = &theme.palette;
            iced::widget::text_editor::Style {
                background: Color::TRANSPARENT.into(),
                border: iced::Border::default(),
                placeholder: Color::TRANSPARENT,
                value: p.fg_secondary,
                selection: p.accent.scale_alpha(0.4),
            }
        })
        .padding(theme::SPACING_LG)
        .height(Length::Fill)
        .into()
}
