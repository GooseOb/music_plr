use std::borrow::Cow;

use iced::{
    alignment,
    widget::{scrollable, text, Button, Column, Container, Row},
    Element, Length,
};

use crate::{
    infrastructure::support::load_state::LoadState,
    presentation::{
        model::{pane::PaneId, LyricsState, LyricsViewMode, Message, MusicPlayer},
        theme,
        theme::AppTheme,
        ui::{
            ids::lyrics_scroll_id,
            styles::{button_style_panel_item, fg_secondary},
            widgets::scope_tab_row_h_scroll,
        },
    },
};

pub(super) fn view_translation_row<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    lyrics_state: &'a LyricsState,
) -> Option<Element<'a, Message, AppTheme>> {
    let LoadState::Ready(lyrics) = &lyrics_state.lyrics else {
        return None;
    };
    if lyrics.translations.is_empty() {
        return None;
    }
    let selected = lyrics_state.selected_translation.as_deref();
    let loading = lyrics_state.loading_translation.as_deref();
    let original = (
        Cow::Borrowed(player.strings.lyrics_original),
        selected.is_none(),
        Some(Message::SelectLyricsTranslation(pane, None)),
    );
    let languages = lyrics.translations.iter().map(|translation| {
        let language = translation.language.clone();
        let busy = loading == Some(language.as_str());
        (
            crate::infrastructure::lyrics::language_name(&translation.language),
            selected == Some(language.as_str()) && translation.is_loaded(),
            (!busy).then_some(Message::SelectLyricsTranslation(pane, Some(language))),
        )
    });
    let row = scope_tab_row_h_scroll(std::iter::once(original).chain(languages));
    let dir = player.strings.direction;
    Some(
        dir.row(
            [
                text(player.strings.lyrics_translations)
                    .size(theme::TEXT_SIZE_SM)
                    .style(fg_secondary())
                    .into(),
                dir.trailing(row),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .padding([0.0, theme::SPACING_SM])
        .align_y(alignment::Vertical::Center)
        .into(),
    )
}

pub(super) fn view_bottom_controls<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    lyrics_state: &'a LyricsState,
) -> Row<'a, Message, AppTheme> {
    const MODES: [LyricsViewMode; 3] = [
        LyricsViewMode::Selectable,
        LyricsViewMode::Synced,
        LyricsViewMode::Plain,
    ];
    let labels = [
        player.strings.lyrics_selectable,
        player.strings.lyrics_synced,
        player.strings.lyrics_plain,
    ];

    let picker = scope_tab_row_h_scroll(MODES.iter().zip(labels).map(|(&mode, label)| {
        (
            label,
            lyrics_state.mode == mode,
            lyrics_state
                .mode_available(mode)
                .then_some(Message::SetLyricsViewMode(pane, mode)),
        )
    }));

    let selected_provider = lyrics_state.provider;
    let selected_custom = lyrics_state.selected_custom.as_deref();
    let provider_row = scope_tab_row_h_scroll(
        player
            .config
            .enabled_lyrics_providers()
            .into_iter()
            .map(|provider| {
                (
                    Cow::Borrowed(provider.name()),
                    selected_custom.is_none() && provider == selected_provider,
                    Some(Message::SelectLyricsProvider(pane, provider)),
                )
            })
            .chain(lyrics_state.custom_names.iter().map(|name| {
                (
                    Cow::Owned(name.clone()),
                    selected_custom == Some(name.as_str()),
                    Some(Message::SelectCustomLyrics(pane, name.clone())),
                )
            }))
            .chain([
                (
                    Cow::Borrowed(player.strings.translate_with_ai),
                    false,
                    Some(Message::OpenTranslateDialog(pane)),
                ),
                (
                    Cow::Borrowed(player.strings.add_custom),
                    false,
                    Some(Message::StartCustomLyricsEdit(pane)),
                ),
            ]),
    );

    let dir = player.strings.direction;
    dir.row([dir.leading(provider_row), dir.trailing(picker)].into_iter())
        .spacing(theme::SPACING_SM)
        .padding(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center)
}

pub(super) fn view_plain_notes(
    pane: PaneId,
    lines: &[String],
    picked: Option<usize>,
) -> Element<'_, Message, AppTheme> {
    let rows = lines.iter().enumerate().map(|(i, line)| {
        let centered = Container::new(text(line).size(theme::TEXT_SIZE_LG).style(fg_secondary()))
            .center(Length::Fill);

        Button::new(centered)
            .padding([theme::SPACING_SM, theme::SPACING_LG])
            .style(button_style_panel_item(picked == Some(i)))
            .on_press(Message::SelectLyricLine(pane, i))
            .into()
    });

    scrollable(
        Column::with_children(rows)
            .spacing(theme::SPACING_SM)
            .padding(theme::SPACING_LG),
    )
    .into()
}

pub(super) fn view_synced(
    pane: PaneId,
    lyrics: &crate::infrastructure::lyrics::Lyrics,
    scrolled: Option<usize>,
) -> Element<'_, Message, AppTheme> {
    let lines = lyrics.lines.iter().enumerate().filter_map(|(i, line)| {
        let secs = line.time?;
        let is_active = scrolled == Some(i);

        let centered =
            Container::new(text(&line.text).size(theme::TEXT_SIZE_XL)).center(Length::Fill);

        Some(
            Button::new(centered)
                .padding([theme::SPACING_SM, theme::SPACING_LG])
                .style(button_style_panel_item(is_active))
                .on_press(Message::LyricsLineClicked(pane, secs))
                .into(),
        )
    });

    scrollable(
        Column::with_children(lines)
            .spacing(theme::SPACING_SM)
            .padding(theme::SPACING_LG),
    )
    .id(lyrics_scroll_id(pane))
    .on_scroll(move |vp| Message::LyricsScrolled {
        pane,
        translation_y: vp.absolute_offset().y,
        viewport_h: vp.bounds().height,
        content_h: vp.content_bounds().height,
    })
    .into()
}
