use iced::{
    alignment,
    widget::{
        button, container, opaque, scrollable, text, text_input, Button, Column, Container, Id,
        MouseArea,
    },
    Element, Length, Rectangle,
};

use super::{
    primary_selection::selectable_input,
    shared_components::{
        empty_state, icon_button, inner_row_layout, loading_state, search_button, text_button,
        thumbnail, thumbnail_mosaic, toggle_bookmark_button, track_row,
    },
    styles::{
        bg_search_hist, bg_secondary, button_style_hist, fg_secondary, icon_color,
        icon_style_fg_secondary, scroll_padding,
    },
    theme, view_track_list, Message, MusicPlayer,
};
use crate::{
    app::{
        interaction::{CardTarget, HoverTarget, Pressed, PressedDrag},
        pane::PaneId,
        ui::{
            overlays::pos_absolute,
            shared_components::{
                icon_button_delete, leading_number, open_in_browser_button, scope_tab_row_h_scroll,
            },
        },
        update::operation::ScrollTarget,
        view_data::SearchData,
    },
    data::library::Card,
    icons,
    load_state::LoadState,
    providers::{CardData, ProviderId, SearchTab},
    theme::AppTheme,
    types::Track,
};

pub fn search_input_id(pane: PaneId) -> Id {
    Id::from(format!("search_input:{pane}"))
}

pub fn search_history_list_id(pane: PaneId) -> Id {
    Id::from(format!("search_history_list:{pane}"))
}

fn scope_label(scope: crate::providers::SearchScope, player: &MusicPlayer) -> &'static str {
    let tr = player.strings;
    match scope {
        crate::providers::SearchScope::Songs => tr.scope_songs,
        crate::providers::SearchScope::Videos => tr.scope_videos,
        crate::providers::SearchScope::Artists => tr.scope_artists,
        crate::providers::SearchScope::Albums => tr.scope_albums,
        crate::providers::SearchScope::Playlists => tr.scope_playlists,
    }
}

pub(super) fn view_search_bar(
    player: &MusicPlayer,
    pane: PaneId,
) -> Element<'_, Message, AppTheme> {
    let dir = player.strings.direction;
    let pane_state = player.pane(pane);
    // Release-only wrapper: press passes through to the input untouched
    // (native focus + cursor placement), release reports the click so the
    // pane can be focused without cursor hit-testing.
    let input = MouseArea::new(selectable_input(
        &pane_state.search_query,
        text_input(
            player
                .strings
                .search_placeholder(pane_state.search_provider)
                .as_str(),
            &pane_state.search_query,
        )
        .on_input(move |q| Message::SearchInputChanged(pane, q))
        .on_submit(Message::SearchExecute(pane))
        .align_x(player.strings.direction.align())
        .padding([theme::SPACING_SM, theme::SPACING_MD])
        .id(search_input_id(pane))
        .width(Length::Fill),
    ))
    .on_release(Message::SearchInputClicked(pane))
    .into();

    let search_btn = search_button(
        pane_state
            .search_provider
            .capabilities()
            .search
            .then_some(Message::SearchExecute(pane)),
    )
    .into();

    let controls = dir
        .row([input, search_btn].into_iter())
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center);

    let provider_row = scope_tab_row_h_scroll(
        ProviderId::searchable()
            .iter()
            .filter(|p| p.capabilities().search)
            .map(|&provider| {
                (
                    player.strings.provider(provider),
                    pane_state.search_provider == provider,
                    Some(Message::SearchProviderChanged(pane, provider)),
                )
            }),
    );

    let scope_row =
        scope_tab_row_h_scroll(pane_state.search_provider.supported_scopes().iter().map(
            |&scope| {
                (
                    scope_label(scope, player),
                    pane_state.search_scope == scope,
                    Some(Message::SearchScopeChanged(pane, scope)),
                )
            },
        ));

    let dir = player.strings.direction;
    let rows = Column::with_children([
        controls.into(),
        dir.row([dir.leading(scope_row), dir.trailing(provider_row)].into_iter())
            .spacing(theme::SPACING_SM)
            .align_y(alignment::Vertical::Center)
            .into(),
    ])
    .spacing(theme::SPACING_SM);

    Container::new(rows)
        .padding([theme::SPACING_SM, theme::SPACING_XL])
        .style(bg_secondary())
        .into()
}

pub(super) fn view_search<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    search: &'a SearchData,
) -> Element<'a, Message, AppTheme> {
    let tab = &search.tab;
    let content = &player.view_data_in(pane).content;
    match content {
        LoadState::Failed(e) => empty_state((player.strings.search_failed)(e)),
        LoadState::Loading => loading_state(player.strings.searching),
        LoadState::Ready(results) if tab.is_track_tab() => {
            view_search_track_tab(player, pane, search, results)
        }
        LoadState::Ready(_) => view_search_card_tab(player, pane, search, tab),
    }
}

