use std::collections::HashMap;

use super::{track::GenreSource, *};
use crate::providers::ProviderId;

fn make_track(id: &str, url: &str) -> Track {
    let mut t = Track {
        title: format!("Track {id}"),
        artists: vec!["Artist".into()],
        genres: Vec::new(),
        source: ProviderId::YouTube,
        providers: HashMap::new(),
    };
    t.set_provider(
        ProviderId::YouTube,
        ProviderTrack {
            id: id.into(),
            url: url.into(),
            artist_ids: Vec::new(),
            duration: 10,
            thumbnail: String::new(),
            album: None,
            play_count: 0,
            genres: Vec::new(),
        },
    );
    t
}

#[test]
fn multiple_artists_keep_ids_aligned_and_clickable() {
    let track = Track::from_provider_artists(
        ProviderId::YouTube,
        "id".into(),
        "url".into(),
        "Title",
        vec!["A".into(), "A".into(), String::new(), "B".into()],
        0,
        String::new(),
        None,
        vec![
            "yt-a".into(),
            "duplicate".into(),
            "unnamed".into(),
            "yt-b".into(),
        ],
    );

    assert_eq!(track.artists, ["A", "B"]);
    assert_eq!(
        track.provider_artist_ids(ProviderId::YouTube),
        ["yt-a", "yt-b"]
    );
    assert_eq!(track.artist_target(1), Some(("yt-b", ProviderId::YouTube)));
    assert_eq!(track.primary_artist(), "A");
    assert_eq!(track.artist_text(), "A, B");
}

#[test]
fn legacy_single_artist_fields_migrate_to_lists() {
    let legacy = r#"{"title":"T","artist":"A, B","source":"YouTube",
        "providers":{"YouTube":{"id":"x","url":"u","artist_id":"yt-a",
        "duration":0,"thumbnail":"","album":null}}}"#;
    let track: Track = serde_json::from_str(legacy).unwrap();
    assert_eq!(track.artists, ["A, B"]);
    assert_eq!(track.provider_artist_ids(ProviderId::YouTube), ["yt-a"]);

    let saved = serde_json::to_value(&track).unwrap();
    assert!(saved.get("artist").is_none());
    assert_eq!(saved["artists"][0], "A, B");
    assert!(saved["providers"]["YouTube"].get("artist_id").is_none());
    assert_eq!(saved["providers"]["YouTube"]["artist_ids"][0], "yt-a");
}

#[test]
fn play_queue_advance_and_restore_previous() {
    let mut q = PlayQueue::new();
    q.tracks = vec![
        make_track("1", "url1"),
        make_track("2", "url2"),
        make_track("3", "url3"),
    ];
    assert_eq!(
        q.current().map(|t| t.provider_id(ProviderId::YouTube)),
        Some(Some("1"))
    );

    assert!(q.advance());
    assert_eq!(
        q.current().map(|t| t.provider_id(ProviderId::YouTube)),
        Some(Some("2"))
    );

    let t1 = make_track("1", "url1");
    q.record_played(&t1, 50);
    q.restore_previous(0);
    assert_eq!(
        q.current().map(|t| t.provider_id(ProviderId::YouTube)),
        Some(Some("1"))
    );

    assert!(q.advance());
    assert_eq!(
        q.current().map(|t| t.provider_id(ProviderId::YouTube)),
        Some(Some("2"))
    );
    assert!(q.advance());
    assert_eq!(
        q.current().map(|t| t.provider_id(ProviderId::YouTube)),
        Some(Some("3"))
    );
    assert!(q.advance());
    assert!(q.current().is_none());
    assert!(!q.advance());
}

#[test]
fn shuffle_upcoming_keeps_the_current_track_first() {
    let mut q = PlayQueue::new();
    q.tracks = (0..12)
        .map(|i| make_track(&i.to_string(), &format!("url{i}")))
        .collect();
    q.shuffle_upcoming(7);

    assert_eq!(
        q.current().and_then(|t| t.provider_id(ProviderId::YouTube)),
        Some("0")
    );
    let mut ids: Vec<&str> = q
        .tracks
        .iter()
        .filter_map(|t| t.provider_id(ProviderId::YouTube))
        .collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        ["0", "1", "10", "11", "2", "3", "4", "5", "6", "7", "8", "9"]
    );
}

#[test]
fn play_queue_empty() {
    let mut q = PlayQueue::new();
    assert!(q.current().is_none());
    assert!(!q.advance());
    assert!(q.current().is_none());
}

#[test]
fn restore_previous_drains_through_pos() {
    let mut q = PlayQueue::new();
    q.tracks = vec![make_track("9", "url9")];
    for id in ["1", "2", "3"] {
        q.record_played(&make_track(id, &format!("url{id}")), 50);
    }
    // Most-recent-first: [3, 2, 1]. Restoring index 1 drops "3" and
    // brings back "2", leaving "1" in history.
    q.restore_previous(1);
    assert_eq!(
        q.current().map(|t| t.provider_id(ProviderId::YouTube)),
        Some(Some("2"))
    );
    let recent: Vec<_> = q
        .recently_played
        .iter()
        .map(|t| t.provider_id(ProviderId::YouTube).unwrap_or(""))
        .collect();
    assert_eq!(recent, vec!["1"]);
}

