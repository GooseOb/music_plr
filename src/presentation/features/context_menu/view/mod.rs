mod card;
mod context;

use std::borrow::Cow;

pub(crate) use card::view_card_menu;
pub(crate) use context::view_context_menu;
use iced::{
    alignment,
    widget::{opaque, text, Column, Container, MouseArea},
    Element, Length,
};

use crate::presentation::{
    i18n::Direction,
    icons,
    model::{
        interaction::{ContextMenuFocus, MenuAnchor},
        Message, MusicPlayer,
    },
    theme,
    theme::AppTheme,
    ui::{
        ids::{CONTEXT_MENU_PANEL_ID, CONTEXT_MENU_ROW_ID},
        overlay::pos_absolute,
        styles::{bg_popup, context_menu_item_style, icon_style_fg_muted, icon_style_fg_secondary},
    },
};

pub(super) fn menu_row_len(player: &MusicPlayer) -> Length {
    player
        .bounds
        .context_menu
        .as_ref()
        .filter(|g| g.stable)
        .map_or(Length::Shrink, |_| Length::Fill)
}

/// Width of a menu panel: measured on the first frames, then shared by the
/// panel and its submenu so rows fill it and the submenu can flip side without
/// remeasuring.
pub(super) fn menu_panel_width(player: &MusicPlayer) -> Length {
    player
        .bounds
        .context_menu
        .as_ref()
        .filter(|g| g.stable)
        .map_or(Length::Shrink, |g| Length::Fixed(g.panel.width))
}

/// One menu panel: rows in display order inside the measured popup container.
/// Untagged, so only [`main_menu_panel`] (whose rect drives the window-edge
/// flip) carries the capture id — a submenu sharing it would overwrite the main
/// panel's measured bounds.
pub(super) fn menu_panel<'a>(
    player: &MusicPlayer,
    rows: impl IntoIterator<Item = Element<'a, Message, AppTheme>>,
) -> Container<'a, Message, AppTheme> {
    Container::new(
        Column::with_children(rows)
            .spacing(theme::SPACING_XXS)
            .padding(theme::SPACING_SM),
    )
    .width(menu_panel_width(player))
    .style(bg_popup())
}

/// The menu's main panel, tagged so `CaptureContextMenu` records its rect
/// alongside the row tops.
pub(super) fn main_menu_panel<'a>(
    player: &MusicPlayer,
    rows: impl IntoIterator<Item = Element<'a, Message, AppTheme>>,
) -> Element<'a, Message, AppTheme> {
    menu_panel(player, rows).id(CONTEXT_MENU_PANEL_ID).into()
}

/// Place `panels` at the anchor's (possibly flipped) position under a
/// full-window backdrop that closes the menu on press. Shared by the track and
/// card context menus.
pub(super) fn anchored_menu<'a>(
    anchor: &MenuAnchor,
    panels: Element<'a, Message, AppTheme>,
) -> Element<'a, Message, AppTheme> {
    let (pos_x, pos_y) = anchor.position;
    let panels = MouseArea::new(panels).on_exit(Message::ContextMenuHover(None));
    let overlay = pos_absolute(opaque(panels), pos_x.max(0.0), pos_y)
        .width(Length::Fill)
        .height(Length::Fill);

    opaque(MouseArea::new(overlay).on_press(Message::CloseContextMenu))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn menu_item<'a>(
    dir: Direction,
    label: Cow<'a, str>,
    icon: &'static [u8],
    index: usize,
    focused: bool,
    chevron: bool,
    on_press: Message,
    row_len: Length,
) -> Element<'a, Message, AppTheme> {
    let children = [
        icons::icon(icon, theme::ICON_SIZE_MD)
            .style(icon_style_fg_muted())
            .into(),
        dir.leading(text(label)),
    ]
    .into_iter()
    .chain(chevron.then(|| {
        icons::icon(
            dir.mirror(icons::CHEVRON_RIGHT_ICON, icons::CHEVRON_LEFT_ICON),
            theme::ICON_SIZE_MD,
        )
        .style(icon_style_fg_secondary())
        .into()
    }));
    let item = context_menu_item(dir, children, focused);

    context_menu_button(
        item.id(CONTEXT_MENU_ROW_ID).width(row_len),
        on_press,
        ContextMenuFocus::Item(index),
    )
}

pub(super) fn context_menu_item<'a>(
    dir: Direction,
    children: impl DoubleEndedIterator<Item = Element<'a, Message, AppTheme>>,
    focused: bool,
) -> Container<'a, Message, AppTheme> {
    Container::new(
        dir.row(children)
            .spacing(theme::SPACING_SM)
            .padding([theme::SPACING_XS, theme::SPACING_SM])
            .align_y(alignment::Vertical::Center),
    )
    .style(context_menu_item_style(focused))
}

pub(super) fn context_menu_button<'a>(
    item: impl Into<Element<'a, Message, AppTheme>>,
    on_press: Message,
    target: ContextMenuFocus,
) -> Element<'a, Message, AppTheme> {
    MouseArea::new(item.into())
        .interaction(iced::mouse::Interaction::Pointer)
        .on_press(on_press)
        .on_enter(Message::ContextMenuHover(Some(target)))
        .into()
}
