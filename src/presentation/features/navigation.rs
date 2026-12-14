use crate::{
    domain::catalog::SearchScope,
    presentation::{
        model::{
            interaction::TrackPos,
            pane::{PaneId, SplitDir, MAX_PANES},
            Dialog, PaletteMode, ViewKind,
        },
        ui::ids::track_list_id,
        update::{is_main_pane, pane_first_index, Message, MusicPlayer, Task, ViewData},
    },
};

impl MusicPlayer {
    pub fn can_navigate_back(&self, pane: PaneId) -> bool {
        self.pane(pane).can_navigate_back()
    }

    pub fn can_navigate_forward(&self, pane: PaneId) -> bool {
        self.pane(pane).can_navigate_forward()
    }

    fn sync_search_query(&mut self, pane: PaneId) {
        if let ViewKind::Search(s) = &self.view_data_in(pane).kind {
            let query = s.query.clone();
            self.pane_mut(pane).search_query = query;
        }
    }

    pub(super) fn sync_search_scope(&mut self, pane: PaneId) {
        if let ViewKind::Search(s) = &self.view_data_in(pane).kind {
            let scope = SearchScope::from(&s.tab);
            self.pane_mut(pane).search_scope = scope;
        }
    }

    pub(super) fn sync_search_provider(&mut self, pane: PaneId) {
        if let ViewKind::Search(s) = &self.view_data_in(pane).kind {
            let provider = s.provider;
            self.pane_mut(pane).search_provider = provider;
        }
    }

    /// Run the side effects that follow the current history entry changing.
    /// The entry already lives at `nav_history[nav_history_pos]`, so nothing
    /// has to be copied back into the pane.
    pub(super) fn after_nav_change(&mut self, pane: PaneId) -> Task<Message> {
        let lyrics_task = self.enter_lyrics_view(pane);
        // Scroll position is stored relative to the main track_list scrollable.
        // (Queue view uses a different Id and is not navigated via history.)
        let y = self.view_data_in(pane).scroll;
        if matches!(&self.view_data_in(pane).kind, ViewKind::Home(_)) {
            self.bounds.forget_home_rails(pane);
        }
        self.sync_search_query(pane);
        self.sync_search_scope(pane);
        self.sync_search_provider(pane);
        self.sync_downloads_view(pane);
        let home_task = self.start_home(pane, false);

        iced::widget::operation::scroll_to::<Message>(
            track_list_id(pane),
            iced::widget::operation::AbsoluteOffset { x: 0.0, y },
        )
        .chain(home_task)
        .chain(lyrics_task)
    }

    pub(super) fn sync_downloads_view(&mut self, pane: PaneId) {
        if matches!(self.view_data_in(pane).kind, ViewKind::Downloads) {
            let tracks = self
                .download_registry
                .tracks()
                .into_iter()
                .cloned()
                .collect();
            self.view_data_in_mut(pane).set_tracks(tracks);
        }
    }

    /// Replace the current view, recording the destination as a *new* history
    /// slot while leaving `nav_history[pos]` (the outgoing view) intact, so
    /// overwriting the live slot never clobbers the entry Back can return to.
    pub(crate) fn push_new_view(&mut self, pane: PaneId, data: ViewData) -> Task<Message> {
        // Showing content in a pane focuses it (click-to-focus for drill-downs,
        // search, radio, and playlist jumps).
        self.session.focused = pane;
        // A Home page rebuilds its rails from the top, so offsets remembered
        // from the last visit are dropped rather than misplacing the next
        // card menu.
        if matches!(data.kind, ViewKind::Home(_)) {
            self.bounds.forget_home_rails(pane);
        }
        let p = self.pane_mut(pane);
        p.nav_history.truncate(p.nav_history_pos + 1);
        p.nav_history.push(std::sync::Arc::new(data));
        if p.nav_history.len() > 20 {
            p.nav_history.remove(0);
        }
        p.nav_history_pos = p.nav_history.len() - 1;
        let lyrics_task = self.enter_lyrics_view(pane);
        self.capture_bounds_task().chain(lyrics_task)
    }

