use iced::{
    alignment,
    widget::{scrollable, text, text_input, Button, Column, Container, MouseArea, Stack},
    Element, Length,
};

use super::{
    primary_selection::selectable_input,
    shared_components::{icon_button, thumbnail, toggle_bookmark_button},
    styles::{
        bg_secondary, button_style_list_item, button_style_nav, button_style_panel_item,
        button_style_primary, fg_secondary, icon_color, icon_style_fg_muted, icon_style_primary,
    },
    theme, widget, Message, MusicPlayer,
};
use crate::{
    app::{
        interaction::{CardTarget, DropTarget, HoverTarget, Pressed, PressedDrag},
        ui::styles::{fg_tab, icon_style_accent_dimmed, icon_style_fg_secondary, icon_style_tab},
        update::operation::{
            ScrollTarget, LIBRARY_LIST_ID, SIDEBAR_LIST_ID, SIDEBAR_SERVER_PLAYLISTS_LIST_ID,
        },
        ViewData, ViewKind,
    },
    data::{library::Card, server_playlists::ServerPlaylistEntry},
    icons,
    providers::ProviderId,
    theme::AppTheme,
};

fn shared_row<'a>(
    dir: crate::i18n::Direction,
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

fn playlist_row<'a>(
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

fn server_playlist_row<'a>(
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
fn server_group_header(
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

fn library_row<'a>(
    player: &'a MusicPlayer,
    item: &'a Card,
    index: usize,
) -> Element<'a, Message, AppTheme> {
    let p = &player.app_theme.palette;
    let is_active = match &player.view_data().kind {
        ViewKind::Artist(entry) => entry.id == item.id,
        ViewKind::Album(r) => r.id == item.id,
        ViewKind::PlaylistView(r) => r.id == item.id,
        _ => false,
    };
    let is_dragging_this = matches!(
        player.drag.pressed,
        Some(PressedDrag { what: Pressed::Card(ref c, _), .. }) if c == item
    );
    let text_color = if is_active || is_dragging_this {
        p.fg
    } else {
        p.fg_secondary
    };
    let thumb = player.thumbnail_index.get(item.provider, &item.id);
    let thumb = thumbnail(theme::ICON_SIZE_LG + 4.0, thumb);
    let is_hovered = player.drag.is_hovered_card(item);
    let dir = player.strings.direction;
    let label = dir.leading(
        dir.row([thumb, text(&item.title).color(text_color).into()].into_iter())
            .spacing(theme::SPACING_MD)
            .align_y(alignment::Vertical::Center),
    );
    let toggle_btn = toggle_bookmark_button(true)
        .padding(theme::SPACING_XS)
        .on_press(Message::ToggleLibrarySave(item.clone()));

    let background = if is_dragging_this {
        Some(p.bg_current.into())
    } else if is_active {
        Some(p.bg_current.scale_alpha(0.7).into())
    } else if is_hovered {
        Some(p.bg_hover.scale_alpha(0.7).into())
    } else {
        None
    };
    let area = MouseArea::new(
        shared_row(
            dir,
            [label, toggle_btn.into()].into_iter(),
            background,
            is_dragging_this,
        )
        .id(iced::widget::Id::from(format!("library:{index}"))),
    )
    .interaction(player.drag.clickable_cursor_interaction())
    .on_press(Message::DragPress(Pressed::Card(item.clone(), None)))
    .on_enter(Message::HoverStart(HoverTarget::Card(item.clone())))
    .on_exit(Message::HoverEnd(HoverTarget::Card(item.clone())));
    // A sidebar row belongs to no pane: its menu opens in the focused one.
    super::right_click::RightClickArea::new(
        area,
        CardTarget {
            host: ScrollTarget::Library,
            pane: player.session.focused,
            target: crate::app::view_data::CardMenuTarget::new(item.clone()),
            rail: None,
        },
        CardTarget::into_message,
    )
    .into()
}

