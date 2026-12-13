use iced::{widget::Column, Element};

use crate::{
    infrastructure::providers,
    presentation::{
        features::{
            artist::view::view_artist,
            home::view::view_home,
            lyrics::view::view_lyrics,
            playlists::view::{view_downloads, view_playlist, view_trashbin},
            search::view::{view_browse, view_radio, view_search, view_search_bar},
            server_playlists::view::view_server_playlist,
            settings::view::view_settings,
            stats::view::view_stats,
        },
        model::{pane::PaneId, Message, MusicPlayer, ViewKind},
        theme::AppTheme,
        ui::widgets::{browse_meta, view_track_list_search},
    },
};

pub(super) fn view_main_content(
    player: &MusicPlayer,
    pane: PaneId,
) -> Element<'_, Message, AppTheme> {
    let list_search = view_track_list_search(player, |owner| owner == pane);

    let view = if let Some(lyrics_state) = player.pane(pane).lyrics.as_ref() {
        view_lyrics(player, pane, lyrics_state)
    } else {
        match &player.view_data_in(pane).kind {
            ViewKind::Home(_) => view_home(player, pane),
            ViewKind::Search(s) => view_search(player, pane, s),
            ViewKind::SongRadio(data) => view_radio(player, pane, data, player.strings.song_radio),
            ViewKind::ArtistRadio(data) => {
                view_radio(player, pane, data, player.strings.artist_radio)
            }
            ViewKind::Artist(_) => view_artist(player, pane),
            ViewKind::Album(r) => view_browse(
                player,
                pane,
                r.provider,
                &r.name,
                &r.id,
                browse_meta(&r.meta.badge, &r.meta.date),
            ),
            ViewKind::PlaylistView(r) => {
                if providers::capabilities(r.provider).server_playlists {
                    view_server_playlist(player, pane, r)
                } else {
                    view_browse(player, pane, r.provider, &r.name, &r.id, "".into())
                }
            }
            ViewKind::Playlist(entry) => view_playlist(player, pane, entry),
            ViewKind::Downloads => view_downloads(player, pane),
            ViewKind::Trashbin => view_trashbin(player, pane),
            ViewKind::Settings => view_settings(player),
            ViewKind::Stats(data) => view_stats(player, pane, data),
        }
    };

    Column::with_children(
        std::iter::once(view_search_bar(player, pane))
            .chain(list_search)
            .chain([view]),
    )
    .into()
}
