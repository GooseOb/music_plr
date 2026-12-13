use iced::{
    alignment,
    widget::{text, Button, Column},
    Element,
};

pub(crate) mod delete;
pub(crate) mod import;

use crate::{
    infrastructure::support::load_state::LoadState,
    presentation::{
        icons,
        model::{pane::PaneId, view_data::PlaylistEntry, Message, MusicPlayer},
        theme,
        theme::AppTheme,
        ui::{
            styles::{fg_secondary, icon_style_fg, icon_style_fg_muted},
            widgets::{
                empty_state, icon_button_delete, track_page_header, view_track_list, PageThumbnail,
                PageTitle, TrackPage,
            },
        },
    },
};

pub(crate) fn view_playlist<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    entry: &'a PlaylistEntry,
) -> Element<'a, Message, AppTheme> {
    let tr = player.strings;
    let Some(pl) = player.playlists.playlists.get(entry.index) else {
        return empty_state(tr.playlist_not_found);
    };

    // The local page mirrors the server playlist page: the same header with
    // the inline name input and the delete action, only without the refresh
    // button — a refetch would ask the server for what this view already
    // holds in the store.
    let dir = tr.direction;
    let add_local = Button::new(
        dir.row(
            [
                icons::icon(icons::FOLDER_ICON, theme::ICON_SIZE_MD)
                    .style(icon_style_fg())
                    .into(),
                text(tr.add_local)
                    .align_y(alignment::Vertical::Center)
                    .into(),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center),
    )
    .padding([theme::SPACING_XS, theme::SPACING_SM])
    .on_press(Message::AddLocalMusic);

    // The cover is the first four tracks' thumbnails — a track's own
    // artwork marks its quarter; they are already seeded into the index
    // when the view becomes active, so missing quarters fill in as the
    // tick lands the downloads.
    let cover = std::array::from_fn(|i| {
        pl.tracks
            .get(i)
            .and_then(|track| player.thumbnail_index.get(track.source, track.primary_id()))
    });

    let header = track_page_header(
        player,
        TrackPage {
            thumbnail: PageThumbnail::Mosaic(cover),
            title: PageTitle::Rename {
                // The live store name is both mirror and truth: what the box
                // shows is what the store holds (the typed name saves at
                // once). The snapshot on the history entry stays for nav
                // reconstructs.
                placeholder: &pl.name,
                value: &pl.name,
                on_input: Box::new(move |name| Message::RenamePlaylist(entry.index, name)),
            },
            meta: (tr.n_tracks)(pl.tracks.len()).into(),
        },
        None,
        [
            add_local.into(),
            icon_button_delete()
                .on_press(Message::ShowDeleteConfirm(entry.index))
                .into(),
        ]
        .into_iter(),
    );

    let track_list = view_track_list(&pl.tracks, player, pane, 0);

    Column::with_children([dir.leading(header), track_list]).into()
}

pub(crate) fn view_trashbin(player: &MusicPlayer, pane: PaneId) -> Element<'_, Message, AppTheme> {
    if player.trashbin.tracks.is_empty() {
        empty_state(player.strings.no_tracks_found)
    } else {
        view_track_list(&player.trashbin.tracks, player, pane, 0)
    }
}

pub(crate) fn view_downloads(player: &MusicPlayer, pane: PaneId) -> Element<'_, Message, AppTheme> {
    let tr = player.strings;
    let dir = tr.direction;
    let header = dir
        .row(
            [
                icons::icon(icons::DOWNLOAD_ICON, theme::ICON_SIZE_MD)
                    .style(icon_style_fg_muted())
                    .into(),
                text(tr.downloaded_tracks).style(fg_secondary()).into(),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center)
        .padding([theme::SPACING_SM, theme::SPACING_XL]);

    let track_list = match &player.view_data_in(pane).content {
        LoadState::Ready(tracks) if !tracks.is_empty() => {
            view_track_list(tracks.as_slice(), player, pane, 0)
        }
        _ => empty_state(tr.no_downloaded_tracks),
    };

    Column::with_children([dir.leading(header), track_list]).into()
}
