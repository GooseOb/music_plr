#[cfg(test)]
mod tests {
    use crate::{
        app::{
            interaction::{HoverTarget, TrackPos},
            pane::{QUEUE_PANE_ID, RECENT_PANE_ID},
            Message, MusicPlayer, ViewData, ViewKind,
        },
        data::config,
        providers::ProviderId,
        types::Track,
    };

    fn player_with_playlists(names: &[&str]) -> MusicPlayer {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.server_playlists.entries.clear();
        p.playlists.playlists.clear();
        for n in names {
            p.playlists.create(n);
        }
        p.reset_test_pane(vec![ViewData::new_playlist(0, String::new())]);
        p
    }

    fn track_from(provider: ProviderId, id: &str) -> Track {
        Track::from_provider(
            provider,
            id.into(),
            format!("https://example.com/{id}"),
            format!("Track {id}"),
            "Artist",
            10,
            String::new(),
            None,
            None,
        )
    }

    fn track(id: &str) -> Track {
        track_from(ProviderId::YouTube, id)
    }

    fn hover(p: &mut MusicPlayer, pos: TrackPos) {
        p.drag.set_hovered(HoverTarget::Track(pos));
    }

    /// Search-incapable tracks never spawn a streamer in `play_track_internal`,
    /// keeping the test hermetic (same trick as the playlist-jump play test).
    fn unstreamable(id: &str) -> Track {
        track_from(ProviderId::MusicBrainz, id)
    }

    #[test]
    fn renaming_a_playlist_renames_every_view_of_it() {
        let mut p = player_with_playlists(&["A", "B"]);
        let pane = p.session.focused;
        // The history holds two views of the same playlist: the open one and
        // an older one Back would return to.
        p.pane_mut(pane).nav_history = vec![
            std::sync::Arc::new(ViewData::new_playlist(0, "A".into())),
            std::sync::Arc::new(ViewData::new_playlist(0, "A".into())),
        ];
        p.pane_mut(pane).nav_history_pos = 1;

        let _ = p.update(Message::RenamePlaylist(0, "  Renamed ".into()));

        assert_eq!(p.playlists.playlists[0].name, "Renamed");
        for view in &p.pane(pane).nav_history {
            assert_eq!(
                view.kind,
                ViewKind::Playlist(crate::app::view_data::PlaylistEntry {
                    index: 0,
                    name: "Renamed".into()
                })
            );
        }
    }

    #[test]
    fn renaming_to_a_blank_name_is_noop() {
        let mut p = player_with_playlists(&["A"]);
        let _ = p.update(Message::RenamePlaylist(0, "   ".into()));

        assert_eq!(p.playlists.playlists[0].name, "A");
    }

    #[test]
    fn previous_track_skips_trashed_recent() {
        let mut p = player_with_playlists(&["A"]);
        p.session.queue.tracks = vec![unstreamable("c")];
        p.trashbin.add_tracks([unstreamable("t")].iter());
        p.session.queue.recently_played = vec![unstreamable("t"), unstreamable("a")].into();
        p.previous_track();
        assert_eq!(
            p.session.queue.current().map(|t| t.title.clone()),
            Some("Track a".to_string())
        );
        assert!(p.session.queue.recently_played.is_empty());
    }

    #[test]
    fn previous_track_is_noop_when_all_recent_trashed() {
        let mut p = player_with_playlists(&["A"]);
        p.session.queue.tracks = vec![unstreamable("c")];
        p.trashbin.add_tracks([unstreamable("t")].iter());
        p.session.queue.recently_played = vec![unstreamable("t")].into();
        p.previous_track();
        assert_eq!(
            p.session.queue.current().map(|t| t.title.clone()),
            Some("Track c".to_string())
        );
        assert_eq!(p.session.queue.recently_played.len(), 1);
    }

