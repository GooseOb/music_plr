pub use crate::domain::listening::{BucketKind, ProviderRank, Ranked, StatsPeriod, TimeBucket};
use crate::{
    domain::listening::{self, PlayRecord},
    presentation::{
        i18n::{stats_date_label, DateGranularity, Strings},
        model::{DateInputAction, DateSide},
    },
};

pub type SnapshotKey = (StatsPeriod, Option<u64>, u64, u64);

impl StatsPeriod {
    pub fn label(self, strings: &Strings) -> &'static str {
        match self {
            Self::Today => strings.stats_today,
            Self::Days7 => strings.stats_7d,
            Self::Days30 => strings.stats_30d,
            Self::Months12 => strings.stats_12m,
            Self::AllTime => strings.stats_all,
            Self::Custom { .. } => strings.stats_custom,
        }
    }
}

#[derive(Debug, Clone)]
pub enum StatsAction {
    Period(StatsPeriod),
    DateInput(DateSide, DateInputAction),
    ApplyCustom,
    ClearRequest,
    ClearCancel,
    ClearConfirm,
    Hover(Option<usize>),
    ClickBucket(usize),
}

#[derive(Debug, Clone)]
pub struct PendingListen {
    pub record: PlayRecord,
    pub secs: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatsSnapshot {
    pub plays: usize,
    pub listened_secs: u64,
    pub completed: usize,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub unique_albums: usize,
    pub avg_secs: u64,
    pub completion_pct: f32,
    pub active_days: usize,
    pub current_streak: usize,
    pub longest_streak: usize,
    pub best_day: Option<(String, u64)>,
    pub bucket_kind: BucketKind,
    pub timeline: Vec<TimeBucket>,
    pub hours: [u64; 24],
    pub artists: Vec<Ranked>,
    pub tracks: Vec<Ranked>,
    pub albums: Vec<Ranked>,
    pub genres: Vec<Ranked>,
    pub providers: Vec<ProviderRank>,
}

impl StatsSnapshot {
    pub fn max_bucket_secs(&self) -> u64 {
        self.timeline.iter().map(|b| b.secs).max().unwrap_or(1)
    }