/// The Songs/Videos tab: a scrollable, paged track list with "Load More".
fn view_search_track_tab<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    search: &SearchData,
    results: &'a [Track],
) -> Element<'a, Message, AppTheme> {
    if results.is_empty() {
        empty_state(player.strings.no_tracks_found)
    } else {
        Column::with_children(
            [view_track_list(results, player, pane, 0)]
                .into_iter()
                .chain(
                    (!search.exhausted)
                        .then(|| load_more_button(player, pane, search.append_in_flight)),
                ),
        )
        .into()
    }
}

/// "Load More" for either result kind: a full-width button that appends the
/// next page to whatever the tab lists (tracks or cards).
fn load_more_button<'a>(
    player: &MusicPlayer,
    pane: PaneId,
    in_flight: bool,
) -> Element<'a, Message, AppTheme> {
    let btn = Button::new(text(if in_flight {
        player.strings.loading
    } else {
        player.strings.load_more
    }))
    .padding(theme::SPACING_SM)
    .width(Length::Fill)
    .on_press_maybe((!in_flight).then_some(Message::SearchLoadMore(pane)));

    Container::new(btn).padding(theme::SPACING_SM).into()
}

/// An Artists/Albums/Playlists tab: the concrete card list, filling the page.
fn view_search_card_tab<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    search: &SearchData,
    tab: &'a SearchTab,
) -> Element<'a, Message, AppTheme> {
    let items: &[CardData] = match tab {
        SearchTab::Artists(items) | SearchTab::Albums(items) | SearchTab::Playlists(items) => items,
        _ => unreachable!(
            "view_search_card_tab should only be called for Artists, Albums, or Playlists tabs"
        ),
    };

    if items.is_empty() {
        return empty_state(player.strings.no_results_found);
    }

    let cards = items
        .iter()
        .enumerate()
        .map(|(i, c)| card_row(player, pane, i, &c.card.title, &c.subtitle, &c.card));

    let children = cards.chain(
        (!search.exhausted).then(|| load_more_button(player, pane, search.append_in_flight)),
    );

    super::card_scrollable(pane, Column::with_children(children)).into()
}

/// A single drill-down card row. The main area is a `MouseArea` so the
/// card can be dragged (onto the playlist list to become a local playlist, or
/// onto the library to save/reorder); a plain click drills down into it. The
/// trailing bookmark button toggles library membership.
fn card_row<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    index: usize,
    title: &'a str,
    subtitle: &'a str,
    item: &Card,
) -> Element<'a, Message, AppTheme> {
    let p = &player.app_theme.palette;
    let thumb = player.thumbnail_index.get(item.provider, &item.id);
    let leading = leading_number(index);
    let thumb = thumbnail(theme::THUMBNAIL_SIZE, thumb);
    let saved = player.library.contains(item.kind, item.provider, &item.id);
    let toggle = toggle_bookmark_button(saved)
        .on_press(Message::ToggleLibrarySave(item.clone()))
        .into();
    let subtitle_el = text(subtitle)
        .size(theme::TEXT_SIZE_SM)
        .style(fg_secondary())
        .into();
    let main = inner_row_layout(
        player.strings.direction,
        leading,
        thumb,
        title,
        Some(subtitle_el),
        toggle,
    );
    let is_hovered = player.drag.is_hovered_card(item);
    let is_dragging_this = matches!(
        player.drag.pressed,
        Some(PressedDrag { what: Pressed::Card(ref c, _), .. }) if c == item
    );
    let main = MouseArea::new(main)
        .interaction(player.drag.clickable_cursor_interaction())
        .on_press(Message::DragPress(Pressed::Card(item.clone(), Some(pane))))
        .on_enter(Message::HoverStart(HoverTarget::Card(item.clone())))
        .on_exit(Message::HoverEnd(HoverTarget::Card(item.clone())));
    let main = super::right_click::RightClickArea::new(
        main,
        CardTarget {
            host: ScrollTarget::Cards(pane),
            pane,
            // The menu's "Open" lands on exactly what a click opens.
            target: crate::app::view_data::CardMenuTarget::new(item.clone()),
            rail: None,
        },
        CardTarget::into_message,
    );
    track_row(
        main,
        if is_dragging_this || is_hovered {
            p.bg_hover
        } else {
            p.bg
        },
        None,
        is_dragging_this.then_some(p.accent),
    )
    .into()
}