    #[test]
    fn cycle_playlist_wraps_and_handles_empty() {
        let mut p = player_with_playlists(&["A", "B"]);
        let _ = p.cycle_playlist(1);
        assert!(matches!(
            &p.view_data().kind,
            ViewKind::Playlist(e) if e.index == 1
        ));
        let _ = p.cycle_playlist(1);
        assert!(matches!(
            &p.view_data().kind,
            ViewKind::Playlist(e) if e.index == 0
        ));
        let _ = p.cycle_playlist(-1);
        assert!(matches!(
            &p.view_data().kind,
            ViewKind::Playlist(e) if e.index == 1
        ));
        p.playlists.playlists.clear();
        let _ = p.cycle_playlist(1);
    }

    #[test]
    fn palette_confirm_plays_only_with_shift_held() {
        use crate::app::{palette::PaletteItem, Dialog};
        let mut p = player_with_playlists(&["A"]);
        // `new_with` restores the real on-disk session queue; drop it so the
        // test starts from an empty queue.
        p.session.queue.tracks.clear();
        // MusicBrainz is search-only: confirming play still fills the queue
        // but never spawns a streamer, keeping the test hermetic.
        p.playlists.playlists[0].tracks = vec![Track::from_provider(
            ProviderId::MusicBrainz,
            "x".into(),
            "https://example.com/x".into(),
            "Track x".to_string(),
            "Artist",
            10,
            String::new(),
            None,
            None,
        )];

        let select_playlist_row = |p: &mut MusicPlayer| {
            let pos = p
                .palette_rows()
                .iter()
                .position(|row| row.item == PaletteItem::Playlist(0))
                .expect("playlist row");
            if let Some(Dialog::Palette(palette)) = &mut p.dialog {
                palette.selected = pos;
            }
        };

        let _ = p.open_palette();
        select_playlist_row(&mut p);
        let _ = p.update(Message::Shortcut(crate::app::Shortcut::PaletteConfirm {
            play: false,
        }));
        assert!(matches!(
            &p.view_data().kind,
            ViewKind::Playlist(e) if e.index == 0
        ));
        assert!(p.session.queue.tracks.is_empty());

        let _ = p.open_palette();
        select_playlist_row(&mut p);
        let _ = p.update(Message::Shortcut(crate::app::Shortcut::PaletteConfirm {
            play: true,
        }));
        assert_eq!(p.session.queue.tracks.len(), 1);
        assert_eq!(p.session.queue.tracks[0].title, "Track x");
    }

    #[test]
    fn deleting_selected_playlist_keeps_view_valid() {
        let mut p = player_with_playlists(&["A", "B", "C"]);
        let pane = p.session.focused;
        p.pane_mut(pane).nav_history =
            vec![std::sync::Arc::new(ViewData::new_playlist(1, "B".into()))];
        p.pane_mut(pane).nav_history_pos = 0;

        // Delete the playlist currently being viewed (B at index 1).
        let _ = p.handle_delete_playlist(1);
        match &p.view_data().kind {
            ViewKind::Playlist(entry) => {
                assert_eq!(entry.index, 1);
                assert_eq!(entry.name, "C");
            }
            other => panic!("expected Playlist view, got {other:?}"),
        }

        // Deleting a playlist above the selected one shifts the selection down.
        let pane = p.session.focused;
        p.pane_mut(pane).nav_history =
            vec![std::sync::Arc::new(ViewData::new_playlist(1, "C".into()))];
        p.pane_mut(pane).nav_history_pos = 0;
        let _ = p.handle_delete_playlist(0);
        assert_eq!(
            p.view_data().kind,
            ViewKind::Playlist(crate::app::view_data::PlaylistEntry {
                index: 0,
                name: "C".into(),
            })
        );
    }

    #[test]
    fn deleting_last_playlist_navigates_away() {
        let mut p = player_with_playlists(&["A"]);
        let pane = p.session.focused;
        p.pane_mut(pane).nav_history =
            vec![std::sync::Arc::new(ViewData::new_playlist(0, "A".into()))];
        p.pane_mut(pane).nav_history_pos = 0;

        // Deleting the only playlist (while viewing it) must leave the
        // Playlist view rather than leaving it with no selection.
        let _ = p.handle_delete_playlist(0);
        assert!(p.playlists.playlists.is_empty());
        assert!(!matches!(p.view_data().kind, ViewKind::Playlist(_)));
    }

