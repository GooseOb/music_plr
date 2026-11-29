use iced::{
    alignment,
    widget::{rule, text, Button, Column, Container, Id, Space},
    Element, Length, Padding,
};

use super::{
    shared_components::{empty_state, icon_button, link_button},
    styles::{bg_secondary, button_style_panel_item, fg_secondary, icon_style_fg},
    track_list::{track_row_layout, view_track_list, view_track_row, virtual_scrollable},
    track_list_search, Message, MusicPlayer,
};
use crate::{
    app::{
        interaction::TrackPos,
        pane::{is_main_pane, QUEUE_PANE_ID, RECENT_PANE_ID},
        ui::styles::{fg_accent, icon_style_tab},
        ViewKind,
    },
    i18n::Strings,
    icons,
    theme::{self, AppTheme},
    types::QueueTab,
};

pub const QUEUE_LIST_ID: Id = Id::new("queue_list");
pub const QUEUE_RECENT_LIST_ID: Id = Id::new("queue_recent_list");

pub(super) fn view_queue_panel(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let queue_width =
        (player.window_size.width * theme::QUEUE_WIDTH_RATIO).max(theme::QUEUE_MIN_WIDTH);

    let tab_bar = Container::new(view_queue_tabs(player))
        .width(Length::Fill)
        .style(bg_secondary());

    let list_search = track_list_search::track_list_search(player, |owner| !is_main_pane(owner));

    let view = match player.session.queue.queue_tab {
        QueueTab::Queue => view_queue_tab(player),
        QueueTab::RecentlyPlayed => view_recently_played_tab(player),
    };

    Container::new(Column::with_children(
        std::iter::once(tab_bar.into())
            .chain(list_search)
            .chain([view]),
    ))
    .width(queue_width)
    .style(bg_secondary())
    .into()
}

fn view_queue_tabs(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let dir = player.strings.direction;
    dir.row(
        [
            queue_tab(player, player.strings.queue, QueueTab::Queue),
            queue_tab(
                player,
                player.strings.recently_played,
                QueueTab::RecentlyPlayed,
            ),
        ]
        .into_iter(),
    )
    .spacing(theme::SPACING_SM)
    .padding(theme::SPACING_SM)
    .into()
}

fn queue_tab<'a>(
    player: &'a MusicPlayer,
    label: &'a str,
    queue_tab: QueueTab,
) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let active = player.session.queue.queue_tab == queue_tab;

    Button::new(
        player.strings.direction.leading(
            dir.row(
                [
                    icons::icon(icons::MUSIC_ICON, theme::ICON_SIZE_SM)
                        .style(icon_style_tab(active))
                        .into(),
                    text(label).into(),
                ]
                .into_iter(),
            )
            .spacing(theme::SPACING_SM)
            .padding([theme::SPACING_SM, theme::SPACING_MD])
            .align_y(alignment::Vertical::Center),
        ),
    )
    .padding(0)
    .style(button_style_panel_item(active))
    .width(Length::Fill)
    .on_press(Message::SwitchQueueTab(queue_tab))
    .into()
}

pub fn now_playing_source_label<'a>(
    kind: &'a ViewKind,
    tr: &'a crate::i18n::Strings,
) -> Option<&'a str> {
    match kind {
        ViewKind::Search(s) => (!s.query.is_empty()).then_some(s.query.as_str()),
        ViewKind::SongRadio(data) | ViewKind::ArtistRadio(data) => Some(&data.title),
        ViewKind::Artist(e) => Some(&e.name),
        ViewKind::Album(r) => Some(&r.name),
        ViewKind::PlaylistView(r) => Some(&r.name),
        ViewKind::Playlist(e) => Some(e.name.as_str()),
        ViewKind::Downloads => Some(tr.downloads),
        ViewKind::Home(_) => Some(tr.home),
        _ => None,
    }
}

pub(super) fn section_text(label: &str) -> Element<'_, Message, AppTheme> {
    text(label)
        .size(theme::TEXT_SIZE_XS)
        .style(fg_accent())
        .into()
}

