use iced::{
    alignment, border,
    widget::{container, scrollable, text, Column, Container, ProgressBar, Space},
    Element, Length,
};

use super::{
    date::{date_action, date_input},
    shared_components::{
        empty_state, leading_number, loading_state, scope_tab_row, section_label, text_button,
        thumbnail,
    },
    stats_chart::StatsChart,
    styles::{bg_popup, fg_accent, fg_secondary},
    Message, MusicPlayer,
};
use crate::{
    app::{
        pane::PaneId,
        stats::{bucket_detail, duration_text, ProviderRank, Ranked, StatsAction, StatsPeriod},
        DateSide, StatsData, StatsSnapshot,
    },
    i18n::{Direction, Strings},
    theme::{self, AppTheme},
};

const TOOLTIP_HEIGHT: f32 = 20.0;

fn section<'a>(
    dir: Direction,
    label: &'a str,
    children: impl IntoIterator<Item = Element<'a, Message, AppTheme>>,
) -> Element<'a, Message, AppTheme> {
    dir.column([
        section_label(dir, label),
        dir.column(children).spacing(theme::SPACING_SM).into(),
    ])
    .spacing(theme::SPACING_MD)
    .into()
}

fn kpi(value: String, label: &'static str) -> Element<'static, Message, AppTheme> {
    Container::new(
        Column::with_children([
            text(value)
                .size(theme::TEXT_SIZE_XL)
                .style(fg_accent())
                .into(),
            text(label)
                .size(theme::TEXT_SIZE_SM)
                .style(fg_secondary())
                .into(),
        ])
        .spacing(theme::SPACING_2XS),
    )
    .width(196.0)
    .padding(theme::SPACING_MD)
    .style(bg_popup())
    .into()
}

fn kpi_section<'a>(
    dir: Direction,
    tr: &'a Strings,
    snapshot: &StatsSnapshot,
) -> Element<'a, Message, AppTheme> {
    dir.row(
        [
            kpi(
                duration_text(snapshot.listened_secs, tr),
                tr.stats_total_time,
            ),
            kpi(snapshot.plays.to_string(), tr.stats_plays),
            kpi(snapshot.unique_tracks.to_string(), tr.stats_unique_tracks),
            kpi(snapshot.unique_artists.to_string(), tr.artists),
            kpi(snapshot.unique_albums.to_string(), tr.albums),
            kpi(duration_text(snapshot.avg_secs, tr), tr.stats_avg_play),
            kpi(
                format!("{:.0}%", snapshot.completion_pct),
                tr.stats_completion,
            ),
            kpi(snapshot.active_days.to_string(), tr.stats_active_days),
            kpi(
                format!("{} {}", snapshot.current_streak, tr.stats_days),
                tr.stats_current_streak,
            ),
            kpi(
                format!("{} {}", snapshot.longest_streak, tr.stats_days),
                tr.stats_longest_streak,
            ),
            kpi(
                snapshot
                    .best_day
                    .as_ref()
                    .map_or_else(String::new, |(day, secs)| {
                        format!("{} · {}", day, duration_text(*secs, tr))
                    }),
                tr.stats_best_day,
            ),
        ]
        .into_iter(),
    )
    .spacing(theme::SPACING_SM)
    .wrap()
    .into()
}

fn rank_row(
    dir: Direction,
    player: &MusicPlayer,
    index: usize,
    item: Ranked,
    max: u64,
) -> Element<'_, Message, AppTheme> {
    let fraction = if max == 0 {
        0.0
    } else {
        (item.secs as f32 / max as f32).clamp(0.0, 1.0)
    };
    let info = Column::with_children([
        text(item.label).size(theme::TEXT_SIZE_MD).into(),
        text(item.detail)
            .size(theme::TEXT_SIZE_XS)
            .style(fg_secondary())
            .into(),
    ])
    .spacing(theme::SPACING_XXS)
    .width(Length::Fill);
    let trailing = Column::with_children([
        ProgressBar::new(0.0..=1.0, fraction)
            .length(Length::Fill)
            .girth(6.0)
            .into(),
        text(format!(
            "{} · {}",
            (player.strings.n_plays)(item.plays as u64),
            duration_text(item.secs, player.strings)
        ))
        .size(theme::TEXT_SIZE_XS)
        .style(fg_secondary())
        .into(),
    ])
    .spacing(theme::SPACING_XXS)
    .width(Length::Fill);
    let art = thumbnail(
        theme::THUMBNAIL_SIZE,
        item.source
            .and_then(|provider| player.thumbnail_index.get(provider, &item.id)),
    );
    dir.row([leading_number(index), art, info.into(), trailing.into()].into_iter())
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center)
        .into()
}

fn ranked_section<'a>(
    dir: Direction,
    player: &'a MusicPlayer,
    label: &'a str,
    items: &'a [Ranked],
) -> Element<'a, Message, AppTheme> {
    let max = items.first().map_or(1, |item| item.secs.max(1));
    section(
        dir,
        label,
        items
            .iter()
            .enumerate()
            .map(|(index, item)| rank_row(dir, player, index, item.clone(), max)),
    )
}

