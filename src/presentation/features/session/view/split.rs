use iced::{
    alignment,
    widget::{text, Button, Column, Container, MouseArea, Space, Stack},
    Element, Length,
};

use super::content::view_main_content;
use crate::presentation::{
    icons,
    model::{pane::PaneId, Message, MusicPlayer, ViewKind},
    theme,
    theme::{AppTheme, Palette},
    ui::styles::{button_style_nav, fg_secondary, icon_color},
};

pub(crate) fn view_split_tree<'a>(
    player: &'a MusicPlayer,
    node: &'a crate::presentation::model::pane::SplitNode,
) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    match node {
        crate::presentation::model::pane::SplitNode::Leaf(pane) => view_pane(player, *pane),
        crate::presentation::model::pane::SplitNode::Row { first, second } => dir
            .row(
                [
                    Container::new(view_split_tree(player, first))
                        .width(Length::FillPortion(1))
                        .height(Length::Fill)
                        .into(),
                    Container::new(view_split_tree(player, second))
                        .width(Length::FillPortion(1))
                        .height(Length::Fill)
                        .into(),
                ]
                .into_iter(),
            )
            .height(Length::Fill)
            .into(),
        crate::presentation::model::pane::SplitNode::Column { first, second } => {
            Column::with_children([
                Container::new(view_split_tree(player, first))
                    .height(Length::FillPortion(1))
                    .width(Length::Fill)
                    .into(),
                Container::new(view_split_tree(player, second))
                    .height(Length::FillPortion(1))
                    .width(Length::Fill)
                    .into(),
            ])
            .width(Length::Fill)
            .into()
        }
    }
}

fn view_pane(player: &MusicPlayer, pane: PaneId) -> Element<'_, Message, AppTheme> {
    let multi = player.session.root.leaf_count() > 1;
    let focused = multi && player.session.focused == pane;
    let body = Column::with_children(
        multi
            .then(|| view_pane_header(player, pane))
            .into_iter()
            .chain([view_main_content(player, pane)]),
    );
    let mut content = MouseArea::new(body);
    if player.session.focused != pane {
        content = content.on_press(Message::FocusPane(pane));
        if !player.drag.is_hover_controlled {
            content = content.on_enter(Message::FocusPane(pane));
        }
    }
    // The Stack and its overlay are always rendered (even unfocused and
    // single-pane) so the widget tree keeps a stable shape across focus
    // changes — iced reconciles widget state positionally by type, and
    // adding/removing the wrapper would discard the scrollables' scroll
    // offsets. Only the ring's width toggles. The overlay is a plain
    // container, so it never intercepts mouse events meant for the content
    // beneath, and a zero-width border draws nothing.
    let ring_width = if focused { 2.0 } else { 0.0 };
    Stack::with_children([
        content.into(),
        Container::new(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |theme: &AppTheme| iced::widget::container::Style {
                border: iced::Border {
                    width: ring_width,
                    color: theme.palette.accent,
                    radius: 0.into(),
                },
                ..Default::default()
            })
            .into(),
    ])
    .into()
}

fn view_pane_header(player: &MusicPlayer, pane: PaneId) -> Element<'_, Message, AppTheme> {
    let can_back = player.can_navigate_back(pane);
    let can_forward = player.can_navigate_forward(pane);
    let p = player.app_theme.palette;
    let dir = player.strings.direction;
    let (back_icon, forward_icon) = dir.mirrored_pair(icons::BACK_ICON, icons::FORWARD_ICON);
    let buttons = [
        header_button(&p, can_back, back_icon, Message::NavigateBack(pane)).into(),
        header_button(
            &p,
            can_forward,
            forward_icon,
            Message::NavigateForward(pane),
        )
        .into(),
        text(pane_title(player, pane))
            .size(theme::TEXT_SIZE_SM)
            .style(fg_secondary())
            .width(Length::Fill)
            .align_x(dir.align())
            .into(),
        header_button(&p, true, icons::CLOSE_ICON, Message::ClosePane(pane)).into(),
    ];
    dir.row(buttons.into_iter())
        .spacing(theme::SPACING_XS)
        .align_y(alignment::Vertical::Center)
        .padding([theme::SPACING_XS, theme::SPACING_SM])
        .into()
}

fn header_button(
    p: &Palette,
    can: bool,
    icon_data: &'static [u8],
    on_press: Message,
) -> Button<'static, Message, AppTheme> {
    Button::new(
        icons::icon(icon_data, theme::ICON_SIZE_SM).style(icon_color(if can {
            p.fg
        } else {
            p.fg_muted
        })),
    )
    .padding(theme::SPACING_XS)
    .style(button_style_nav(can))
    .on_press_maybe(can.then_some(on_press))
}

fn pane_title(player: &MusicPlayer, pane: PaneId) -> &str {
    match &player.view_data_in(pane).kind {
        ViewKind::Home(_) => player.strings.home,
        ViewKind::Search(s) if s.query.is_empty() => player.strings.search,
        ViewKind::Search(s) => &s.query,
        ViewKind::SongRadio(data) | ViewKind::ArtistRadio(data) => &data.title,
        ViewKind::Artist(entry) => &entry.name,
        ViewKind::Album(r) => &r.name,
        ViewKind::PlaylistView(r) => &r.name,
        ViewKind::Playlist(entry) => &entry.name,
        ViewKind::Downloads => player.strings.downloads,
        ViewKind::Trashbin => player.strings.trashbin,
        ViewKind::Settings => player.strings.settings,
        ViewKind::Stats(_) => player.strings.stats,
        ViewKind::Lyrics(_) => player.strings.lyrics,
    }
}
