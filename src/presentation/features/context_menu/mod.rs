//! Track and card context menus, their anchors and default actions.
pub(crate) mod view;

use iced::{Point, Task};

use crate::{
    domain::catalog::ProviderId,
    infrastructure::providers,
    presentation::{
        features::operation::CaptureContextMenu,
        model::{
            dialog::Dialog,
            interaction::{CardMenuState, ContextMenuState, MenuAnchor, TrackPos},
            pane::{is_main_pane, PaneId},
            Message, ViewKind,
        },
        ui::scroll::ScrollTarget,
        update::MusicPlayer,
    },
};

impl MusicPlayer {
    /// Open the context menu for `pos` anchored at `point` (absolute window
    /// coordinates), instead of the live cursor. Used by the keyboard
    /// shortcuts, which anchor at the center of the hovered row.
    pub fn show_context_menu_at(&mut self, pos: TrackPos, point: Point) -> Task<Message> {
        let Some(track) = self.get_track_at(pos) else {
            return Task::none();
        };
        let TrackPos { index, pane } = pos;
        let in_playlist = is_main_pane(pane)
            && match &self.view_data_in(pane).kind {
                ViewKind::Playlist(_) => true,
                ViewKind::PlaylistView(r) => providers::capabilities(r.provider).server_playlists,
                _ => false,
            };

        let sel = self.selection_in(pane);
        let target_indices = if sel.binary_search(&index).is_ok() {
            sel.to_vec()
        } else {
            vec![index]
        };
        let target_tracks = self.get_tracks_at(&target_indices, pane);

        // A menu can be opened from inside a dialog (the Edit popup's
        // manual search), which the single-overlay slot would otherwise
        // destroy: it is stashed here and put back when the menu closes.
        let return_to = self.dialog.take().map(Box::new);
        self.dialog = Some(Dialog::ContextMenu(
            crate::presentation::model::interaction::ContextMenuState {
                anchor: crate::presentation::model::interaction::MenuAnchor::at(point),
                pos,
                target_indices,
                target_tracks,
                in_playlist,
                is_trashed: self.is_trashed(&track),
                track,
                return_to,
            },
        ));
        CaptureContextMenu::default().into()
    }

    /// Convert a cursor point reported inside a track list to absolute window
    /// coordinates. Every scrollable above the row shifts the cursor it hands
    /// to its content by its own offset, so each one comes back off: the list
    /// itself, plus — on an artist page — the pane's card host, whose page
    /// scroll carries the popular-tracks list. Lists scroll vertically only,
    /// so only `y` shifts.
    pub(crate) fn window_point(&self, pane: PaneId, point: Point) -> Point {
        let scroll = self
            .bounds
            .list_geo(pane)
            .map_or(0.0, |geo| geo.translation_y);
        Point::new(point.x, point.y - scroll - self.track_host_scroll(pane))
    }

    /// How far the scrollable that hosts `pane`'s track list is scrolled
    /// *above* the list. Only an artist page nests its popular-tracks list
    /// inside the pane's card host; every other view's list is its own page.
    pub(crate) fn track_host_scroll(&self, pane: PaneId) -> f32 {
        let nested_in_card_host =
            is_main_pane(pane) && matches!(self.view_data_in(pane).kind, ViewKind::Artist(_));
        if nested_in_card_host {
            self.bounds.scroll_offset(ScrollTarget::Cards(pane))
        } else {
            0.0
        }
    }

    /// Close the open menu and hand its state to the caller. `None` when no
    /// menu of that kind is open (the dialog is put back untouched).
    pub(crate) fn take_context_menu(&mut self) -> Option<ContextMenuState> {
        self.bounds.context_menu = None;
        match self.dialog.take() {
            Some(Dialog::ContextMenu(mut menu)) => {
                // Hand back the dialog the menu covered (the Edit popup's
                // manual search) so the action runs on top of it, as it would
                // with no menu at all.
                self.dialog = menu.return_to.take().map(|dialog| *dialog);
                Some(menu)
            }
            other => {
                self.dialog = other;
                None
            }
        }
    }