    #[test]
    fn reorder_playlist_moves_row_and_keeps_active_selection() {
        let mut p = player_with_playlists(&["A", "B", "C", "D"]);
        let pane = p.session.focused;
        p.pane_mut(pane).nav_history =
            vec![std::sync::Arc::new(ViewData::new_playlist(1, "B".into()))];
        p.pane_mut(pane).nav_history_pos = 0;

        // Drag playlist B (index 1) down to the end (insertion index 4).
        p.drag.drop_target =
            Some(crate::app::interaction::DropTarget::PlaylistReorder { from: 1, to: 4 });
        p.handle_playlist_drop();

        let names: Vec<&str> = p
            .playlists
            .playlists
            .iter()
            .map(|pl| pl.name.as_str())
            .collect();
        assert_eq!(names, vec!["A", "C", "D", "B"]);
        // The active view still points at B, now at index 3.
        assert_eq!(
            p.view_data().kind,
            ViewKind::Playlist(crate::app::view_data::PlaylistEntry {
                index: 3,
                name: "B".into(),
            })
        );
    }

    #[test]
    fn reordering_a_server_playlist_view_moves_its_rows() {
        let mut p = player_with_playlists(&["A"]);
        let _guard = crate::data::custom_providers::test_registry();
        let provider = ProviderId::Custom(
            crate::data::custom_providers::CustomProviderKind::Subsonic,
            9,
        );
        let mut view = ViewData {
            kind: ViewKind::PlaylistView(crate::app::view_data::PlaylistRef {
                id: "pl".into(),
                name: "Server".into(),
                provider,
                thumbnail: String::new(),
                url: String::new(),
            }),
            ..Default::default()
        };
        view.set_tracks(vec![track("a"), track("b"), track("c")]);
        p.reset_test_pane(vec![view]);
        let pane = p.session.focused;
        p.view_data_in_mut(pane).selection = vec![0];

        let positions = p.handle_reorder_tracks_selected(pane, 3, &[0]);

        let titles: Vec<&str> = p
            .view_data_in(pane)
            .tracks()
            .iter()
            .map(|t| t.title.as_str())
            .collect();
        assert_eq!(titles, ["Track b", "Track c", "Track a"]);
        assert_eq!(positions, [2]);
    }

    #[test]
    fn reorder_playlist_above_active_shifts_selection_down() {
        let mut p = player_with_playlists(&["A", "B", "C", "D"]);
        let pane = p.session.focused;
        p.pane_mut(pane).nav_history =
            vec![std::sync::Arc::new(ViewData::new_playlist(2, "C".into()))];
        p.pane_mut(pane).nav_history_pos = 0;

        // Drag D (index 3) up to the front (insertion index 0).
        p.drag.drop_target =
            Some(crate::app::interaction::DropTarget::PlaylistReorder { from: 3, to: 0 });
        p.handle_playlist_drop();

        let names: Vec<&str> = p
            .playlists
            .playlists
            .iter()
            .map(|pl| pl.name.as_str())
            .collect();
        assert_eq!(names, vec!["D", "A", "B", "C"]);
        // C was at index 2; a row moved in above it, so it shifts to index 3.
        assert_eq!(
            p.view_data().kind,
            ViewKind::Playlist(crate::app::view_data::PlaylistEntry {
                index: 3,
                name: "C".into(),
            })
        );
    }

    #[test]
    fn delete_key_removes_hovered_or_selected_tracks() {
        for (pane, ids, selected, hovered, expected) in [
            (
                QUEUE_PANE_ID,
                vec!["0", "1", "2"],
                vec![],
                1,
                vec!["Track 0", "Track 2"],
            ),
            (RECENT_PANE_ID, vec!["1", "2"], vec![0], 0, vec!["Track 2"]),
            (RECENT_PANE_ID, vec!["1", "2"], vec![], 1, vec!["Track 1"]),
        ] {
            let mut p = player_with_playlists(&["A"]);
            let tracks: Vec<_> = ids.iter().map(|id| track(id)).collect();
            if pane == QUEUE_PANE_ID {
                p.session.queue.tracks = tracks;
            } else {
                p.session.queue.recently_played = tracks.into();
            }
            p.recent_selected_indices = selected;
            hover(&mut p, TrackPos::new(hovered, pane));
            p.handle_delete_in_hovered_list();
            let titles: Vec<_> = if pane == QUEUE_PANE_ID {
                p.session
                    .queue
                    .tracks
                    .iter()
                    .map(|t| t.title.clone())
                    .collect()
            } else {
                p.session
                    .queue
                    .recently_played
                    .iter()
                    .map(|t| t.title.clone())
                    .collect()
            };
            assert_eq!(titles, expected);
        }
    }