fn provider_section<'a>(
    player: &'a MusicPlayer,
    dir: Direction,
    providers: &'a [ProviderRank],
) -> Element<'a, Message, AppTheme> {
    let ranked: Vec<Ranked> = providers
        .iter()
        .map(|item| Ranked {
            label: player.strings.provider(item.provider).into_owned(),
            detail: String::new(),
            source: None,
            id: String::new(),
            secs: item.secs,
            plays: item.plays,
        })
        .collect();
    let max = ranked.first().map_or(1, |item| item.secs.max(1));
    section(
        dir,
        player.strings.stats_by_provider,
        ranked
            .into_iter()
            .enumerate()
            .map(|(index, item)| rank_row(dir, player, index, item, max)),
    )
}

fn hour_heatmap(dir: Direction, hours: &[u64; 24], max: u64) -> Element<'_, Message, AppTheme> {
    let cells = hours.iter().enumerate().map(|(hour, secs)| {
        let ratio = (*secs as f32 / max.max(1) as f32).clamp(0.0, 1.0);
        Container::new(
            text(format!("{hour:02}"))
                .size(theme::TEXT_SIZE_XS)
                .center(),
        )
        .center(Length::Fill)
        .height(26.0)
        .style(move |theme: &AppTheme| {
            let palette = &theme.palette;
            let color = theme::blend_colors(
                palette.bg_secondary,
                palette.accent,
                if *secs == 0 {
                    0.05
                } else {
                    0.15 + ratio * 0.85
                },
            );
            container::Style {
                background: Some(color.into()),
                border: border::rounded(theme::RADIUS_SM),
                text_color: Some(if color.relative_contrast(palette.fg) < 3.0 {
                    palette.bg_tertiary
                } else {
                    palette.fg
                }),
                ..Default::default()
            }
        })
        .into()
    });
    dir.row(cells).spacing(theme::SPACING_2XS).into()
}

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

fn controls<'a>(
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

fn chart_section<'a>(
    strings: &'a Strings,
    label: &'a str,
    snapshot: &'a StatsSnapshot,
    pane: PaneId,
    hover: Option<usize>,
    selection: Option<(u64, u64)>,
) -> Element<'a, Message, AppTheme> {
    let dir = strings.direction;
    let values: Vec<f32> = snapshot
        .timeline
        .iter()
        .map(|bucket| bucket.secs as f32)
        .collect();
    let selected = selection.and_then(|(from, _)| {
        snapshot
            .timeline
            .iter()
            .position(|bucket| bucket.start == from)
    });
    let chart: Element<'a, Message, AppTheme> = StatsChart::new(
        pane,
        values,
        snapshot.max_bucket_secs() as f32,
        hover,
        selected,
    )
    .into();
    let step = (snapshot.timeline.len() / 16).max(1);
    let labels = dir.row(
        snapshot
            .timeline
            .iter()
            .enumerate()
            .filter_map(|(index, bucket)| {
                (index % step == 0 || index + 1 == snapshot.timeline.len()).then_some(
                    text(&bucket.label)
                        .size(theme::TEXT_SIZE_XS)
                        .width(Length::Fill)
                        .center()
                        .into(),
                )
            }),
    );
    let tooltip: Element<'a, Message, AppTheme> = hover
        .or(selected)
        .and_then(|index| snapshot.timeline.get(index))
        .map_or_else(
            || Space::new().height(TOOLTIP_HEIGHT).into(),
            |bucket| {
                Container::new(
                    text(bucket_detail(bucket, strings))
                        .size(theme::TEXT_SIZE_SM)
                        .style(fg_secondary())
                        .wrapping(text::Wrapping::None),
                )
                .height(TOOLTIP_HEIGHT)
                .align_y(alignment::Vertical::Center)
                .into()
            },
        );
    let body = dir
        .column([tooltip, chart, labels.into()])
        .spacing(theme::SPACING_2XS);
    section(dir, label, [body.into()])
}

pub(super) fn view_stats<'a>(
    player: &'a MusicPlayer,
    pane: PaneId,
    data: &'a StatsData,
) -> Element<'a, Message, AppTheme> {
    let tr = player.strings;
    let dir = tr.direction;
    let header = section_label(dir, tr.stats);
    let control_column = dir
        .column(controls(player, pane, data))
        .spacing(theme::SPACING_SM);

    let stats_container = |content| {
        scrollable(Container::new(content).padding([theme::SPACING_MD, theme::SPACING_XL])).into()
    };

    let Some(snapshot) = data.snapshot.as_ref() else {
        return stats_container(dir.column([header, loading_state(tr.loading)]));
    };

    if snapshot.plays == 0 {
        let content = dir
            .column([header, control_column.into(), empty_state(tr.stats_empty)])
            .spacing(theme::SPACING_MD);
        return stats_container(content);
    }

    let genres = (!snapshot.genres.is_empty())
        .then(|| ranked_section(dir, player, tr.stats_top_genres, &snapshot.genres));
    let hours = section(
        dir,
        tr.stats_by_hour,
        [hour_heatmap(dir, &snapshot.hours, snapshot.max_hour_secs())],
    );
    let content = dir
        .column(
            [
                header,
                control_column.into(),
                kpi_section(dir, tr, snapshot),
                chart_section(
                    tr,
                    tr.stats_activity,
                    snapshot,
                    pane,
                    data.hover,
                    data.bucket_selection,
                ),
                ranked_section(dir, player, tr.top_artists, &snapshot.artists),
                ranked_section(dir, player, tr.stats_top_tracks, &snapshot.tracks),
                ranked_section(dir, player, tr.stats_top_albums, &snapshot.albums),
            ]
            .into_iter()
            .chain(genres)
            .chain([provider_section(player, dir, &snapshot.providers), hours]),
        )
        .spacing(theme::SPACING_LG);

    stats_container(content)
}