    pub fn handle_navigate_to(&mut self, pane: PaneId, data: ViewData) -> Task<Message> {
        if self.view_data_in(pane).same_kind(&data) {
            return Task::none();
        }
        // Capture the live query into the outgoing `Search` entry (if any) so
        // Back navigation restores it.
        let live_query = self.pane(pane).search_query.clone();
        if let ViewKind::Search(s) = &mut self.view_data_in_mut(pane).kind {
            s.query = live_query;
        }
        self.drag.cleanup();

        // Push the destination as a fresh slot; the outgoing view stays at the
        // previous position.
        let nav_task = self.push_new_view(pane, data);
        self.sync_search_query(pane);
        self.sync_search_scope(pane);
        self.sync_search_provider(pane);
        self.sync_downloads_view(pane);

        self.seed_active_view_thumbnails(pane);
        self.save_session();
        let home_task = self.start_home(pane, false);
        nav_task.chain(home_task)
    }

    pub fn handle_navigate_back(&mut self, pane: PaneId) -> Task<Message> {
        if self.pane(pane).can_navigate_back() {
            self.pane_mut(pane).nav_history_pos -= 1;
            return self.sync_navigation(pane);
        }
        Task::none()
    }

    pub fn handle_navigate_forward(&mut self, pane: PaneId) -> Task<Message> {
        if self.pane(pane).can_navigate_forward() {
            self.pane_mut(pane).nav_history_pos += 1;
            return self.sync_navigation(pane);
        }
        Task::none()
    }

    fn sync_navigation(&mut self, pane: PaneId) -> Task<Message> {
        let task = self.after_nav_change(pane);
        self.save_session();
        task.chain(self.capture_bounds_task())
    }

    pub fn handle_reveal_now_playing(&mut self) -> Task<Message> {
        let pane = self.session.focused;
        let Some(origin) = self.session.now_playing_from.clone() else {
            return Task::none();
        };
        let Some(track) = self.session.queue.current().cloned() else {
            return Task::none();
        };
        // Zero the id so an in-flight response for the live view can never be
        // routed into the restored snapshot. Reveal is a one-off action, so
        // copying the snapshot out of its `Arc` here is fine.
        let mut origin = (*origin).clone();
        origin.request_id = 0;
        let nav_task = self.handle_navigate_to(pane, origin);
        let index = self
            .view_tracks_in(pane)
            .iter()
            .position(|t| t.same_identity(&track));
        let Some(index) = index else {
            return nav_task;
        };
        nav_task.chain(self.move_hovered(TrackPos::new(index, pane)))
    }

    pub(crate) fn slot_for_request(&self, rid: u64) -> Option<(PaneId, usize)> {
        for (id, pane) in &self.session.panes {
            if let Some(idx) = pane.nav_history.iter().position(|v| v.request_id == rid) {
                return Some((*id, idx));
            }
        }
        None
    }

    /// Split `pane` into two independently navigable panes, duplicating its
    /// current state (navigation history fork). `SplitDir::Horizontal` places
    /// the new pane to the right, `SplitDir::Vertical` stacks it below. Focus
    /// moves to the new pane. The fork keeps the lyrics view open; transient
    /// dropdown state starts closed.
    pub fn split_pane(&mut self, pane: PaneId, dir: SplitDir) -> Task<Message> {
        if !self.session.root.contains(pane) {
            return Task::none();
        }
        if self.session.root.leaf_count() >= MAX_PANES {
            self.notify(self.strings.max_panes_reached);
            return Task::none();
        }
        let Some(source) = self.session.panes.get(&pane).cloned() else {
            return Task::none();
        };
        let new_id = self.next_pane_id;
        self.next_pane_id += 1;
        let scroll_y = source.view_data().scroll;
        let mut fork = source;
        fork.id = new_id;
        fork.show_search_history = false;
        fork.last_filtered_history = Vec::new();
        // The fork clones the source's live history entry, including its
        // request id. Give it a distinct one so late results route to the
        // pane that issued them instead of an arbitrary one.
        let next = self.request_ids.next();
        fork.view_data_mut().request_id = next;
        self.session.panes.insert(new_id, fork);
        self.session.root.split_leaf(pane, new_id, dir);
        self.session.focused = new_id;
        self.save_session();
        // Splitting reveals the pane header, which reshapes the widget tree
        // and drops the scrollables' offsets — capture the new geometry first,
        // then restore both panes' positions in order.
        let capture: Task<Message> = self.capture_bounds_task();
        let task = capture
            .chain(iced::widget::operation::scroll_to::<Message>(
                track_list_id(pane),
                iced::widget::operation::AbsoluteOffset {
                    x: 0.0,
                    y: scroll_y,
                },
            ))
            .chain(iced::widget::operation::scroll_to::<Message>(
                track_list_id(new_id),
                iced::widget::operation::AbsoluteOffset {
                    x: 0.0,
                    y: scroll_y,
                },
            ));
        // A keyboard-driven hover is an artifact of the pre-split layout, so
        // carry it to the fork's first row; a mouse-driven hover tells the
        // truth about the cursor position and is left alone (the hover
        // widgets re-assert it on the next enter).
        if !self.drag.is_hover_controlled {
            return task;
        }
        let first = pane_first_index(new_id);
        if self.track_count_in(new_id) > first {
            task.chain(self.move_hovered(TrackPos::new(first, new_id)))
        } else {
            self.drag.clear_hovered_track();
            task
        }
    }