    #[test]
    fn delete_key_in_search_view_is_noop() {
        let mut p = player_with_playlists(&["A"]);
        let pane = p.session.focused;
        p.pane_mut(pane).nav_history = vec![std::sync::Arc::new(ViewData::new_search(
            String::new(),
            ProviderId::YouTube,
            crate::providers::SearchScope::Songs,
        ))];
        p.pane_mut(pane).nav_history_pos = 0;
        p.view_data_mut().set_tracks(vec![track("1")]);
        p.view_data_mut().selection = vec![0];
        {
            let pane = p.session.focused;
            hover(&mut p, TrackPos::new(0, pane));
        };
        p.handle_delete_in_hovered_list();
        assert_eq!(p.view_tracks_in(p.session.focused).len(), 1);
        assert_eq!(p.selection_in(pane), &[0]);
    }

    #[test]
    fn delete_in_one_list_keeps_other_lists_selections() {
        let mut p = player_with_playlists(&["A"]);
        p.playlists.playlists[0].tracks = vec![track("a1"), track("a2")];
        p.session.queue.tracks = vec![track("0"), track("q1"), track("q2")];
        p.session.queue.recently_played = vec![track("r1"), track("r2")].into();
        p.view_data_mut().selection = vec![0];
        p.queue_selected_indices = vec![2];
        p.recent_selected_indices = vec![0];

        hover(&mut p, TrackPos::new(2, QUEUE_PANE_ID));
        p.handle_delete_in_hovered_list();

        assert!(p.selection_in(QUEUE_PANE_ID).is_empty());
        assert_eq!(p.selection_in(p.session.focused), &[0]);
        assert_eq!(p.selection_in(RECENT_PANE_ID), &[0]);
    }

    #[test]
    fn delete_in_recent_keeps_other_lists_selections() {
        let mut p = player_with_playlists(&["A"]);
        p.playlists.playlists[0].tracks = vec![track("a1"), track("a2")];
        p.session.queue.tracks = vec![track("0"), track("q1")];
        p.session.queue.recently_played = vec![track("r1"), track("r2")].into();
        p.view_data_mut().selection = vec![1];
        p.queue_selected_indices = vec![1];
        p.recent_selected_indices = vec![0];

        hover(&mut p, TrackPos::new(0, RECENT_PANE_ID));
        p.handle_delete_in_hovered_list();

        assert!(p.selection_in(RECENT_PANE_ID).is_empty());
        assert_eq!(p.selection_in(p.session.focused), &[1]);
        assert_eq!(p.selection_in(QUEUE_PANE_ID), &[1]);
    }

    #[test]
    fn copy_uses_hovered_list_selection() {
        for (pane, ids, selected, hovered, expected, active_selection) in [
            (
                QUEUE_PANE_ID,
                vec!["0", "q1", "q2"],
                vec![2],
                2,
                vec!["Track q2"],
                true,
            ),
            (
                QUEUE_PANE_ID,
                vec!["0", "q1"],
                vec![],
                1,
                vec!["Track q1"],
                false,
            ),
            (
                RECENT_PANE_ID,
                vec!["r1", "r2"],
                vec![1],
                1,
                vec!["Track r2"],
                false,
            ),
        ] {
            let mut p = player_with_playlists(&["A"]);
            if active_selection {
                p.playlists.playlists[0].tracks = vec![track("a1"), track("a2")];
                p.view_data_mut().selection = vec![0];
            }
            let tracks: Vec<_> = ids.iter().map(|id| track(id)).collect();
            if pane == QUEUE_PANE_ID {
                p.session.queue.tracks = tracks;
                p.queue_selected_indices = selected;
            } else {
                p.session.queue.recently_played = tracks.into();
                p.recent_selected_indices = selected;
            }
            hover(&mut p, TrackPos::new(hovered, pane));
            p.handle_copy_selected();
            let titles: Vec<_> = p.clipboard.iter().map(|t| t.title.clone()).collect();
            assert_eq!(titles, expected);
        }
    }

