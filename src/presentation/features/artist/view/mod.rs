mod sections;

use iced::{
    alignment,
    widget::{text, Column, Container},
    Element, Length,
};

use self::sections::{section_body, section_header};
use crate::{
    domain::catalog::ProviderId,
    infrastructure::{providers, providers::ArtistSectionKind},
    presentation::{
        model::{pane::PaneId, Message, MusicPlayer, ViewKind},
        theme::{self, AppTheme},
        ui::{
            card_scrollable,
            styles::fg_secondary,
            widgets::{
                empty_state, open_in_browser_button, scope_tab_row, thumbnail,
                toggle_bookmark_button,
            },
        },
    },
};

/// How many popular rows fit before the list scrolls inside its own viewport.
const POPULAR_TRACK_ROWS: usize = 8;

pub(super) fn section_kind_label(
    kind: ArtistSectionKind,
    tr: &crate::presentation::i18n::Strings,
) -> &str {
    match kind {
        ArtistSectionKind::Popular => tr.most_popular_songs,
        ArtistSectionKind::Albums => tr.albums,
        ArtistSectionKind::Playlists => tr.playlists,
        ArtistSectionKind::Related => tr.fans_also_like,
    }
}

pub(crate) fn view_artist(player: &MusicPlayer, pane: PaneId) -> Element<'_, Message, AppTheme> {
    let ViewKind::Artist(entry) = &player.view_data_in(pane).kind else {
        return empty_state(player.strings.not_an_artist_page);
    };
    let children = std::iter::once(header(
        player,
        pane,
        &entry.id,
        &entry.name,
        entry.page.header.as_ref(),
        entry.page.header_provider,
    ))
    .chain(
        [
            ArtistSectionKind::Popular,
            ArtistSectionKind::Albums,
            ArtistSectionKind::Playlists,
            ArtistSectionKind::Related,
        ]
        .into_iter()
        .flat_map(|kind| {
            let section = entry.page.section(kind);
            [
                section_header(pane, kind, section.provider, entry.source, player.strings),
                section_body(player, pane, section, kind),
            ]
        }),
    );

    card_scrollable(
        pane,
        Column::with_children(children)
            .spacing(theme::SPACING_2XS)
            .padding(iced::Padding {
                bottom: theme::SPACING_LG,
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Thumbnail cache key for the artist header image, namespaced by the
/// provider supplying it so switching providers swaps the picture. The `large`
/// marker keeps the full-size header art from being served by an older
/// small-thumbnail cache entry.
pub(crate) fn header_thumb_key(id: &str) -> String {
    format!("artist-header:large:{id}")
}

/// Provider picker for the header block (thumbnail / description source).
fn header_provider_picker(
    pane: PaneId,
    selected: Option<ProviderId>,
    tr: &'static crate::presentation::i18n::Strings,
) -> Element<'static, Message, AppTheme> {
    tr.direction
        .row(
            [
                text(tr.provided_by)
                    .size(theme::TEXT_SIZE_XS)
                    .style(fg_secondary())
                    .into(),
                scope_tab_row(
                    tr.direction,
                    providers::header_providers().iter().map(|&p| {
                        (
                            tr.provider(p),
                            selected == Some(p),
                            Message::ArtistHeaderProviderChanged(pane, p),
                        )
                    }),
                ),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_XS)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// Header block: picture, artist name and the "label: value" stat pairs of
/// whichever provider's header arrived first.
fn header<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    id: &str,
    name: &'a str,
    header: Option<&'a crate::infrastructure::providers::ArtistHeader>,
    header_provider: Option<ProviderId>,
) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let thumb = player
        .thumbnail_index
        .get(header_provider.unwrap_or_default(), &header_thumb_key(id));
    let image = thumbnail(theme::PAGE_THUMBNAIL_SIZE, thumb);

    let stats_line = header
        .as_ref()
        .map(|h| {
            h.stats
                .iter()
                .map(|(label, value)| format!("{label}: {value}"))
                .collect::<Vec<_>>()
                .join("  \u{00b7}  ")
        })
        .unwrap_or_default();

    let info = [
        text(name).size(theme::TEXT_SIZE_XL).into(),
        text(stats_line)
            .size(theme::TEXT_SIZE_SM)
            .style(fg_secondary())
            .into(),
    ]
    .into_iter()
    .chain(
        header
            .as_ref()
            .map(|h| h.description.as_str())
            .filter(|d| !d.is_empty())
            .map(|description| {
                text(description)
                    .size(theme::TEXT_SIZE_XS)
                    .style(fg_secondary())
                    .into()
            }),
    );

    let actions = std::iter::once(header_provider_picker(
        pane,
        header_provider,
        player.strings,
    ))
    .chain(player.current_library_item(pane).map(|item| {
        let saved = player.library.contains(item.kind, item.provider, &item.id);
        // The artist's public page, when the provider advertised one.
        let browser_url = item.web_url().map(str::to_string);
        let buttons = [toggle_bookmark_button(saved)
            .on_press(Message::ToggleLibrarySave(item))
            .into()]
        .into_iter()
        .chain(browser_url.map(|url| open_in_browser_button(player.strings, &url)));
        Container::new(dir.row(buttons).spacing(theme::SPACING_XS))
            .align_y(alignment::Vertical::Bottom)
            .height(Length::Fill)
            .into()
    }));

    let dir = player.strings.direction;
    dir.row(
        [
            image,
            dir.column(info)
                .spacing(theme::SPACING_2XS)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            Column::with_children(actions)
                .align_x(player.strings.direction.end_align())
                .into(),
        ]
        .into_iter(),
    )
    .spacing(theme::SPACING_LG)
    .padding([theme::SPACING_MD, theme::SPACING_XL])
    .into()
}