    pub fn close_pane(&mut self, pane: PaneId) -> Task<Message> {
        if self.session.root.leaf_count() <= 1 {
            return Task::none();
        }
        // A dialog anchored to the closing pane (context menu, card menu,
        // playlist-jump add target, track editor) must go with it; its
        // position would otherwise resolve against a missing pane.
        let dialog_pane = match &self.dialog {
            Some(Dialog::ContextMenu(m)) if is_main_pane(m.pos.pane) => Some(m.pos.pane),
            Some(Dialog::Palette(p)) => match &p.mode {
                PaletteMode::AddToPlaylist(add) if is_main_pane(add.pane) => Some(add.pane),
                _ => None,
            },
            Some(Dialog::CardMenu(m)) if is_main_pane(m.pane) => Some(m.pane),
            Some(Dialog::Edit(e)) => Some(e.pos.pane),
            Some(Dialog::Translate(d)) => Some(d.pane),
            _ => None,
        };
        if dialog_pane == Some(pane) {
            self.dialog = None;
        }
        self.cancel_translation_for(pane);
        if self
            .drag
            .hovered_track()
            .is_some_and(|pos| is_main_pane(pos.pane) && pos.pane == pane)
        {
            self.drag.hovered = None;
        }
        if self
            .track_list_search
            .as_ref()
            .is_some_and(|fs| fs.pane == pane)
        {
            self.track_list_search = None;
        }
        self.bounds.forget_pane(pane);
        self.drag.forget_pane(pane);
        let survivor = self.session.root.remove_leaf(pane);
        self.session.panes.remove(&pane);
        if let Some(survivor) = survivor {
            if self.session.focused == pane
                || !self.session.panes.contains_key(&self.session.focused)
            {
                self.session.focused = survivor;
            }
        }
        self.save_session();
        // Closing reflows the layout, which can drop the scrollables'
        // offsets — capture the new geometry first, then restore the focused
        // pane's position.
        let focused = self.session.focused;
        let scroll_y = self
            .session
            .panes
            .get(&focused)
            .map_or(0.0, |p| p.view_data().scroll);
        let capture: Task<Message> = self.capture_bounds_task();
        capture.chain(iced::widget::operation::scroll_to::<Message>(
            track_list_id(focused),
            iced::widget::operation::AbsoluteOffset {
                x: 0.0,
                y: scroll_y,
            },
        ))
    }

    pub fn focus_pane(&mut self, pane: PaneId) -> bool {
        let needs_focus = self.session.focused != pane && self.session.panes.contains_key(&pane);
        if needs_focus {
            self.session.focused = pane;
            self.save_session();
        }
        needs_focus
    }

    pub fn focus_pane_at(&mut self, index: usize) -> Task<Message> {
        let mut leaves = Vec::new();
        self.session.root.leaves(&mut leaves);
        if let Some(&id) = leaves.get(index) {
            self.focus_pane_and_recall(id)
        } else {
            Task::none()
        }
    }

    pub fn focus_next_pane(&mut self, dir: isize) -> Task<Message> {
        let mut leaves = Vec::new();
        self.session.root.leaves(&mut leaves);
        let cur = leaves
            .iter()
            .position(|&id| id == self.session.focused)
            .unwrap_or(0)
            .cast_signed();
        let next = leaves[((cur + dir).rem_euclid(leaves.len().max(1).cast_signed())) as usize];
        self.focus_pane_and_recall(next)
    }

