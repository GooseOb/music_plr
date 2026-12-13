use std::collections::{HashMap, HashSet};

use chrono::{Datelike, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    app::{DateInputAction, DateSide},
    data::listening_history::{PlayEndReason, PlayRecord},
    i18n::{date_from_secs, stats_date_label, DateGranularity, Strings},
    providers::ProviderId,
};

const DAY_SECS: u64 = 86_400;

pub type SnapshotKey = (StatsPeriod, Option<u64>, u64, u64);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatsPeriod {
    Today,
    Days7,
    #[default]
    Days30,
    Months12,
    AllTime,
    Custom {
        from: u64,
        to: u64,
    },
}

impl StatsPeriod {
    pub const ALL: [Self; 6] = [
        Self::Today,
        Self::Days7,
        Self::Days30,
        Self::Months12,
        Self::AllTime,
        Self::Custom { from: 0, to: 0 },
    ];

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

    pub fn range(self, now: u64) -> (u64, u64) {
        let today = now / DAY_SECS * DAY_SECS;
        match self {
            Self::Today => (today, now.max(today)),
            Self::Days7 => (today.saturating_sub(6 * DAY_SECS), now),
            Self::Days30 => (today.saturating_sub(29 * DAY_SECS), now),
            Self::Months12 => (now.saturating_sub(365 * DAY_SECS), now),
            Self::AllTime => (0, now),
            Self::Custom { from, to } => (from.min(to), to.max(from).min(now)),
        }
    }

