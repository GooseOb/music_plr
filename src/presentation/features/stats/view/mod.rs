mod controls;
mod sections;

use iced::{
    widget::{scrollable, Container},
    Element,
};

use self::{
    controls::controls,
    sections::{chart_section, hour_heatmap, kpi_section, provider_section, ranked_section},
};
use crate::presentation::{
    i18n::Direction,
    model::{pane::PaneId, Message, MusicPlayer, StatsData},
    theme,
    theme::AppTheme,
    ui::widgets::{empty_state, loading_state, section_label},
};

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

pub(crate) fn view_stats<'a>(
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
