use iced::{
    widget::{scrollable, text, Column, Container, MouseArea, Row},
    Element,
};

use super::{right_click::RightClickArea, thumbnail::thumbnail};
use crate::presentation::{
    model::{
        interaction::{CardTarget, HoverTarget, Pressed, PressedDrag},
        pane::PaneId,
        view_data::CardMenuTarget,
        Message, MusicPlayer,
    },
    theme,
    theme::AppTheme,
    ui::{
        ids::card_row_id,
        scroll::{scrolled, RailKey, ScrollTarget},
        styles::fg_secondary,
    },
};

/// Width of one square art card and of its picture, shared by every card shelf
/// (an artist page's sections, the Home feed's rails).
pub const CARD_WIDTH: f32 = 140.0;
pub const CARD_IMAGE_SIZE: f32 = 120.0;

/// A horizontal shelf of cards: the row in a sideways scrollable that reports
/// its own offset, so a card's right-click can be mapped back to window
/// coordinates. Callers decide what an empty rail draws.
pub fn card_rail<'a, I>(pane: PaneId, rail: RailKey, cards: I) -> Element<'a, Message, AppTheme>
where
    I: IntoIterator<Item = Element<'a, Message, AppTheme>>,
{
    scrollable(
        Row::with_children(cards)
            .spacing(theme::SPACING_MD)
            .padding([theme::SPACING_SM, theme::SPACING_XL]),
    )
    .id(card_row_id(pane, rail))
    .direction(scrollable::Direction::Horizontal(
        scrollable::Scrollbar::new(),
    ))
    .on_scroll(move |vp| scrolled(ScrollTarget::CardRow(pane, rail), vp.absolute_offset()))
    .into()
}

/// The body every tile shares: the picture with its title underneath and an
/// optional subtitle. Both [`art_card`] and [`click_card`] draw it, so the two
/// kinds of tile cannot drift apart.
fn card_body<'a>(
    image: Element<'a, Message, AppTheme>,
    title: &'a str,
    subtitle: &str,
    title_style: impl Fn(&AppTheme) -> iced::widget::text::Style + 'a,
) -> Container<'a, Message, AppTheme> {
    let trimmed_subtitle = subtitle.trim();
    let body = [
        image,
        text(title)
            .size(theme::TEXT_SIZE_SM)
            .width(CARD_WIDTH)
            .wrapping(text::Wrapping::Word)
            .style(title_style)
            .into(),
    ]
    .into_iter()
    .chain((!trimmed_subtitle.is_empty()).then(|| {
        text(trimmed_subtitle.to_string())
            .size(theme::TEXT_SIZE_XS)
            .style(fg_secondary())
            .into()
    }));
    Container::new(Column::with_children(body).spacing(theme::SPACING_2XS))
        .padding(theme::SPACING_2XS)
        .width(CARD_WIDTH)
}

/// One square art card on a shelf: picture with title and subtitle underneath.
/// It is a full drag-and-drop citizen — a press starts a card drag (onto a
/// playlist, the library or the queue), a plain click opens `target` and a
/// right-click opens the card menu — and hovering recolours its title.
pub fn art_card<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    target: CardMenuTarget,
    title: &'a str,
    subtitle: &str,
    rail: RailKey,
) -> Element<'a, Message, AppTheme> {
    let card = target.card_ref();
    let card_handle = target.card.clone();
    let is_hovered = player.drag.is_hovered_card(&target.card);
    let is_dragging_this = matches!(
        player.drag.pressed,
        Some(PressedDrag {
            what: Pressed::Card(ref c, _),
            ..
        }) if c == &target.card
    );
    let hot = is_hovered || is_dragging_this;
    let thumb_path = player.thumbnail_index.get(card.provider, card.id);
    let image = Container::new(thumbnail(CARD_IMAGE_SIZE, thumb_path)).height(CARD_IMAGE_SIZE);
    let body = card_body(image.into(), title, subtitle, move |t: &AppTheme| {
        iced::widget::text::Style {
            color: Some(if hot {
                t.palette.fg
            } else {
                t.palette.fg_secondary
            }),
        }
    });
    let area = MouseArea::new(body)
        .interaction(player.drag.clickable_cursor_interaction())
        .on_press(Message::DragPress(Pressed::Card(
            card_handle.clone(),
            Some(pane),
        )))
        .on_enter(Message::HoverStart(HoverTarget::Card(card_handle.clone())))
        .on_exit(Message::HoverEnd(HoverTarget::Card(card_handle)));
    RightClickArea::new(
        area,
        CardTarget {
            host: ScrollTarget::Cards(pane),
            pane,
            target,
            rail: Some(rail),
        },
        CardTarget::into_message,
    )
    .into()
}

/// A tile that only carries a click: the same shape as [`art_card`] for things
/// with no card identity of their own (a track, a local playlist), so it has
/// neither a drag nor a menu.
pub fn click_card<'a>(
    image: Element<'a, Message, AppTheme>,
    title: &'a str,
    subtitle: &str,
    message: Message,
) -> Element<'a, Message, AppTheme> {
    MouseArea::new(card_body(image, title, subtitle, |_| {
        iced::widget::text::Style::default()
    }))
    .on_press(message)
    .interaction(iced::mouse::Interaction::Pointer)
    .into()
}