#[test]
fn record_played_order_and_dedup() {
    let mut q = PlayQueue::new();
    let t1 = make_track("1", "url1");
    let t2 = make_track("2", "url2");
    let t3 = make_track("3", "url3");

    q.record_played(&t1, 50);
    q.record_played(&t2, 50);
    q.record_played(&t3, 50);

    assert_eq!(q.recently_played.len(), 3);
    assert_eq!(
        q.recently_played[0].provider_id(ProviderId::YouTube),
        Some("3")
    );
    assert_eq!(
        q.recently_played[2].provider_id(ProviderId::YouTube),
        Some("1")
    );

    q.record_played(&t2, 50);
    assert_eq!(q.recently_played.len(), 3);
    assert_eq!(
        q.recently_played[0].provider_id(ProviderId::YouTube),
        Some("2")
    );
    assert_eq!(
        q.recently_played[1].provider_id(ProviderId::YouTube),
        Some("3")
    );
    assert_eq!(
        q.recently_played[2].provider_id(ProviderId::YouTube),
        Some("1")
    );
}

#[test]
fn remove_recent_at_unsorted_and_dedup() {
    let mut q = PlayQueue::new();
    for i in 1..=5 {
        q.recently_played
            .push_back(make_track(&i.to_string(), &format!("url{i}")));
    }
    assert_eq!(q.remove_recent_at(&[3, 0, 3, 99]), 2);
    let ids: Vec<_> = q
        .recently_played
        .iter()
        .map(|t| t.provider_id(ProviderId::YouTube).unwrap_or(""))
        .collect();
    assert_eq!(ids, vec!["2", "3", "5"]);
}

#[test]
fn record_played_truncates_to_max() {
    let mut q = PlayQueue::new();
    for i in 1..=60 {
        q.record_played(&make_track(&i.to_string(), &format!("url{i}")), 50);
    }
    assert_eq!(q.recently_played.len(), 50);
    assert_eq!(
        q.recently_played[0].provider_id(ProviderId::YouTube),
        Some("60")
    );
    assert_eq!(
        q.recently_played[49].provider_id(ProviderId::YouTube),
        Some("11")
    );
}

#[test]
fn cache_key_uses_slug_prefix() {
    let track = make_track("abc123", "url");
    assert_eq!(track.cache_key(), "youtube:abc123");
    assert_eq!(
        ProviderId::SoundCloud.cache_key("abc123"),
        "soundcloud:abc123"
    );
    assert_eq!(ProviderId::LastFm.cache_key("x"), "lastfm:x");
}

#[test]
fn same_identity_matches_cache_key_equality() {
    let a = make_track("abc123", "url");
    let b = make_track("abc123", "other-url");
    assert!(a.same_identity(&b));

    let mut same_id_other_source = a.clone();
    same_id_other_source.source = ProviderId::SoundCloud;
    assert!(!a.same_identity(&same_id_other_source));

    let other_id = make_track("def456", "url");
    assert!(!a.same_identity(&other_id));
}

#[test]
fn web_url_prefers_the_source_provider_then_any_carrier() {
    let mut t = make_track("abc123", "https://youtube.com/watch?v=abc123");
    assert_eq!(
        t.web_url().as_deref(),
        Some("https://youtube.com/watch?v=abc123")
    );

    // MusicBrainz carries no url, so the page is built from the MBID.
    t.set_provider(
        ProviderId::MusicBrainz,
        ProviderTrack {
            id: "mbid-1".into(),
            ..Default::default()
        },
    );
    assert_eq!(
        t.web_url().as_deref(),
        Some("https://youtube.com/watch?v=abc123")
    );
    t.source = ProviderId::MusicBrainz;
    assert_eq!(
        t.web_url().as_deref(),
        Some("https://musicbrainz.org/track/mbid-1")
    );

    // No page anywhere: a Bandcamp source with a direct MP3 url.
    let mut bc = Track {
        title: "T".into(),
        artists: vec!["A".into()],
        genres: Vec::new(),
        source: ProviderId::Bandcamp,
        providers: HashMap::new(),
    };
    bc.set_provider(
        ProviderId::Bandcamp,
        ProviderTrack {
            id: "12345".into(),
            url: "https://t4.bcbits.com/stream/abc/file.mp3".into(),
            ..Default::default()
        },
    );
    assert_eq!(bc.web_url(), None);
}

#[test]
fn queue_tab_serde() {
    let json = r#"{"tracks":[],"recently_played":[],"queue_tab":"RecentlyPlayed"}"#;
    let q: PlayQueue = serde_json::from_str(json).unwrap();
    assert_eq!(q.queue_tab, QueueTab::RecentlyPlayed);

    let serialized = serde_json::to_string(&q).unwrap();
    let restored: PlayQueue = serde_json::from_str(&serialized).unwrap();
    assert_eq!(restored.queue_tab, QueueTab::RecentlyPlayed);
}

#[test]
fn genres_normalize_and_merge_sources() {
    let mut track = make_track("genres", "");
    track.set_genres(["Hip-Hop", "hip hop", " Indie Rock "]);
    assert_eq!(track.genres, ["hip hop", "indie rock"]);

    track.set_provider_genres(ProviderId::YouTube, ["HIP HOP", "Ambient", "hip-hop"]);
    track.set_provider(ProviderId::MusicBrainz, ProviderTrack::default());
    track.set_provider_genres(ProviderId::MusicBrainz, ["HipHop", "Trip-Hop"]);

    let genres = track.all_genres();
    assert_eq!(
        genres.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
        ["ambient", "hip hop", "indie rock", "trip hop"]
    );
    let hip_hop = genres.iter().find(|g| g.name == "hip hop").unwrap();
    assert_eq!(
        hip_hop.sources,
        [
            GenreSource::Manual,
            GenreSource::Provider(ProviderId::YouTube),
            GenreSource::Provider(ProviderId::MusicBrainz),
        ]
    );
}

#[test]
fn genres_default_when_missing_from_saved_json() {
    let track: Track =
        serde_json::from_str(r#"{"title":"T","artists":["A"],"source":"youtube","providers":{}}"#)
            .unwrap();
    assert!(track.genres.is_empty());
    assert!(track.all_genres().is_empty());
}
