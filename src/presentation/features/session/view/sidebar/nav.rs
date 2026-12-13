use iced::{
    alignment,
    widget::{text, Button, Container},
    Element, Length,
};

use crate::presentation::{
    icons,
    model::{Message, MusicPlayer, ViewData, ViewKind},
    theme,
    theme::AppTheme,
    ui::styles::{button_style_nav, button_style_panel_item, icon_color, icon_style_tab},
};

pub(super) fn sidebar_button<'a>(
    content: impl Into<Element<'a, Message, AppTheme>>,
) -> Button<'a, Message, AppTheme> {
    Button::new(content)
        .width(Length::Fill)
        .padding([theme::SPACING_SM, theme::SPACING_MD])
}

pub(super) fn nav_icon_button(
    can: bool,
    icon: &'static [u8],
    p: &crate::presentation::theme::Palette,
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

pub(super) fn sidebar_nav_item<'a>(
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
