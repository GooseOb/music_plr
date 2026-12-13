#[cfg(test)]
mod tests {
    use crate::{
        app::{MusicPlayer, ViewData, ViewKind},
        data::{
            config,
            custom_providers::{self, CustomProviderKind},
            server_playlists::{ServerPlaylistEntry, ServerPlaylistId},
        },
        providers::{ErrorKind, ProviderError, ServerPlaylist},
        types::Track,
    };

    /// Trades the test servers into the registry for the body's duration, then
    /// restores whatever was registered before it.
    fn with_test_server(body: impl FnOnce()) {
        let _guard = custom_providers::test_registry();
        body();
    }

    fn provider() -> crate::providers::ProviderId {
        crate::providers::ProviderId::Custom(CustomProviderKind::Subsonic, 9)
    }

    fn track(id: &str) -> Track {
        Track::from_provider(
            provider(),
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

    fn target() -> ServerPlaylistId {
        ServerPlaylistId {
            provider: provider(),
            id: "pl".into(),
        }
    }

    fn s3_provider() -> crate::providers::ProviderId {
        crate::providers::ProviderId::Custom(CustomProviderKind::S3, 8)
    }

    fn s3_target() -> ServerPlaylistId {
        ServerPlaylistId {
            provider: s3_provider(),
            id: "pl".into(),
        }
    }

    /// A player whose single pane shows a server playlist holding `ids`.
    fn player_with_playlist(ids: &[&str]) -> MusicPlayer {
        player_with_playlist_of(provider(), ids)
    }

    fn player_with_s3_playlist(ids: &[&str]) -> MusicPlayer {
        player_with_playlist_of(s3_provider(), ids)
    }

    fn player_with_playlist_of(
        provider: crate::providers::ProviderId,
        ids: &[&str],
    ) -> MusicPlayer {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.server_playlists.entries.clear();
        p.server_playlists.replace_provider(
            provider,
            &[ServerPlaylist {
                id: "pl".into(),
                name: "Server".into(),
                thumbnail: String::new(),
                track_count: ids.len(),
            }],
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
        view.set_tracks(ids.iter().map(|id| track(id)).collect());
        p.reset_test_pane(vec![view]);
        p
    }

    fn titles(p: &MusicPlayer) -> Vec<String> {
        p.view_data()
            .tracks()
            .iter()
            .map(|t| t.title.clone())
            .collect()
    }

    fn count(p: &MusicPlayer) -> Option<usize> {
        count_for(p, &target())
    }

    fn count_for(p: &MusicPlayer, target: &ServerPlaylistId) -> Option<usize> {
        p.server_playlists
            .get(target)
            .map(|entry| entry.track_count)
    }

    fn fail(p: &mut MusicPlayer) {
        fail_for(p, &target());
    }

    fn fail_for(p: &mut MusicPlayer, target: &ServerPlaylistId) {
        settle_for(
            p,
            target,
            Err(ProviderError::new(ErrorKind::Unavailable, "gone")),
        );
    }

    /// Answer the newest write still in flight, the way the background thread
    /// would.
    fn settle(
        p: &mut MusicPlayer,
        result: Result<crate::app::ServerPlaylistChange, ProviderError>,
    ) {
        settle_for(p, &target(), result);
    }

    fn settle_for(
        p: &mut MusicPlayer,
        target: &ServerPlaylistId,
        result: Result<crate::app::ServerPlaylistChange, ProviderError>,
    ) {
        let write_id = *p
            .server_playlist_writes
            .keys()
            .max()
            .expect("a write in flight");
        let _ = p.apply_server_playlist_write(write_id, target, result);
    }

    #[test]
    fn added_tracks_show_up_before_the_write_lands() {
        let mut p = player_with_playlist(&["a"]);
        let _ = p.add_tracks_to_server_playlist(target(), vec![track("b")]);

        assert_eq!(titles(&p), ["Track a", "Track b"]);
        assert_eq!(count(&p), Some(2));
        // The write and the inverse of what it changed are tracked together.
        assert!(p.server_playlist_write_pending(&target()));
    }

    #[test]
    fn a_failed_add_rolls_the_rows_and_count_back() {
        let mut p = player_with_playlist(&["a"]);
        p.view_data_mut().selection = vec![0];
        let _ = p.add_tracks_to_server_playlist(target(), vec![track("b")]);
        fail(&mut p);

        assert_eq!(titles(&p), ["Track a"]);
        assert_eq!(count(&p), Some(1));
        assert_eq!(p.view_data().selection, [0]);
        assert!(!p.server_playlist_write_pending(&target()));
    }

    #[test]
    fn a_failed_write_leaves_a_sibling_write_alone() {
        let mut p = player_with_playlist(&["a"]);
        let _ = p.add_tracks_to_server_playlist(target(), vec![track("b")]);
        let first = *p.server_playlist_writes.keys().min().expect("a write");
        let _ = p.add_tracks_to_server_playlist(target(), vec![track("c")]);

        let error = ProviderError::new(ErrorKind::Unavailable, "gone");
        let _ = p.apply_server_playlist_write(first, &target(), Err(error));

        // Only the failed append is undone; the other write is still in flight
        // and keeps its rows.
        assert_eq!(titles(&p), ["Track a", "Track c"]);
        assert_eq!(count(&p), Some(2));
        assert!(p.server_playlist_write_pending(&target()));
    }

    #[test]
    fn inserted_tracks_land_at_the_drop_position() {
        let mut p = player_with_s3_playlist(&["a", "b"]);
        let _guard = custom_providers::test_registry();
        p.view_data_mut().selection = vec![1];
        let _ = p.insert_tracks_into_server_playlist(s3_target(), vec![track("x")], 1);

        assert_eq!(titles(&p), ["Track a", "Track x", "Track b"]);
        assert_eq!(count_for(&p, &s3_target()), Some(3));
        assert_eq!(p.view_data().selection, [2]);
    }

    #[test]
    fn a_failed_insert_rolls_the_rows_and_selection_back() {
        let mut p = player_with_s3_playlist(&["a", "b"]);
        let _guard = custom_providers::test_registry();
        p.view_data_mut().selection = vec![1];
        let _ = p.insert_tracks_into_server_playlist(s3_target(), vec![track("x")], 1);
        fail_for(&mut p, &s3_target());

        assert_eq!(titles(&p), ["Track a", "Track b"]);
        assert_eq!(count_for(&p, &s3_target()), Some(2));
        assert_eq!(p.view_data().selection, [1]);
    }

    #[test]
    fn adding_to_a_snapshot_playlist_prepends() {
        let mut p = player_with_s3_playlist(&["a", "b"]);
        let _guard = custom_providers::test_registry();
        let _ = p.add_tracks_to_server_playlist(s3_target(), vec![track("x")]);

        assert_eq!(titles(&p), ["Track x", "Track a", "Track b"]);
        assert_eq!(count_for(&p, &s3_target()), Some(3));
    }

    #[test]
    fn pasting_into_a_server_playlist_prepends_the_clipboard() {
        let mut p = player_with_s3_playlist(&["a", "b"]);
        let _guard = custom_providers::test_registry();
        p.clipboard = vec![track("x")];
        let _ = p.handle_paste_clipboard();

        assert_eq!(titles(&p), ["Track x", "Track a", "Track b"]);
        assert_eq!(count_for(&p, &s3_target()), Some(3));
    }

    #[test]
    fn a_dropped_server_playlist_becomes_a_local_playlist() {
        use crate::app::interaction::{DropTarget, Pressed, PressedDrag};

        let mut p = player_with_playlist(&["a"]);
        p.playlists.playlists.clear();
        p.drag.pressed = Some(PressedDrag {
            what: Pressed::ServerPlaylist(target()),
            origin: iced::Point::ORIGIN,
        });
        p.drag.drag_active = true;
        p.drag.drop_target = Some(DropTarget::Playlist(0));

        let _ = p.handle_left_release();

        // The tracks arrive from the server afterwards, exactly like a card
        // dropped on the local list: the playlist exists first, then fills.
        assert_eq!(p.playlists.playlists.len(), 1);
        assert_eq!(p.playlists.playlists[0].name, "Server");
        assert!(p.playlists.playlists[0].tracks.is_empty());
    }

    #[test]
    fn a_created_playlist_lands_in_the_index_with_its_count() {
        let mut p = player_with_playlist(&["a"]);
        with_test_server(|| {
            let created = ServerPlaylistId {
                provider: provider(),
                id: String::new(),
            };
            let write_id = p.request_ids.next();
            let _ = p.apply_server_playlist_write(
                write_id,
                &created,
                Ok(crate::app::ServerPlaylistChange::Created {
                    id: "new".into(),
                    name: "New".into(),
                    track_count: 7,
                    thumbnail: String::new(),
                }),
            );

            let entry = p.server_playlists.get(&ServerPlaylistId {
                provider: provider(),
                id: "new".into(),
            });
            assert_eq!(entry.map(|entry| entry.track_count), Some(7));
        });
    }

    #[test]
    fn a_track_the_server_cannot_address_is_not_shown() {
        let mut p = player_with_playlist(&["a"]);
        let foreign = Track::from_provider(
            crate::providers::ProviderId::YouTube,
            "y".into(),
            "https://example.com/y".into(),
            String::from("YouTube"),
            "Artist",
            10,
            String::new(),
            None,
            None,
        );
        let _ = p.add_tracks_to_server_playlist(target(), vec![foreign]);

        assert_eq!(titles(&p), ["Track a"]);
        assert_eq!(count(&p), Some(1));
    }

    #[test]
    fn removed_rows_leave_the_page_at_once_and_come_back_on_failure() {
        let mut p = player_with_playlist(&["a", "b", "c"]);
        let _guard = custom_providers::test_registry();
        p.view_data_mut().selection = vec![0, 2];
        let pane = p.session.focused;
        p.remove_from_server_playlist(pane, &[1]);

        assert_eq!(titles(&p), ["Track a", "Track c"]);
        assert_eq!(count(&p), Some(2));
        assert_eq!(p.view_data().selection, [0, 1]);

        fail(&mut p);

        assert_eq!(titles(&p), ["Track a", "Track b", "Track c"]);
        assert_eq!(count(&p), Some(3));
        assert_eq!(p.view_data().selection, [0, 2]);
    }

    #[test]
    fn a_failed_reorder_restores_the_old_order() {
        let mut p = player_with_playlist(&["a", "b", "c"]);
        let _guard = custom_providers::test_registry();
        let pane = p.session.focused;
        p.view_data_mut().selection = vec![0];

        let positions = p.handle_reorder_tracks_selected(pane, 3, &[0]);
        assert_eq!(titles(&p), ["Track b", "Track c", "Track a"]);
        assert_eq!(positions, [2]);

        fail(&mut p);

        assert_eq!(titles(&p), ["Track a", "Track b", "Track c"]);
        assert_eq!(p.view_data().selection, [0]);
    }

    #[test]
    fn a_failed_rename_restores_the_name_everywhere() {
        let mut p = player_with_playlist(&["a"]);
        let _guard = custom_providers::test_registry();
        p.handle_server_playlist_rename(p.session.focused, " Renamed ");

        // The rename is optimistic: the index record and the open page show
        // the typed name at once.
        assert_eq!(p.server_playlist_name(&target()), "Renamed");
        assert_eq!(
            p.server_playlists
                .get(&target())
                .map(|entry| entry.name.clone()),
            Some("Renamed".to_string())
        );
        match &p.view_data().kind {
            ViewKind::PlaylistView(reference) => assert_eq!(reference.name, "Renamed"),
            other => panic!("expected server playlist view, got {other:?}"),
        }

        // The write waits out the debounce; answering its failure puts the
        // name back everywhere.
        let target = target();
        p.pending_server_renames
            .get_mut(&target)
            .expect("a typed rename")
            .due = std::time::Instant::now();
        p.flush_server_playlist_renames();

        fail(&mut p);

        assert_eq!(p.server_playlist_name(&target), "Server");
        assert_eq!(
            p.server_playlists
                .get(&target)
                .map(|entry| entry.name.clone()),
            Some("Server".to_string())
        );
        match &p.view_data().kind {
            ViewKind::PlaylistView(reference) => assert_eq!(reference.name, "Server"),
            other => panic!("expected server playlist view, got {other:?}"),
        }
    }

    #[test]
    fn typed_renames_debounce_into_one_server_write() {
        let mut p = player_with_playlist(&["a"]);
        let _guard = custom_providers::test_registry();
        for name in ["R", "Re", "Renamed"] {
            p.handle_server_playlist_rename(p.session.focused, name);
        }

        // Nothing went out while the typing was under way.
        assert!(p.server_playlist_writes.is_empty());
        let target = target();
        assert_eq!(p.server_playlist_name(&target), "Renamed");

        p.pending_server_renames
            .get_mut(&target)
            .expect("a typed rename")
            .due = std::time::Instant::now();
        p.flush_server_playlist_renames();

        // One write carries the name as it read when the typing stopped, and
        // its success keeps the optimistic state as is.
        assert_eq!(p.server_playlist_writes.len(), 1);
        settle(
            &mut p,
            Ok(crate::app::ServerPlaylistChange::Renamed("Renamed".into())),
        );
        assert_eq!(p.server_playlist_name(&target), "Renamed");
        assert!(p.pending_server_renames.is_empty());
    }

    #[test]
    fn deleting_a_playlist_drops_its_typed_rename() {
        let mut p = player_with_playlist(&["a"]);
        let _guard = custom_providers::test_registry();
        p.handle_server_playlist_rename(p.session.focused, "R");
        assert!(p.pending_server_renames.contains_key(&target()));

        let write_id = p.request_ids.next();
        let _ = p.apply_server_playlist_write(
            write_id,
            &target(),
            Ok(crate::app::ServerPlaylistChange::Deleted),
        );

        assert!(p.pending_server_renames.is_empty());
    }

    #[test]
    fn a_successful_write_keeps_the_optimistic_state() {
        let mut p = player_with_playlist(&["a"]);
        let _ = p.add_tracks_to_server_playlist(target(), vec![track("b")]);

        settle(
            &mut p,
            Ok(crate::app::ServerPlaylistChange::Added {
                added: 1,
                skipped: 0,
            }),
        );

        assert_eq!(titles(&p), ["Track a", "Track b"]);
        assert_eq!(count(&p), Some(2));
        assert!(p.server_playlist_writes.is_empty());
    }

    #[test]
    fn the_index_row_keeps_its_place_after_a_rollback() {
        let mut p = player_with_playlist(&["a"]);
        p.server_playlists.replace_provider(
            provider(),
            &[
                ServerPlaylist {
                    id: "first".into(),
                    name: "First".into(),
                    thumbnail: String::new(),
                    track_count: 1,
                },
                ServerPlaylist {
                    id: "pl".into(),
                    name: "Server".into(),
                    thumbnail: String::new(),
                    track_count: 1,
                },
            ],
        );
        assert_eq!(
            p.server_playlists.entries.last(),
            Some(&ServerPlaylistEntry::new(
                provider(),
                ServerPlaylist {
                    id: "pl".into(),
                    name: "Server".into(),
                    thumbnail: String::new(),
                    track_count: 1,
                },
            ))
        );

        let _ = p.add_tracks_to_server_playlist(target(), vec![track("b")]);
        fail(&mut p);

        let order: Vec<&str> = p
            .server_playlists
            .entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect();
        assert_eq!(order, ["first", "pl"]);
    }

    #[test]
    fn a_stale_index_request_lets_the_next_refresh_through() {
        let mut p = player_with_playlist(&["a"]);

        p.server_playlists_requested
            .insert(provider(), std::time::Instant::now());
        assert!(p.server_playlist_index_busy(provider()));

        let stale = std::time::Instant::now()
            .checked_sub(crate::app::update::server_playlists::INDEX_REQUEST_TIMEOUT)
            .expect("the timeout fits in an instant");
        p.server_playlists_requested.insert(provider(), stale);
        assert!(!p.server_playlist_index_busy(provider()));
    }
}
