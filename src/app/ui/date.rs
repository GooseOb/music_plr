use chrono::{Datelike, NaiveDate, Utc};
use iced::{
    widget::{opaque, text, text_input, Button, Container, Id, MouseArea, Space},
    Element, Length, Rectangle,
};

use super::{
    overlays::pos_absolute,
    primary_selection::selectable_input,
    styles::{bg_popup, button_style_scope, fg_accent, icon_style_fg},
    Message, MusicPlayer,
};
use crate::{
    app::{
        pane::PaneId, ui::styles::icon_style_playbar_button, DateInputAction, DatePickerOpen,
        DatePickerView, DateRange, DateSide, StatsAction,
    },
    i18n::{Direction, Strings},
    icons,
    theme::{self, AppTheme},
};

const CELL_WIDTH: f32 = 34.0;
const CELL_HEIGHT: f32 = 28.0;
pub(super) const DATE_PICKER_WIDTH: f32 = 280.0;
const DATE_PICKER_HEIGHT: f32 = 260.0;

pub(crate) fn date_picker_button_id(pane: PaneId, side: DateSide) -> Id {
    Id::from(format!("date_picker_button:{pane}:{side:?}"))
}

pub(super) fn date_action(
    pane: PaneId,
    side: DateSide,
) -> impl Fn(DateInputAction) -> Message + Clone {
    move |action| Message::StatsAction(pane, StatsAction::DateInput(side, action))
}

fn date_input_style(
    invalid: bool,
) -> impl Fn(&AppTheme, text_input::Status) -> text_input::Style + 'static {
    move |theme, status| {
        let mut style = text_input::Catalog::style(
            theme,
            &<AppTheme as text_input::Catalog>::default(),
            status,
        );
        if invalid {
            style.border.color = theme.palette.danger;
            style.border.width = 2.0;
        }
        style
    }
}

/// A date field driven by the locale's `date_format`. Typing keeps the raw
/// text; update corrects it on submit or apply. The calendar button reveals a
/// floating picker that writes the same layout back into the field.
pub(super) fn date_input<'a, F>(
    player: &MusicPlayer,
    anchor: (PaneId, DateSide),
    label: &'a str,
    value: &str,
    range: DateRange,
    picker_open: bool,
    on_action: F,
) -> Element<'a, Message, AppTheme>
where
    F: Fn(DateInputAction) -> Message + Clone + 'a,
{
    let strings = player.strings;
    let dir = strings.direction;
    let (pane, side) = anchor;
    let invalid = !value.is_empty()
        && player
            .date_pattern
            .parse(value)
            .is_none_or(|date| !range.contains(date));
    let on_input = on_action.clone();
    let input = text_input(strings.date_placeholder(), value)
        .align_x(dir.align())
        .padding([theme::SPACING_SM, theme::SPACING_MD])
        .on_input(move |raw| on_input(DateInputAction::Edited(raw)))
        .on_submit(on_action(DateInputAction::Submitted))
        .style(date_input_style(invalid));
    let picker_button = Container::new(
        Button::new(
            icons::icon(icons::CALENDAR_ICON, theme::ICON_SIZE_LG)
                .style(icon_style_playbar_button(picker_open)),
        )
        .padding(theme::SPACING_SM)
        .style(button_style_scope(picker_open))
        .on_press(on_action(DateInputAction::TogglePicker)),
    )
    .id(date_picker_button_id(pane, side));

    dir.column([
        text(label).into(),
        dir.row([selectable_input(value, input), picker_button.into()].into_iter())
            .spacing(theme::SPACING_XS)
            .align_y(iced::alignment::Vertical::Center)
            .into(),
    ])
    .spacing(theme::SPACING_XS)
    .into()
}

