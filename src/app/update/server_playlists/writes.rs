//! Optimistic server-playlist writes and their undo paths.

use iced::Task;

use super::{results::shows_playlist, AddedRows, BackendResult, Message, MusicPlayer, PREPEND};
use crate::{
    app::{pane::PaneId, PendingPlaylistWrite, ServerPlaylistChange, ServerPlaylistUndo, ViewKind},
    data::{library::LibraryItem, server_playlists::ServerPlaylistId},
    load_state::LoadState,
    providers::{self, ProviderError, ProviderId},
    types::Track,
};

impl MusicPlayer {
    /// Add `tracks` to a server playlist. Snapshot playlists put them at the
    /// beginning, like an add to a local playlist; id-based servers append,
    /// since their write API has no insertion parameter. The sidebar count and
    /// every open page update right away (no loading state); tracks without an
    /// id on that server are reported as skipped, and a failed write rolls
    /// both back.
    pub fn add_tracks_to_server_playlist(
        &mut self,
        target: ServerPlaylistId,
        tracks: Vec<Track>,
    ) -> Task<Message> {
        self.write_tracks_to_server_playlist(target, tracks, PREPEND)
    }

    /// Add `tracks` at `index` in a server playlist. Snapshot playlists (S3)
    /// keep the exact position; id-based servers append, since their write
    /// API has no insertion parameter.
    pub fn insert_tracks_into_server_playlist(
        &mut self,
        target: ServerPlaylistId,
        tracks: Vec<Track>,
        index: usize,
    ) -> Task<Message> {
        self.write_tracks_to_server_playlist(target, tracks, index)
    }

    pub(super) fn write_tracks_to_server_playlist(
        &mut self,
        target: ServerPlaylistId,
        tracks: Vec<Track>,
        at: usize,
    ) -> Task<Message> {
        if tracks.is_empty() {
            return Task::none();
        }
        let provider = target.provider;
        let snapshots = provider.playlists_store_snapshots();
        // Only the tracks that can land are shown right away; the provider
        // repeats the same filter and reports the rest as skipped once the
        // write lands. A snapshot playlist (S3) stores whole tracks, so every
        // track fits, but it skips the ones it already holds — the optimistic
        // rows have to skip those too or the page would show rows the bucket
        // never stored.
        let added: Vec<Track> = if snapshots {
            let known = providers::snapshot_playlist_tracks(provider, &target.id);
            tracks
                .iter()
                .filter(|track| {
                    !known
                        .iter()
                        .any(|existing| existing.cache_key() == track.cache_key())
                })
                .cloned()
                .collect()
        } else {
            tracks
                .iter()
                .filter(|track| track.provider_id(provider).is_some_and(|id| !id.is_empty()))
                .cloned()
                .collect()
        };
        if added.is_empty() {
            if snapshots {
                let name = self.server_playlist_name(&target);
                self.notify((self.strings.added_to)(0, &name));
            } else {
                self.notify_error((self.strings.skipped_not_on_server)(tracks.len()));
            }
            return Task::none();
        }
        let (count, rows) = self.apply_inserted_tracks(&target, &added, snapshots.then_some(at));
        let undo = ServerPlaylistUndo::Added { count, rows };
        let playlist_id = target.id.clone();
        let request = if snapshots { added } else { tracks };
        self.spawn_playlist_write(target, Some(undo), move || {
            let write = if snapshots {
                providers::insert_into_playlist(provider, &playlist_id, at, &request)?
            } else {
                providers::add_to_playlist(provider, &playlist_id, &request)?
            };
            Ok(ServerPlaylistChange::Added {
                added: write.added,
                skipped: write.skipped,
            })
        });
        Task::none()
    }

    /// Rewrite a server playlist's track order. The caller has already
    /// reordered the rows it shows, so a success needs no refetch; `undo` puts
    /// the order it had back if the server rejects the write.
    pub fn reorder_server_playlist(
        &mut self,
        target: ServerPlaylistId,
        tracks: Vec<Track>,
        undo: ServerPlaylistUndo,
    ) {
        let provider = target.provider;
        let playlist_id = target.id.clone();
        self.spawn_playlist_write(target, Some(undo), move || {
            providers::reorder_playlist(provider, &playlist_id, &tracks)?;
            Ok(ServerPlaylistChange::Reordered)
        });
    }