    /// The card-menu counterpart of [`take_context_menu`](Self::take_context_menu).
    pub(crate) fn take_card_menu(&mut self) -> Option<CardMenuState> {
        self.bounds.context_menu = None;
        match self.dialog.take() {
            Some(Dialog::CardMenu(menu)) => Some(menu),
            other => {
                self.dialog = other;
                None
            }
        }
    }

    /// The open menu's anchor, for hover focus and the window-edge flip.
    pub(crate) fn menu_anchor_mut(&mut self) -> Option<&mut MenuAnchor> {
        match &mut self.dialog {
            Some(Dialog::ContextMenu(menu)) => Some(&mut menu.anchor),
            Some(Dialog::CardMenu(menu)) => Some(&mut menu.anchor),
            _ => None,
        }
    }

    /// The pane a menu acts on: the row's own pane, or the focused one for the
    /// global queue/recent lists. `None` when that pane has since been closed.
    pub(crate) fn menu_pane(&self, menu: &ContextMenuState) -> Option<PaneId> {
        let pane = if is_main_pane(menu.pos.pane) {
            menu.pos.pane
        } else {
            self.session.focused
        };
        self.session.panes.contains_key(&pane).then_some(pane)
    }

    /// Open the context menu for the card at `target` (an artist, album or
    /// playlist card from a search tab, an artist page or the sidebar
    /// library), anchored at `point` in window coordinates. A card in a pane
    /// focuses it first, like clicking it does.
    pub fn show_card_menu_at(
        &mut self,
        pane: PaneId,
        target: crate::presentation::model::view_data::CardMenuTarget,
        point: Point,
    ) -> Task<Message> {
        self.session.focused = pane;
        self.dialog = Some(Dialog::CardMenu(CardMenuState {
            anchor: MenuAnchor::at(point),
            pane,
            target,
        }));
        CaptureContextMenu::default().into()
    }

    /// Convert a cursor point reported inside a card list to absolute window
    /// coordinates, like [`window_point`](Self::window_point): a scrollable
    /// hands its content a cursor shifted by the *whole* translation vector, so
    /// both axes may need undoing. `rail` names the card shelf the card sits in,
    /// which scrolls sideways on top of the host's vertical offset.
    pub(crate) fn card_window_point(
        &self,
        host: crate::presentation::ui::scroll::ScrollTarget,
        rail: Option<crate::presentation::ui::scroll::RailKey>,
        point: Point,
    ) -> Point {
        let vertical = self.bounds.scroll_offset(host);
        let horizontal = match (host, rail) {
            (crate::presentation::ui::scroll::ScrollTarget::Cards(pane), Some(rail)) => {
                self.bounds.rail_scroll(pane, rail)
            }
            _ => 0.0,
        };
        Point::new(point.x - horizontal, point.y - vertical)
    }

    /// Drill into the card the card menu was opened on, exactly as clicking it
    /// would: artist pages have their own load path, everything else goes
    /// through the generic browse flow.
    pub fn open_card(&mut self, pane: PaneId, target: &ViewKind) -> Task<Message> {
        let Some(card) = target.card_ref() else {
            return Task::none();
        };
        if matches!(target, ViewKind::Artist(_)) {
            return self.open_artist(pane, Some(card.id), card.title, card.provider, card.url);
        }
        self.handle_browse(pane, target, card.provider)
    }

    /// Open the card menu's public page in the desktop's default browser.
    pub fn handle_card_menu_open_in_browser(&mut self) {
        let Some(menu) = self.take_card_menu() else {
            return;
        };
        if let Some(url) = menu.card().web_url() {
            self.open_in_browser(url);
        }
    }

    /// Save the card menu's card in the library, or drop it if already saved —
    /// the menu's "Add to library" / "Remove from library" entry.
    pub fn handle_card_menu_toggle_library(&mut self) -> Task<Message> {
        let Some(menu) = self.take_card_menu() else {
            return Task::none();
        };
        self.toggle_library_save_with_toast(menu.target.card)
    }

