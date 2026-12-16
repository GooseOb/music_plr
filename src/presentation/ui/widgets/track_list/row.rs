use iced::{
    alignment,
    widget::{text, Button, Container, MouseArea, Row},
    Element, Length,
};

use super::super::{
    button::{play_pause_button, playbar_toggle_button_unsized},
    right_click::RightClickArea,
    row::{inner_row_layout, leading_number, subtitle_artists, track_row},
    thumbnail::thumbnail,
};
use crate::{
    domain::library::Track,
    presentation::{
        icons,
        model::{
            interaction::{row_id, HoverTarget, Pressed, TrackPos},
            pane::is_main_pane,
            Message, MusicPlayer,
        },
        theme,
        theme::AppTheme,
        ui::styles::{button_style_album, fg_secondary, icon_style_accent},
    },
};

pub(crate) fn leading_control(
    pos: TrackPos,
    player: &MusicPlayer,
    trashed: bool,
    is_hovered: bool,
    is_current: bool,
) -> Element<'_, Message, AppTheme> {
    if is_current {
        play_pause_button(player.is_playing, player.track_loading)
            .padding(theme::SPACING_2XS)
            .on_press_maybe((!player.track_loading).then_some(Message::TogglePlayPause))
            .into()
    } else if is_hovered && !trashed {
        play_pause_button(false, false)
            .padding(theme::SPACING_2XS)
            .on_press(Message::PlayTrackAt(pos))
            .into()
    } else {
        leading_number(pos.index)
    }
}

pub(crate) fn view_track_row<'a>(
    track: &'a Track,
    pos: TrackPos,
    player: &'a MusicPlayer,
    show_album: bool,
) -> Element<'a, Message, AppTheme> {
    view_track_row_inner(track, pos, player, show_album, false)
}

pub(super) fn view_track_row_inner<'a>(
    track: &'a Track,
    pos: TrackPos,
    player: &'a MusicPlayer,
    show_album: bool,
    show_plays: bool,
) -> Element<'a, Message, AppTheme> {
    let p = &player.app_theme.palette;
    let is_selected = player.is_selected_in(pos.pane, pos.index);
    let is_hovered = player.drag.hovered_track() == Some(pos);
    let is_dragging = player.is_dragging_track(pos);
    let is_current = player
        .session
        .queue
        .current()
        .is_some_and(|t| t.same_identity(track));
    let is_match = player.is_track_list_match(pos);
    let trashed = player.is_trashed(track);
    let is_interacting = is_hovered || is_dragging;

    let row_bg = {
        let current = if is_selected {
            Some((1.0, 1.0))
        } else if is_current {
            Some((0.6, 0.8))
        } else {
            None
        };
        if let Some((idle, hot)) = current {
            p.bg_current
                .scale_alpha(if is_interacting { hot } else { idle })
        } else if is_interacting {
            p.bg_hover
        } else {
            p.bg
        }
    };

    let leading = leading_control(pos, player, trashed, is_hovered, is_current);

    let inner =
        track_row_layout_inner(leading, track, player, pos, show_album, show_plays, trashed);

    let track_area = RightClickArea::new(
        MouseArea::new(inner)
            .interaction(player.drag.clickable_cursor_interaction())
            .on_press(Message::DragPress(Pressed::Track(pos)))
            .on_enter(Message::HoverStart(HoverTarget::Track(pos)))
            .on_exit(Message::HoverEnd(HoverTarget::Track(pos))),
        pos,
        Message::TrackRightClicked,
    );

    let border =
        (is_match || is_dragging).then_some(if is_interacting { p.accent } else { p.fg_muted });

    track_row(
        track_area,
        row_bg,
        Some(row_id(pos.pane, pos.index)),
        border,
    )
    .into()
}

