use iced::{
    widget::{text, Button, Column, Container, MouseArea},
    Element, Length,
};

use crate::{
    domain::{catalog::CardData, library::Track},
    infrastructure::{data::library::Card, providers::SearchTab},
    presentation::{
        model::{
            interaction::{CardTarget, HoverTarget, Pressed, PressedDrag},
            pane::PaneId,
            view_data::SearchData,
            Message, MusicPlayer,
        },
        theme,
        theme::AppTheme,
        ui::{
            card_scrollable,
            scroll::ScrollTarget,
            styles::fg_secondary,
            widgets::{
                empty_state, inner_row_layout, leading_number, thumbnail, toggle_bookmark_button,
                track_row, view_track_list, RightClickArea,
            },
        },
    },
};

pub(super) fn view_search_track_tab<'a>(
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
pub(super) fn view_search_card_tab<'a>(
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

    card_scrollable(pane, Column::with_children(children)).into()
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
    let main = RightClickArea::new(
        main,
        CardTarget {
            host: ScrollTarget::Cards(pane),
            pane,
            // The menu's "Open" lands on exactly what a click opens.
            target: crate::presentation::model::view_data::CardMenuTarget::new(item.clone()),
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