    /// Save the card menu's album/playlist as a local playlist, fetching its
    /// tracks in the background.
    pub fn handle_card_menu_save_as_playlist(&mut self) -> Task<Message> {
        let Some(menu) = self.take_card_menu() else {
            return Task::none();
        };
        let item = menu.target.card;
        self.create_playlist_from_card(&item, self.playlists.playlists.len())
    }

    pub(crate) fn track_center_point(&self, pos: TrackPos) -> Option<Point> {
        let TrackPos { index, pane } = pos;
        let geo = self.bounds.list_geo(pane)?;
        let scroll = geo.translation_y + self.track_host_scroll(pane);
        let visual_index = index - crate::presentation::update::pane_first_index(pane).min(index);
        Some(if let Some(row) = geo.rows.get(visual_index) {
            Point::new(row.x + row.width / 2.0, row.y - scroll + row.height / 2.0)
        } else {
            let row_y = visual_index as f32 * crate::presentation::theme::ROW_HEIGHT - scroll;
            Point::new(
                geo.bounds.x + geo.bounds.width / 2.0,
                geo.bounds.y + row_y + crate::presentation::theme::ROW_HEIGHT / 2.0,
            )
        })
    }

    /// Open the context menu for the hovered track, anchored at its row center
    /// — the keyboard equivalent of right-clicking the row. No-op when nothing
    /// is hovered (so the shortcut is inert outside a track list).
    pub fn open_context_menu_for_hovered_track(&mut self) -> Task<Message> {
        if let Some(pos) = self.drag.hovered_track() {
            let point = self.track_center_point(pos).unwrap_or(self.drag.cursor_pos);
            self.show_context_menu_at(pos, point)
        } else {
            Task::none()
        }
    }

    /// Open the artist page on `provider`, using the track's stored artist
    /// id when present and resolving by name otherwise.
    pub fn handle_context_menu_go_to_artist(&mut self, provider: ProviderId) -> Task<Message> {
        let Some(menu) = self.take_context_menu() else {
            return Task::none();
        };
        let Some(pane) = self.menu_pane(&menu) else {
            return Task::none();
        };
        // The artist's page, when the provider identifies its artists by a
        // public address (channel id, MBID, Last.fm name).
        let url = menu
            .track
            .provider_artist_id(provider)
            .and_then(|id| provider.artist_page_url(id))
            .unwrap_or_default();
        self.open_artist(
            pane,
            menu.track.provider_artist_id(provider),
            menu.track.primary_artist(),
            provider,
            &url,
        )
    }

    pub fn handle_context_menu_song_radio(&mut self, provider: ProviderId) -> Task<Message> {
        let Some(menu) = self.take_context_menu() else {
            return Task::none();
        };
        let Some(pane) = self.menu_pane(&menu) else {
            return Task::none();
        };
        self.start_radio_provider(pane, provider, &menu.track, false)
    }

    pub fn handle_context_menu_artist_radio(&mut self, provider: ProviderId) -> Task<Message> {
        let Some(menu) = self.take_context_menu() else {
            return Task::none();
        };
        let Some(pane) = self.menu_pane(&menu) else {
            return Task::none();
        };
        self.start_radio_provider(pane, provider, &menu.track, true)
    }

    /// Clear the stream cache for every selected track on `provider`.
    pub fn handle_context_menu_clear_cache(&mut self, provider: ProviderId) {
        let Some(menu) = self.take_context_menu() else {
            return;
        };
        let cleared = self.stream_cache.remove_many(
            menu.target_tracks
                .iter()
                .filter_map(|track| track.provider_id(provider).map(|id| (provider, id))),
        );
        self.notify((self.strings.cache_cleared_for)(
            cleared,
            &self.strings.provider(provider),
        ));
    }

