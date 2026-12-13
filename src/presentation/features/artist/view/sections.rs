use iced::{
    alignment,
    widget::{text, Button, Column, Container},
    Element, Length,
};

use super::{section_kind_label, POPULAR_TRACK_ROWS};
use crate::{
    domain::catalog::ProviderId,
    infrastructure::{
        providers::{ArtistSection, ArtistSectionKind, SectionContent},
        support::load_state::LoadState,
    },
    presentation::{
        model::{pane::PaneId, view_data::CardMenuTarget, Message, MusicPlayer},
        theme::{self, AppTheme},
        ui::{
            scroll::RailKey,
            styles::{fg_accent, fg_secondary},
            widgets::{
                art_card, card_rail, empty_state, loading_state, scope_tab_row, view_track_list,
            },
        },
    },
};

pub(super) fn section_header(
    pane: PaneId,
    kind: ArtistSectionKind,
    selected: Option<ProviderId>,
    source: ProviderId,
    tr: &'static crate::presentation::i18n::Strings,
) -> Element<'static, Message, AppTheme> {
    let picker = scope_tab_row(
        tr.direction,
        kind.providers(source).iter().map(|&provider| {
            (
                tr.provider(provider),
                selected == Some(provider),
                Message::ArtistSectionProviderChanged(pane, kind, provider),
            )
        }),
    );
    Container::new(
        tr.direction
            .row(
                [
                    text(section_kind_label(kind, tr))
                        .style(fg_accent())
                        .size(theme::TEXT_SIZE_LG)
                        .width(Length::Fill)
                        .into(),
                    text(tr.provided_by)
                        .size(theme::TEXT_SIZE_SM)
                        .style(fg_secondary())
                        .into(),
                    picker,
                ]
                .into_iter(),
            )
            .align_y(alignment::Vertical::Center)
            .spacing(theme::SPACING_MD)
            .padding([theme::SPACING_SM, theme::SPACING_XL]),
    )
    .into()
}

/// Render one card section's contents into card widgets. Each card carries the
/// exact view its click opens, which is also what its right-click menu acts on.
fn cards<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    content: &'a SectionContent,
    row: ArtistSectionKind,
) -> Vec<Element<'a, Message, AppTheme>> {
    match content {
        SectionContent::Albums(v) => v
            .iter()
            .map(|c| {
                let subtitle: std::borrow::Cow<'_, str> =
                    crate::presentation::ui::widgets::browse_meta(&c.badge, &c.date);
                art_card(
                    player,
                    pane,
                    CardMenuTarget::album(c.card.clone(), &c.badge, &c.date),
                    &c.card.title,
                    &subtitle,
                    RailKey::Artist(row),
                )
            })
            .collect(),
        SectionContent::Playlists(v) => v
            .iter()
            .map(|c| {
                art_card(
                    player,
                    pane,
                    CardMenuTarget::new(c.card.clone()),
                    &c.card.title,
                    "",
                    RailKey::Artist(row),
                )
            })
            .collect(),
        SectionContent::Related(v) => v
            .iter()
            .map(|r| {
                art_card(
                    player,
                    pane,
                    CardMenuTarget::new(r.card.clone()),
                    &r.card.title,
                    &r.stat,
                    RailKey::Artist(row),
                )
            })
            .collect(),
        SectionContent::Tracks(_) | SectionContent::Header(_) => Vec::new(),
    }
}

fn failed_state<'a>(
    pane: PaneId,
    provider: Option<ProviderId>,
    kind: ArtistSectionKind,
    e: &str,
    tr: &'a crate::presentation::i18n::Strings,
) -> Element<'a, Message, AppTheme> {
    Container::new(
        Column::with_children([
            text((tr.couldnt_load)(e)).into(),
            Button::new(tr.retry)
                .padding([theme::SPACING_2XS, theme::SPACING_SM])
                .on_press_maybe(
                    provider.map(|p| Message::ArtistSectionProviderChanged(pane, kind, p)),
                )
                .into(),
        ])
        .align_x(alignment::Horizontal::Center)
        .spacing(theme::SPACING_SM),
    )
    .center(Length::Fill)
    .into()
}

pub(super) fn section_body<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    section: &'a ArtistSection,
    kind: ArtistSectionKind,
) -> Element<'a, Message, AppTheme> {
    let view_data = player.view_data_in(pane);

    if kind == ArtistSectionKind::Popular {
        // Popular tracks live in the view's track list so all the usual
        // interactions (play, context menu, drag) work on them.
        return match &view_data.content {
            LoadState::Ready(tracks) => {
                if tracks.is_empty() {
                    empty_state(player.strings.nothing_here)
                } else {
                    // Bounded like Home's quick picks, so a long popular list
                    // scrolls inside its own viewport instead of stretching
                    // the page.
                    let rows = tracks.len().min(POPULAR_TRACK_ROWS);
                    Container::new(view_track_list(tracks.as_slice(), player, pane, 0))
                        .height(Length::Fixed(theme::ROW_HEIGHT * rows as f32))
                        .into()
                }
            }
            LoadState::Failed(e) => {
                return failed_state(pane, section.provider, kind, e, player.strings);
            }
            LoadState::Loading => {
                return loading_state(player.strings.loading);
            }
        };
    }

    // Failed sections offer an in-place retry (re-requesting the provider).
    let content = match &section.state {
        LoadState::Ready(content) => content,
        LoadState::Failed(e) => {
            return failed_state(pane, section.provider, kind, e, player.strings);
        }
        LoadState::Loading => {
            return loading_state(player.strings.loading);
        }
    };
    h_scroll_cards(
        cards(player, pane, content, kind),
        player.strings,
        pane,
        kind,
    )
}

/// A horizontal row of square art cards, or the section's empty state.
fn h_scroll_cards<'a, I>(
    cards: I,
    tr: &'a crate::presentation::i18n::Strings,
    pane: PaneId,
    section: ArtistSectionKind,
) -> Element<'a, Message, AppTheme>
where
    I: IntoIterator<Item = Element<'a, Message, AppTheme>>,
{
    let mut cards = cards.into_iter().peekable();
    if cards.peek().is_none() {
        return empty_state(tr.nothing_here);
    }
    card_rail(pane, RailKey::Artist(section), cards)
}
