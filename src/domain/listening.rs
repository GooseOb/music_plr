//! Listening context: play records, the history aggregate and the statistics
//! derived from them.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};

use super::{catalog::ProviderId, library::Track};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayEndReason {
    Completed,
    Skipped,
    Stopped,
    AppClosed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayRecord {
    pub track_key: String,
    #[serde(default)]
    pub provider_id: String,
    pub dedup_key: String,
    pub title: String,
    pub artists: Vec<String>,
    pub artist_ids: Vec<String>,
    pub album: Option<super::catalog::TrackAlbum>,
    pub genres: Vec<String>,
    pub source: ProviderId,
    pub duration_secs: u32,
    pub started_at: u64,
    pub ended_at: u64,
    pub listened_secs: u32,
    pub end_reason: PlayEndReason,
}

impl PlayRecord {
    pub fn from_track(track: &Track, started_at: u64) -> Self {
        let source = track.source;
        Self {
            track_key: track.cache_key(),
            provider_id: track.primary_id().to_string(),
            dedup_key: track.dedup_key(),
            title: track.title.clone(),
            artists: track.artists.clone(),
            artist_ids: track.provider_artist_ids(source).to_vec(),
            album: track.album().cloned(),
            genres: track
                .all_genres()
                .into_iter()
                .map(|genre| genre.name)
                .collect(),
            source,
            duration_secs: track.duration(),
            started_at,
            ended_at: started_at,
            listened_secs: 0,
            end_reason: PlayEndReason::Stopped,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListeningHistory {
    pub records: Vec<PlayRecord>,
    #[serde(skip)]
    revision: u64,
}

impl ListeningHistory {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn time_range(&self) -> Option<(u64, u64)> {
        let (first, rest) = self.records.split_first()?;
        Some(rest.iter().fold(
            (first.started_at, first.started_at),
            |(from, to), record| (from.min(record.started_at), to.max(record.started_at)),
        ))
    }

    pub fn append(&mut self, record: PlayRecord) {
        self.records.insert(0, record);
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.records.clear();
        self.revision = self.revision.wrapping_add(1);
    }
}

pub const DAY_SECS: u64 = 86_400;

/// Window a statistics page shows.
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

/// Granularity of one bar in the timeline chart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BucketKind {
    Hour,
    #[default]
    Day,
    Week,
    Month,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeBucket {
    pub start: u64,
    pub end: u64,
    pub secs: u64,
    pub plays: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    pub label: String,
    pub detail: String,
    pub source: Option<ProviderId>,
    pub id: String,
    pub secs: u64,
    pub plays: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRank {
    pub provider: ProviderId,
    pub secs: u64,
    pub plays: usize,
}

/// Everything the statistics page shows, with raw timestamps and unlocalized
/// names: the presentation layer formats labels from it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListeningSummary {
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
    /// Start of the day with the most listening time, and that time.
    pub best_day: Option<(u64, u64)>,
    pub bucket_kind: BucketKind,
    pub timeline: Vec<TimeBucket>,
    pub hours: [u64; 24],
    pub artists: Vec<Ranked>,
    pub tracks: Vec<Ranked>,
    pub albums: Vec<Ranked>,
    pub genres: Vec<Ranked>,
    pub providers: Vec<ProviderRank>,
}

fn day_start(secs: u64) -> u64 {
    secs / DAY_SECS * DAY_SECS
}

fn date_from_secs(secs: u64) -> Option<chrono::DateTime<Utc>> {
    chrono::DateTime::from_timestamp(i64::try_from(secs).unwrap_or(i64::MAX), 0)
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

fn timeline(buckets: &HashMap<u64, (u64, usize)>, now: u64) -> Vec<TimeBucket> {
    let mut sorted: Vec<u64> = buckets.keys().copied().collect();
    sorted.sort_unstable();
    sorted
        .iter()
        .enumerate()
        .map(|(index, start)| TimeBucket {
            start: *start,
            end: sorted.get(index + 1).copied().unwrap_or(now + 1),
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

/// Aggregate `records` inside `period` into the numbers the statistics page
/// shows. Labels are left to the presentation layer.
pub fn summarize(records: &[PlayRecord], period: StatsPeriod, now: u64) -> ListeningSummary {
    let (from, to) = period.range(now);
    let selected: Vec<&PlayRecord> = records
        .iter()
        .filter(|record| record.started_at >= from && record.started_at <= to)
        .collect();
    let kind = bucket_kind(to.saturating_sub(from));
    if selected.is_empty() {
        return ListeningSummary {
            bucket_kind: kind,
            ..Default::default()
        };
    }

    let agg = aggregate(&selected, kind);
    let mut summary = ListeningSummary {
        bucket_kind: kind,
        hours: agg.hours,
        plays: agg.plays,
        listened_secs: agg.listened_secs,
        completed: agg.completed,
        unique_tracks: agg.tracks.len(),
        unique_artists: agg.artists.len(),
        unique_albums: agg.albums.len(),
        active_days: agg.days.len(),
        best_day: agg
            .days
            .iter()
            .max_by_key(|(_, secs)| **secs)
            .map(|(day, secs)| (*day, *secs)),
        timeline: timeline(&agg.buckets, now),
        ..Default::default()
    };
    summary.avg_secs = summary.listened_secs / u64::try_from(summary.plays).unwrap_or(1);
    summary.completion_pct = summary.completed as f32 * 100.0 / summary.plays as f32;
    let (longest, current) = streaks(&agg.days, now);
    summary.longest_streak = longest;
    summary.current_streak = current;
    summary.artists = rank(&selected, |record| {
        record.artists.first().map(|name| {
            let id = record.artist_ids.first().cloned().unwrap_or_default();
            let source = (!id.is_empty()).then_some(record.source);
            (name.clone(), String::new(), source, id)
        })
    });
    summary.tracks = rank(&selected, |record| {
        let source = (!record.provider_id.is_empty()).then_some(record.source);
        Some((
            record.title.clone(),
            record.artists.join(", "),
            source,
            record.provider_id.clone(),
        ))
    });
    summary.albums = rank(&selected, |record| {
        record.album.as_ref().map(|album| {
            let source = (!album.id.is_empty()).then_some(record.source);
            (
                album.name.clone(),
                record.artists.join(", "),
                source,
                album.id.clone(),
            )
        })
    });
    summary.genres = rank(&selected, |record| {
        record
            .genres
            .first()
            .map(|genre| (genre.clone(), String::new(), None, String::new()))
    });
    summary.providers = rank_providers(agg.providers);
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::catalog::TrackAlbum;
    #[test]
    fn the_time_range_spans_the_oldest_and_newest_records() {
        let mut history = ListeningHistory::default();
        assert_eq!(history.time_range(), None);
        for started_at in [300, 100, 200] {
            history.records.push(PlayRecord {
                track_key: "demo".into(),
                provider_id: String::new(),
                dedup_key: "demo".into(),
                title: "Demo".into(),
                artists: vec![],
                artist_ids: vec![],
                album: None,
                genres: vec![],
                source: ProviderId::YouTube,
                duration_secs: 60,
                started_at,
                ended_at: started_at + 60,
                listened_secs: 60,
                end_reason: PlayEndReason::Completed,
            });
        }
        assert_eq!(history.time_range(), Some((100, 300)));
    }

    #[test]
    fn a_record_keeps_a_snapshot_of_the_track() {
        let track = Track::from_provider(
            ProviderId::YouTube,
            "abc".into(),
            "https://example.com/watch?v=abc".into(),
            "Song",
            "Artist",
            180,
            "",
            Some(TrackAlbum {
                name: "Album".into(),
                id: "al-1".into(),
            }),
            Some("ar-1".into()),
        );
        let record = PlayRecord::from_track(&track, 1000);

        assert_eq!(record.title, "Song");
        assert_eq!(record.dedup_key, "Song|Artist");
        assert_eq!(record.duration_secs, 180);
        assert_eq!(record.album.as_ref().unwrap().name, "Album");
        assert_eq!(record.started_at, 1000);
    }

    #[test]
    fn a_record_round_trips_through_json() {
        let track = Track::from_provider(
            ProviderId::YouTube,
            "demo-id".into(),
            String::new(),
            "Song",
            "Artist",
            200,
            "",
            None,
            None,
        );
        let record = PlayRecord::from_track(&track, 1000);
        let json = serde_json::to_string(&record).unwrap();
        let loaded: PlayRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.provider_id, "demo-id");
        assert_eq!(loaded.track_key, record.track_key);
        assert_eq!(loaded.end_reason, PlayEndReason::Stopped);
    }

    #[test]
    fn appending_and_clearing_bump_the_revision() {
        let mut history = ListeningHistory::default();
        let revision = history.revision();
        history.append(PlayRecord::from_track(&Track::default(), 1));
        assert_eq!(history.revision(), revision + 1);
        history.clear();
        assert_eq!(history.revision(), revision + 2);
        assert!(history.records.is_empty());
    }
}

#[cfg(test)]
mod stats_tests {
    use super::*;

    fn record(day: u64, hour: u32, title: &str, secs: u32) -> PlayRecord {
        PlayRecord {
            track_key: title.to_string(),
            provider_id: title.to_string(),
            dedup_key: title.to_string(),
            title: title.to_string(),
            artists: vec!["Artist".to_string()],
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
    fn periods_window_back_from_now() {
        let now = 20_010 * DAY_SECS + 23 * 3600;
        assert_eq!(StatsPeriod::Today.range(now), (20_010 * DAY_SECS, now));
        assert_eq!(StatsPeriod::Days7.range(now).0, 20_004 * DAY_SECS);
        assert_eq!(StatsPeriod::Days30.range(now).0, 19_981 * DAY_SECS);
        assert_eq!(
            StatsPeriod::Months12.range(now),
            (now - 365 * DAY_SECS, now)
        );
        assert_eq!(StatsPeriod::AllTime.range(now), (0, now));
        assert_eq!(
            StatsPeriod::Custom { from: 5, to: 1 }.range(now),
            (1, 5),
            "a reversed custom range is ordered, not rejected"
        );
    }

    #[test]
    fn spans_choose_the_bucket_granularity() {
        assert_eq!(bucket_kind(DAY_SECS), BucketKind::Hour);
        assert_eq!(bucket_kind(30 * DAY_SECS), BucketKind::Day);
        assert_eq!(bucket_kind(100 * DAY_SECS), BucketKind::Week);
        assert_eq!(bucket_kind(500 * DAY_SECS), BucketKind::Month);
    }

    #[test]
    fn the_summary_keeps_raw_time_ranges_and_streaks() {
        let now = 20_010 * DAY_SECS + 23 * 3600;
        let records = [
            record(20_008, 9, "A", 60),
            record(20_009, 9, "B", 120),
            record(20_010, 23, "C", 180),
        ];
        let summary = summarize(&records, StatsPeriod::Days30, now);
        assert_eq!(summary.plays, 3);
        assert_eq!(summary.best_day, Some((20_010 * DAY_SECS, 180)));
        assert_eq!(summary.longest_streak, 3);
        assert_eq!(summary.current_streak, 3);
        assert_eq!(summary.timeline.len(), 3);
        assert_eq!(summary.tracks[0].id, "C");
        assert_eq!(summary.providers[0].provider, ProviderId::YouTube);
    }
}
