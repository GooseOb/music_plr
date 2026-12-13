use crate::{
    domain::library::Track,
    infrastructure::{
        data::thumbnails::ThumbnailIndex,
        providers::{home, SearchTab},
    },
    presentation::{
        model::{pane::PaneId, ViewKind},
        update::{spawn_thumbnail_download, MusicPlayer},
    },
};

impl MusicPlayer {
    pub(crate) fn seed_tracks_thumbnails(index: &mut ThumbnailIndex, tracks: &[Track]) {
        for track in tracks {
            if !track.thumbnail().is_empty() {
                index.ensure(track.source, track.primary_id(), track.thumbnail());
            }
        }
    }

    /// Seed a nav-history slot's thumbnail ids into the index so the next
    /// tick drains any missing ones. Called wherever a view becomes active
    /// (navigation, results installed) — the tick only drains, it never
    /// re-scans visibility. Store-backed views (`Playlist`, `Trashbin`) seed
    /// from their store, since their tracks don't live in `ViewData`.
    pub(crate) fn seed_view_thumbnails(&mut self, pane: PaneId, idx: usize) {
        let Some(entry) = self
            .session
            .panes
            .get_mut(&pane)
            .and_then(|p| p.nav_history.get_mut(idx))
        else {
            return;
        };
        if entry.thumbnails_seeded {
            return;
        }
        let view = std::sync::Arc::make_mut(entry);
        let index = &mut self.thumbnail_index;
        Self::seed_tracks_thumbnails(index, view.tracks());
        match &view.kind {
            ViewKind::Playlist(entry) => {
                if let Some(playlist) = self.playlists.playlists.get(entry.index) {
                    Self::seed_tracks_thumbnails(index, &playlist.tracks);
                }
            }
            ViewKind::Trashbin => {
                Self::seed_tracks_thumbnails(index, &self.trashbin.tracks);
            }
            ViewKind::Album(r) => {
                index.ensure(r.provider, &r.id, &r.meta.thumbnail);
            }
            ViewKind::PlaylistView(r) => {
                index.ensure(r.provider, &r.id, &r.thumbnail);
            }
            ViewKind::Search(s) => {
                if let SearchTab::Artists(cards)
                | SearchTab::Albums(cards)
                | SearchTab::Playlists(cards) = &s.tab
                {
                    for card in cards {
                        index.ensure(card.card.provider, &card.card.id, &card.card.thumbnail);
                    }
                }
            }
            _ => {}
        }
        view.thumbnails_seeded = true;
    }

    pub(crate) fn seed_active_view_thumbnails(&mut self, pane: PaneId) {
        let Some(pos) = self.session.panes.get(&pane).map(|p| p.nav_history_pos) else {
            return;
        };
        self.seed_view_thumbnails(pane, pos);
    }

    /// Home's rows are drawn straight from their stores and from the fetched
    /// sections, so their artwork is seeded here every tick (the per-view pass
    /// only runs when the view changes, and these rows move under it).
    pub(crate) fn seed_home_row_thumbnails(&mut self) {
        let shows_home = self.session.panes.values().any(|pane| {
            matches!(
                pane.nav_history
                    .get(pane.nav_history_pos)
                    .map(|view| &view.kind),
                Some(ViewKind::Home(_))
            )
        });
        if !shows_home {
            return;
        }
        for track in &self.session.queue.recently_played {
            if !track.thumbnail().is_empty() {
                self.thumbnail_index
                    .ensure(track.source, track.primary_id(), track.thumbnail());
            }
        }
        for track in self.download_registry.iter() {
            if !track.thumbnail().is_empty() {
                self.thumbnail_index
                    .ensure(track.source, track.primary_id(), track.thumbnail());
            }
        }
        for item in &self.library.items {
            self.thumbnail_index
                .ensure(item.provider, &item.id, &item.thumbnail);
        }
        for playlist in &self.playlists.playlists {
            if let Some(track) = playlist.tracks.first() {
                if !track.thumbnail().is_empty() {
                    self.thumbnail_index.ensure(
                        track.source,
                        track.primary_id(),
                        track.thumbnail(),
                    );
                }
            }
        }
        for entry in &self.server_playlists.entries {
            if !entry.thumbnail.is_empty() {
                self.thumbnail_index
                    .ensure(entry.provider, &entry.id, &entry.thumbnail);
            }
        }
        let Self {
            session,
            thumbnail_index,
            ..
        } = self;
        for pane in session.panes.values() {
            let Some(view) = pane.nav_history.get(pane.nav_history_pos) else {
                continue;
            };
            if let ViewKind::Home(home) = &view.kind {
                for section in &home.sections {
                    home::seed_thumbnails(&section.data, thumbnail_index);
                }
            }
        }
    }

    pub(crate) fn update_thumbnails(&mut self) {
        if let Some(entries) = self.thumbnail_index.drain_pending() {
            spawn_thumbnail_download(entries, &self.result_tx);
        }
    }
}
