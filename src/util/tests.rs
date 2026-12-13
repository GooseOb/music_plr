use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Track;

    #[test]
    fn fuzzy_score_rewards_exact_and_prefix_matches() {
        let query = FuzzyQuery::new("play");
        let exact = query.score("play").unwrap();
        let prefix = query.score("playlist").unwrap();
        let scattered = query.score("p l a y").unwrap();
        assert!(exact > prefix, "{exact} <= {prefix}");
        assert!(prefix > scattered, "{prefix} <= {scattered}");
    }

    #[test]
    fn fuzzy_score_ignores_case_and_accents() {
        assert_eq!(
            FuzzyQuery::new("motör").score("Motorhead"),
            FuzzyQuery::new("motor").score("Motorhead")
        );
    }

    #[test]
    fn formats_count_boundaries() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_234), "1.2K");
        assert_eq!(format_count(9_999), "10.0K");
        assert_eq!(format_count(12_345), "12.3K");
        assert_eq!(format_count(841_000), "841.0K");
        assert_eq!(format_count(999_499), "999.5K");
        assert_eq!(format_count(999_500), "1.0M");
        assert_eq!(format_count(1_234_567), "1.2M");
        assert_eq!(format_count(949_999_999), "950.0M");
        assert_eq!(format_count(1_000_000_000), "1.0B");
        assert_eq!(format_count(1_234_567_891), "1.2B");
    }

    #[test]
    fn format_bytes_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_bytes(1536 * 1024), "1.5 MB");
    }

    #[test]
    fn format_duration_units() {
        for (secs, expected) in [
            (0, "--:--"),
            (30, "0:30"),
            (59, "0:59"),
            (60, "1:00"),
            (90, "1:30"),
            (369, "6:09"),
            (3600, "60:00"),
        ] {
            assert_eq!(format_duration(secs).as_ref(), expected);
        }
    }

    #[test]
    fn version_compares_numerically() {
        assert!(version_gt("2026.11.23", "2026.08.19"));
        assert!(version_gt("2026.11.23.232746", "2026.11.23"));
        assert!(version_gt("2027.01.01", "2026.12.31"));
        assert!(version_gt("v1.10.0", "1.9.0"));
        assert!(!version_gt("2026.08.19", "2026.11.23"));
        assert!(!version_gt("2026.08.19", "2026.08.19"));
        assert!(!version_gt("1.7.0", "v1.7.0"));
    }

    fn matched(query: &str, text: &str) -> bool {
        FuzzyQuery::new(query).matches(text)
    }

    #[test]
    fn fuzzy_match_basic_cases() {
        for (query, text, expected) in [
            ("hello", "hello", true),
            ("hlo", "hello", true),
            ("hlo", "Hello World", true),
            ("", "anything", true),
            ("xyz", "hello", false),
            ("HELLO", "hello", true),
            ("HeLlO", "HELLO", true),
            ("ell", "hello", true),
            ("leh", "hello", false),
        ] {
            assert_eq!(matched(query, text), expected, "{query} vs {text}");
        }
    }

    #[test]
    fn fuzzy_match_ignores_accents() {
        assert!(matched("bjork", "Björk"));
        assert!(matched("motörhead", "Motorhead"));
        assert!(matched("sao paulo", "São Paulo"));
        assert!(matched("zolc", "Żółć"));
        assert!(matched("smorrebrod", "Smørrebrød"));
        assert!(matched("strasse", "Straße"));
        assert!(matched("piotr", "Piotr Łukasz"));
    }

    #[test]
    fn fuzzy_match_transliterates_cyrillic() {
        assert!(matched("kino", "Кино"));
        assert!(matched("zemfira", "Земфира"));
        assert!(matched("mumiy troll", "Мумий Тролль"));
        assert!(matched("korolev", "Королёв"));
        assert!(matched("yolka", "Ёлка"));
        assert!(matched("tolstoi", "Толстой"));
        assert!(matched("tolstoy", "Толстой"));
        assert!(matched("kharkiv", "Харків"));
        assert!(matched("kyiv", "Київ"));
        assert!(matched("minsk", "Мінск"));
        assert!(matched("tchaikovsky", "Чайковский"));
        assert!(matched("chekhov", "Чехов"));
        assert!(matched("кот", "kot"));
        assert!(matched("кино", "Kino"));
    }

    #[test]
    fn fuzzy_match_ignores_normalization() {
        let composed = "café";
        let decomposed = "cafe\u{301}";
        assert!(matched(composed, decomposed));
        assert!(matched(decomposed, composed));
        assert!(matched("cafe", decomposed));
    }

    #[test]
    fn fuzzy_match_keeps_distinct_letters_apart() {
        assert!(!matched("cat", "dog"));
        assert!(!matched("kot", "корова"));
        assert!(!matched("kot", "κοτ"));
    }

    #[test]
    fn remove_at_multiple() {
        let mut v = vec![0, 1, 2, 3, 4];
        assert_eq!(remove_at(&mut v, &[1, 3]), 2);
        assert_eq!(v, vec![0, 2, 4]);
    }

    #[test]
    fn remove_at_unsorted_and_dedup() {
        let mut v = vec![0, 1, 2, 3, 4];
        assert_eq!(remove_at(&mut v, &[3, 0, 3, 99]), 2);
        assert_eq!(v, vec![1, 2, 4]);
    }

    #[test]
    fn shuffle_permutes_and_is_seed_stable() {
        let mut items: Vec<usize> = (0..32).collect();
        shuffle(&mut items, 42);
        let mut sorted = items.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..32).collect::<Vec<_>>());
        assert_ne!(items, (0..32).collect::<Vec<_>>());

        let mut same: Vec<usize> = (0..32).collect();
        shuffle(&mut same, 42);
        assert_eq!(items, same);

        let mut other: Vec<usize> = (0..32).collect();
        shuffle(&mut other, 43);
        assert_ne!(items, other);
    }

    #[test]
    fn shuffle_leaves_tiny_lists_alone() {
        let mut empty: [u8; 0] = [];
        shuffle(&mut empty, 7);
        let mut one = [9u8];
        shuffle(&mut one, 7);
        assert_eq!(one, [9]);
    }

    #[test]
    fn remap_removed_indices_drops_and_shifts() {
        let mut selection = vec![0, 1, 3, 5];
        remap_removed_indices(&mut selection, &[1, 2]);
        assert_eq!(selection, [0, 1, 3]);

        let mut selection = vec![2];
        remap_removed_indices(&mut selection, &[2]);
        assert!(selection.is_empty());

        let mut selection = vec![0, 4];
        remap_removed_indices(&mut selection, &[]);
        assert_eq!(selection, [0, 4]);
    }

    #[test]
    fn remap_reinserted_indices_restores_the_original_positions() {
        let mut selection = vec![0, 1, 3, 5];
        remap_removed_indices(&mut selection, &[1, 2]);
        remap_reinserted_indices(&mut selection, &[1, 2]);
        assert_eq!(selection, [0, 3, 5]);

        let mut selection = vec![2];
        remap_removed_indices(&mut selection, &[1, 3]);
        remap_reinserted_indices(&mut selection, &[1, 3]);
        assert_eq!(selection, [2]);
    }

    #[test]
    fn probe_duration_missing_file() {
        assert_eq!(
            try_probe_duration("/nonexistent/path/file.mp3").unwrap_or(0),
            0
        );
    }

    fn make_tracks(count: usize) -> Vec<Track> {
        (0..count)
            .map(|i| {
                let mut providers = std::collections::HashMap::new();
                providers.insert(
                    crate::providers::ProviderId::YouTube,
                    crate::types::ProviderTrack {
                        id: format!("id{i}"),
                        url: format!("url{i}"),
                        artist_ids: Vec::new(),
                        duration: 10,
                        thumbnail: String::new(),
                        album: None,
                        play_count: 0,
                        genres: Vec::new(),
                    },
                );
                Track {
                    title: format!("Track {i}"),
                    artists: vec!["Artist".into()],
                    genres: Vec::new(),
                    source: crate::providers::ProviderId::YouTube,
                    providers,
                }
            })
            .collect()
    }

    #[test]
    fn move_single_row_to_end_reports_landing() {
        let mut tracks = make_tracks(5); // [id0, id1, id2, id3, id4]
        let (adjusted_drop, moved) = move_items(&mut tracks, 5, &[1]);
        assert_eq!(tracks_ids(&tracks), ["id0", "id2", "id3", "id4", "id1"]);
        assert_eq!(adjusted_drop, 4);
        assert_eq!(moved, 1);
    }

    #[test]
    fn move_single_not_selected_remaps_selection() {
        let mut tracks = make_tracks(5);
        let selection = vec![1, 2];
        let new_sel = reorder_tracks(&mut tracks, 0, &[4], selection);
        assert_eq!(tracks_ids(&tracks), ["id4", "id0", "id1", "id2", "id3"]);
        assert_eq!(new_sel, [2, 3]);
    }

    #[test]
    fn move_single_selected_remaps_selection() {
        let mut tracks = make_tracks(5);
        let selection = vec![1, 2];
        let new_sel = reorder_tracks(&mut tracks, 0, &[2], selection);
        assert_eq!(tracks_ids(&tracks), ["id2", "id0", "id1", "id3", "id4"]);
        assert_eq!(new_sel, [0, 2]);
    }

    #[test]
    fn move_multiple_selected_remaps_selection() {
        let mut tracks = make_tracks(6);
        let selection = vec![1, 2, 4];
        let new_sel = reorder_tracks(&mut tracks, 5, &[1, 2], selection);
        assert_eq!(
            tracks_ids(&tracks),
            ["id0", "id3", "id4", "id1", "id2", "id5"]
        );
        assert_eq!(new_sel, [2, 3, 4]);
    }

    #[test]
    fn move_non_selected_above_selection() {
        let mut tracks = make_tracks(5);
        let selection = vec![2, 3];
        let new_sel = reorder_tracks(&mut tracks, 4, &[0], selection);
        assert_eq!(tracks_ids(&tracks), ["id1", "id2", "id3", "id0", "id4"]);
        assert_eq!(new_sel, [1, 2]);
    }

    #[test]
    fn move_non_selected_between_selected() {
        let mut tracks = make_tracks(6);
        let selection = vec![1, 3, 4];
        let new_sel = reorder_tracks(&mut tracks, 2, &[0], selection);
        assert_eq!(
            tracks_ids(&tracks),
            ["id1", "id0", "id2", "id3", "id4", "id5"]
        );
        assert_eq!(new_sel, [0, 3, 4]);
    }

    #[test]
    fn empty_selection_returns_empty() {
        let mut tracks = make_tracks(3);
        let new_sel = reorder_tracks(&mut tracks, 0, &[1], Vec::new());
        assert!(new_sel.is_empty());
    }

    #[test]
    fn move_all_selected_to_front() {
        let mut tracks = make_tracks(5);
        let selection = vec![0, 1, 2, 3, 4];
        let new_sel = reorder_tracks(&mut tracks, 4, &[0, 1, 2, 3, 4], selection);
        assert_eq!(tracks_ids(&tracks), ["id0", "id1", "id2", "id3", "id4"]);
        assert_eq!(new_sel, [0, 1, 2, 3, 4]);
    }

    fn tracks_ids(tracks: &[Track]) -> Vec<&str> {
        tracks
            .iter()
            .map(|t| {
                t.provider_id(crate::providers::ProviderId::YouTube)
                    .unwrap_or("")
            })
            .collect()
    }

    #[test]
    fn urlencode_keeps_unreserved() {
        assert_eq!(urlencode("abc-XYZ_0189.~"), "abc-XYZ_0189.~");
    }

    #[test]
    fn file_segments_cannot_escape_a_directory() {
        assert_eq!(file_segment("a/b/../c"), "a%2Fb%2F..%2Fc");
        assert_eq!(file_segment("plain-_.9"), "plain-_.9");
        assert_eq!(file_segment("naïve"), "na%C3%AFve");
        assert_eq!(file_segment("a:b"), "a%3Ab");
    }

    #[test]
    fn urlencode_space_becomes_plus() {
        assert_eq!(urlencode("daft punk"), "daft+punk");
    }

    #[test]
    fn urlencode_reserved_chars() {
        assert_eq!(urlencode("a+b&c=d#e"), "a%2Bb%26c%3Dd%23e");
        assert_eq!(urlencode("?/:"), "%3F%2F%3A");
        assert_eq!(urlencode("%"), "%25");
    }

    #[test]
    fn urlencode_multibyte_utf8() {
        assert_eq!(urlencode("café"), "caf%C3%A9");
        assert_eq!(
            urlencode("初音ミク"),
            "%E5%88%9D%E9%9F%B3%E3%83%9F%E3%82%AF"
        );
    }
}