    /// Save a card as a new playlist on `provider`. The server needs the track
    /// ids, so the card's contents are browsed first and the playlist is
    /// created with them; like the dialog's create, the row only appears once
    /// the server has the playlist (a new id exists only afterwards).
    pub fn create_server_playlist_from_card(&mut self, item: &LibraryItem, provider: ProviderId) {
        let name = item.title.clone();
        let id = item.id.clone();
        let kind = item.kind.browse_kind();
        self.spawn_playlist_write(
            ServerPlaylistId {
                provider,
                id: String::new(),
            },
            None,
            move || {
                let (tracks, _) = providers::browse(provider, &id, kind)?;
                let created = providers::create_playlist(provider, &name, &tracks)?;
                Ok(ServerPlaylistChange::Created {
                    id: created.id,
                    name: created.name,
                    track_count: created.track_count,
                    thumbnail: created.thumbnail,
                })
            },
        );
    }

    /// Remove the rows at `indices` from the server playlist the pane shows.
    /// The rows leave every open page immediately; a failed write puts them
    /// back where they were.
    pub fn remove_from_server_playlist(&mut self, pane: PaneId, indices: &[usize]) {
        if indices.is_empty() {
            return;
        }
        let ViewKind::PlaylistView(reference) = &self.view_data_in(pane).kind else {
            return;
        };
        let provider = reference.provider;
        if !provider.capabilities().server_playlists {
            return;
        }
        let target = ServerPlaylistId {
            provider,
            id: reference.id.clone(),
        };
        let rows = self.apply_removed_rows(&target, indices);
        let playlist_id = target.id.clone();
        let positions = indices.to_vec();
        self.spawn_playlist_write(
            target,
            Some(ServerPlaylistUndo::Removed {
                count: indices.len(),
                rows,
            }),
            move || {
                let removed = providers::remove_from_playlist(provider, &playlist_id, &positions)?;
                Ok(ServerPlaylistChange::Removed(removed))
            },
        );
    }

    /// Put `tracks` at `index` (`None` appends) in every open page showing the
    /// playlist, shifting the selection along with the rows that moved down.
    pub(super) fn apply_inserted_tracks(
        &mut self,
        target: &ServerPlaylistId,
        tracks: &[Track],
        index: Option<usize>,
    ) -> (usize, AddedRows) {
        self.server_playlists
            .adjust_count(target, tracks.len().cast_signed());
        Self::seed_tracks_thumbnails(&mut self.thumbnail_index, tracks);
        let mut rows = Vec::new();
        for pane in self.panes_showing(target) {
            let view = self.view_data_in_mut(pane);
            let LoadState::Ready(list) = &mut view.content else {
                continue;
            };
            let at = index.unwrap_or(list.len()).min(list.len());
            list.splice(at..at, tracks.iter().cloned());
            for selected in &mut view.selection {
                if *selected >= at {
                    *selected += tracks.len();
                }
            }
            rows.push((
                pane,
                tracks
                    .iter()
                    .enumerate()
                    .map(|(offset, track)| (at + offset, track.clone()))
                    .collect(),
            ));
        }
        (tracks.len(), rows)
    }

    /// Drop `indices` from the cached count and from every open page showing
    /// the playlist, remapping each page's selection. Returns the rows it took
    /// out, grouped by pane, so a failed write can put them back.
    pub(super) fn apply_removed_rows(
        &mut self,
        target: &ServerPlaylistId,
        indices: &[usize],
    ) -> Vec<(PaneId, Vec<(usize, Track)>)> {
        self.server_playlists
            .adjust_count(target, -(indices.len().cast_signed()));
        let mut removed = Vec::new();
        for pane in self.panes_showing(target) {
            let view = self.view_data_in_mut(pane);
            let Some(list) = view.tracks_mut() else {
                continue;
            };
            let mut rows: Vec<(usize, Track)> = indices
                .iter()
                .filter_map(|&index| list.get(index).map(|track| (index, track.clone())))
                .collect();
            rows.sort_unstable_by_key(|(index, _)| *index);
            crate::util::remove_at(list, indices);
            crate::util::remap_removed_indices(&mut view.selection, indices);
            removed.push((pane, rows));
        }
        removed
    }