    pub fn is_custom(self) -> bool {
        matches!(self, Self::Custom { .. })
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BucketKind {
    Hour,
    #[default]
    Day,
    Week,
    Month,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimeBucket {
    pub start: u64,
    pub end: u64,
    pub label: String,
    pub secs: u64,
    pub plays: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub label: String,
    pub detail: String,
    pub source: Option<ProviderId>,
    pub id: String,
    pub secs: u64,
    pub plays: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderRank {
    pub provider: ProviderId,
    pub secs: u64,
    pub plays: usize,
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

fn day_start(secs: u64) -> u64 {
    secs / DAY_SECS * DAY_SECS
}

fn week_start(secs: u64) -> u64 {
    date_from_secs(secs).map_or_else(
        || day_start(secs),
        |date| {
            let days = u64::from(date.weekday().num_days_from_monday());
            day_start(secs).saturating_sub(days * DAY_SECS)
        },
    )
}

fn month_start(secs: u64) -> u64 {
    date_from_secs(secs).map_or_else(
        || day_start(secs),
        |date| {
            Utc.with_ymd_and_hms(date.year(), date.month(), 1, 0, 0, 0)
                .single()
                .map_or_else(|| day_start(secs), |start| start.timestamp() as u64)
        },
    )
}

fn bucket_start(kind: BucketKind, secs: u64) -> u64 {
    match kind {
        BucketKind::Hour => secs / 3600 * 3600,
        BucketKind::Day => day_start(secs),
        BucketKind::Week => week_start(secs),
        BucketKind::Month => month_start(secs),
    }
}

fn bucket_label(kind: BucketKind, start: u64, strings: &Strings) -> String {
    let granularity = match kind {
        BucketKind::Hour => DateGranularity::Hour,
        BucketKind::Day | BucketKind::Week => DateGranularity::Day,
        BucketKind::Month => DateGranularity::Month,
    };
    stats_date_label(start, granularity, strings)
}

fn bucket_kind(span: u64) -> BucketKind {
    if span <= 2 * DAY_SECS {
        BucketKind::Hour
    } else if span <= 62 * DAY_SECS {
        BucketKind::Day
    } else if span <= 400 * DAY_SECS {
        BucketKind::Week
    } else {
        BucketKind::Month
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum RankKey {
    Id(String),
    Label(String),
}

#[derive(Default)]
struct RankAcc {
    label: String,
    detail: String,
    source: Option<ProviderId>,
    id: String,
    secs: u64,
    plays: usize,
}

fn rank(
    records: &[&PlayRecord],
    key: impl Fn(&PlayRecord) -> Option<(String, String, Option<ProviderId>, String)>,
) -> Vec<Ranked> {
    let mut by_key: HashMap<RankKey, RankAcc> = HashMap::new();
    for record in records {
        let Some((label, detail, source, id)) = key(record) else {
            continue;
        };
        let map_key = if id.is_empty() {
            RankKey::Label(label.clone())
        } else {
            RankKey::Id(id.clone())
        };
        let entry = by_key.entry(map_key).or_insert_with(|| RankAcc {
            label,
            detail,
            source,
            id,
            ..Default::default()
        });
        entry.secs += u64::from(record.listened_secs);
        entry.plays += 1;
    }
    let mut ranked: Vec<Ranked> = by_key
        .into_values()
        .map(|acc| Ranked {
            label: acc.label,
            detail: acc.detail,
            source: acc.source,
            id: acc.id,
            secs: acc.secs,
            plays: acc.plays,
        })
        .collect();
    ranked.sort_by(|a, b| b.secs.cmp(&a.secs).then(b.plays.cmp(&a.plays)));
    ranked.truncate(10);
    ranked
}

#[derive(Default)]
struct Aggregates {
    plays: usize,
    listened_secs: u64,
    completed: usize,
    tracks: HashSet<String>,
    artists: HashSet<String>,
    albums: HashSet<String>,
    days: HashMap<u64, u64>,
    hours: [u64; 24],
    buckets: HashMap<u64, (u64, usize)>,
    providers: HashMap<ProviderId, (u64, usize)>,
}

fn aggregate(selected: &[&PlayRecord], kind: BucketKind) -> Aggregates {
    let mut agg = Aggregates::default();
    for record in selected {
        let secs = u64::from(record.listened_secs);
        agg.plays += 1;
        agg.listened_secs += secs;
        if record.end_reason == PlayEndReason::Completed {
            agg.completed += 1;
        }
        agg.tracks.insert(record.dedup_key.clone());
        for artist in &record.artists {
            agg.artists.insert(artist.clone());
        }
        if let Some(album) = &record.album {
            if !album.name.is_empty() {
                agg.albums.insert(album.name.clone());
            }
        }
        *agg.days.entry(day_start(record.started_at)).or_default() += secs;
        if let Some(date) = date_from_secs(record.started_at) {
            agg.hours[date.hour() as usize] += secs;
        }
        let bucket = agg
            .buckets
            .entry(bucket_start(kind, record.started_at))
            .or_default();
        bucket.0 += secs;
        bucket.1 += 1;
        let provider = agg.providers.entry(record.source).or_default();
        provider.0 += secs;
        provider.1 += 1;
    }
    agg
}

fn streaks(days: &HashMap<u64, u64>, now: u64) -> (usize, usize) {
    let mut sorted: Vec<u64> = days.keys().copied().collect();
    sorted.sort_unstable();
    let mut longest = 0;
    let mut run = 0;
    let mut previous = None;
    for day in &sorted {
        run = if previous.is_some_and(|prev| *day == prev + DAY_SECS) {
            run + 1
        } else {
            1
        };
        longest = longest.max(run);
        previous = Some(*day);
    }
    let tail = sorted.last().copied().unwrap_or(0);
    let current = if tail == day_start(now) || tail + DAY_SECS == day_start(now) {
        run
    } else {
        0
    };
    (longest, current)
}

fn timeline(
    buckets: &HashMap<u64, (u64, usize)>,
    now: u64,
    kind: BucketKind,
    strings: &Strings,
) -> Vec<TimeBucket> {
    let mut sorted: Vec<u64> = buckets.keys().copied().collect();
    sorted.sort_unstable();
    sorted
        .iter()
        .enumerate()
        .map(|(index, start)| TimeBucket {
            start: *start,
            end: sorted.get(index + 1).copied().unwrap_or(now + 1),
            label: bucket_label(kind, *start, strings),
            secs: buckets[start].0,
            plays: buckets[start].1,
        })
        .collect()
}

fn rank_providers(providers: HashMap<ProviderId, (u64, usize)>) -> Vec<ProviderRank> {
    let mut ranked: Vec<ProviderRank> = providers
        .into_iter()
        .map(|(provider, (secs, plays))| ProviderRank {
            provider,
            secs,
            plays,
        })
        .collect();
    ranked.sort_by(|a, b| b.secs.cmp(&a.secs).then(b.plays.cmp(&a.plays)));
    ranked
}

pub fn summarize(
    records: &[PlayRecord],
    period: StatsPeriod,
    now: u64,
    strings: &Strings,
) -> StatsSnapshot {
    let (from, to) = period.range(now);
    let selected: Vec<&PlayRecord> = records
        .iter()
        .filter(|record| record.started_at >= from && record.started_at <= to)
        .collect();
    let kind = bucket_kind(to.saturating_sub(from));
    if selected.is_empty() {
        return StatsSnapshot {
            bucket_kind: kind,
            ..Default::default()
        };
    }

    let agg = aggregate(&selected, kind);
    let mut snapshot = StatsSnapshot {
        bucket_kind: kind,
        hours: agg.hours,
        ..Default::default()
    };
    snapshot.plays = agg.plays;
    snapshot.listened_secs = agg.listened_secs;
    snapshot.completed = agg.completed;
    snapshot.unique_tracks = agg.tracks.len();
    snapshot.unique_artists = agg.artists.len();
    snapshot.unique_albums = agg.albums.len();
    snapshot.avg_secs = snapshot.listened_secs / u64::try_from(snapshot.plays).unwrap_or(1);
    snapshot.completion_pct = snapshot.completed as f32 * 100.0 / snapshot.plays as f32;
    snapshot.active_days = agg.days.len();
    snapshot.best_day = agg
        .days
        .iter()
        .max_by_key(|(_, secs)| **secs)
        .map(|(day, secs)| (bucket_label(BucketKind::Day, *day, strings), *secs));
    let (longest, current) = streaks(&agg.days, now);
    snapshot.longest_streak = longest;
    snapshot.current_streak = current;
    snapshot.timeline = timeline(&agg.buckets, now, kind, strings);
    snapshot.artists = rank(&selected, |record| {
        record.artists.first().map(|name| {
            let id = record.artist_ids.first().cloned().unwrap_or_default();
            let source = (!id.is_empty()).then_some(record.source);
            (name.clone(), String::new(), source, id)
        })
    });
    snapshot.tracks = rank(&selected, |record| {
        let source = (!record.provider_id.is_empty()).then_some(record.source);
        Some((
            record.title.clone(),
            record.artists.join(", "),
            source,
            record.provider_id.clone(),
        ))
    });
    snapshot.albums = rank(&selected, |record| {
        record.album.as_ref().map(|album| {
            let source = (!album.id.is_empty()).then_some(record.source);
            (
                if album.name.is_empty() {
                    String::new()
                } else {
                    album.name.clone()
                },
                record.artists.join(", "),
                source,
                album.id.clone(),
            )
        })
    });
    snapshot.genres = rank(&selected, |record| {
        record
            .genres
            .first()
            .map(|genre| (genre.clone(), String::new(), None, String::new()))
    });
    snapshot.providers = rank_providers(agg.providers);
    snapshot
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

pub fn bucket_detail(bucket: &TimeBucket, strings: &Strings) -> String {
    format!(
        "{} · {} · {}",
        bucket.label,
        (strings.n_plays)(bucket.plays as u64),
        duration_text(bucket.secs, strings)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
            &crate::i18n::en::STRINGS,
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
            &crate::i18n::en::STRINGS,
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
            &crate::i18n::en::STRINGS,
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
            &crate::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.bucket_kind, BucketKind::Hour);
        assert_eq!(snapshot.timeline[0].label, "09:00");
    }

    #[test]
    fn an_empty_period_has_no_aggregates() {
        let snapshot = summarize(
            &[],
            StatsPeriod::Days30,
            20_010 * DAY_SECS,
            &crate::i18n::en::STRINGS,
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
            &crate::i18n::en::STRINGS,
        );
        assert_eq!(snapshot.tracks.len(), 2);
        assert_eq!(snapshot.unique_tracks, 2);
        assert_eq!(snapshot.tracks[0].label, "Song");
        assert_eq!(snapshot.tracks[0].id, "id-2");
    }
}
