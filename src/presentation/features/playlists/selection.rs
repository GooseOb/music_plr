//! Selection-wide reorder, copy, paste and delete actions.
use super::ReorderTarget;
use crate::{
    infrastructure::{
        data::{server_playlists::ServerPlaylistId, JsonFileStore},
        providers,
    },
    presentation::{
        model::{pane::PaneId, ViewKind},
        update::{Message, MusicPlayer, Task, TrackPos, PREPEND, QUEUE_PANE_ID, RECENT_PANE_ID},
    },
};

impl MusicPlayer {
    pub fn handle_reorder_tracks_selected(
        &mut self,
        pane: PaneId,
        drop_idx: usize,
        indices: &[usize],
    ) -> Vec<usize> {
        let target = match &self.view_data_in(pane).kind {
            ViewKind::Playlist(p) => ReorderTarget::Local(p.index),
            ViewKind::PlaylistView(reference)
                if providers::capabilities(reference.provider).server_playlists =>
            {
                ReorderTarget::Server(ServerPlaylistId {
                    provider: reference.provider,
                    id: reference.id.clone(),
                })
            }
            _ => return Vec::new(),
        };
        // The selection travels through the reorder so it lands on the moved
        // rows; a server write also keeps a copy of what it replaced.
        let selection = std::mem::take(&mut self.view_data_in_mut(pane).selection);
        match target {
            ReorderTarget::Local(index) => {
                let new_positions = crate::util::reorder_tracks(
                    &mut self.playlists.playlists[index].tracks,
                    drop_idx,
                    indices,
                    selection,
                );
                self.playlists.save();
                new_positions
            }
            ReorderTarget::Server(playlist) => {
                let Some(tracks) = self.view_data_in_mut(pane).tracks_mut() else {
                    return Vec::new();
                };
                let undo = crate::presentation::model::ServerPlaylistUndo::Reordered {
                    pane,
                    tracks: tracks.clone(),
                    selection: selection.clone(),
                };
                let new_positions =
                    crate::util::reorder_tracks(tracks, drop_idx, indices, selection);
                let order = tracks.clone();
                self.reorder_server_playlist(playlist, order, undo);
                new_positions
            }
        }
    }

    pub(super) fn resolve_selected_indices(&self) -> Option<(PaneId, Vec<usize>)> {
        let hovered = self.focused_hovered_track();
        let list = hovered.map_or(self.session.focused, |h| h.pane);
        let sel = self.selection_in(list);
        if sel.is_empty() {
            hovered
                .filter(|h| h.pane == list)
                .map(|h| (list, vec![h.index]))
        } else {
            Some((list, sel.to_vec()))
        }
    }

    pub fn handle_copy_selected(&mut self) {
        self.clipboard.clear();
        let Some((list, indices)) = self.resolve_selected_indices() else {
            return;
        };
        for &i in &indices {
            if let Some(track) = self.get_track_at(TrackPos::new(i, list)) {
                self.clipboard.push(track);
            }
        }
    }

    pub fn handle_paste_clipboard(&mut self) -> Task<Message> {
        if self.clipboard.is_empty() {
            return Task::none();
        }
        let pane = self.session.focused;
        let hovered = self.focused_hovered_track();
        let list = hovered.map_or(pane, |h| h.pane);
        // A server playlist page is a paste target of its own, but only while
        // the focused pane's own list is what the cursor is on: hovering the
        // queue keeps the queue.
        if list == pane {
            if let ViewKind::PlaylistView(reference) = &self.view_data_in(pane).kind {
                if providers::capabilities(reference.provider).server_playlists {
                    let target = ServerPlaylistId {
                        provider: reference.provider,
                        id: reference.id.clone(),
                    };
                    let tracks = self.clipboard.clone();
                    return self.insert_tracks_into_server_playlist(target, tracks, PREPEND);
                }
            }
        }
        let msg = match list {
            QUEUE_PANE_ID => {
                let insert_at = hovered
                    .map_or(self.session.queue.tracks.len(), |h| h.index + 1)
                    .min(self.session.queue.tracks.len());
                let count = self.clipboard.len();
                self.session
                    .queue
                    .tracks
                    .splice(insert_at..insert_at, self.clipboard.iter().cloned());
                self.save_session();
                (self.strings.added_to)(count, self.strings.queue)
            }
            RECENT_PANE_ID => return Task::none(),
            _ => {
                let idx = match &self.view_data_in(pane).kind {
                    ViewKind::Playlist(p) => p.index,
                    _ => return Task::none(),
                };
                self.playlists
                    .insert_tracks_at(idx, self.clipboard.iter(), PREPEND);
                let count = self.clipboard.len();
                let name = &self.playlists.playlists[idx].name;
                (self.strings.pasted_into)(count, name)
            }
        };
        self.notify(msg);
        Task::none()
    }

    pub fn handle_delete_selected(&mut self) {
        if self.view_data_mut().selection.is_empty() {
            return;
        }
        let indices: Vec<usize> = self.view_data_mut().selection.clone();

        let removable_playlist = match &self.view_data().kind {
            ViewKind::Playlist(_) => true,
            ViewKind::PlaylistView(r) => providers::capabilities(r.provider).server_playlists,
            _ => false,
        };
        if removable_playlist {
            self.handle_remove_from_playlist_batch(self.session.focused, &indices);
        } else if matches!(self.view_data().kind, ViewKind::Trashbin) {
            self.handle_remove_from_trashbin(self.session.focused, &indices);
        } else if let ViewKind::Downloads = &self.view_data().kind {
            if let Some(tracks) = self.view_data_mut().tracks_mut() {
                let removed_keys: Vec<String> = indices
                    .iter()
                    .filter_map(|&i| tracks.get(i).map(crate::domain::library::Track::cache_key))
                    .collect();
                let removed = crate::util::remove_at(tracks, &indices);
                let tr = self.strings;
                self.notify((tr.removed_from)(removed, tr.downloads));
                for key in removed_keys {
                    self.download_registry.remove(&key);
                }
            }
        }
        self.clear_selection_in(self.session.focused);
    }

    pub fn handle_delete_in_hovered_list(&mut self) {
        let pane = self.session.focused;
        let Some((list, indices)) = self.resolve_selected_indices() else {
            return;
        };
        match list {
            QUEUE_PANE_ID => self.handle_remove_from_queue_batch(&indices),
            RECENT_PANE_ID => self.handle_remove_from_recent_batch(&indices),
            _ => {
                let removable = match &self.view_data_in(pane).kind {
                    ViewKind::Playlist(_) | ViewKind::Downloads | ViewKind::Trashbin => true,
                    ViewKind::PlaylistView(r) => {
                        providers::capabilities(r.provider).server_playlists
                    }
                    _ => false,
                };
                if !removable {
                    return;
                }
                if self.selection_in(pane).is_empty() {
                    self.view_data_mut().selection = indices;
                }
                self.handle_delete_selected();
            }
        }
    }
}