    #[test]
    fn paste_into_hovered_list() {
        for (pane, ids, clipboard, hovered, expected) in [
            (
                QUEUE_PANE_ID,
                vec!["0", "q1"],
                vec!["n1", "n2"],
                1,
                vec!["Track 0", "Track q1", "Track n1", "Track n2"],
            ),
            (RECENT_PANE_ID, vec!["r1"], vec!["n1"], 0, vec!["Track r1"]),
        ] {
            let mut p = player_with_playlists(&["A"]);
            let tracks: Vec<_> = ids.iter().map(|id| track(id)).collect();
            if pane == QUEUE_PANE_ID {
                p.session.queue.tracks = tracks;
            } else {
                p.session.queue.recently_played = tracks.into();
            }
            p.clipboard = clipboard.iter().map(|id| track(id)).collect();
            hover(&mut p, TrackPos::new(hovered, pane));
            let _ = p.handle_paste_clipboard();
            let titles: Vec<_> = if pane == QUEUE_PANE_ID {
                p.session
                    .queue
                    .tracks
                    .iter()
                    .map(|t| t.title.clone())
                    .collect()
            } else {
                p.session
                    .queue
                    .recently_played
                    .iter()
                    .map(|t| t.title.clone())
                    .collect()
            };
            assert_eq!(titles, expected);
            assert_eq!(p.clipboard.len(), clipboard.len());
        }
    }

    #[test]
    fn like_toggles_current_track_in_first_playlist() {
        let mut p = player_with_playlists(&["A", "B"]);
        p.session.queue.set_queue(vec![track("x")], 100);
        assert!(!p.is_current_track_liked());
        p.toggle_like_current_track();
        assert!(p.is_current_track_liked());
        assert_eq!(p.playlists.playlists[0].tracks.len(), 1);
        assert_eq!(p.playlists.playlists[0].tracks[0].title, "Track x");
        assert!(p.playlists.playlists[1].tracks.is_empty());
        p.toggle_like_current_track();
        assert!(!p.is_current_track_liked());
        assert!(p.playlists.playlists[0].tracks.is_empty());
        assert_eq!(p.playlists.playlists.len(), 2);
    }

    #[test]
    fn like_without_playlists_creates_liked_songs() {
        let mut p = player_with_playlists(&[]);
        p.session.queue.set_queue(vec![track("x")], 100);
        p.toggle_like_current_track();
        assert_eq!(p.playlists.playlists.len(), 1);
        assert_eq!(p.playlists.playlists[0].name, p.strings.liked_songs);
        assert_eq!(p.playlists.playlists[0].tracks.len(), 1);
        assert!(p.is_current_track_liked());
    }

    #[test]
    fn like_without_current_track_is_noop() {
        let mut p = player_with_playlists(&["A"]);
        p.session.queue.tracks.clear();
        p.toggle_like_current_track();
        assert!(!p.is_current_track_liked());
        assert!(p.playlists.playlists[0].tracks.is_empty());
    }

    #[test]
    fn paste_into_search_view_is_noop_and_keeps_clipboard() {
        let mut p = player_with_playlists(&["A"]);
        let pane = p.session.focused;
        p.pane_mut(pane).nav_history = vec![std::sync::Arc::new(ViewData::new_search(
            String::new(),
            ProviderId::YouTube,
            crate::providers::SearchScope::Songs,
        ))];
        p.pane_mut(pane).nav_history_pos = 0;
        p.view_data_mut().set_tracks(vec![track("1")]);
        p.clipboard = vec![track("n1")];
        hover(&mut p, TrackPos::new(0, pane));
        let _ = p.handle_paste_clipboard();
        assert!(p.playlists.playlists[0].tracks.is_empty());
    }
}
