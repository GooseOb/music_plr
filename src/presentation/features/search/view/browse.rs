use iced::Element;

use crate::{
    domain::catalog::ProviderId,
    presentation::{
        model::{pane::PaneId, Message, MusicPlayer},
        theme::AppTheme,
        ui::widgets::{
            toggle_bookmark_button, view_track_page, PageThumbnail, PageTitle, TrackPage,
        },
    },
};

pub(crate) fn view_browse<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    provider: ProviderId,
    label: &'a str,
    thumb_key: &'a str,
    meta: std::borrow::Cow<'a, str>,
) -> Element<'a, Message, AppTheme> {
    let item = player
        .current_library_item(pane)
        .expect("view_browse should only be called for album/playlist views");

    let saved = player.library.contains(item.kind, item.provider, &item.id);
    // The album/playlist page, when the provider advertised one.
    let browser_url = item.web_url().map(str::to_string);
    view_track_page(
        player,
        pane,
        TrackPage {
            thumbnail: PageThumbnail::Single(player.thumbnail_index.get(provider, thumb_key)),
            title: PageTitle::Label(label),
            meta,
        },
        browser_url.as_deref(),
        player.strings.loading,
        [toggle_bookmark_button(saved)
            .on_press(Message::ToggleLibrarySave(item))
            .into()]
        .into_iter(),
    )
}

pub(crate) fn view_radio<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    data: &'a crate::presentation::model::RadioData,
    meta: &'static str,
) -> Element<'a, Message, AppTheme> {
    view_track_page(
        player,
        pane,
        TrackPage {
            thumbnail: PageThumbnail::Single(
                player
                    .thumbnail_index
                    .get(data.thumb_provider, &data.thumb_id),
            ),
            title: PageTitle::Label(&data.title),
            meta: meta.into(),
        },
        None,
        player.strings.generating_radio,
        std::iter::empty(),
    )
}
