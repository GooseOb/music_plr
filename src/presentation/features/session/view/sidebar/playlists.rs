use iced::{
    alignment,
    widget::{text, Container, MouseArea},
    Element, Length,
};

use super::shared_row;
use crate::{
    domain::catalog::ProviderId,
    infrastructure::data::server_playlists::ServerPlaylistEntry,
    presentation::{
        icons,
        model::{
            interaction::{DropTarget, HoverTarget, Pressed, PressedDrag},
            Message, MusicPlayer, ViewKind,
        },
        theme,
        theme::AppTheme,
        ui::{
            styles::{
                fg_secondary, fg_tab, icon_style_fg_muted, icon_style_fg_secondary, icon_style_tab,
            },
            widgets::icon_button,
        },
    },
};

pub(super) fn playlist_row<'a>(
    player: &'a MusicPlayer,
    index: usize,
    name: &'a str,
    track_count: usize,
    is_active: bool,
) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let p = &player.app_theme.palette;
    let is_dragged_over = matches!(
        player.drag.drop_target,
        Some(DropTarget::PlaylistAdd(j)) if j == index
    );
    let is_dragging_this = matches!(
        player.drag.pressed,
        Some(PressedDrag { what: Pressed::Playlist(i), .. }) if i == index
    );
    let is_hovered = player.drag.hovered_playlist() == Some(index);
    let interacting = is_active || is_dragged_over || is_hovered;
    let background = if is_dragged_over {
        Some(p.bg_current.into())
    } else if is_active {
        Some(p.bg_current.scale_alpha(0.7).into())
    } else if is_hovered {
        Some(p.bg_hover.scale_alpha(0.7).into())
    } else {
        None
    };

    let icon = if index == 0 {
        icons::HEART_ICON
    } else {
        icons::MUSIC_ICON
    };
    MouseArea::new(shared_row(
        player.strings.direction,
        [
            icons::icon(icon, theme::ICON_SIZE_MD)
                .style(icon_style_tab(interacting))
                .into(),
            text(name).style(fg_tab(interacting)).into(),
            dir.trailing(text(track_count).style(fg_secondary())),
        ]
        .into_iter(),
        background,
        is_dragging_this,
    ))
    .interaction(player.drag.clickable_cursor_interaction())
    .on_press(Message::DragPress(Pressed::Playlist(index)))
    .on_double_click(Message::OpenAndPlayPlaylist(index))
    .on_enter(Message::HoverStart(HoverTarget::Playlist(index)))
    .on_exit(Message::HoverEnd(HoverTarget::Playlist(index)))
    .into()
}

pub(super) fn server_playlist_row<'a>(
    player: &'a MusicPlayer,
    entry: &'a ServerPlaylistEntry,
) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let p = &player.app_theme.palette;
    let target = entry.target();
    let is_active = matches!(
        &player.view_data().kind,
        ViewKind::PlaylistView(r) if r.provider == target.provider && r.id == target.id
    );
    let is_dragged_over = matches!(
        &player.drag.drop_target,
        Some(DropTarget::ServerPlaylist(t)) if *t == target
    );
    let is_dragging_this = matches!(
        &player.drag.pressed,
        Some(PressedDrag { what: Pressed::ServerPlaylist(t), .. }) if *t == target
    );
    let is_hovered = player.drag.hovered_server_playlist() == Some(&target);
    let interacting = is_active || is_dragged_over || is_hovered;
    let background = if is_dragged_over || is_dragging_this {
        Some(p.bg_current.into())
    } else if is_active {
        Some(p.bg_current.scale_alpha(0.7).into())
    } else if is_hovered {
        Some(p.bg_hover.scale_alpha(0.7).into())
    } else {
        None
    };
    // A write in flight (add/remove) is shown in place of the track count: the
    // server is the source of truth, so the count is stale until it lands.
    let trailing: Element<'a, Message, AppTheme> = if player.server_playlist_write_pending(&target)
    {
        icons::icon(icons::REFRESH_ICON, theme::ICON_SIZE_SM)
            .style(icon_style_fg_muted())
            .into()
    } else {
        text(entry.track_count).style(fg_secondary()).into()
    };

    MouseArea::new(shared_row(
        dir,
        [
            icons::icon(icons::MUSIC_ICON, theme::ICON_SIZE_MD)
                .style(icon_style_tab(interacting))
                .into(),
            text(&entry.name).style(fg_tab(interacting)).into(),
            dir.trailing(trailing),
        ]
        .into_iter(),
        background,
        is_dragging_this,
    ))
    .interaction(player.drag.clickable_cursor_interaction())
    .on_press(Message::DragPress(Pressed::ServerPlaylist(target.clone())))
    .on_double_click(Message::OpenAndPlayServerPlaylist(
        target.clone(),
        entry.name.clone(),
    ))
    .on_enter(Message::HoverStart(HoverTarget::ServerPlaylist(
        target.clone(),
    )))
    .on_exit(Message::HoverEnd(HoverTarget::ServerPlaylist(target)))
    .into()
}

/// A server's group header: its brand name, a "new playlist" button and a
/// refresh button. It carries no widget id on purpose — the captured row
/// indices of the server list must map onto
/// [`MusicPlayer::server_playlist_rows`] one-to-one, so only rows are id'd.
pub(super) fn server_group_header(
    player: &MusicPlayer,
    provider: ProviderId,
) -> Element<'_, Message, AppTheme> {
    let dir = player.strings.direction;
    let busy = player.server_playlist_index_busy(provider);
    let is_drop_target = matches!(
        player.drag.drop_target,
        Some(DropTarget::ServerPlaylistCreate(p)) if p == provider
    );
    let header = dir
        .row(
            [
                icons::icon(icons::CACHE_ICON, theme::ICON_SIZE_MD)
                    .style(icon_style_fg_muted())
                    .into(),
                text(player.strings.provider(provider))
                    .style(fg_secondary())
                    .into(),
                dir.trailing(
                    dir.row(
                        [
                            icon_button(
                                icons::ADD_ICON,
                                theme::ICON_SIZE_SM,
                                icon_style_fg_secondary(),
                            )
                            .on_press(Message::OpenNewServerPlaylist(provider))
                            .into(),
                            icon_button(
                                icons::REFRESH_ICON,
                                theme::ICON_SIZE_SM,
                                icon_style_fg_muted(),
                            )
                            .on_press_maybe(
                                (!busy).then_some(Message::RefreshServerPlaylists(Some(provider))),
                            )
                            .into(),
                        ]
                        .into_iter(),
                    )
                    .spacing(theme::SPACING_XS)
                    .align_y(alignment::Vertical::Center),
                ),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center);

    Container::new(header)
        .padding([theme::SPACING_XS, theme::SPACING_MD])
        .width(Length::Fill)
        .style(move |theme: &AppTheme| iced::widget::container::Style {
            background: is_drop_target.then(|| theme.palette.bg_current.into()),
            border: iced::border::rounded(theme::RADIUS_MD),
            ..Default::default()
        })
        .into()
}
