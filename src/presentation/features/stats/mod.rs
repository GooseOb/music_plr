pub(crate) mod chart;
pub(crate) mod date_picker;
pub(crate) mod view;

use std::time::{Duration, Instant};

use chrono::NaiveDate;
use iced::Task;

use crate::{
    domain::{
        catalog::ProviderId,
        library::Track,
        listening::{PlayEndReason, PlayRecord},
    },
    infrastructure::data::{home_cache::now_secs, JsonFileStore},
    presentation::{
        i18n::date_from_secs,
        model::{
            pane::PaneId,
            stats::{summarize, PendingListen, StatsAction, StatsPeriod},
            CustomDateRange, DateInputAction, DatePattern, DatePickerOpen, DatePickerView,
            DateRange, DateSide, Message,
        },
        update::MusicPlayer,
    },
};

const STATS_FLUSH_INTERVAL: Duration = Duration::from_mins(1);

impl MusicPlayer {
    pub(crate) fn begin_listen(&mut self, track: &Track) {
        if !self.config.collect_stats {
            return;
        }
        self.finish_listen(PlayEndReason::Skipped);
        self.pending_listen = Some(PendingListen {
            record: PlayRecord::from_track(track, now_secs()),
            secs: 0.0,
        });
        self.listen_tick_at = None;
    }

