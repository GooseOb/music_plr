mod body;
mod editor;

use iced::{
    alignment,
    widget::{container, opaque, Column, Container, MouseArea, Stack},
    Border, Color, Element, Length,
};

use self::{
    body::{view_bottom_controls, view_plain_notes, view_synced, view_translation_row},
    editor::{view_custom_editor, view_select_editor},
};
use crate::{
    infrastructure::{lyrics::LyricsProvider, support::load_state::LoadState},
    presentation::{
        model::{pane::PaneId, LyricsState, LyricsViewMode, Message, MusicPlayer},
        theme,
        theme::AppTheme,
        ui::{
            styles::bg_secondary,
            widgets::{corner_radius, dialog_button, empty_state, loading_state},
        },
    },
};

pub(crate) fn view_lyrics<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    lyrics_state: &'a LyricsState,
) -> Element<'a, Message, AppTheme> {
    if lyrics_state.editing {
        return view_custom_editor(player, pane, lyrics_state);
    }

    let tr = player.strings;

    if player.session.queue.current().is_none() {
        return empty_state(tr.play_a_track_for_lyrics);
    }

    let displayed = lyrics_state.displayed_lyrics();
    let lyrics_ready = displayed.is_some();

    let body: Element<'a, Message, AppTheme> =
        if lyrics_state.mode == LyricsViewMode::Selectable && lyrics_ready {
            view_select_editor(pane, &lyrics_state.editor)
        } else {
            let mode = lyrics_state.mode;
            let scrolled = lyrics_state.scrolled_to;
            let picked = lyrics_state.picked_line;
            match &lyrics_state.lyrics {
                LoadState::Ready(_) => match displayed {
                    Some(lyrics) if lyrics.has_timed() && mode == LyricsViewMode::Synced => {
                        view_synced(pane, lyrics, scrolled)
                    }
                    Some(_) => view_plain_notes(pane, &lyrics_state.plain_lines, picked),
                    // `displayed` is always `Some` once lyrics are ready.
                    None => empty_state(""),
                },
                LoadState::Loading => loading_state(tr.looking_up_lyrics),
                LoadState::Failed(e) => empty_state((tr.couldnt_load_lyrics)(e)),
            }
        };

    let body: Element<'a, Message, AppTheme> = MouseArea::new(body)
        .on_right_press(Message::CopyLyrics(pane))
        .into();

    let note_idx = lyrics_state.note_target();
    let note_visible = match (displayed, note_idx) {
        (Some(lyrics), Some(idx)) => lyrics.lines.get(idx).is_some_and(|line| {
            !line.description.is_empty()
                || (lyrics_state.note_line == Some(idx)
                    && lyrics_state.note_editor.text().trim_end() != line.description)
        }),
        _ => false,
    };
    let corner_btn_data = if let Some(name) = lyrics_state.selected_custom.as_deref() {
        Some((
            tr.edit_lyrics,
            Message::EditCustomLyrics(pane, name.to_string()),
        ))
    } else if lyrics_state.provider != LyricsProvider::Custom && !lyrics_state.lyrics.is_loading() {
        Some((tr.refresh_lyrics, Message::RefreshLyrics(pane)))
    } else {
        None
    };

    let body: Element<'a, Message, AppTheme> = match corner_btn_data {
        Some((label, msg)) => {
            Stack::with_children([body, view_corner_button(dialog_button(label).on_press(msg))])
                .height(Length::Fill)
                .into()
        }
        None => Container::new(body).height(Length::Fill).into(),
    };

    let children = std::iter::once(body)
        .chain(note_visible.then(|| view_note_block(pane, lyrics_state)))
        .chain(
            view_translation_row(player, pane, lyrics_state)
                .map(|row| Container::new(row).style(bg_secondary()).into()),
        )
        .chain([
            Container::new(view_bottom_controls(player, pane, lyrics_state))
                .style(bg_secondary())
                .into(),
        ]);
    Column::with_children(children).into()
}

fn view_note_block(pane: PaneId, lyrics_state: &LyricsState) -> Element<'_, Message, AppTheme> {
    iced::widget::text_editor(&lyrics_state.note_editor)
        .on_action(move |a| Message::LyricNoteAction(pane, a))
        .style(|theme: &AppTheme, _| {
            let p = &theme.palette;
            iced::widget::text_editor::Style {
                background: p.bg_secondary.into(),
                border: iced::Border::default(),
                placeholder: Color::TRANSPARENT,
                value: p.fg_secondary,
                selection: p.accent.scale_alpha(0.4),
            }
        })
        .padding([theme::SPACING_MD, theme::SPACING_LG])
        .height(Length::Shrink)
        .into()
}

fn view_corner_button<'a>(
    btn: impl Into<Element<'a, Message, AppTheme>>,
) -> Element<'a, Message, AppTheme> {
    Container::new(opaque(
        Container::new(btn)
            .width(Length::Shrink)
            .style(|theme| container::Style {
                background: Some(theme.palette.bg_secondary.into()),
                border: Border {
                    width: 0.0,
                    color: Color::TRANSPARENT,
                    radius: corner_radius(0.0, theme::RADIUS_MD, 0.0, 0.0),
                },
                ..Default::default()
            })
            .padding(theme::SPACING_SM),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(alignment::Horizontal::Left)
    .align_y(alignment::Vertical::Bottom)
    .into()
}
