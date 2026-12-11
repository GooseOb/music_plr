use std::time::{Duration, Instant};

use iced::Task;

use super::MusicPlayer;
use crate::{
    app::{
        pane::PaneId,
        stats::{summarize, PendingListen, StatsAction, StatsPeriod},
        Message,
    },
    data::{
        home_cache::now_secs,
        listening_history::{PlayEndReason, PlayRecord},
        JsonStore,
    },
    providers::ProviderId,
    types::Track,
};

const STATS_FLUSH_INTERVAL: Duration = Duration::from_mins(1);

fn parse_date(value: &str) -> Option<u64> {
    chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
        .ok()?
        .and_hms_opt(0, 0, 0)
        .map(|date| date.and_utc().timestamp() as u64)
}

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
                    &crate::data::thumbnails::thumbnail_url(&track.id),
                );
            }
        }
        if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
            data.snapshot = Some(snapshot);
            data.snapshot_key = Some(key);
        }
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
                }
                self.refresh_stats_snapshot(pane);
            }
            StatsAction::DateFrom(value) => {
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.date_from = value;
                }
            }
            StatsAction::DateTo(value) => {
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.date_to = value;
                }
            }
            StatsAction::ApplyCustom => {
                let Some((from, to)) = self
                    .view_data_in(pane)
                    .stats()
                    .and_then(|data| parse_date(&data.date_from).zip(parse_date(&data.date_to)))
                    .filter(|(from, to)| from < to)
                else {
                    self.notify_error(self.strings.stats_invalid_range);
                    return Task::none();
                };
                if let Some(data) = self.view_data_in_mut(pane).stats_mut() {
                    data.period = StatsPeriod::Custom { from, to };
                    data.bucket_selection = None;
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
                    data.bucket_selection = if same { None } else { Some(range) };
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
        let mut player = MusicPlayer::new_with(crate::data::config::Config::default());
        player.reset_test_pane(vec![crate::app::ViewData::new_stats()]);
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

    #[test]
    fn parsing_requires_an_iso_date() {
        let day = parse_date("2026-12-09");
        assert_eq!(
            day,
            parse_date("2026-12-08").map(|previous| previous + 86_400)
        );
        assert_eq!(parse_date("09/12/2026"), None);
        assert_eq!(parse_date("not-a-date"), None);
    }

    #[test]
    fn custom_dates_that_end_before_they_start_are_rejected() {
        assert!(parse_date("2026-12-09") > parse_date("2026-12-01"));
    }

    #[test]
    fn the_period_belongs_to_the_page_not_the_config() {
        let mut player = MusicPlayer::new_with(crate::data::config::Config::default());
        player.reset_test_pane(vec![crate::app::ViewData::new_stats()]);

        let _ = player.handle_stats_action(0, StatsAction::Period(StatsPeriod::Days7));
        assert!(!player.config.collect_stats);
        assert_eq!(
            player.view_data_in(0).stats().unwrap().period,
            StatsPeriod::Days7
        );

        let _ = player.handle_stats_action(0, StatsAction::DateFrom("2026-01-01".into()));
        let _ = player.handle_stats_action(0, StatsAction::DateTo("2026-01-31".into()));
        let _ = player.handle_stats_action(0, StatsAction::ApplyCustom);
        assert_eq!(
            player.view_data_in(0).stats().unwrap().period,
            StatsPeriod::Custom {
                from: parse_date("2026-01-01").unwrap(),
                to: parse_date("2026-01-31").unwrap(),
            }
        );

        let _ = player.handle_stats_action(0, StatsAction::DateFrom("2026-02-01".into()));
        let _ = player.handle_stats_action(0, StatsAction::ApplyCustom);
        assert!(matches!(
            player.view_data_in(0).stats().unwrap().period,
            StatsPeriod::Custom { .. }
        ));
    }
}
