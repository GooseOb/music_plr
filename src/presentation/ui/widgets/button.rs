use iced::{
    widget::{svg, text, Button, Container, Row},
    Element, Length,
};

use super::spinner::Spinner;
use crate::presentation::{
    i18n::{Direction, Strings},
    icons,
    model::Message,
    theme,
    theme::AppTheme,
    ui::styles::{
        button_style_album, button_style_danger, button_style_playbar, button_style_primary,
        button_style_scope, icon_style_fg, icon_style_playbar_button, icon_style_primary,
    },
};

pub fn scope_button(
    label: impl text::IntoFragment<'static>,
    selected: bool,
) -> Button<'static, Message, AppTheme> {
    Button::new(text(label).size(theme::TEXT_SIZE_SM))
        .padding([theme::SPACING_XS, theme::SPACING_SM])
        .style(button_style_scope(selected))
}

/// The magnifier button that runs a search: the search bar's, reused by the
/// Edit popup's manual-search step so both read as the same control.
/// `on_press` is `None` while no query can run (blank query, or one already
/// in flight), which renders it disabled.
pub fn search_button(on_press: Option<Message>) -> Button<'static, Message, AppTheme> {
    Button::new(icons::icon(icons::SEARCH_ICON, theme::ICON_SIZE_LG).style(icon_style_primary()))
        .padding(theme::SPACING_SM)
        .style(button_style_primary())
        .on_press_maybe(on_press)
}

/// Play/pause control; while a track is loading it shows a spinner instead,
/// since there is nothing to pause yet.
pub fn play_pause_button(is_playing: bool, loading: bool) -> Button<'static, Message, AppTheme> {
    let content: Element<'static, Message, AppTheme> = if loading {
        Element::new(
            Spinner::new(theme::ICON_SIZE_LG).style(|theme| super::spinner::Style {
                color: theme.palette.fg_on_accent,
            }),
        )
    } else {
        icons::icon(
            if is_playing {
                icons::PAUSE_ICON
            } else {
                icons::PLAY_ICON
            },
            theme::ICON_SIZE_LG,
        )
        .style(icon_style_primary())
        .into()
    };
    Button::new(content).style(button_style_primary())
}

pub fn toggle_bookmark_button(is_saved: bool) -> Button<'static, Message, AppTheme> {
    Button::new(
        icons::icon(icons::BOOKMARK_ICON, theme::ICON_SIZE_SM)
            .style(icon_style_playbar_button(is_saved)),
    )
    .padding(theme::SPACING_SM)
    .style(button_style_scope(is_saved))
}

/// The header button that opens a page in the desktop's browser. Shared by
/// every page that has one (artist headers, album/playlist pages).
pub fn open_in_browser_button(
    tr: &'static Strings,
    url: &str,
) -> Element<'static, Message, AppTheme> {
    text_button(tr.ctx_open_in_browser)
        .on_press(Message::OpenInBrowser(url.to_string()))
        .into()
}

pub fn dialog_button(
    label: impl text::IntoFragment<'static>,
) -> Button<'static, Message, AppTheme> {
    Button::new(Container::new(text(label)).center_x(Length::Fill)).padding(theme::SPACING_SM)
}

pub fn dialog_button_row(
    dir: Direction,
    buttons: impl DoubleEndedIterator<Item = Element<'static, Message, AppTheme>>,
) -> Row<'static, Message, AppTheme> {
    dir.row(buttons)
        .spacing(theme::SPACING_SM)
        .align_y(iced::alignment::Vertical::Center)
}

pub fn text_button(label: impl text::IntoFragment<'static>) -> Button<'static, Message, AppTheme> {
    Button::new(text(label)).padding([theme::SPACING_XS, theme::SPACING_MD])
}

pub fn icon_button(
    icon_data: &'static [u8],
    size: f32,
    style: impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static,
) -> Button<'static, Message, AppTheme> {
    Button::new(icons::icon(icon_data, size).style(style)).padding(theme::SPACING_2XS)
}

pub fn icon_button_delete() -> Button<'static, Message, AppTheme> {
    icon_button(icons::DELETE_ICON, theme::ICON_SIZE_MD, icon_style_fg())
        .style(button_style_danger())
}

pub fn link_button<'a>(
    content: impl Into<Element<'a, Message, AppTheme>>,
) -> Button<'a, Message, AppTheme> {
    Button::new(content).padding(0).style(button_style_album())
}

pub fn playbar_toggle_button_unsized(
    icon_data: &'static [u8],
    active: bool,
) -> Button<'static, Message, AppTheme> {
    icon_button(
        icon_data,
        theme::ICON_SIZE_MD,
        icon_style_playbar_button(active),
    )
    .style(button_style_playbar(active))
}

pub fn playbar_toggle_button(
    icon_data: &'static [u8],
    active: bool,
) -> Button<'static, Message, AppTheme> {
    playbar_toggle_button_unsized(icon_data, active)
        .width(theme::QUEUE_BTN_WIDTH)
        .height(theme::QUEUE_BTN_WIDTH)
}
