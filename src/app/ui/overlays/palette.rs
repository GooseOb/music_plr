//! The command palette (`F1` / `?` / `Ctrl+P`): fuzzy search over commands, views, saved
//! library entries and playlists. `PaletteMode::Playlists` is the `Ctrl+K`
//! picker, and `PaletteMode::AddToPlaylist` narrows to the add-to-playlist
//! picker.

use iced::{
    alignment,
    widget::{container, scrollable, text, text_input, Column, Container, MouseArea},
    Element, Length,
};

use super::{theme, view_dialog, Message, MusicPlayer};
use crate::{
    app::{
        palette::{Palette, PaletteGroup, PaletteMode, PaletteRow, PaletteSurface},
        set_field::{RowAccent, SetFieldKind},
        ui::{
            primary_selection::selectable_input,
            styles::{fg_accent, fg_danger, fg_secondary, scroll_padding},
        },
    },
    theme::AppTheme,
};

pub fn palette_input_id() -> iced::widget::Id {
    iced::widget::Id::new("palette_input")
}

pub fn palette_list_id() -> iced::widget::Id {
    iced::widget::Id::new("palette_list")
}

pub(super) fn view_palette<'a>(
    player: &'a MusicPlayer,
    palette: &'a Palette,
) -> Element<'a, Message, AppTheme> {
    let strings = player.strings;
    let dir = strings.direction;
    let rows = palette.rows(player);
    let empty = rows.is_empty();

    let mut group = None;
    let list = rows.into_iter().enumerate().flat_map(|(pos, row)| {
        let new_group = group != Some(row.group);
        group = Some(row.group);
        new_group
            .then(|| group_header(row.group, player))
            .into_iter()
            .chain([row_view(player, palette, pos, row)])
    });

    let list: Element<'_, Message, AppTheme> = if empty {
        Container::new(
            text(strings.no_results_found)
                .style(fg_secondary())
                .width(Length::Fill),
        )
        .padding([theme::SPACING_XS, theme::SPACING_MD])
        .into()
    } else {
        scrollable(
            Column::with_children(list)
                .spacing(theme::SPACING_XS)
                .padding(scroll_padding()),
        )
        .id(palette_list_id())
        .on_scroll(|viewport| Message::PaletteViewport(viewport.bounds().height))
        .height(Length::Fill)
        .into()
    };

    let in_set = !matches!(palette.surface, PaletteSurface::Search);
    let placeholder = if in_set {
        if matches!(palette.surface, PaletteSurface::Set { field: Some(_), .. }) {
            strings.palette_set_hint
        } else {
            strings.palette_set_field_hint
        }
    } else if palette.mode == PaletteMode::All {
        strings.palette_hint
    } else {
        strings.find_in_list
    };
    let input = selectable_input(
        &palette.query,
        text_input(placeholder, &palette.query)
            .on_input(Message::PaletteInput)
            .align_x(dir.align())
            .padding(theme::SPACING_SM)
            .id(palette_input_id())
            .width(Length::Fill),
    );

    let title = palette_title(player, palette);
    let hint = palette_hint(player, palette);

    // Fixed slots keep the input at the same tree position when `=` is typed.
    let children = [title, input, hint, list];

    view_dialog(
        Column::with_children(children)
            .align_x(alignment::Horizontal::Center)
            .spacing(theme::SPACING_SM)
            .width(theme::DIALOG_WIDTH_LG)
            .height(player.window_size.height * 0.6)
            .padding(theme::SPACING_MD)
            .into(),
        Message::CloseDialog,
    )
}