    pub(crate) fn finish_listen(&mut self, reason: PlayEndReason) {
        let Some(mut pending) = self.pending_listen.take() else {
            return;
        };
        self.listen_tick_at = None;
        pending.record.ended_at = now_secs();
        pending.record.listened_secs =
            (pending.secs.round() as u32).min(pending.record.duration_secs);
        pending.record.end_reason = reason;
        if pending.record.listened_secs == 0 && reason == PlayEndReason::Stopped {
            return;
        }
        self.listen_history.append(pending.record);
        self.stats_dirty = true;
        for pane in self.pane_ids_unsorted() {
            if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                data.snapshot_key = None;
            }
        }
    }

    pub(crate) fn finish_and_flush_stats(&mut self, reason: PlayEndReason) {
        self.finish_listen(reason);
        self.flush_stats(true);
    }

    pub(crate) fn tick_listen(&mut self, is_playing: bool) {
        let Some(pending) = &mut self.pending_listen else {
            self.listen_tick_at = None;
            return;
        };
        if !is_playing {
            self.listen_tick_at = None;
            return;
        }
        let now = Instant::now();
        if let Some(previous) = self.listen_tick_at {
            // Cap one tick's credit so a suspended app resuming with a large
            // elapsed time doesn't count as listening.
            pending.secs += previous.elapsed().as_secs_f32().min(2.0);
        }
        self.listen_tick_at = Some(now);
    }

    pub(crate) fn flush_stats(&mut self, force: bool) {
        if !self.stats_dirty {
            return;
        }
        if !force && self.last_stats_flush.elapsed() < STATS_FLUSH_INTERVAL {
            return;
        }
        self.listen_history.save();
        self.stats_dirty = false;
        self.last_stats_flush = Instant::now();
    }

    /// Recompute the snapshot of an open Statistics page when the period, the
    /// history or the hour changes. The result is stored on the page itself so
    /// `view()` only reads it.
    pub(crate) fn refresh_stats_snapshot(&mut self, pane: PaneId) {
        let Some(data) = self.view_data_in(pane).stats() else {
            return;
        };
        let selection = data.bucket_selection;
        let now = now_secs();
        let key = (
            data.period,
            selection.map(|(from, _)| from),
            self.listen_history.revision(),
            now / 3600,
        );
        if data.snapshot_key == Some(key) {
            return;
        }
        let full = summarize(&self.listen_history.records, data.period, now, self.strings);
        let snapshot = match selection {
            Some((from, to)) => {
                let mut focused = summarize(
                    &self.listen_history.records,
                    StatsPeriod::Custom { from, to },
                    now,
                    self.strings,
                );
                focused.timeline = full.timeline;
                focused.bucket_kind = full.bucket_kind;
                focused
            }
            None => full,
        };
        for track in &snapshot.tracks {
            if track.source == Some(ProviderId::YouTube) && !track.id.is_empty() {
                self.thumbnail_index.ensure(
                    ProviderId::YouTube,
                    &track.id,
                    &crate::infrastructure::data::thumbnails::thumbnail_url(&track.id),
                );
            }
        }
        if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
            data.snapshot = Some(snapshot);
            data.snapshot_key = Some(key);
        }
    }

    pub(crate) fn stats_selected_date(&self, pane: PaneId, side: DateSide) -> Option<NaiveDate> {
        self.view_data_in(pane)
            .stats()
            .and_then(|data| self.date_pattern.parse(data.date(side)))
    }

    fn stats_date_ranges(&self, pane: PaneId) -> (DateRange, DateRange) {
        let available = self
            .listen_history
            .time_range()
            .and_then(|(first, last)| {
                Some(DateRange {
                    first: date_from_secs(first)?.date_naive(),
                    last: date_from_secs(last)?.date_naive(),
                })
            })
            .unwrap_or_default();
        let within = |date: Option<NaiveDate>| date.filter(|date| available.contains(*date));
        let from = within(self.stats_selected_date(pane, DateSide::From));
        let to = within(self.stats_selected_date(pane, DateSide::To));
        (
            DateRange {
                first: available.first,
                last: to.map_or(available.last, |to| available.last.min(to)),
            },
            DateRange {
                first: from.map_or(available.first, |from| available.first.max(from)),
                last: available.last,
            },
        )
    }

    pub(crate) fn stats_date_range(&self, pane: PaneId, side: DateSide) -> DateRange {
        let (from, to) = self.stats_date_ranges(pane);
        match side {
            DateSide::From => from,
            DateSide::To => to,
        }
    }

    pub(crate) fn stats_custom_range(&self, pane: PaneId) -> Option<CustomDateRange> {
        let data = self.view_data_in(pane).stats()?;
        let from_text = self.date_pattern.correct(data.date(DateSide::From));
        let to_text = self.date_pattern.correct(data.date(DateSide::To));
        let from = self.date_pattern.parse(&from_text)?;
        let to = self.date_pattern.parse(&to_text)?;
        let (from_range, to_range) = self.stats_date_ranges(pane);
        (from <= to && from_range.contains(from) && to_range.contains(to)).then_some(
            CustomDateRange {
                from_text,
                to_text,
                from,
                to,
            },
        )
    }

    fn set_stats_date(&mut self, pane: PaneId, side: DateSide, value: String) {
        if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
            *data.date_mut(side) = value;
        }
    }

    fn set_date_picker(&mut self, pane: PaneId, picker: Option<DatePickerOpen>) {
        if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
            data.date_picker = picker;
        }
    }

    fn handle_date_input(
        &mut self,
        pane: PaneId,
        side: DateSide,
        action: DateInputAction,
    ) -> Task<Message> {
        match action {
            DateInputAction::Edited(raw) => self.set_stats_date(pane, side, raw),
            DateInputAction::Submitted => {
                let value = self
                    .view_data_in(pane)
                    .stats()
                    .map(|data| self.date_pattern.correct(data.date(side)));
                if let Some(value) = value {
                    self.set_stats_date(pane, side, value);
                }
            }
            DateInputAction::TogglePicker => {
                let range = self.stats_date_range(pane, side);
                let current = self.stats_selected_date(pane, side);
                let already_open = self
                    .view_data_in(pane)
                    .stats()
                    .and_then(|data| data.date_picker)
                    .is_some_and(|open| open.side == side);
                let picker = (!already_open).then_some(DatePickerOpen {
                    side,
                    view: DatePickerView::new(current, range),
                });
                self.set_date_picker(pane, picker);
            }
            DateInputAction::ShiftMonth(delta) => {
                let range = self.stats_date_range(pane, side);
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    if let Some(open) = &mut data.date_picker {
                        open.view = open.view.shifted(delta, range);
                    }
                }
            }
            DateInputAction::Picked(date) => {
                let range = self.stats_date_range(pane, side);
                if !range.contains(date) {
                    return Task::none();
                }
                self.set_stats_date(pane, side, self.date_pattern.format(date));
                self.set_date_picker(pane, None);
            }
        }
        Task::none()
    }

    pub(crate) fn handle_stats_action(
        &mut self,
        pane: PaneId,
        action: StatsAction,
    ) -> Task<Message> {
        match action {
            StatsAction::Period(period) => {
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.period = period;
                    data.bucket_selection = None;
                    data.date_picker = None;
                }
                self.refresh_stats_snapshot(pane);
                return self.capture_bounds_task();
            }
            StatsAction::DateInput(side, action) => {
                return self.handle_date_input(pane, side, action);
            }
            StatsAction::ApplyCustom => {
                let Some(range) = self.stats_custom_range(pane) else {
                    self.notify_error(self.strings.stats_invalid_range);
                    return Task::none();
                };
                let from = DatePattern::secs(range.from);
                let to = DatePattern::secs(range.to);
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    *data.date_mut(DateSide::From) = range.from_text;
                    *data.date_mut(DateSide::To) = range.to_text;
                    data.period = StatsPeriod::Custom { from, to };
                    data.bucket_selection = None;
                    data.date_picker = None;
                }
                self.refresh_stats_snapshot(pane);
            }
            StatsAction::ClearRequest => {
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.clear_confirm = true;
                }
            }
            StatsAction::ClearCancel => {
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.clear_confirm = false;
                }
            }
            StatsAction::ClearConfirm => {
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.clear_confirm = false;
                }
                self.finish_listen(PlayEndReason::Stopped);
                self.listen_history.clear();
                self.stats_dirty = true;
                self.flush_stats(true);
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.snapshot_key = None;
                    data.bucket_selection = None;
                }
                self.refresh_stats_snapshot(pane);
                self.notify(self.strings.stats_cleared);
            }
            StatsAction::Hover(index) => {
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.hover = index;
                }
            }
            StatsAction::ClickBucket(index) => {
                let range = self
                    .view_data_in(pane)
                    .stats()
                    .and_then(|data| data.snapshot.as_ref())
                    .and_then(|snapshot| snapshot.timeline.get(index))
                    .map(|bucket| (bucket.start, bucket.end));
                let Some(range) = range else {
                    return Task::none();
                };
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    let same = data
                        .bucket_selection
                        .is_some_and(|(from, _)| from == range.0);
                    data.bucket_selection = (!same).then_some(range);
                }
                self.refresh_stats_snapshot(pane);
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presentation::i18n::StringsFor;

    fn play(started_at: u64, secs: u32) -> PlayRecord {
        PlayRecord {
            track_key: "youtube:demo".into(),
            provider_id: "demo".into(),
            dedup_key: "demo".into(),
            title: "Demo".into(),
            artists: vec![],
            artist_ids: vec![],
            album: None,
            genres: vec![],
            source: ProviderId::YouTube,
            duration_secs: secs,
            started_at,
            ended_at: started_at + u64::from(secs),
            listened_secs: secs,
            end_reason: PlayEndReason::Completed,
        }
    }

    #[test]
    fn clicking_a_bar_focuses_it_and_clicking_again_clears() {
        let mut player = stats_player();
        let now = now_secs();
        let day = now / 86_400 * 86_400;
        let elapsed = now - day;
        player
            .listen_history
            .append(play(day - 86_400 + elapsed / 3, 60));
        player.listen_history.append(play(day + elapsed / 3, 60));
        player
            .listen_history
            .append(play(day + 2 * elapsed / 3, 60));

        player.refresh_stats_snapshot(0);
        assert_eq!(
            player
                .view_data_in(0)
                .stats()
                .unwrap()
                .snapshot
                .as_ref()
                .unwrap()
                .plays,
            3
        );

        let _ = player.handle_stats_action(0, StatsAction::ClickBucket(1));
        let data = player.view_data_in(0).stats().unwrap();
        assert!(data.bucket_selection.is_some());
        assert_eq!(data.snapshot.as_ref().unwrap().plays, 2);
        assert_eq!(data.snapshot.as_ref().unwrap().timeline.len(), 2);

        let _ = player.handle_stats_action(0, StatsAction::ClickBucket(1));
        let data = player.view_data_in(0).stats().unwrap();
        assert!(data.bucket_selection.is_none());
        assert_eq!(data.snapshot.as_ref().unwrap().plays, 3);
    }

    fn pattern() -> DatePattern {
        DatePattern::new(
            crate::application::language::Language::En
                .strings()
                .date_format,
        )
    }

    fn stats_player() -> MusicPlayer {
        let mut player =
            MusicPlayer::new_with(crate::infrastructure::data::config::Config::default());
        player.reset_test_pane(vec![crate::presentation::model::ViewData::new_stats()]);
        player
    }

    fn edit(side: DateSide, value: &str) -> StatsAction {
        StatsAction::DateInput(side, DateInputAction::Edited(value.into()))
    }

    #[test]
    fn custom_dates_outside_the_available_range_are_rejected() {
        let p = pattern();
        let mut player = stats_player();
        player
            .listen_history
            .append(play(p.to_secs("2026-01-10").unwrap(), 60));
        player
            .listen_history
            .append(play(p.to_secs("2026-01-20").unwrap(), 60));
        assert_eq!(
            player.stats_date_range(0, DateSide::From),
            DateRange {
                first: chrono::NaiveDate::from_ymd_opt(2026, 1, 10).unwrap(),
                last: chrono::NaiveDate::from_ymd_opt(2026, 1, 20).unwrap(),
            }
        );

        let apply = |player: &mut MusicPlayer, from: &str, to: &str| {
            let _ = player.handle_stats_action(0, edit(DateSide::From, from));
            let _ = player.handle_stats_action(0, edit(DateSide::To, to));
            let _ = player.handle_stats_action(0, StatsAction::ApplyCustom);
            player.view_data_in(0).stats().unwrap().period
        };
        let accepted = StatsPeriod::Custom {
            from: p.to_secs("2026-01-11").unwrap(),
            to: p.to_secs("2026-01-19").unwrap(),
        };

        assert_eq!(apply(&mut player, "2026-01-11", "2026-01-19"), accepted);
        assert_eq!(apply(&mut player, "2026-01-09", "2026-01-19"), accepted);
        assert_eq!(apply(&mut player, "2026-01-11", "2026-01-21"), accepted);
        assert_eq!(apply(&mut player, "2026-01-19", "2026-01-11"), accepted);
        assert_eq!(
            apply(&mut player, "2026-01-15", "2026-01-15"),
            StatsPeriod::Custom {
                from: p.to_secs("2026-01-15").unwrap(),
                to: p.to_secs("2026-01-15").unwrap(),
            }
        );
    }

    #[test]
    fn the_field_range_includes_the_other_fields_constraint() {
        let p = pattern();
        let mut player = stats_player();
        let to = p.parse("2026-01-15").unwrap();

        let _ = player.handle_stats_action(0, edit(DateSide::To, "2026-01-15"));
        let from_range = player.stats_date_range(0, DateSide::From);
        assert_eq!(from_range.last, to);
        assert!(from_range.contains(to));
        assert!(!from_range.contains(to.succ_opt().unwrap()));

        let _ = player.handle_stats_action(0, edit(DateSide::From, "2026-01-10"));
        let to_range = player.stats_date_range(0, DateSide::To);
        assert_eq!(to_range.first, p.parse("2026-01-10").unwrap());
        assert!(to_range.contains(to));
        assert!(!to_range.contains(p.parse("2026-01-09").unwrap()));
    }

    #[test]
    fn the_period_belongs_to_the_page_not_the_config() {
        let p = pattern();
        let mut player = stats_player();

        let _ = player.handle_stats_action(0, StatsAction::Period(StatsPeriod::Days7));
        assert!(!player.config.collect_stats);
        assert_eq!(
            player.view_data_in(0).stats().unwrap().period,
            StatsPeriod::Days7
        );

        let _ = player.handle_stats_action(0, edit(DateSide::From, "2026-01-01"));
        let _ = player.handle_stats_action(0, edit(DateSide::To, "2026-01-31"));
        let _ = player.handle_stats_action(0, StatsAction::ApplyCustom);
        assert_eq!(
            player.view_data_in(0).stats().unwrap().period,
            StatsPeriod::Custom {
                from: p.to_secs("2026-01-01").unwrap(),
                to: p.to_secs("2026-01-31").unwrap(),
            }
        );

        let _ = player.handle_stats_action(0, edit(DateSide::From, "2026-02-01"));
        let _ = player.handle_stats_action(0, StatsAction::ApplyCustom);
        assert!(matches!(
            player.view_data_in(0).stats().unwrap().period,
            StatsPeriod::Custom { .. }
        ));
    }

    #[test]
    fn editing_keeps_the_text_and_submitting_corrects_it() {
        let mut player = stats_player();
        let _ = player.handle_stats_action(0, edit(DateSide::From, "2026-2-31"));
        assert_eq!(
            player.view_data_in(0).stats().unwrap().date(DateSide::From),
            "2026-2-31"
        );
        let _ = player.handle_stats_action(
            0,
            StatsAction::DateInput(DateSide::From, DateInputAction::Submitted),
        );
        assert_eq!(
            player.view_data_in(0).stats().unwrap().date(DateSide::From),
            "2026-02-28"
        );
    }

    #[test]
    fn applying_corrects_partial_dates() {
        let mut player = stats_player();
        let _ = player.handle_stats_action(0, edit(DateSide::From, "20260101"));
        let _ = player.handle_stats_action(0, edit(DateSide::To, "20260203"));
        let _ = player.handle_stats_action(0, StatsAction::ApplyCustom);
        let data = player.view_data_in(0).stats().unwrap();
        assert_eq!(data.date(DateSide::From), "2026-01-01");
        assert_eq!(data.date(DateSide::To), "2026-02-03");
    }

    #[test]
    fn the_picker_writes_the_localized_layout_and_then_closes() {
        let mut player = stats_player();
        let toggle = StatsAction::DateInput(DateSide::To, DateInputAction::TogglePicker);
        let _ = player.handle_stats_action(0, toggle.clone());
        assert_eq!(
            player
                .view_data_in(0)
                .stats()
                .unwrap()
                .date_picker
                .unwrap()
                .side,
            DateSide::To
        );
        let _ = player.handle_stats_action(
            0,
            StatsAction::DateInput(DateSide::To, DateInputAction::ShiftMonth(1)),
        );
        let picked = chrono::NaiveDate::from_ymd_opt(2026, 5, 17).unwrap();
        let _ = player.handle_stats_action(
            0,
            StatsAction::DateInput(DateSide::To, DateInputAction::Picked(picked)),
        );
        let data = player.view_data_in(0).stats().unwrap();
        assert_eq!(data.date(DateSide::To), "2026-05-17");
        assert!(data.date_picker.is_none());
    }

    #[test]
    fn an_out_of_range_other_field_does_not_invert_the_picker_range() {
        let p = pattern();
        let mut player = stats_player();
        for secs in ["2026-01-10", "2026-01-20"] {
            player
                .listen_history
                .append(play(p.to_secs(secs).unwrap(), 60));
        }
        let available = player.stats_date_range(0, DateSide::From);

        let _ = player.handle_stats_action(0, edit(DateSide::To, "2020-01-01"));
        assert_eq!(player.stats_date_range(0, DateSide::From), available);

        let _ = player.handle_stats_action(0, edit(DateSide::From, "2030-01-01"));
        assert_eq!(player.stats_date_range(0, DateSide::To), available);

        let toggle = StatsAction::DateInput(DateSide::To, DateInputAction::TogglePicker);
        let _ = player.handle_stats_action(0, toggle);
        assert!(player
            .view_data_in(0)
            .stats()
            .unwrap()
            .date_picker
            .is_some());
    }
}