/// A month grid whose weekday names and month title come from `Strings`. The
/// selected date comes from the field being edited; navigation and clicks are
/// reported through the same action channel as typing.
pub(super) fn date_picker<'a, F>(
    strings: &'a Strings,
    view: DatePickerView,
    selected: Option<NaiveDate>,
    range: DateRange,
    on_action: F,
) -> Element<'a, Message, AppTheme>
where
    F: Fn(DateInputAction) -> Message + Clone + 'a,
{
    let dir = strings.direction;
    let (previous_icon, next_icon) =
        dir.mirrored_pair(icons::CHEVRON_LEFT_ICON, icons::CHEVRON_RIGHT_ICON);
    let nav_button = |icon: &'static [u8], delta: i32, enabled: bool| {
        Button::new(icons::icon(icon, theme::ICON_SIZE_SM).style(icon_style_fg()))
            .padding(theme::SPACING_2XS)
            .style(button_style_scope(false))
            .on_press_maybe(enabled.then(|| on_action(DateInputAction::ShiftMonth(delta))))
    };
    let can_shift = |delta| view.shifted(delta, range) != view;
    let previous = nav_button(previous_icon, -1, can_shift(-1));
    let next = nav_button(next_icon, 1, can_shift(1));
    let title = dir.leading(
        text(format!(
            "{} {}",
            strings.date_months[view.month as usize - 1],
            view.year
        ))
        .size(theme::TEXT_SIZE_MD)
        .center(),
    );
    let days_in_month = view.days_in_month() as usize;
    let offset = view.first_day().weekday().num_days_from_monday() as usize;
    let today = Utc::now().date_naive();

    let header: Element<'a, Message, AppTheme> = dir
        .row([previous.into(), title, next.into()].into_iter())
        .spacing(theme::SPACING_XS)
        .into();
    let weekdays: Element<'a, Message, AppTheme> = dir
        .row((0..7).map(|index| {
            text(strings.date_weekdays[index])
                .size(theme::TEXT_SIZE_XS)
                .width(Length::Fill)
                .center()
                .into()
        }))
        .into();
    let week_rows = (0..(offset + days_in_month).div_ceil(7)).map(|week| {
        dir.row((0..7).map(|column| {
            let index = week * 7 + column;
            let cell: Element<'a, Message, AppTheme> =
                if index < offset || index >= offset + days_in_month {
                    Space::new().width(CELL_WIDTH).height(CELL_HEIGHT).into()
                } else {
                    let day = u32::try_from(index - offset + 1).unwrap_or(1);
                    let date = NaiveDate::from_ymd_opt(view.year, view.month, day)
                        .unwrap_or_else(|| view.first_day());
                    let chosen = selected == Some(date);
                    let mut number = text(day.to_string())
                        .size(theme::TEXT_SIZE_SM)
                        .width(Length::Fill)
                        .center();
                    if date == today && !chosen {
                        number = number.style(fg_accent());
                    }
                    let pickable = range.contains(date);
                    Button::new(number)
                        .width(Length::Fixed(CELL_WIDTH))
                        .height(Length::Fixed(CELL_HEIGHT))
                        .padding(0)
                        .style(button_style_scope(chosen))
                        .on_press_maybe(pickable.then(|| on_action(DateInputAction::Picked(date))))
                        .into()
                };
            cell
        }))
        .spacing(theme::SPACING_XS)
        .into()
    });

    let content = dir.column([header, weekdays].into_iter().chain(week_rows));
    Container::new(content.spacing(theme::SPACING_2XS))
        .width(Length::Fixed(DATE_PICKER_WIDTH))
        .padding(theme::SPACING_SM)
        .style(bg_popup())
        .into()
}

/// The floating layer for an open picker. It is anchored to the calendar
/// button's captured rect and lives in the root `Stack`, so opening it never
/// reflows the page. Pressing anywhere outside the popup dismisses it.
pub(super) fn view_date_picker_overlay(
    player: &MusicPlayer,
    pane: PaneId,
    open: DatePickerOpen,
    anchor: Rectangle,
) -> Element<'_, Message, AppTheme> {
    let strings = player.strings;
    let dir = strings.direction;
    let selected = player.stats_selected_date(pane, open.side);
    let range = player.stats_date_range(pane, open.side);
    let on_action = date_action(pane, open.side);
    let dismiss = on_action(DateInputAction::TogglePicker);

    let max_x = (player.window_size.width - DATE_PICKER_WIDTH).max(0.0);
    let x = match dir {
        Direction::Ltr => anchor.x + anchor.width - DATE_PICKER_WIDTH,
        Direction::Rtl => anchor.x,
    }
    .clamp(0.0, max_x);
    let y = if anchor.y + anchor.height + DATE_PICKER_HEIGHT > player.window_size.height {
        (anchor.y - DATE_PICKER_HEIGHT).max(0.0)
    } else {
        anchor.y + anchor.height + theme::SPACING_2XS
    };

    opaque(
        MouseArea::new(pos_absolute(
            opaque(date_picker(strings, open.view, selected, range, on_action)),
            x,
            y,
        ))
        .on_press(dismiss),
    )
}