fn view_queue_tab(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    const NOW_PLAYING_PADDING: Padding = Padding {
        top: 0.0,
        right: theme::SPACING_MD,
        bottom: theme::SPACING_XS,
        left: theme::SPACING_MD,
    };
    let tr = player.strings;
    let dir = tr.direction;
    let now_playing_header = player
        .session
        .now_playing_from
        .as_ref()
        .and_then(|v| now_playing_source_label(&v.kind, tr))
        .map_or_else(
            || {
                Container::new(section_text(tr.now_playing))
                    .padding(NOW_PLAYING_PADDING)
                    .width(Length::Fill)
                    .align_x(dir.align())
                    .into()
            },
            |source| {
                dir.row(
                    [
                        section_text(tr.now_playing_from),
                        link_button(text(source).size(theme::TEXT_SIZE_XS))
                            .on_press(Message::RevealNowPlaying)
                            .into(),
                    ]
                    .into_iter(),
                )
                .spacing(theme::SPACING_XS)
                .padding(NOW_PLAYING_PADDING)
                .align_y(alignment::Vertical::Center)
                .into()
            },
        );

    let now_playing_row = player.session.queue.current().map_or_else(
        || {
            Container::new(
                text(tr.no_track_playing)
                    .size(theme::TEXT_SIZE_SM)
                    .style(fg_secondary()),
            )
            .padding(theme::SPACING_MD)
            .width(Length::Fill)
            .align_x(dir.align())
            .into()
        },
        |track| {
            Container::new(track_row_layout(
                Space::new().into(),
                track,
                player,
                TrackPos::new(0, QUEUE_PANE_ID),
                false,
            ))
            .height(theme::ROW_HEIGHT)
            .into()
        },
    );

    let offset = 1;
    let upcoming = if offset <= player.session.queue.tracks.len() {
        &player.session.queue.tracks[offset..]
    } else {
        &[]
    };

    let up_next: Element<'_, Message, AppTheme> = if upcoming.is_empty() {
        Container::new(
            text(tr.no_more_tracks_in_queue)
                .size(theme::TEXT_SIZE_SM)
                .style(fg_secondary()),
        )
        .padding(theme::SPACING_MD)
        .width(Length::Fill)
        .align_x(dir.align())
        .into()
    } else {
        view_track_list(upcoming, player, QUEUE_PANE_ID, offset)
    };

    Column::with_children([
        now_playing_header,
        now_playing_row,
        rule::horizontal(1)
            .style(move |theme: &AppTheme| rule::Style {
                color: theme.palette.fg_muted,
                radius: 0.into(),
                fill_mode: rule::FillMode::Padded(theme::SPACING_MD as u16),
                snap: true,
            })
            .into(),
        up_next_header(tr, upcoming.len() > 1),
        up_next,
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(dir.align())
    .into()
}

fn up_next_header(tr: &Strings, can_shuffle: bool) -> Element<'_, Message, AppTheme> {
    let up_next_text = text(tr.up_next).style(fg_accent()).into();
    Container::new(if can_shuffle {
        tr.direction
            .row(
                [
                    up_next_text,
                    Space::new().width(Length::Fill).into(),
                    icon_button(icons::SHUFFLE_ICON, theme::ICON_SIZE_SM, icon_style_fg())
                        .on_press(Message::ShuffleQueue)
                        .into(),
                ]
                .into_iter(),
            )
            .spacing(theme::SPACING_XS)
            .align_y(alignment::Vertical::Center)
            .into()
    } else {
        up_next_text
    })
    .align_x(tr.direction.align())
    .padding([theme::SPACING_XS, theme::SPACING_MD])
    .width(Length::Fill)
    .into()
}

fn view_recently_played_tab(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let tracks = &player.session.queue.recently_played;

    if tracks.is_empty() {
        return empty_state(player.strings.no_recently_played_tracks);
    }

    virtual_scrollable(tracks.len(), RECENT_PANE_ID, player, |i| {
        view_track_row(&tracks[i], TrackPos::new(i, RECENT_PANE_ID), player, false)
    })
}