fn palette_title<'a>(
    player: &'a MusicPlayer,
    palette: &'a Palette,
) -> Element<'a, Message, AppTheme> {
    let strings = player.strings;
    match &palette.mode {
        PaletteMode::AddToPlaylist(add) => Some(if add.indices.len() > 1 {
            text((strings.ctx_add_to_playlist_n)(add.indices.len()))
        } else {
            text(strings.ctx_add_to_playlist)
        }),
        _ => match &palette.surface {
            PaletteSurface::Set {
                field: Some(field), ..
            } => Some(text((strings.palette_set_title)((field.field().label)(
                strings,
            )))),
            PaletteSurface::Set { field: None, .. } => Some(text(strings.palette_set_fields)),
            PaletteSurface::Search => palette.filter.title(strings).map(text),
        },
    }
    .map(|element| element.size(theme::TEXT_SIZE_LG))
    .into()
}

fn palette_hint<'a>(
    player: &'a MusicPlayer,
    palette: &'a Palette,
) -> Element<'a, Message, AppTheme> {
    let has_hint = matches!(
        &palette.surface,
        PaletteSurface::Set {
            field: Some(field),
            ..
        } if field.kind() == SetFieldKind::Numeric
    );
    let at_mode_home = match &palette.surface {
        PaletteSurface::Search => true,
        PaletteSurface::Set { field: None, value } => value.is_empty(),
        PaletteSurface::Set { .. } => false,
    };
    let show_modes = palette.mode == PaletteMode::All
        && at_mode_home
        && palette.effective_query().trim().is_empty();
    let hint = if has_hint {
        Some(text(palette.set_hint(player)))
    } else if show_modes {
        Some(text(player.strings.palette_modes_hint))
    } else {
        None
    };
    hint.map(|element| element.size(theme::TEXT_SIZE_SM).style(fg_secondary()))
        .into()
}

fn group_header(group: PaletteGroup, player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    Container::new(
        text(group.title(player.strings))
            .size(theme::TEXT_SIZE_SM)
            .style(fg_secondary()),
    )
    .padding([theme::SPACING_XS, theme::SPACING_MD])
    .height(theme::PALETTE_HEADER_HEIGHT)
    .width(Length::Fill)
    .align_x(player.strings.direction.align())
    .align_y(alignment::Vertical::Center)
    .into()
}

fn row_view<'a>(
    player: &'a MusicPlayer,
    palette: &'a Palette,
    pos: usize,
    row: PaletteRow<'a>,
) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let accent = row.accent;
    // Labels are pinned to one line and clipped inside their own box: the row
    // height is fixed (so the scroll offset can be computed), and a long title
    // must not wrap into the next row or run under the detail.
    let mut label = text(row.label)
        .size(theme::TEXT_SIZE_MD)
        .wrapping(iced::widget::text::Wrapping::None);
    if accent == Some(RowAccent::OnLabel) {
        label = label.style(fg_accent());
    } else if accent == Some(RowAccent::OffLabel) {
        label = label.style(fg_danger());
    }
    let label = Container::new(label)
        .width(Length::Fill)
        .align_x(dir.align())
        .clip(true);
    let content = dir
        .row([label.into()].into_iter().chain(row.detail.map(|detail| {
            let value = text(detail);
            let value = match accent {
                Some(RowAccent::OnDetail) => value.style(fg_accent()),
                Some(RowAccent::OffDetail) => value.style(fg_danger()),
                _ => value.style(fg_secondary()),
            };
            value
                .size(theme::TEXT_SIZE_MD)
                .wrapping(iced::widget::text::Wrapping::None)
                .into()
        })))
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(theme::PALETTE_ROW_HEIGHT)
        .spacing(theme::SPACING_MD)
        .padding([theme::SPACING_SM, theme::SPACING_MD]);
    let selected = pos == palette.selected;
    let highlighted = Container::new(
        MouseArea::new(content)
            .on_press(Message::PaletteRun(pos))
            .on_enter(Message::PaletteHover(pos))
            .interaction(iced::mouse::Interaction::Pointer),
    )
    .style(move |theme: &AppTheme| container::Style {
        background: selected.then(|| theme.palette.bg_current.into()),
        border: iced::border::rounded(theme::RADIUS_SM),
        ..Default::default()
    });
    highlighted.into()
}