fn sidebar_button<'a>(
    content: impl Into<Element<'a, Message, AppTheme>>,
) -> Button<'a, Message, AppTheme> {
    Button::new(content)
        .width(Length::Fill)
        .padding([theme::SPACING_SM, theme::SPACING_MD])
}

fn library_collapsed<'a>(
    dir: crate::i18n::Direction,
    msg: impl text::IntoFragment<'a>,
) -> Element<'a, Message, AppTheme> {
    Container::new(text(msg).style(fg_secondary()).size(theme::TEXT_SIZE_SM))
        .padding([theme::SPACING_XS, theme::SPACING_MD])
        .width(Length::Fill)
        .align_x(dir.align())
        .into()
}

fn nav_icon_button(
    can: bool,
    icon: &'static [u8],
    p: &crate::theme::Palette,
    on_press: Message,
) -> Element<'static, Message, AppTheme> {
    Button::new(
        Container::new(
            icons::icon(icon, theme::ICON_SIZE_MD).style(icon_color(if can {
                p.fg
            } else {
                p.fg_muted
            })),
        )
        .center(Length::Fill),
    )
    .padding(theme::SPACING_2XS)
    .style(button_style_nav(can))
    .height(Length::Shrink)
    .on_press_maybe(if can { Some(on_press) } else { None })
    .into()
}

#[allow(clippy::too_many_lines)]
pub(super) fn view_sidebar(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let p = &player.app_theme.palette;

    let focused = player.session.focused;
    let focused_pane = player.focused_pane();
    let can_back = player.can_navigate_back(focused);
    let can_forward = player.can_navigate_forward(focused);

    let dir = player.strings.direction;
    let nav_buttons = dir
        .row(
            [
                nav_icon_button(
                    can_back,
                    dir.mirror(icons::BACK_ICON, icons::FORWARD_ICON),
                    p,
                    Message::NavigateBack(focused),
                ),
                nav_icon_button(
                    can_forward,
                    dir.mirror(icons::FORWARD_ICON, icons::BACK_ICON),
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
            .on_scroll(|vp| super::scrolled(ScrollTarget::Library, vp.absolute_offset()))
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
                    .on_scroll(|vp| {
                        super::scrolled(ScrollTarget::ServerPlaylists, vp.absolute_offset())
                    })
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
                .on_scroll(|vp| super::scrolled(ScrollTarget::Sidebar, vp.absolute_offset()))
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

fn sidebar_nav_item<'a>(
    name: &'a str,
    target: ViewData,
    player: &'a MusicPlayer,
    count: Option<usize>,
) -> Element<'a, Message, AppTheme> {
    let is_active = player.focused_pane().view_data().same_kind(&target);
    let icon_name: &[u8] = match target.kind {
        ViewKind::Home(_) => icons::HOME_ICON,
        ViewKind::Downloads => icons::DOWNLOAD_ICON,
        ViewKind::Trashbin => icons::DELETE_ICON,
        ViewKind::Settings => icons::SETTINGS_ICON,
        _ => icons::MUSIC_ICON,
    };

    let dir = player.strings.direction;
    let content = dir
        .row(
            [
                icons::icon(icon_name, theme::ICON_SIZE_MD)
                    .style(icon_style_tab(is_active))
                    .into(),
                text(name).into(),
            ]
            .into_iter()
            .chain(count.map(|count| dir.trailing(text(count)))),
        )
        .spacing(theme::SPACING_MD)
        .align_y(alignment::Vertical::Center);
    // A row with a count fills its button through the trailing container, which
    // already pushes the label group to the reading start; without one the group
    // needs a filling container of its own.
    let content: Element<'a, Message, AppTheme> = if count.is_none() {
        dir.leading(content)
    } else {
        content.into()
    };

    sidebar_button(content)
        .style(button_style_panel_item(is_active))
        .on_press(Message::NavigateTo(player.session.focused, target))
        .into()
}
