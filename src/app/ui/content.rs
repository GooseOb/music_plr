use iced::widget::Column;

use super::{
    artist, home, lyrics, playlist, search, settings, stats, track_list_search, Element, Message,
    MusicPlayer,
};
use crate::{
    app::{pane::PaneId, ui::search::browse_meta, ViewKind},
    theme::AppTheme,
};

pub(super) fn view_main_content(
    player: &MusicPlayer,
    pane: PaneId,
) -> Element<'_, Message, AppTheme> {
    let list_search = track_list_search::track_list_search(player, |owner| owner == pane);

    let view = if let Some(lyrics_state) = player.pane(pane).lyrics.as_ref() {
        lyrics::view_lyrics(player, pane, lyrics_state)
    } else {
        match &player.view_data_in(pane).kind {
            ViewKind::Home(_) => home::view_home(player, pane),
            ViewKind::Search(s) => search::view_search(player, pane, s),
            ViewKind::SongRadio(data) => {
                search::view_radio(player, pane, data, player.strings.song_radio)
            }
            ViewKind::ArtistRadio(data) => {
                search::view_radio(player, pane, data, player.strings.artist_radio)
            }
            ViewKind::Artist(_) => artist::view_artist(player, pane),
            ViewKind::Album(r) => search::view_browse(
                player,
                pane,
                r.provider,
                &r.name,
                &r.id,
                browse_meta(&r.meta.badge, &r.meta.date),
            ),
            ViewKind::PlaylistView(r) => {
                if r.provider.capabilities().server_playlists {
                    search::view_server_playlist(player, pane, r)
                } else {
                    search::view_browse(player, pane, r.provider, &r.name, &r.id, "".into())
                }
            }
            ViewKind::Playlist(entry) => playlist::view_playlist(player, pane, entry),
            ViewKind::Downloads => playlist::view_downloads(player, pane),
            ViewKind::Trashbin => playlist::view_trashbin(player, pane),
            ViewKind::Settings => settings::view_settings(player),
            ViewKind::Stats(data) => stats::view_stats(player, pane, data),
        }
    };

    Column::with_children(
        std::iter::once(search::view_search_bar(player, pane))
            .chain(list_search)
            .chain([view]),
    )
    .into()
}