    /// Clear the stream cache on the selected tracks' own source providers:
    /// the direct click on the "Clear cache" parent row. A mixed-source
    /// selection clears each track's source cache.
    pub fn handle_context_menu_clear_cache_current(&mut self) {
        let Some(menu) = self.take_context_menu() else {
            return;
        };
        let cleared = self.stream_cache.remove_many(
            menu.target_tracks
                .iter()
                .filter(|track| track.source != ProviderId::Local)
                .filter_map(|track| track.provider_id(track.source).map(|id| (track.source, id))),
        );
        self.notify((self.strings.cache_cleared_n)(cleared));
    }

    /// Open the context menu's track page in the desktop's default browser.
    /// The page is the first provider identity on the track that has one, so
    /// the item is only ever offered for such tracks.
    pub fn handle_context_menu_open_in_browser(&mut self) {
        let Some(menu) = self.take_context_menu() else {
            return;
        };
        if let Some(url) = menu.track.web_url() {
            self.open_in_browser(&url);
        }
    }

    /// Hand `url` to the desktop's default browser, reporting a launcher
    /// failure as a toast. Shared by every "Open in browser" entry (the track
    /// and card menus, the browse-page header button).
    pub fn open_in_browser(&mut self, url: &str) {
        if let Err(e) = crate::infrastructure::support::external::open_external(url) {
            tracing::warn!("opening {url} failed: {e}");
            self.notify_error((self.strings.open_in_browser_failed)(url));
        }
    }