/// "Badge · date" line for album views; empty when both are empty.
/// Borrows when only one side is present, allocating just for the joined
/// pair.
pub(super) fn browse_meta<'a>(badge: &'a str, date: &'a str) -> std::borrow::Cow<'a, str> {
    match (badge.trim(), date.trim()) {
        ("", "") => "".into(),
        (badge, "") => badge.into(),
        ("", date) => date.into(),
        (badge, date) => format!("{badge} \u{00b7} {date}").into(),
    }
}

pub(super) fn view_browse<'a>(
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

/// A playlist that lives on a user-configured server: the same header as the
/// local playlist page (inline name input, delete) plus the refresh button,
/// since its contents are always the server's and edits made elsewhere only
/// show up through a refetch. Renaming happens in the name input; the write
/// to the server is debounced.
pub(super) fn view_server_playlist<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    reference: &'a crate::app::view_data::PlaylistRef,
) -> Element<'a, Message, AppTheme> {
    let tr = player.strings;
    let target = crate::data::server_playlists::ServerPlaylistId {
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

pub(super) fn view_radio<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    data: &'a crate::app::RadioData,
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

/// The heading of one of these pages: a plain label (album, radio), or the
/// inline name input that playlist pages use for renames — local and server
/// pages alike, each carrying its own rename message.
pub(super) enum PageTitle<'a> {
    Label(&'a str),
    Rename {
        placeholder: &'a str,
        value: &'a str,
        on_input: Box<dyn Fn(String) -> Message + 'a>,
    },
}

/// The artwork slot of a track page: most pages paint one image, a local
/// playlist builds its cover out of the first four tracks'.
pub(super) enum PageThumbnail<'a> {
    Single(Option<&'a std::path::PathBuf>),
    Mosaic([Option<&'a std::path::PathBuf>; 4]),
}

pub(super) struct TrackPage<'a> {
    pub(super) thumbnail: PageThumbnail<'a>,
    pub(super) title: PageTitle<'a>,
    pub(super) meta: std::borrow::Cow<'a, str>,
}

/// The save-as-playlist button of a page whose tracks are already loaded —
/// the copy the page can become in the local store. Rendered only when it
/// does something: no button while the page is loading or failed.
fn save_as_playlist_button<'a>(
    player: &MusicPlayer,
    pane: PaneId,
) -> Option<Element<'a, Message, AppTheme>> {
    matches!(
        &player.view_data_in(pane).content,
        LoadState::Ready(tracks) if !tracks.is_empty()
    )
    .then(|| {
        text_button(player.strings.save_as_playlist)
            .on_press(Message::SaveBrowseAsPlaylist(pane))
            .into()
    })
}

/// Shared artwork/title/meta header for album/playlist browse pages, radio
/// pages and playlist pages: layout over the button iterator the caller
/// hands in, plus an "open in browser" button when `browser_url` names a
/// page for what is being viewed. Pages usually arrive through
/// `view_track_page`; the local playlist page builds the header itself,
/// because its body reads the store instead of the pane's `LoadState`.
pub(super) fn track_page_header<'a>(
    player: &'a MusicPlayer,
    spec: TrackPage<'a>,
    browser_url: Option<&str>,
    leading_buttons: impl DoubleEndedIterator<Item = Element<'a, Message, AppTheme>>,
) -> Element<'a, Message, AppTheme> {
    let buttons = leading_buttons
        .into_iter()
        .chain(browser_url.map(|url| open_in_browser_button(player.strings, url)));

    let dir = player.strings.direction;
    let align = dir.align();
    let heading: Element<'a, Message, AppTheme> = match spec.title {
        PageTitle::Label(label) => text(label).size(theme::TEXT_SIZE_LG).into(),
        PageTitle::Rename {
            placeholder,
            value,
            on_input,
        } => selectable_input(
            value,
            text_input(placeholder, value)
                .on_input(on_input)
                .align_x(align)
                .size(theme::TEXT_SIZE_LG)
                .padding([theme::SPACING_XS, theme::SPACING_SM])
                .width(Length::Fill),
        ),
    };
    let art: Element<'a, Message, AppTheme> = match spec.thumbnail {
        PageThumbnail::Single(thumb) => thumbnail(theme::PAGE_THUMBNAIL_SIZE, thumb),
        PageThumbnail::Mosaic(tiles) => thumbnail_mosaic(theme::PAGE_THUMBNAIL_SIZE, tiles),
    };
    dir.row(
        [
            art,
            Column::with_children([
                heading,
                text(spec.meta)
                    .size(theme::TEXT_SIZE_SM)
                    .style(fg_secondary())
                    .into(),
                dir.row(buttons).spacing(theme::SPACING_SM).into(),
            ])
            .spacing(theme::SPACING_MD)
            .align_x(align)
            .into(),
        ]
        .into_iter(),
    )
    .align_y(alignment::Vertical::Center)
    .spacing(theme::SPACING_MD)
    .padding([theme::SPACING_SM, theme::SPACING_XL])
    .into()
}

