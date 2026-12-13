use iced::widget::{text, text_input, Container};

use super::primary_selection::selectable_input;
use crate::presentation::{i18n::Direction, model::Message, theme, theme::AppTheme};

fn raw_input<'a>(
    dir: Direction,
    value: &str,
    placeholder: &'a str,
) -> text_input::TextInput<'a, Message, AppTheme> {
    text_input(placeholder, value)
        .align_x(dir.align())
        .padding([theme::SPACING_SM, theme::SPACING_MD])
}

fn labeled<'a>(
    dir: Direction,
    label: &'a str,
    element: iced::Element<'a, Message, AppTheme>,
) -> iced::Element<'a, Message, AppTheme> {
    dir.column([
        Container::new(text(label))
            .padding([0.0, theme::SPACING_XS])
            .into(),
        element,
    ])
    .spacing(theme::SPACING_XS)
    .into()
}

pub fn disabled_text_input_row<'a>(
    dir: Direction,
    label: &'a str,
    value: &str,
) -> iced::Element<'a, Message, AppTheme> {
    labeled(
        dir,
        label,
        selectable_input(value, raw_input(dir, value, "")),
    )
}

pub fn text_input_row<'a>(
    dir: Direction,
    label: &'a str,
    value: &str,
    placeholder: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> iced::Element<'a, Message, AppTheme> {
    labeled(
        dir,
        label,
        selectable_input(value, raw_input(dir, value, placeholder).on_input(on_input)),
    )
}

pub fn secure_text_input_row<'a>(
    dir: Direction,
    label: &'a str,
    value: &str,
    placeholder: &'a str,
    on_input: fn(String) -> Message,
) -> iced::Element<'a, Message, AppTheme> {
    labeled(
        dir,
        label,
        raw_input(dir, value, placeholder)
            .on_input(on_input)
            .secure(true)
            .into(),
    )
}
