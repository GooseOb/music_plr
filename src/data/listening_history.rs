use serde::{Deserialize, Serialize};

use crate::{providers::ProviderId, types::Track};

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
    pub album: Option<crate::types::TrackAlbum>,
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

impl super::JsonStore for ListeningHistory {
    const FILE: &'static str = "listening_history.json";
    const LOCATION: super::StoreLocation = super::StoreLocation::Data;

    #[cfg(test)]
    fn load() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TrackAlbum;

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