    pub(super) fn spawn_playlist_write<F>(
        &mut self,
        target: ServerPlaylistId,
        undo: Option<ServerPlaylistUndo>,
        run: F,
    ) where
        F: FnOnce() -> anyhow::Result<ServerPlaylistChange> + Send + 'static,
    {
        let write_id = self.request_ids.next();
        self.server_playlist_writes.insert(
            write_id,
            PendingPlaylistWrite {
                target: target.clone(),
                undo,
            },
        );
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let result = run().map_err(ProviderError::from);
            let _ = tx.send(BackendResult::ServerPlaylistWritten {
                write_id,
                target,
                result,
            });
        });
    }

    /// Undo one failed write by reversing what it changed, so a write that
    /// overlapped it keeps its own optimistic state.
    pub(super) fn undo_playlist_write(
        &mut self,
        target: &ServerPlaylistId,
        undo: ServerPlaylistUndo,
    ) {
        match undo {
            ServerPlaylistUndo::Added { count, rows } => {
                self.undo_added_tracks(target, count, &rows);
            }
            ServerPlaylistUndo::Removed { count, rows } => {
                self.undo_removed_rows(target, count, &rows);
            }
            ServerPlaylistUndo::Reordered {
                pane,
                tracks,
                selection,
            } => {
                if !self.shows_playlist_in(pane, target) {
                    return;
                }
                let view = self.view_data_in_mut(pane);
                view.content = LoadState::Ready(tracks);
                view.selection = selection;
            }
            ServerPlaylistUndo::Renamed { previous } => {
                self.server_playlists.rename(target, &previous);
                self.rename_server_playlist_views(target, &previous);
            }
        }
    }

    /// Take back the rows an add put on every page showing the playlist. The
    /// recorded index is used while the row still matches; a row that moved
    /// because the page changed under the write is found by identity instead,
    /// so an overlapping removal keeps its own rows.
    pub(super) fn undo_added_tracks(
        &mut self,
        target: &ServerPlaylistId,
        count: usize,
        rows: &AddedRows,
    ) {
        self.server_playlists
            .adjust_count(target, -(count.cast_signed()));
        for (pane, rows) in rows {
            if !self.shows_playlist_in(*pane, target) {
                continue;
            }
            let view = self.view_data_in_mut(*pane);
            let Some(list) = view.tracks_mut() else {
                continue;
            };
            let mut targets = Vec::with_capacity(rows.len());
            for (index, track) in rows {
                let at = if list.get(*index) == Some(track) {
                    Some(*index)
                } else {
                    list.iter().position(|row| row == track)
                };
                if let Some(at) = at {
                    if !targets.contains(&at) {
                        targets.push(at);
                    }
                }
            }
            targets.sort_unstable();
            crate::util::remove_at(list, &targets);
            crate::util::remap_removed_indices(&mut view.selection, &targets);
        }
    }

    /// Put the rows a failed removal took out back where they were, and shift
    /// the selection back with them.
    pub(super) fn undo_removed_rows(
        &mut self,
        target: &ServerPlaylistId,
        count: usize,
        rows: &AddedRows,
    ) {
        self.server_playlists
            .adjust_count(target, count.cast_signed());
        for pane in self.panes_showing(target) {
            let Some((_, rows)) = rows.iter().find(|(recorded, _)| *recorded == pane) else {
                continue;
            };
            let view = self.view_data_in_mut(pane);
            let Some(list) = view.tracks_mut() else {
                continue;
            };
            let mut restored = Vec::with_capacity(rows.len());
            for (index, track) in rows {
                let at = (*index).min(list.len());
                list.insert(at, track.clone());
                restored.push(at);
            }
            crate::util::remap_reinserted_indices(&mut view.selection, &restored);
        }
    }

    pub(super) fn panes_showing(&self, target: &ServerPlaylistId) -> Vec<PaneId> {
        self.pane_ids()
            .into_iter()
            .filter(|pane| self.shows_playlist_in(*pane, target))
            .collect()
    }

    /// Whether `pane` still exists and shows `target` — a pane can be closed
    /// while a write is in flight.
    pub(super) fn shows_playlist_in(&self, pane: PaneId, target: &ServerPlaylistId) -> bool {
        self.session
            .panes
            .get(&pane)
            .is_some_and(|pane| shows_playlist(pane.view_data(), target))
    }
}
