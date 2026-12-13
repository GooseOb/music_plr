mod rails;

use std::borrow::Cow;

use iced::{
    alignment,
    widget::{text, Button, Container, Space},
    Element, Length,
};

use self::rails::{
    continue_strip, downloads_rail, library_rail, playlists_rail, recent_rail,
    server_playlists_rail,
};
use crate::{
    domain::catalog::{CardData, HomeSection, HomeSectionData, ProviderId},
    infrastructure::support::load_state::LoadState,
    presentation::{
        home_titles, icons,
        model::{
            home::{HomeRailId, HomeTrackSource},
            pane::PaneId,
            view_data::CardMenuTarget,
            Message, MusicPlayer, ViewKind,
        },
        theme,
        theme::AppTheme,
        ui::{
            card_scrollable,
            scroll::RailKey,
            styles::icon_style_fg_secondary,
            widgets::{art_card, card_rail, click_card, section_label, thumbnail, CARD_IMAGE_SIZE},
        },
    },
};

const CONTINUE_IMAGE_SIZE: f32 = 56.0;
const QUICK_PICK_ROWS: usize = 8;

pub(crate) fn view_home(player: &MusicPlayer, pane: PaneId) -> Element<'_, Message, AppTheme> {
    let dir = player.strings.direction;
    let view = player.view_data_in(pane);
    let ViewKind::Home(home) = &view.kind else {
        return text(player.strings.nothing_here).into();
    };

    let quick_tracks = match &view.content {
        LoadState::Ready(tracks) if !tracks.is_empty() => Some(tracks.as_slice()),
        _ => None,
    };
    let quick_title = quick_tracks.map(|_| {
        let label = match home.quick_picks_provider {
            Some(provider) => Cow::Owned(home_titles::titled(
                player.strings,
                player.strings.quick_picks,
                provider,
            )),
            None => Cow::Borrowed(player.strings.quick_picks),
        };
        section_title(dir, label)
    });
    // Bounded so the page scrolls around it instead of the list trapping the
    // wheel for its whole height; longer lists scroll inside their own
    // viewport.
    let quick_list = quick_tracks.map(|tracks| {
        let rows = tracks.len().min(QUICK_PICK_ROWS);
        Container::new(crate::presentation::ui::widgets::view_track_list(
            tracks, player, pane, 0,
        ))
        .height(Length::Fixed(theme::ROW_HEIGHT * rows as f32))
        .into()
    });
    let loading =
        (quick_tracks.is_none() && matches!(view.content, LoadState::Loading) && home.is_loading())
            .then(|| crate::presentation::ui::widgets::loading_state(player.strings.loading));

    let mut block: Option<ProviderId> = None;
    let sections = home.sections.iter().flat_map(|section| {
        let provider = section.key.provider;
        let new_block = block != Some(provider);
        block = Some(provider);
        new_block
            .then(|| provider_header(player, provider))
            .into_iter()
            .chain(
                new_block
                    .then(|| server_playlists_rail(player, pane, provider))
                    .flatten(),
            )
            .chain([section_rail(player, pane, section)])
    });

    let children = std::iter::once(header(player, pane))
        .chain(continue_strip(player))
        .chain(recent_rail(player, pane))
        .chain(playlists_rail(player, pane))
        .chain(library_rail(player, pane))
        .chain(downloads_rail(player, pane))
        .chain(quick_title)
        .chain(quick_list)
        .chain(loading)
        .chain(sections);

    card_scrollable(
        pane,
        iced::widget::Column::with_children(children)
            .spacing(theme::SPACING_SM)
            .padding(iced::Padding {
                bottom: theme::SPACING_LG,
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn header(player: &MusicPlayer, pane: PaneId) -> Element<'_, Message, AppTheme> {
    let dir = player.strings.direction;
    let refresh = Button::new(
        icons::icon(icons::REFRESH_ICON, theme::ICON_SIZE_MD).style(icon_style_fg_secondary()),
    )
    .padding(theme::SPACING_2XS)
    .on_press(Message::HomeRefresh(pane));

    dir.row(
        [
            text(player.strings.home).size(theme::TEXT_SIZE_XL).into(),
            Space::new().width(Length::Fill).into(),
            refresh.into(),
        ]
        .into_iter(),
    )
    .align_y(alignment::Vertical::Center)
    .padding([theme::SPACING_MD, theme::SPACING_XL])
    .into()
}

fn provider_header(player: &MusicPlayer, provider: ProviderId) -> Element<'_, Message, AppTheme> {
    Container::new(section_label(
        player.strings.direction,
        player.strings.provider(provider),
    ))
    .width(Length::Fill)
    .padding([theme::SPACING_MD, theme::SPACING_XL])
    .into()
}

pub(super) fn section_title<'a>(
    dir: crate::presentation::i18n::Direction,
    label: impl text::IntoFragment<'a>,
) -> Element<'a, Message, AppTheme> {
    Container::new(
        dir.row(
            [text(label)
                .size(theme::TEXT_SIZE_LG)
                .width(Length::Fill)
                .into()]
            .into_iter(),
        )
        .padding([theme::SPACING_SM, theme::SPACING_XL]),
    )
    .width(Length::Fill)
    .into()
}

/// Shared shell for a horizontal rail: title above the shared card shelf,
/// which carries the rail's stable identity so its offset stays put across
/// refreshes and a card's right-click lands where the cursor is.
pub(super) fn rail<'a>(
    pane: PaneId,
    rail: HomeRailId,
    title: Element<'a, Message, AppTheme>,
    cards: impl IntoIterator<Item = Element<'a, Message, AppTheme>>,
) -> Element<'a, Message, AppTheme> {
    iced::widget::Column::with_children([title, card_rail(pane, RailKey::Home(rail), cards)])
        .width(Length::Fill)
        .into()
}

pub(super) fn track_tile<'a>(
    player: &'a MusicPlayer,
    track: &'a crate::domain::library::Track,
    message: Message,
) -> Element<'a, Message, AppTheme> {
    let image = thumbnail(
        CARD_IMAGE_SIZE,
        player.thumbnail_index.get(track.source, track.primary_id()),
    );
    click_card(image, &track.title, &track.artist_text(), message)
}

fn section_rail<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    section: &'a HomeSection,
) -> Element<'a, Message, AppTheme> {
    let rail_id = HomeRailId::Section(section.key);
    let cards: Vec<Element<'a, Message, AppTheme>> = match section.data.as_ref() {
        HomeSectionData::Tracks(tracks) => tracks
            .iter()
            .enumerate()
            .map(|(track_index, track)| {
                track_tile(
                    player,
                    track,
                    Message::PlayHomeTrack {
                        pane,
                        source: HomeTrackSource::Section(section.key),
                        index: track_index,
                    },
                )
            })
            .collect(),
        HomeSectionData::Cards(cards) => cards
            .iter()
            .map(|card| card_rail_tile(player, pane, rail_id, card))
            .collect(),
    };
    rail(
        pane,
        rail_id,
        section_title(
            player.strings.direction,
            home_titles::display_title(section, player.strings),
        ),
        cards,
    )
}

pub(super) fn card_rail_tile<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    rail: HomeRailId,
    card: &'a CardData,
) -> Element<'a, Message, AppTheme> {
    art_card(
        player,
        pane,
        CardMenuTarget::new(card.card.clone()),
        &card.card.title,
        &card.subtitle,
        RailKey::Home(rail),
    )
}
