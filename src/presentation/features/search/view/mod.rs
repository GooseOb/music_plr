mod browse;
mod results;

pub(crate) use browse::{view_browse, view_radio};
use iced::{
    alignment,
    widget::{
        button, container, opaque, scrollable, text, text_input, Button, Column, Container,
        MouseArea,
    },
    Element, Length, Rectangle,
};

use self::results::{view_search_card_tab, view_search_track_tab};
use crate::{
    infrastructure::{providers, support::load_state::LoadState},
    presentation::{
        icons,
        model::{
            interaction::HoverTarget, pane::PaneId, view_data::SearchData, Message, MusicPlayer,
        },
        theme,
        theme::AppTheme,
        ui::{
            ids::{search_history_list_id, search_input_id},
            overlay::pos_absolute,
            styles::{
                bg_search_hist, bg_secondary, button_style_hist, fg_secondary, icon_color,
                icon_style_fg_secondary, scroll_padding,
            },
            widgets::{
                empty_state, icon_button, loading_state, scope_tab_row_h_scroll, search_button,
                selectable_input,
            },
        },
    },
};

fn scope_label(scope: crate::domain::catalog::SearchScope, player: &MusicPlayer) -> &'static str {
    let tr = player.strings;
    match scope {
        crate::domain::catalog::SearchScope::Songs => tr.scope_songs,
        crate::domain::catalog::SearchScope::Videos => tr.scope_videos,
        crate::domain::catalog::SearchScope::Artists => tr.scope_artists,
        crate::domain::catalog::SearchScope::Albums => tr.scope_albums,
        crate::domain::catalog::SearchScope::Playlists => tr.scope_playlists,
    }
}

pub(crate) fn view_search_bar(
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
        .align_x(dir.align())
        .padding([theme::SPACING_SM, theme::SPACING_MD])
        .id(search_input_id(pane))
        .width(Length::Fill),
    ))
    .on_release(Message::SearchInputClicked(pane))
    .into();

    let search_btn = search_button(
        providers::capabilities(pane_state.search_provider)
            .search
            .then_some(Message::SearchExecute(pane)),
    )
    .into();

    let controls = dir
        .row([input, search_btn].into_iter())
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center);

    let provider_row = scope_tab_row_h_scroll(
        providers::searchable()
            .iter()
            .filter(|p| providers::capabilities(**p).search)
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

pub(crate) fn view_search<'a>(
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
pub(crate) fn view_search_history(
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