    /// Move keyboard focus to the pane adjacent to the focused one in `dir`,
    /// wrapping to the far edge past the last pane (like track navigation
    /// wraps at list ends).
    pub fn focus_neighbor(
        &mut self,
        dir: crate::presentation::model::pane::PaneDir,
    ) -> Task<Message> {
        let next = self
            .session
            .root
            .neighbor(self.session.focused, dir)
            .unwrap_or_else(|| self.session.root.wrap_edge(self.session.focused, dir));
        self.focus_pane_and_recall(next)
    }

    /// Focus `pane` and move the keyboard cursor (hover) to its recalled row,
    /// scrolling it into view. Keyboard-driven focus moves go through here so
    /// focus and hover can't drift apart; mouse-driven `focus_pane` leaves
    /// the hover alone because the cursor already owns it.
    fn focus_pane_and_recall(&mut self, pane: PaneId) -> Task<Message> {
        if !self.focus_pane(pane) {
            return Task::none();
        }
        let pane = self.session.focused;
        let first = pane_first_index(pane);
        let count = self.track_count_in(pane);
        if count > first {
            let index = self.drag.recall_focus(pane).clamp(first, count - 1);
            self.move_hovered(TrackPos::new(index, pane))
        } else {
            self.drag.clear_hovered_track();
            Task::none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::catalog::{ProviderId, SearchScope},
        infrastructure::data::config,
        presentation::model::{message::BackendResult, ViewKind},
    };

    fn player() -> MusicPlayer {
        // `new_with` inits media controls (spawns a thread, no-ops if D-Bus is absent),
        // so it is safe to construct headlessly in tests. The nav history is
        // reset to a deterministic Playlist view so the navigation tests
        // don't depend on on-disk session state.
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.reset_test_pane(vec![ViewData::new_playlist(0, String::new())]);
        p
    }

    #[test]
    fn stamped_ids_resolve_to_their_own_slot() {
        let mut p = player();
        let first = p.request_ids.next();
        p.view_data_mut().request_id = first;

        let pane = p.session.focused;
        let _ = p.handle_navigate_to(pane, ViewData::new_playlist(1, "Other".into()));
        let second = p.request_ids.next();
        p.view_data_mut().request_id = second;

        assert_ne!(p.slot_for_request(first), p.slot_for_request(second));
        assert_eq!(
            p.slot_for_request(second),
            Some((pane, p.pane(pane).nav_history_pos))
        );
    }

    #[test]
    fn navigate_back_restores_outgoing_view() {
        let mut p = player();
        // Default view is Search. Navigate to a Playlist as the outgoing view.
        let pane = p.session.focused;
        let _ = p.handle_navigate_to(pane, ViewData::new_playlist(2, "My List".into()));
        assert_eq!(p.pane(pane).nav_history.len(), 2);
        assert!(p.can_navigate_back(pane));

        // Navigate to a Search view (simulates `run_search` pushing a slot).
        let _ = p.handle_navigate_to(
            pane,
            ViewData::new_search("song".into(), ProviderId::YouTube, SearchScope::Songs),
        );
        assert_eq!(p.pane(pane).nav_history.len(), 3);
        assert!(matches!(p.view_data().kind, ViewKind::Search { .. }));

        // Back must restore the Playlist(2) view without clobbering it.
        let _ = p.handle_navigate_back(pane);
        assert!(matches!(p.view_data().kind, ViewKind::Playlist(_)));
        let active = match &p.view_data().kind {
            ViewKind::Playlist(entry) => entry.index,
            _ => unreachable!(),
        };
        assert_eq!(active, 2);
        // The outgoing entry is preserved as a distinct history slot.
        assert_eq!(p.pane(pane).nav_history.len(), 3);
    }

    #[test]
    fn replacing_view_keeps_outgoing_slot() {
        let mut p = player();
        let pane = p.session.focused;
        let _ = p.handle_navigate_to(pane, ViewData::new_playlist(0, "A".into()));
        let _ = p.handle_navigate_to(pane, ViewData::new_playlist(1, "B".into()));
        // Three slots: initial Playlist (from PlaylistStore), Playlist(0), Playlist(1).
        assert_eq!(p.pane(pane).nav_history.len(), 3);
        let _ = p.handle_navigate_back(pane);
        assert_eq!(
            match &p.view_data().kind {
                ViewKind::Playlist(e) => Some(e.index),
                _ => None,
            },
            Some(0)
        );
        let _ = p.handle_navigate_back(pane);
        // Returns to the initial (pre-navigation) view, not clobbered.
        assert!(matches!(p.view_data().kind, ViewKind::Playlist(_)));
        assert_eq!(p.pane(pane).nav_history.len(), 3);
    }

    #[test]
    fn search_results_land_in_requesting_slot_not_active() {
        let mut p = player();
        // Replicates `run_search`'s slot stamping; the threaded version can't
        // run here.
        let pane = p.session.focused;
        let _ = p.handle_navigate_to(
            pane,
            ViewData::new_search("song".into(), ProviderId::YouTube, SearchScope::Songs),
        );
        let rid = p.request_ids.next();
        p.view_data_mut().request_id = rid;

        // Navigate away to a different view before results arrive.
        let _ = p.handle_navigate_to(pane, ViewData::new_playlist(5, "Other".into()));
        assert!(matches!(p.view_data().kind, ViewKind::Playlist(_)));
        assert_eq!(p.view_data().request_id, 0);

        // Deliver the search results (simulating the background thread).
        let mut providers = std::collections::HashMap::new();
        providers.insert(
            crate::domain::catalog::ProviderId::YouTube,
            crate::domain::catalog::ProviderTrack {
                id: "t1".into(),
                url: String::new(),
                artist_ids: Vec::new(),
                duration: 0,
                thumbnail: String::new(),
                album: None,
                play_count: 0,
                genres: Vec::new(),
            },
        );
        let track = crate::domain::library::Track {
            title: "Song".into(),
            artists: vec!["Artist".into()],
            genres: Vec::new(),
            source: crate::domain::catalog::ProviderId::YouTube,
            providers,
        };
        let _ = p.process_result(BackendResult::SearchResults(
            rid,
            vec![track],
            crate::infrastructure::providers::SearchTab::Songs,
        ));

        // The active (Playlist) slot must be untouched.
        assert!(matches!(p.view_data().kind, ViewKind::Playlist(_)));
        assert!(p.view_data().tracks().is_empty());

        // Going back to the search slot shows the delivered results.
        let _ = p.handle_navigate_back(pane);
        assert!(matches!(p.view_data().kind, ViewKind::Search { .. }));
        assert_eq!(p.view_data().tracks().len(), 1);
        assert_eq!(
            p.view_data().request_id,
            0,
            "request id cleared after delivery"
        );
    }

    #[test]
    fn split_forks_history_and_navigates_independently() {
        let mut p = player();
        let pane = p.session.focused;
        let _ = p.handle_navigate_to(pane, ViewData::new_playlist(2, "My List".into()));

        let _ = p.split_pane(pane, SplitDir::Horizontal);
        let fork = p.session.focused;
        assert_ne!(pane, fork);
        assert_eq!(p.session.root.leaf_count(), 2);
        assert!(matches!(p.view_data_in(fork).kind, ViewKind::Playlist(_)));

        let _ = p.handle_navigate_to(fork, ViewData::new_playlist(5, "Other".into()));
        assert!(matches!(p.view_data_in(pane).kind, ViewKind::Playlist(_)));
        assert_eq!(
            match &p.view_data_in(pane).kind {
                ViewKind::Playlist(e) => e.index,
                _ => unreachable!(),
            },
            2
        );

        let _ = p.handle_navigate_back(fork);
        assert!(matches!(p.view_data_in(fork).kind, ViewKind::Playlist(_)));
        let _ = p.close_pane(fork);
        assert_eq!(p.session.root.leaf_count(), 1);
        assert_eq!(p.session.focused, pane);
        assert!(matches!(p.view_data().kind, ViewKind::Playlist(_)));
    }

    #[test]
    fn split_gives_the_fork_its_own_request_id() {
        let mut p = player();
        let pane = p.session.focused;
        let rid = p.slot_request_id(pane);

        let _ = p.split_pane(pane, SplitDir::Horizontal);
        let fork = p.session.focused;

        assert_eq!(p.view_data_in(pane).request_id, rid);
        assert_ne!(p.view_data_in(fork).request_id, rid);
    }

    #[test]
    fn focus_wraps_past_edge() {
        use crate::presentation::model::pane::PaneDir;
        let mut p = player();
        let pane = p.session.focused;
        let _ = p.split_pane(pane, SplitDir::Horizontal);
        let fork = p.session.focused;
        let _ = p.focus_neighbor(PaneDir::Right);
        assert_eq!(p.session.focused, pane);
        let _ = p.focus_neighbor(PaneDir::Left);
        assert_eq!(p.session.focused, fork);
        let _ = p.focus_neighbor(PaneDir::Left);
        assert_eq!(p.session.focused, pane);

        // Stack the left pane: vertical wraps hold the column.
        let _ = p.split_pane(pane, SplitDir::Vertical);
        let bottom = p.session.focused;
        let _ = p.focus_neighbor(PaneDir::Down);
        assert_eq!(p.session.focused, pane);
        let _ = p.focus_neighbor(PaneDir::Up);
        assert_eq!(p.session.focused, bottom);
    }

    #[test]
    fn keyboard_focus_move_carries_hover() {
        use crate::{domain::library::Track, presentation::model::interaction::HoverTarget};
        fn track(id: &str) -> Track {
            Track::from_provider(
                ProviderId::YouTube,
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
        let mut p = player();
        let pane = p.session.focused;
        let _ = p.split_pane(pane, SplitDir::Horizontal);
        let fork = p.session.focused;
        for id in [pane, fork] {
            let _ = p.handle_navigate_to(
                id,
                ViewData::new_search(String::new(), ProviderId::YouTube, SearchScope::Songs),
            );
            p.view_data_in_mut(id)
                .set_tracks(vec![track("1"), track("2"), track("3")]);
        }
        // Hover a row in the unfocused pane: keyboard actions see nothing.
        p.drag
            .set_hovered(HoverTarget::Track(TrackPos::new(2, pane)));
        assert_eq!(p.session.focused, fork);
        assert_eq!(p.focused_hovered_track(), None);

        // Ctrl+Arrow back reunites focus and hover on the recalled row.
        let _ = p.focus_neighbor(crate::presentation::model::pane::PaneDir::Right);
        assert_eq!(p.session.focused, pane);
        assert_eq!(p.drag.hovered_track(), Some(TrackPos::new(2, pane)));
        assert_eq!(p.focused_hovered_track(), Some(TrackPos::new(2, pane)));

        // Moving onto an empty pane clears the hover instead of leaving it
        // stale in the old pane.
        p.view_data_in_mut(fork).set_tracks(Vec::new());
        let _ = p.focus_neighbor(crate::presentation::model::pane::PaneDir::Left);
        assert_eq!(p.session.focused, fork);
        assert_eq!(p.drag.hovered_track(), None);
    }

    #[test]
    fn split_carries_controlled_hover_to_fork() {
        use crate::{
            domain::library::Track,
            presentation::model::{interaction::HoverTarget, pane::SplitDir},
        };
        fn track(id: &str) -> Track {
            Track::from_provider(
                ProviderId::YouTube,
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
        let mut p = player();
        let pane = p.session.focused;
        let _ = p.handle_navigate_to(
            pane,
            ViewData::new_search(String::new(), ProviderId::YouTube, SearchScope::Songs),
        );
        p.view_data_in_mut(pane)
            .set_tracks(vec![track("1"), track("2"), track("3")]);

        // Keyboard-owned hover follows focus into the fork's first row.
        p.drag.is_hover_controlled = true;
        p.drag
            .set_hovered(HoverTarget::Track(TrackPos::new(2, pane)));
        let _ = p.split_pane(pane, SplitDir::Horizontal);
        let fork = p.session.focused;
        assert_ne!(fork, pane);
        assert_eq!(p.drag.hovered_track(), Some(TrackPos::new(0, fork)));
        assert_eq!(p.focused_hovered_track(), Some(TrackPos::new(0, fork)));

        // Mouse-owned hover tells the truth about the cursor: left alone.
        // (Re-split from the fork so the source hover is foreign to it.)
        p.drag.is_hover_controlled = false;
        p.drag
            .set_hovered(HoverTarget::Track(TrackPos::new(1, pane)));
        let _ = p.split_pane(fork, SplitDir::Horizontal);
        assert_eq!(p.drag.hovered_track(), Some(TrackPos::new(1, pane)));
    }

    #[test]
    fn pane_cycle_and_jump_follow_leaf_order() {
        let mut p = player();
        let pane = p.session.focused;
        let _ = p.split_pane(pane, SplitDir::Horizontal);
        let fork = p.session.focused;
        assert_ne!(pane, fork);
        let _ = p.focus_next_pane(1);
        assert_eq!(p.session.focused, pane);
        let _ = p.focus_next_pane(-1);
        assert_eq!(p.session.focused, fork);
        let _ = p.focus_pane_at(0);
        assert_eq!(p.session.focused, pane);
        let _ = p.focus_pane_at(1);
        assert_eq!(p.session.focused, fork);
        let _ = p.focus_pane_at(9);
        assert_eq!(p.session.focused, fork);
    }

    #[test]
    fn split_cap_and_last_pane_guard() {
        let mut p = player();
        for _ in 0..10 {
            let pane = p.session.focused;
            let _ = p.split_pane(pane, SplitDir::Horizontal);
        }
        assert_eq!(
            p.session.root.leaf_count(),
            crate::presentation::model::pane::MAX_PANES
        );
        while p.session.root.leaf_count() > 1 {
            let pane = p.session.focused;
            let _ = p.close_pane(pane);
        }
        assert_eq!(p.session.root.leaf_count(), 1);
        let last = p.session.focused;
        let _ = p.close_pane(last);
        assert_eq!(p.session.root.leaf_count(), 1);
        assert!(p.session.panes.contains_key(&last));
    }

    #[test]
    fn lyrics_fetch_applies_only_to_waiting_provider_pane() {
        use crate::{
            infrastructure::{lyrics::LyricsProvider as LP, support::load_state::LoadState},
            presentation::model::LyricsData,
        };
        let mut p = player();
        let pane = p.session.focused;
        let _ = p.split_pane(pane, SplitDir::Horizontal);
        let fork = p.session.focused;
        for (id, provider) in [(pane, LP::LrcLib), (fork, LP::LrcMux)] {
            p.view_data_in_mut(id).kind = ViewKind::Lyrics(LyricsData {
                provider,
                ..Default::default()
            });
            p.lyrics_in_mut(id).unwrap().state.track_id = Some("track1".into());
        }
        let lyrics = crate::infrastructure::lyrics::Lyrics {
            lines: vec![],
            plain: "la".into(),
            provider: LP::LrcLib,
            translations: vec![],
        };
        let _ = p.process_result(BackendResult::LyricsFetched(
            Ok(lyrics),
            "track1".into(),
            LP::LrcLib,
        ));
        assert!(matches!(
            p.lyrics_in(pane).unwrap().state.lyrics,
            LoadState::Ready(_)
        ));
        assert!(matches!(
            p.lyrics_in(fork).unwrap().state.lyrics,
            LoadState::Loading
        ));
    }

    #[test]
    fn reveal_now_playing_navigates_to_origin_and_focuses_track() {
        let mut p = player();
        let track = crate::domain::library::Track::from_provider(
            ProviderId::YouTube,
            "id1".into(),
            "https://example.com".into(),
            "Song",
            "Artist",
            180,
            "",
            None,
            None,
        );
        let mut origin =
            ViewData::new_radio(ViewKind::SongRadio(crate::presentation::model::RadioData {
                title: "Radio".into(),
                ..Default::default()
            }));
        origin.set_tracks(vec![track.clone()]);
        p.session.now_playing_from = Some(std::sync::Arc::new(origin));
        p.session.queue = crate::domain::playback::PlayQueue::new();
        p.session.queue.set_queue(vec![track], 1000);

        // The live view is a Playlist, so reveal must navigate first.
        assert!(matches!(p.view_data().kind, ViewKind::Playlist(_)));
        let _ = p.handle_reveal_now_playing();

        assert!(matches!(p.view_data().kind, ViewKind::SongRadio(_)));
        assert_eq!(
            p.drag.hovered_track(),
            Some(TrackPos::new(0, p.session.focused))
        );
    }
}
