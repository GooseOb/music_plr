use iced::{
    alignment,
    widget::{container, scrollable, text, Column, Container, Id, Row},
    Color, Element, Length,
};

use super::button::{link_button, scope_button};
use crate::{
    domain::library::Track,
    presentation::{
        i18n::Direction,
        model::{pane::PaneId, Message},
        theme,
        theme::AppTheme,
        ui::styles::{fg_accent, fg_secondary},
    },
};

/// A section heading, shared by the settings groups and the Home feed's
/// provider blocks: accent-colored and one step above body text, aligned to the
/// reading start so a right-to-left locale puts it on the right.
pub fn section_label<'a>(
    dir: Direction,
    label: impl text::IntoFragment<'a>,
) -> Element<'a, Message, AppTheme> {
    dir.leading(text(label).size(theme::TEXT_SIZE_LG).style(fg_accent()))
}

pub fn inner_row_layout<'a>(
    dir: Direction,
    leading: Element<'a, Message, AppTheme>,
    thumbnail: Element<'a, Message, AppTheme>,
    title: &'a str,
    subtitle: Option<Element<'a, Message, AppTheme>>,
    trailing: Element<'a, Message, AppTheme>,
) -> Row<'a, Message, AppTheme> {
    let align = dir.align();
    dir.row(
        [
            leading,
            thumbnail,
            Column::with_children(
                std::iter::once(
                    text(title)
                        .size(theme::TEXT_SIZE_MD)
                        .width(Length::Fill)
                        .align_x(align)
                        .into(),
                )
                .chain(subtitle),
            )
            .spacing(theme::SPACING_2XS)
            .align_x(align)
            .into(),
            trailing,
        ]
        .into_iter(),
    )
    .spacing(theme::SPACING_SM)
    .align_y(alignment::Vertical::Center)
    .padding([theme::SPACING_XS, theme::SPACING_SM])
}

/// Wraps row content in a container with an optional fixed height and
/// background color. `id` (when `Some`) tags the container so the bounds
/// `Operation` can capture its measured geometry for drop-target
/// hit-testing.
pub fn track_row<'a>(
    content: impl Into<Element<'a, Message, AppTheme>>,
    bg: Color,
    id: Option<Id>,
    border: Option<Color>,
) -> Container<'a, Message, AppTheme> {
    let container = Container::new(content)
        .height(theme::ROW_HEIGHT)
        .style(move |_: &AppTheme| container::Style {
            background: Some(bg.into()),
            border: border.map_or(iced::border::Border::default(), |color| {
                iced::border::Border {
                    width: 1.0,
                    color,
                    radius: 0.0.into(),
                }
            }),
            ..Default::default()
        });
    if let Some(id) = id {
        container.id(id)
    } else {
        container
    }
}

pub fn leading_number(index: usize) -> Element<'static, Message, AppTheme> {
    text((index + 1).to_string())
        .size(theme::TEXT_SIZE_SM)
        .style(fg_secondary())
        .width(theme::TRACK_LEADING_WIDTH)
        .center()
        .into()
}

/// Build a segmented row of scope/provider chips. Each item is
/// `(label, selected, on_press)`; `pad_x`/`pad_y` set the button padding.
pub fn scope_tab_row<S>(
    dir: Direction,
    items: impl DoubleEndedIterator<Item = (S, bool, Message)>,
) -> Element<'static, Message, AppTheme>
where
    S: text::IntoFragment<'static>,
{
    let tabs = items
        .map(|(label, selected, on_press)| scope_button(label, selected).on_press(on_press).into());
    dir.row(tabs)
        .spacing(theme::SPACING_XS)
        .wrap()
        .align_x(dir.align())
        .into()
}

/// Horizontally scrollable variant of [`scope_tab_row`]: same chips, no
/// wrapping, overflowing tabs scroll instead of spilling onto extra lines.
/// The message is `Option` so tabs can be disabled (`None`); `Fill` parents
/// control the scroller footprint (e.g. a right-aligned trailing row after
/// a `Fill` sibling).
pub fn scope_tab_row_h_scroll<I, S>(items: I) -> Element<'static, Message, AppTheme>
where
    I: IntoIterator<Item = (S, bool, Option<Message>)>,
    S: text::IntoFragment<'static>,
{
    let tabs = items.into_iter().map(|(label, selected, on_press)| {
        scope_button(label, selected)
            .on_press_maybe(on_press)
            .into()
    });
    scrollable(Row::with_children(tabs).spacing(theme::SPACING_XS))
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new()
                .width(theme::SPACING_XXS)
                .scroller_width(theme::SPACING_XXS),
        ))
        .into()
}

pub fn subtitle_artists<'a>(
    pane: PaneId,
    track: &'a Track,
    dir: Direction,
) -> Option<Element<'a, Message, AppTheme>> {
    if track.artists.is_empty() {
        return None;
    }
    let children = track.artists.iter().enumerate().flat_map(|(index, name)| {
        let separator = (index > 0).then(|| {
            text(", ")
                .size(theme::TEXT_SIZE_SM)
                .style(fg_secondary())
                .into()
        });
        let name_element = text(name).size(theme::TEXT_SIZE_SM);
        let name_element: Element<'a, Message, AppTheme> = match track.artist_target(index) {
            Some((id, source)) => link_button(name_element)
                .on_press(Message::OpenArtist {
                    pane,
                    url: source.artist_page_url(id).unwrap_or_default(),
                    id: id.to_string(),
                    name: name.clone(),
                    source,
                })
                .into(),
            None => name_element.style(fg_secondary()).into(),
        };
        separator.into_iter().chain([name_element])
    });
    Some(dir.row(children).into())
}