/// The whole page: the shared header plus a track list for the page's
/// `LoadState` content, with the save-as-playlist button riding along
/// ([`save_as_playlist_button`] — every page routed through here is a
/// `LoadState`-backed one, so the offer applies to all of it).
fn view_track_page<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    spec: TrackPage<'a>,
    browser_url: Option<&str>,
    loading: &'a str,
    leading_buttons: impl DoubleEndedIterator<Item = Element<'a, Message, AppTheme>>,
) -> Element<'a, Message, AppTheme> {
    let header = track_page_header(
        player,
        spec,
        browser_url,
        leading_buttons
            .into_iter()
            .chain(save_as_playlist_button(player, pane)),
    );

    let track_list = match super::shared_components::load_state_tracks(
        &player.view_data_in(pane).content,
        player.strings,
        loading,
    ) {
        Ok(tracks) => view_track_list(tracks, player, pane, 0),
        Err(el) => el,
    };

    Column::with_children([player.strings.direction.leading(header), track_list]).into()
}

pub(super) fn view_search_history(
    player: &MusicPlayer,
    pane: PaneId,
    input_rect: Rectangle,
) -> Element<'_, Message, AppTheme> {
    let dir = player.strings.direction;
    let p = &player.app_theme.palette;
    let pane_state = player.pane(pane);

    let content: Element<'_, Message, AppTheme> = if pane_state.last_filtered_history.is_empty() {
        Container::new(
            text(player.strings.no_recent_searches)
                .style(fg_secondary())
                .width(Length::Fill)
                .align_x(player.strings.direction.align()),
        )
        .padding([theme::SPACING_XS, theme::SPACING_MD])
        .into()
    } else {
        let items = pane_state
            .last_filtered_history
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let is_hovered = player.drag.hovered_search_history() == Some(i);
                let text_color = if is_hovered { p.fg } else { p.fg_muted };
                let row = Container::new(
                    dir.row(
                        [
                            Button::new(
                                player.strings.direction.leading(
                                    dir.row(
                                        [
                                            icons::icon(icons::SEARCH_ICON, theme::ICON_SIZE_SM)
                                                .style(icon_color(text_color))
                                                .into(),
                                            text(q).size(theme::TEXT_SIZE_SM).into(),
                                        ]
                                        .into_iter(),
                                    )
                                    .spacing(theme::SPACING_SM)
                                    .padding([theme::SPACING_XS, theme::SPACING_MD])
                                    .align_y(alignment::Vertical::Center),
                                ),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, _| button::Style {
                                background: None,
                                text_color,
                                ..Default::default()
                            })
                            .on_press(Message::SearchHistorySelected(pane, i))
                            .into(),
                            icon_button(
                                icons::DELETE_ICON,
                                theme::ICON_SIZE_SM,
                                icon_style_fg_secondary(),
                            )
                            .style(button_style_hist())
                            .on_press(Message::DeleteSearchHistory(pane, i))
                            .into(),
                        ]
                        .into_iter(),
                    )
                    .align_y(alignment::Vertical::Center),
                )
                .style(move |theme: &AppTheme| container::Style {
                    background: if is_hovered {
                        Some(theme.palette.bg_secondary.into())
                    } else {
                        None
                    },
                    border: iced::border::rounded(theme::RADIUS_SM),
                    ..Default::default()
                })
                .id(iced::widget::Id::from(format!("search_history:{i}")));
                MouseArea::new(row)
                    .on_enter(Message::HoverStart(HoverTarget::SearchHistory(i)))
                    .on_exit(Message::HoverEnd(HoverTarget::SearchHistory(i)))
                    .into()
            });

        let dropdown_height = player
            .bounds
            .search_history
            .get(&pane)
            .map_or(0.0, |g| g.bounds.height);

        scrollable(Column::with_children(items).padding(scroll_padding()))
            .id(search_history_list_id(pane))
            .height(dropdown_height)
            .into()
    };

    let dropdown = Container::new(content)
        .padding([theme::SPACING_SM, theme::SPACING_XS])
        .style(bg_search_hist())
        .width(input_rect.width);

    pos_absolute(
        opaque(dropdown),
        input_rect.x,
        input_rect.y + input_rect.height,
    )
    .into()
}
