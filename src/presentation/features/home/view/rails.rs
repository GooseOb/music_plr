use iced::{
    alignment,
    widget::{text, Container},
    Element, Length,
};

use super::{rail, section_title, track_tile, CONTINUE_IMAGE_SIZE};
use crate::{
    domain::catalog::ProviderId,
    infrastructure::data::library::LibraryKind,
    presentation::{
        model::{
            home::{HomeRailId, HomeTrackSource},
            pane::PaneId,
            view_data::CardMenuTarget,
            Message, MusicPlayer, ViewData,
        },
        theme,
        theme::AppTheme,
        ui::{
            scroll::RailKey,
            styles::bg_secondary,
            widgets::{
                art_card, click_card, play_pause_button, subtitle_artists, thumbnail,
                CARD_IMAGE_SIZE,
            },
        },
    },
};

pub(super) fn continue_strip(player: &MusicPlayer) -> Option<Element<'_, Message, AppTheme>> {
    let track = player.session.queue.current()?;
    let dir = player.strings.direction;
    let image = thumbnail(
        CONTINUE_IMAGE_SIZE,
        player.thumbnail_index.get(track.source, track.primary_id()),
    );
    let info = iced::widget::Column::with_children(
        std::iter::once(text(track.title.clone()).size(theme::TEXT_SIZE_MD).into())
            .chain(subtitle_artists(player.session.focused, track, dir)),
    )
    .spacing(theme::SPACING_XXS)
    .width(Length::Fill);

    Some(
        Container::new(
            dir.row(
                [
                    image,
                    info.into(),
                    play_pause_button(player.is_playing, player.track_loading)
                        .on_press_maybe((!player.track_loading).then_some(Message::TogglePlayPause))
                        .into(),
                ]
                .into_iter(),
            )
            .spacing(theme::SPACING_MD)
            .align_y(alignment::Vertical::Center),
        )
        .padding(theme::SPACING_MD)
        .width(Length::Fill)
        .style(bg_secondary())
        .into(),
    )
}

pub(super) fn recent_rail(
    player: &MusicPlayer,
    pane: PaneId,
) -> Option<Element<'_, Message, AppTheme>> {
    let mut tracks = player
        .session
        .queue
        .recently_played
        .iter()
        .take(20)
        .enumerate()
        .map(|(index, track)| {
            track_tile(
                player,
                track,
                Message::PlayHomeTrack {
                    pane,
                    source: HomeTrackSource::Recent,
                    index,
                },
            )
        })
        .peekable();
    tracks.peek()?;
    Some(rail(
        pane,
        HomeRailId::Recent,
        section_title(player.strings.direction, player.strings.recently_played),
        tracks,
    ))
}

pub(super) fn playlists_rail(
    player: &MusicPlayer,
    pane: PaneId,
) -> Option<Element<'_, Message, AppTheme>> {
    if player.playlists.playlists.is_empty() {
        return None;
    }
    let dir = player.strings.direction;
    let cards = player
        .playlists
        .playlists
        .iter()
        .enumerate()
        .map(|(index, playlist)| {
            let cover = playlist
                .tracks
                .first()
                .and_then(|track| player.thumbnail_index.get(track.source, track.primary_id()));
            let image = thumbnail(CARD_IMAGE_SIZE, cover);
            click_card(
                image,
                &playlist.name,
                &playlist.tracks.len().to_string(),
                Message::NavigateTo(pane, ViewData::new_playlist(index, playlist.name.clone())),
            )
        });
    Some(rail(
        pane,
        HomeRailId::Playlists,
        section_title(dir, player.strings.playlists),
        cards,
    ))
}

pub(super) fn library_rail(
    player: &MusicPlayer,
    pane: PaneId,
) -> Option<Element<'_, Message, AppTheme>> {
    if player.library.items.is_empty() {
        return None;
    }
    let cards = player.library.items.iter().take(30).map(|item| {
        art_card(
            player,
            pane,
            CardMenuTarget::new(item.clone()),
            &item.title,
            "",
            RailKey::Home(HomeRailId::Library),
        )
    });
    Some(rail(
        pane,
        HomeRailId::Library,
        section_title(player.strings.direction, player.strings.library),
        cards,
    ))
}

pub(super) fn downloads_rail(
    player: &MusicPlayer,
    pane: PaneId,
) -> Option<Element<'_, Message, AppTheme>> {
    let downloaded = player.download_registry.tracks();
    if downloaded.is_empty() {
        return None;
    }
    let cards = downloaded
        .into_iter()
        .take(20)
        .enumerate()
        .map(|(index, track)| {
            track_tile(
                player,
                track,
                Message::PlayHomeTrack {
                    pane,
                    source: HomeTrackSource::Downloads,
                    index,
                },
            )
        });
    Some(rail(
        pane,
        HomeRailId::Downloads,
        section_title(player.strings.direction, player.strings.downloaded_tracks),
        cards,
    ))
}

/// A custom server's playlist index, drawn straight from the store like the
/// local rails (the tracks themselves are fetched when a card is opened).
pub(super) fn server_playlists_rail(
    player: &MusicPlayer,
    pane: PaneId,
    provider: ProviderId,
) -> Option<Element<'_, Message, AppTheme>> {
    let mut cards = player
        .server_playlists
        .for_provider(provider)
        .take(20)
        .map(|entry| {
            let item = crate::domain::library::Card::new(crate::domain::library::LibraryItem {
                kind: LibraryKind::Playlist,
                provider: entry.provider,
                id: entry.id.clone(),
                title: entry.name.clone(),
                thumbnail: entry.thumbnail.clone(),
                url: String::new(),
            });
            art_card(
                player,
                pane,
                CardMenuTarget::new(item),
                &entry.name,
                &entry.track_count.to_string(),
                RailKey::Home(HomeRailId::ServerPlaylists(provider)),
            )
        })
        .peekable();
    cards.peek()?;
    Some(rail(
        pane,
        HomeRailId::ServerPlaylists(provider),
        section_title(player.strings.direction, player.strings.playlists),
        cards,
    ))
}
