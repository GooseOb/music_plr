mod library;
mod nav;
mod playlists;

use iced::{
    alignment,
    widget::{self, scrollable, text, text_input, Button, Column, Container, Stack},
    Element, Length,
};

use self::{
    library::{library_collapsed, library_row},
    nav::{nav_icon_button, sidebar_nav_item},
    playlists::{playlist_row, server_group_header, server_playlist_row},
};
use crate::presentation::{
    icons,
    model::{Message, MusicPlayer, ViewData, ViewKind},
    theme,
    theme::AppTheme,
    ui::{
        ids::{LIBRARY_LIST_ID, SIDEBAR_LIST_ID, SIDEBAR_SERVER_PLAYLISTS_LIST_ID},
        scroll::{scrolled, ScrollTarget},
        styles::{
            bg_secondary, button_style_list_item, button_style_primary, fg_secondary,
            icon_style_accent_dimmed, icon_style_fg_muted, icon_style_fg_secondary,
            icon_style_primary,
        },
        widgets::selectable_input,
    },
};

fn shared_row<'a>(
    dir: crate::presentation::i18n::Direction,
    children: impl DoubleEndedIterator<Item = Element<'a, Message, AppTheme>>,
    background: Option<iced::Background>,
    is_dragging_this: bool,
) -> Container<'a, Message, AppTheme> {
    Container::new(
        dir.row(children)
            .spacing(theme::SPACING_MD)
            .align_y(alignment::Vertical::Center),
    )
    .padding([theme::SPACING_SM, theme::SPACING_MD])
    .style(move |theme: &AppTheme| iced::widget::container::Style {
        background,
        border: if is_dragging_this {
            iced::border::rounded(theme::RADIUS_MD)
                .width(2.0)
                .color(theme.palette.accent)
        } else {
            iced::border::rounded(theme::RADIUS_MD)
        },
        ..Default::default()
    })
}