    pub fn close_context_menu(&mut self) {
        let dialog = self.dialog.take();
        self.bounds.context_menu = None;
        // Hand back the dialog the menu covered (the Edit popup's manual
        // search) instead of leaving no overlay at all.
        if let Some(Dialog::ContextMenu(menu)) = dialog {
            self.dialog = menu.return_to.map(|dialog| *dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        infrastructure::{
            data::{
                config,
                library::{Card, LibraryItem},
            },
            providers::ArtistSectionKind,
        },
        presentation::{
            features::operation::ListGeometry, model::pane::QUEUE_PANE_ID, ui::scroll::RailKey,
        },
    };

    #[test]
    fn right_click_anchor_subtracts_list_scroll() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.bounds.tracks.insert(
            pane,
            ListGeometry {
                translation_y: 200.0,
                ..ListGeometry::default()
            },
        );
        let anchored = p.window_point(pane, Point::new(300.0, 500.0));
        assert_eq!((anchored.x, anchored.y), (300.0, 300.0));

        let unmeasured = p.window_point(QUEUE_PANE_ID, Point::new(10.0, 20.0));
        assert_eq!((unmeasured.x, unmeasured.y), (10.0, 20.0));
    }

    /// An artist page scrolls as a whole, and its popular-tracks list scrolls
    /// inside that page: the row's point arrives shifted by both offsets.
    #[test]
    fn a_popular_list_artist_section_subtracts_the_page_scroll() {
        use crate::infrastructure::data::library::LibraryKind;

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.reset_test_pane(vec![crate::presentation::model::ViewData::default()]);
        p.bounds.cards.insert(
            pane,
            ListGeometry {
                translation_y: 480.0,
                ..ListGeometry::default()
            },
        );

        // Any other view's track list is its own page: the card host offset
        // belongs to no enclosing scrollable there.
        let anchored = p.window_point(pane, Point::new(300.0, 900.0));
        assert_eq!((anchored.x, anchored.y), (300.0, 900.0));

        p.view_data_in_mut(pane).kind = ViewKind::from(&LibraryItem {
            kind: LibraryKind::Artist,
            id: "ar1".into(),
            title: "Artist".into(),
            thumbnail: String::new(),
            provider: ProviderId::YouTube,
            url: String::new(),
        });
        // The popular list has its own scroll offset on top of the page's.
        p.bounds.tracks.insert(
            pane,
            ListGeometry {
                translation_y: 96.0,
                ..ListGeometry::default()
            },
        );
        let anchored = p.window_point(pane, Point::new(300.0, 900.0));
        assert_eq!((anchored.x, anchored.y), (300.0, 324.0));
    }

    /// A card's own view, as the three card hosts build it.
    fn album_view() -> crate::presentation::model::view_data::CardMenuTarget {
        let item = LibraryItem {
            kind: crate::infrastructure::data::library::LibraryKind::Album,
            id: "a1".into(),
            title: "Album".into(),
            thumbnail: String::new(),
            provider: ProviderId::YouTube,
            url: "https://music.youtube.com/browse/MPREb_a1".into(),
        };
        crate::presentation::model::view_data::CardMenuTarget::new(Card::new(item))
    }

    #[test]
    fn a_card_right_click_opens_a_menu_that_reads_off_the_target() {
        use crate::presentation::{model::interaction::CardAction, ui::scroll::ScrollTarget};

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        let _ = p.update(Message::CardRightClicked {
            host: ScrollTarget::Cards(pane),
            pane,
            target: album_view(),
            rail: None,
            point: Point::new(10.0, 20.0),
        });

        let Some(Dialog::CardMenu(menu)) = &p.dialog else {
            panic!("a card right-click should open the card menu");
        };
        assert_eq!(menu.pane, pane);
        assert_eq!(
            menu.actions(),
            vec![
                CardAction::Open,
                CardAction::OpenInBrowser,
                CardAction::SaveAsPlaylist,
                CardAction::ToggleLibrary,
            ]
        );
        assert!(!menu.saved(&p.library));

        // The library entry comes off the same view the card click opens.
        let _ = p.update(Message::CardMenuToggleLibrary);
        assert!(p.dialog.is_none());
        assert!(p.library.contains(
            crate::infrastructure::data::library::LibraryKind::Album,
            ProviderId::YouTube,
            "a1",
        ));
    }

    #[test]
    fn a_reported_scroll_never_invents_track_list_geometry() {
        use crate::presentation::ui::scroll::ScrollTarget;

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        let _ = p.update(Message::Scrolled(
            ScrollTarget::Tracks(pane),
            iced::Vector::new(0.0, 90.0),
        ));
        // Track lists are virtualized off captured bounds, so an offset that
        // arrives before the capture pass must be dropped, not stored against
        // empty bounds (which would look like "fits on screen").
        assert!(p.bounds.tracks.is_empty());
        assert!(p.bounds.queue.is_none());
        assert!(p.bounds.library.is_none());

        // A card host only ever carries an offset, so it can record one.
        let _ = p.update(Message::Scrolled(
            ScrollTarget::Cards(pane),
            iced::Vector::new(0.0, 90.0),
        ));
        assert!((p.bounds.scroll_offset(ScrollTarget::Cards(pane)) - 90.0).abs() < f32::EPSILON);
    }

    #[test]
    fn card_right_click_undoes_the_host_scroll_on_both_axes() {
        use crate::presentation::ui::scroll::ScrollTarget;

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.bounds.cards.insert(
            pane,
            ListGeometry {
                translation_y: 120.0,
                ..ListGeometry::default()
            },
        );

        // A card in a horizontally scrolled artist-page shelf: both the
        // shelf's x offset and the page's y offset come off.
        p.bounds
            .card_rows
            .insert((pane, RailKey::Artist(ArtistSectionKind::Albums)), 210.0);
        let anchored = p.card_window_point(
            ScrollTarget::Cards(pane),
            Some(RailKey::Artist(ArtistSectionKind::Albums)),
            Point::new(300.0, 500.0),
        );
        assert_eq!((anchored.x, anchored.y), (90.0, 380.0));

        // The same host without a shelf only shifts y.
        let vertical =
            p.card_window_point(ScrollTarget::Cards(pane), None, Point::new(300.0, 500.0));
        assert_eq!((vertical.x, vertical.y), (300.0, 380.0));

        // A sidebar row reads the library list's offset, and a shelf with no
        // captured offset yet (a section still loading) leaves x alone.
        p.bounds.library = Some(ListGeometry {
            translation_y: 40.0,
            ..ListGeometry::default()
        });
        let sidebar = p.card_window_point(
            ScrollTarget::Library,
            Some(RailKey::Artist(ArtistSectionKind::Related)),
            Point::new(30.0, 300.0),
        );
        assert_eq!((sidebar.x, sidebar.y), (30.0, 260.0));
    }
}
