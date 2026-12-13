pub(crate) mod dialogs;

use iced::Element;

use crate::presentation::{
    icons,
    model::{pane::PaneId, view_data::PlaylistRef, Message, MusicPlayer},
    theme,
    theme::AppTheme,
    ui::{
        styles::icon_style_fg_secondary,
        widgets::{
            icon_button, icon_button_delete, view_track_page, PageThumbnail, PageTitle, TrackPage,
        },
    },
};

/// A playlist that lives on a user-configured server: the same header as the
/// local playlist page (inline name input, delete) plus the refresh button,
/// since its contents are always the server's and edits made elsewhere only
/// show up through a refetch. Renaming happens in the name input; the write
/// to the server is debounced.
pub(crate) fn view_server_playlist<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    reference: &'a PlaylistRef,
) -> Element<'a, Message, AppTheme> {
    let tr = player.strings;
    let target = crate::infrastructure::data::server_playlists::ServerPlaylistId {
        provider: reference.provider,
        id: reference.id.clone(),
    };
    let busy = player.server_playlist_write_pending(&target);
    let refresh = icon_button(
        icons::REFRESH_ICON,
        theme::ICON_SIZE_MD,
        icon_style_fg_secondary(),
    )
    .on_press_maybe((!busy).then_some(Message::RefreshServerPlaylistView(pane)));
    let delete = icon_button_delete().on_press(Message::ShowDeleteServerPlaylist(
        target,
        reference.name.clone(),
    ));

    let thumbnail = if reference.provider.playlists_store_snapshots() {
        let tracks = player.view_tracks_in(pane);
        let cover = std::array::from_fn(|index| {
            tracks
                .get(index)
                .and_then(|track| player.thumbnail_index.get(track.source, track.primary_id()))
        });
        PageThumbnail::Mosaic(cover)
    } else {
        PageThumbnail::Single(
            player
                .thumbnail_index
                .get(reference.provider, &reference.id),
        )
    };

    view_track_page(
        player,
        pane,
        TrackPage {
            thumbnail,
            title: PageTitle::Rename {
                placeholder: &reference.name,
                value: &reference.name,
                on_input: Box::new(move |name| Message::RenameServerPlaylist(pane, name)),
            },
            meta: tr.provider(reference.provider),
        },
        None,
        tr.loading,
        [refresh.into(), delete.into()].into_iter(),
    )
}