#[allow(clippy::too_many_lines)]
pub(crate) fn view_sidebar(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let p = &player.app_theme.palette;

    let focused = player.session.focused;
    let focused_pane = player.focused_pane();
    let can_back = player.can_navigate_back(focused);
    let can_forward = player.can_navigate_forward(focused);

    let dir = player.strings.direction;
    let (back_icon, forward_icon) = dir.mirrored_pair(icons::BACK_ICON, icons::FORWARD_ICON);
    let nav_buttons = dir
        .row(
            [
                nav_icon_button(can_back, back_icon, p, Message::NavigateBack(focused)),
                nav_icon_button(
                    can_forward,
                    forward_icon,
                    p,
                    Message::NavigateForward(focused),
                ),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_XS)
        .align_y(alignment::Vertical::Center)
        .padding([theme::SPACING_MD, theme::SPACING_XL]);

    let nav_items = [
        sidebar_nav_item(player.strings.home, ViewData::new_home(), player, None),
        sidebar_nav_item(
            player.strings.downloads,
            ViewData::new_downloads(Vec::new()),
            player,
            Some(player.download_registry.len()),
        ),
        sidebar_nav_item(
            player.strings.trashbin,
            ViewData::new_trashbin(),
            player,
            Some(player.trashbin.len()),
        ),
        sidebar_nav_item(
            player.strings.settings,
            ViewData::new_settings(),
            player,
            None,
        ),
    ];

    let current_playlist_index = match &focused_pane.view_data().kind {
        ViewKind::Playlist(entry) => Some(entry.index),
        _ => None,
    };

    let playlist_items = player
        .playlists
        .playlists
        .iter()
        .enumerate()
        .map(|(i, pl)| {
            let is_active = current_playlist_index == Some(i);
            let row = playlist_row(player, i, &pl.name, pl.tracks.len(), is_active);
            iced::widget::Container::new(row)
                .width(Length::Fill)
                .id(iced::widget::Id::from(format!("sidebar_pl:{i}")))
                .into()
        });

    let library_items = player
        .library
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| library_row(player, item, i));

    // One flat row space for every server playlist: provider headers are
    // un-id'd containers, so the captured row indices match
    // `server_playlist_rows()` exactly.
    let index = std::cell::Cell::new(0usize);
    let mut server_playlist_rows = MusicPlayer::server_playlist_providers()
        .into_iter()
        .flat_map(|provider| {
            std::iter::once(server_group_header(player, provider)).chain(
                player.server_playlists.for_provider(provider).map(|entry| {
                    let position = index.get();
                    index.set(position + 1);
                    Container::new(server_playlist_row(player, entry))
                        .width(Length::Fill)
                        .id(iced::widget::Id::from(format!("sidebar_spl:{position}")))
                        .into()
                }),
            )
        })
        .peekable();
    let library_section: Element<'_, Message, AppTheme> = if player.library.items.is_empty() {
        library_collapsed(player.strings.direction, player.strings.nothing_saved_yet)
    } else if player.session.library_expanded {
        scrollable(Column::with_children(library_items).spacing(theme::SPACING_XS))
            .id(LIBRARY_LIST_ID)
            // Keep the captured offset fresh so a row's card menu anchors at
            // the cursor rather than at the unscrolled position.
            .on_scroll(|vp| scrolled(ScrollTarget::Library, vp.absolute_offset()))
            .height(Length::Fill)
            .into()
    } else {
        library_collapsed(
            player.strings.direction,
            (player.strings.n_saved)(player.library.items.len()),
        )
    };

    let library_header = Button::new(
        dir.row(
            [
                icons::icon(icons::BOOKMARK_ICON, theme::ICON_SIZE_LG)
                    .style(icon_style_fg_muted())
                    .into(),
                text(player.strings.library).into(),
                dir.trailing(
                    icons::icon(
                        if player.session.library_expanded {
                            dir.mirror(icons::CHEVRON_RIGHT_ICON, icons::CHEVRON_LEFT_ICON)
                        } else {
                            icons::CHEVRON_DOWN_ICON
                        },
                        theme::ICON_SIZE_LG,
                    )
                    .style(icon_style_fg_muted()),
                ),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center),
    )
    .width(Length::Fill)
    .padding([theme::SPACING_SM, theme::SPACING_MD])
    .style(button_style_list_item(false))
    .on_press(Message::ToggleLibraryExpanded)
    .into();

    let create_row = dir
        .row(
            [
                selectable_input(
                    &player.playlist_create_name,
                    text_input(
                        player.strings.new_playlist_name,
                        &player.playlist_create_name,
                    )
                    .on_input(Message::NewPlaylistNameChanged)
                    .align_x(dir.align())
                    .padding(theme::SPACING_SM),
                ),
                Button::new(
                    icons::icon(icons::ADD_ICON, theme::ICON_SIZE_SM).style(icon_style_primary()),
                )
                .padding(theme::SPACING_SM)
                .style(button_style_primary())
                .on_press(Message::CreatePlaylist)
                .into(),
            ]
            .into_iter(),
        )
        .align_y(alignment::Vertical::Center)
        .spacing(theme::SPACING_SM)
        .padding([theme::SPACING_XS, theme::SPACING_SM]);

    let import_btn = Container::new(
        Button::new(
            dir.leading(
                dir.row(
                    [
                        icons::icon(icons::FOLDER_ICON, theme::ICON_SIZE_MD)
                            .style(icon_style_fg_secondary())
                            .into(),
                        text(player.strings.import_playlist)
                            .style(fg_secondary())
                            .into(),
                    ]
                    .into_iter(),
                )
                .spacing(theme::SPACING_SM)
                .align_y(alignment::Vertical::Center),
            ),
        )
        .width(Length::Fill)
        .padding([theme::SPACING_XS, theme::SPACING_SM])
        .on_press(Message::OpenImportPlaylist),
    )
    .padding(theme::SPACING_XS)
    .into();

    let server_playlist_section: Element<'_, Message, AppTheme> =
        if server_playlist_rows.peek().is_none() {
            widget::Space::new().into()
        } else {
            Column::with_children([
                widget::rule::horizontal(1).into(),
                scrollable(Column::with_children(server_playlist_rows).spacing(theme::SPACING_XS))
                    .id(SIDEBAR_SERVER_PLAYLISTS_LIST_ID)
                    // Keep the captured offset fresh: row hit-testing and drop
                    // targets are resolved against it, so a stale offset would
                    // address the wrong row after scrolling.
                    .on_scroll(|vp| scrolled(ScrollTarget::ServerPlaylists, vp.absolute_offset()))
                    .height(Length::FillPortion(2))
                    .into(),
            ])
            .spacing(theme::SPACING_XS)
            .into()
        };

    let stack = Stack::with_children([
        Container::new(icons::icon(icons::LOGO_ICON, 200.0).style(icon_style_accent_dimmed()))
            .center(Length::Fill)
            .into(),
        dir.column([
            nav_buttons.into(),
            widget::rule::horizontal(1).into(),
            Column::with_children(nav_items)
                .spacing(theme::SPACING_XS)
                .into(),
            widget::rule::horizontal(1).into(),
            create_row.into(),
            scrollable(Column::with_children(playlist_items).spacing(theme::SPACING_XS))
                .id(SIDEBAR_LIST_ID)
                .on_scroll(|vp| scrolled(ScrollTarget::Sidebar, vp.absolute_offset()))
                .height(Length::FillPortion(2))
                .into(),
            server_playlist_section,
            import_btn,
            widget::rule::horizontal(1).into(),
            library_header,
            library_section,
        ])
        .spacing(theme::SPACING_XS)
        .padding([0.0, theme::SPACING_XS])
        .into(),
    ]);

    Container::new(stack)
        .width(theme::SIDEBAR_WIDTH)
        .style(bg_secondary())
        .into()
}
