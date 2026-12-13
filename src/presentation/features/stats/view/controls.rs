use iced::{widget::text, Element};

use crate::presentation::{
    features::stats::date_picker::{date_action, date_input},
    model::{
        pane::PaneId,
        stats::{StatsAction, StatsPeriod},
        DateSide, Message, MusicPlayer, StatsData,
    },
    theme,
    theme::AppTheme,
    ui::{
        styles::fg_secondary,
        widgets::{scope_tab_row, text_button},
    },
};

fn custom_timeframe_rows<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    data: &'a StatsData,
) -> impl Iterator<Item = Element<'a, Message, AppTheme>> + 'a {
    let tr = player.strings;
    let dir = tr.direction;
    let from_range = player.stats_date_range(pane, DateSide::From);
    let to_range = player.stats_date_range(pane, DateSide::To);
    let from_action = date_action(pane, DateSide::From);
    let to_action = date_action(pane, DateSide::To);
    let inputs: Element<'a, Message, AppTheme> = dir
        .row(
            [
                date_input(
                    player,
                    (pane, DateSide::From),
                    tr.stats_from,
                    &data.date_from,
                    from_range,
                    data.date_picker
                        .is_some_and(|open| open.side == DateSide::From),
                    from_action,
                ),
                date_input(
                    player,
                    (pane, DateSide::To),
                    tr.stats_to,
                    &data.date_to,
                    to_range,
                    data.date_picker
                        .is_some_and(|open| open.side == DateSide::To),
                    to_action,
                ),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_MD)
        .into();
    let valid = player.stats_custom_range(pane).is_some();
    let apply: Element<'a, Message, AppTheme> = text_button(tr.stats_apply)
        .on_press_maybe(valid.then_some(Message::StatsAction(pane, StatsAction::ApplyCustom)))
        .into();
    [inputs, apply].into_iter()
}

pub(super) fn controls<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    data: &'a StatsData,
) -> impl Iterator<Item = Element<'a, Message, AppTheme>> {
    let tr = player.strings;
    let dir = tr.direction;
    let period_row = scope_tab_row(
        dir,
        StatsPeriod::ALL.iter().map(|period| {
            (
                period.label(tr),
                data.period == *period,
                Message::StatsAction(pane, StatsAction::Period(*period)),
            )
        }),
    );
    let custom_rows = data
        .period
        .is_custom()
        .then(|| custom_timeframe_rows(player, pane, data));
    let clear_row = if data.clear_confirm {
        dir.row(
            [
                text(tr.stats_clear_confirm).into(),
                text_button(tr.confirm)
                    .on_press(Message::StatsAction(pane, StatsAction::ClearConfirm))
                    .into(),
                text_button(tr.cancel)
                    .on_press(Message::StatsAction(pane, StatsAction::ClearCancel))
                    .into(),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .into()
    } else {
        text_button(tr.stats_clear)
            .on_press(Message::StatsAction(pane, StatsAction::ClearRequest))
            .into()
    };
    let off_row =
        (!player.config.collect_stats).then(|| text(tr.stats_off).style(fg_secondary()).into());

    std::iter::once(period_row)
        .chain(custom_rows.into_iter().flatten())
        .chain(std::iter::once(clear_row))
        .chain(off_row)
}