fn trailing_icon(icon: &'static [u8]) -> Element<'static, Message, AppTheme> {
    icons::icon(icon, theme::ICON_SIZE_MD)
        .style(icon_style_accent())
        .into()
}

/// The inner row layout for a track: leading | thumbnail | title/artist |
/// status icon | duration. Delegates to [`inner_row_layout`].
pub(crate) fn track_row_layout<'a>(
    leading: Element<'a, Message, AppTheme>,
    track: &'a Track,
    player: &'a MusicPlayer,
    pos: TrackPos,
    show_album: bool,
) -> Row<'a, Message, AppTheme> {
    let trashed = player.is_trashed(track);
    track_row_layout_inner(leading, track, player, pos, show_album, false, trashed)
}

#[allow(clippy::too_many_lines)]
fn track_row_layout_inner<'a>(
    leading: Element<'a, Message, AppTheme>,
    track: &'a Track,
    player: &'a MusicPlayer,
    pos: TrackPos,
    show_album: bool,
    show_plays: bool,
    trashed: bool,
) -> Row<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let pane = if is_main_pane(pos.pane) {
        pos.pane
    } else {
        player.session.focused
    };
    let thumb = player.thumbnail_index.get(track.source, track.primary_id());
    let is_downloaded = player.download_registry.contains(&track.cache_key());
    let is_cached = player
        .stream_cache
        .index_contains(track.source, track.primary_id());

    let album_button = show_album.then(|| track.album()).flatten().map(
        |album| -> Element<'a, Message, AppTheme> {
            Container::new(
                Button::new(text(&album.name).size(theme::TEXT_SIZE_SM))
                    .style(button_style_album())
                    .on_press(Message::Browse(
                        pane,
                        crate::presentation::model::ViewKind::Album(
                            crate::presentation::model::view_data::AlbumRef {
                                url: track.album_page_url().unwrap_or_default(),
                                id: album.id.clone(),
                                name: album.name.clone(),
                                provider: track.source,
                                ..Default::default()
                            },
                        ),
                        track.source,
                    )),
            )
            .width(Length::FillPortion(2))
            .into()
        },
    );

    let plays = show_plays
        .then(|| track.play_count())
        .filter(|&plays| plays > 0)
        .map(|plays| {
            text((player.strings.n_plays)(plays))
                .size(theme::TEXT_SIZE_SM)
                .width(Length::Fill)
                .style(fg_secondary())
                .into()
        });

    let trashed_icon = trashed.then(|| trailing_icon(icons::DELETE_ICON));

    let icon = is_downloaded
        .then_some(icons::DOWNLOAD_ICON)
        .or_else(|| is_cached.then_some(icons::CACHE_ICON))
        .map(trailing_icon);

    let liked = player.is_track_liked(track);

    // Unknown durations (0) render blank rather than "--:--".
    let duration = track.duration();

    let trailing_children = album_button
        .into_iter()
        .chain(plays)
        .chain(trashed_icon)
        .chain(icon)
        .chain([
            playbar_toggle_button_unsized(icons::HEART_ICON, liked)
                .padding(theme::SPACING_XS)
                .on_press(Message::ToggleTrackLike(pos))
                .into(),
            Container::new(
                text(if duration > 0 {
                    crate::util::format_duration(duration).into_owned()
                } else {
                    String::new()
                })
                .size(theme::TEXT_SIZE_SM)
                .style(fg_secondary()),
            )
            .padding(theme::SPACING_SM)
            .into(),
        ]);

    let artist_subtitle = subtitle_artists(pane, track, player.strings.direction);

    inner_row_layout(
        player.strings.direction,
        leading,
        thumbnail(theme::THUMBNAIL_SIZE, thumb),
        &track.title,
        artist_subtitle,
        dir.row(trailing_children)
            .spacing(theme::SPACING_SM)
            .align_y(alignment::Vertical::Center)
            .into(),
    )
    .padding(iced::Padding {
        top: theme::SPACING_XS,
        right: theme::SPACING_XL,
        bottom: theme::SPACING_XS,
        left: theme::SPACING_SM,
    })
}