    pub fn max_hour_secs(&self) -> u64 {
        self.hours.iter().copied().max().unwrap_or(1)
    }
}

pub fn bucket_label(kind: BucketKind, start: u64, strings: &Strings) -> String {
    let granularity = match kind {
        BucketKind::Hour => DateGranularity::Hour,
        BucketKind::Day | BucketKind::Week => DateGranularity::Day,
        BucketKind::Month => DateGranularity::Month,
    };
    stats_date_label(start, granularity, strings)
}

/// Map the domain summary onto the page's view model, localizing the labels it
/// shows (bucket and best-day dates).
pub fn summarize(
    records: &[PlayRecord],
    period: StatsPeriod,
    now: u64,
    strings: &Strings,
) -> StatsSnapshot {
    let summary = listening::summarize(records, period, now);
    StatsSnapshot {
        plays: summary.plays,
        listened_secs: summary.listened_secs,
        completed: summary.completed,
        unique_tracks: summary.unique_tracks,
        unique_artists: summary.unique_artists,
        unique_albums: summary.unique_albums,
        avg_secs: summary.avg_secs,
        completion_pct: summary.completion_pct,
        active_days: summary.active_days,
        current_streak: summary.current_streak,
        longest_streak: summary.longest_streak,
        best_day: summary
            .best_day
            .map(|(day, secs)| (bucket_label(BucketKind::Day, day, strings), secs)),
        bucket_kind: summary.bucket_kind,
        timeline: summary.timeline,
        hours: summary.hours,
        artists: summary.artists,
        tracks: summary.tracks,
        albums: summary.albums,
        genres: summary.genres,
        providers: summary.providers,
    }
}

pub fn duration_text(secs: u64, strings: &Strings) -> String {
    if secs >= 3600 {
        let hours = secs / 3600;
        let minutes = (secs % 3600) / 60;
        if minutes == 0 {
            format!("{hours} {}", strings.stats_hours)
        } else {
            format!(
                "{hours} {} {minutes} {}",
                strings.stats_hours, strings.stats_minutes
            )
        }
    } else if secs >= 60 {
        let minutes = secs / 60;
        let seconds = secs % 60;
        if seconds == 0 {
            format!("{minutes} {}", strings.stats_minutes)
        } else {
            format!(
                "{minutes} {} {seconds} {}",
                strings.stats_minutes, strings.stats_seconds
            )
        }
    } else {
        format!("{secs} {}", strings.stats_seconds)
    }
}

pub fn bucket_detail(bucket: &TimeBucket, kind: BucketKind, strings: &Strings) -> String {
    format!(
        "{} · {} · {}",
        bucket_label(kind, bucket.start, strings),
        (strings.n_plays)(bucket.plays as u64),
        duration_text(bucket.secs, strings)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        catalog::ProviderId,
        listening::{PlayEndReason, DAY_SECS},
    };

    fn record(day: u64, hour: u32, title: &str, artist: &str, secs: u32) -> PlayRecord {
        PlayRecord {
            track_key: title.to_string(),
            provider_id: title.to_string(),
            dedup_key: title.to_string(),
            title: title.to_string(),
            artists: vec![artist.to_string()],
            artist_ids: Vec::new(),
            album: None,
            genres: Vec::new(),
            source: ProviderId::YouTube,
            duration_secs: secs,
            started_at: day * DAY_SECS + u64::from(hour) * 3600,
            ended_at: day * DAY_SECS + u64::from(hour) * 3600 + u64::from(secs),
            listened_secs: secs,
            end_reason: PlayEndReason::Completed,
        }
    }

    #[test]
    fn a_period_only_counts_records_inside_its_range() {
        let records = vec![
            record(20_000, 10, "Old", "A", 100),
            record(20_010, 10, "New", "B", 200),
        ];
        let snapshot = summarize(
            &records,
            StatsPeriod::Days7,
            20_010 * DAY_SECS + 23 * 3600,
            &crate::presentation::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.plays, 1);
        assert_eq!(snapshot.unique_tracks, 1);
        assert_eq!(snapshot.listened_secs, 200);
        assert_eq!(snapshot.artists[0].label, "B");
    }

    #[test]
    fn custom_range_includes_both_ends() {
        let records = vec![
            record(20_000, 10, "From", "A", 100),
            record(20_005, 10, "Middle", "A", 100),
            record(20_010, 10, "To", "A", 100),
        ];
        let snapshot = summarize(
            &records,
            StatsPeriod::Custom {
                from: 20_000 * DAY_SECS,
                to: 20_010 * DAY_SECS + 23 * 3600,
            },
            20_010 * DAY_SECS + 23 * 3600,
            &crate::presentation::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.plays, 3);
    }

    #[test]
    fn streaks_and_hours_are_derived_from_play_times() {
        let records = vec![
            record(20_008, 9, "A", "A", 60),
            record(20_009, 9, "B", "A", 120),
            record(20_010, 23, "C", "A", 180),
        ];
        let snapshot = summarize(
            &records,
            StatsPeriod::Days30,
            20_010 * DAY_SECS + 23 * 3600,
            &crate::presentation::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.active_days, 3);
        assert_eq!(snapshot.longest_streak, 3);
        assert_eq!(snapshot.current_streak, 3);
        assert_eq!(snapshot.hours[9], 180);
        assert_eq!(snapshot.hours[23], 180);
        assert_eq!(snapshot.best_day.as_ref().unwrap().1, 180);
    }

    #[test]
    fn short_periods_use_hourly_buckets() {
        let records = vec![record(20_010, 9, "A", "A", 60)];
        let snapshot = summarize(
            &records,
            StatsPeriod::Today,
            20_010 * DAY_SECS + 23 * 3600,
            &crate::presentation::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.bucket_kind, BucketKind::Hour);
        assert_eq!(
            bucket_label(
                snapshot.bucket_kind,
                snapshot.timeline[0].start,
                &crate::presentation::i18n::en::STRINGS
            ),
            "09:00"
        );
    }

    #[test]
    fn an_empty_period_has_no_aggregates() {
        let snapshot = summarize(
            &[],
            StatsPeriod::Days30,
            20_010 * DAY_SECS,
            &crate::presentation::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.plays, 0);
        assert!(snapshot.timeline.is_empty());
        assert_eq!(snapshot.hours, [0; 24]);
    }

    #[test]
    fn ranks_group_by_track_identity_not_title() {
        let mut first = record(20_010, 9, "Song", "A", 100);
        first.provider_id = "id-1".into();
        first.dedup_key = "Song|A".into();
        let mut same_title = record(20_010, 10, "Song", "B", 200);
        same_title.provider_id = "id-2".into();
        same_title.dedup_key = "Song|B".into();
        let snapshot = summarize(
            &[first, same_title],
            StatsPeriod::Days30,
            20_010 * DAY_SECS + 23 * 3600,
            &crate::presentation::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.tracks.len(), 2);
        assert_eq!(snapshot.unique_tracks, 2);
        assert_eq!(snapshot.tracks[0].label, "Song");
        assert_eq!(snapshot.tracks[0].id, "id-2");
    }
}
