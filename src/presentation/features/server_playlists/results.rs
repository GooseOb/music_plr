//! Applying server-playlist index and write results from background threads.
use iced::Task;

use crate::{
    domain::catalog::{ProviderId, ServerPlaylist},
    infrastructure::{
        data::server_playlists::{ServerPlaylistEntry, ServerPlaylistId},
        providers,
        providers::ProviderError,
    },
    presentation::{
        model::{ServerPlaylistChange, ViewKind},
        update::{Message, MusicPlayer, ViewData},
    },
};

impl MusicPlayer {
    /// Apply a loaded playlist index. A failure keeps the rows already cached
    /// (the server may be briefly unreachable) and only reports it.
    pub(crate) fn apply_server_playlists(
        &mut self,
        provider: ProviderId,
        result: Result<Vec<ServerPlaylist>, ProviderError>,
    ) -> Task<Message> {
        self.server_playlists_requested.remove(&provider);
        match result {
            Ok(playlists) => {
                // The sidebar's rows are measured by the capture pass, so a
                // changed listing has to be re-measured before drag and drop
                // can address them.
                if self.server_playlists.replace_provider(provider, &playlists) {
                    self.capture_bounds_task()
                } else {
                    Task::none()
                }
            }
            Err(error) => {
                let message = self.strings.error_reason_on(provider, &error);
                self.notify_error(message);
                Task::none()
            }
        }
    }

    /// Apply a finished write. Every write touches the index and the open pages
    /// as it starts, so success only reports it and re-syncs the count; failure
    /// reverses what this write changed, leaving any sibling write's state
    /// alone.
    pub(crate) fn apply_server_playlist_write(
        &mut self,
        write_id: u64,
        target: &ServerPlaylistId,
        result: Result<ServerPlaylistChange, ProviderError>,
    ) -> Task<Message> {
        let pending = self.server_playlist_writes.remove(&write_id);
        let change = match result {
            Ok(change) => change,
            Err(error) => {
                let message = self.strings.error_reason_on(target.provider, &error);
                self.notify_error(message);
                if let Some(undo) = pending.and_then(|pending| pending.undo) {
                    self.undo_playlist_write(target, undo);
                }
                return Task::none();
            }
        };
        let name = self.server_playlist_name(target);
        match change {
            ServerPlaylistChange::Added { added, skipped } => {
                self.notify((self.strings.added_to)(added, &name));
                if skipped > 0 {
                    let message = (self.strings.skipped_not_on_server)(skipped);
                    self.notify_error(message);
                }
                self.sync_open_playlist_count(target);
                Task::none()
            }
            ServerPlaylistChange::Removed(removed) => {
                self.notify((self.strings.removed_n)(removed));
                self.sync_open_playlist_count(target);
                Task::none()
            }
            ServerPlaylistChange::Reordered => {
                self.sync_open_playlist_count(target);
                self.notify(self.strings.reordered_playlist);
                Task::none()
            }
            ServerPlaylistChange::Created {
                id,
                name,
                track_count,
                thumbnail,
            } => {
                self.notify((self.strings.playlist_created)(&name));
                // The server may have been deleted or switched off between the
                // write and its reply; with no sidebar group to draw the row,
                // the entry is dropped instead of lingering in the index.
                if providers::enabled(target.provider)
                    && providers::capabilities(target.provider).server_playlists
                {
                    self.server_playlists.insert(ServerPlaylistEntry::new(
                        target.provider,
                        crate::domain::catalog::ServerPlaylist {
                            id,
                            name,
                            track_count,
                            thumbnail,
                        },
                    ));
                    // A new row was added to the measured sidebar list.
                    self.capture_bounds_task()
                } else {
                    Task::none()
                }
            }
            ServerPlaylistChange::Renamed(new_name) => {
                self.server_playlists.rename(target, &new_name);
                self.rename_server_playlist_views(target, &new_name);
                Task::none()
            }
            ServerPlaylistChange::Deleted => {
                // A rename typed just before may still sit in the debounce,
                // and there is no playlist left to rename.
                self.pending_server_renames.remove(target);
                self.server_playlists.remove(target);
                self.close_server_playlist_views(target)
            }
        }
    }

    /// Take the cached track count from an open page, whose rows are what the
    /// server confirmed (and what the user sees).
    pub(super) fn sync_open_playlist_count(&mut self, target: &ServerPlaylistId) {
        let Some(pane) = self.panes_showing(target).first().copied() else {
            return;
        };
        let count = self.track_count_in(pane);
        self.server_playlists.set_count(target, count);
    }

    pub(super) fn rename_server_playlist_views(&mut self, target: &ServerPlaylistId, name: &str) {
        for pane in self.pane_ids() {
            for entry in &mut self.pane_mut(pane).nav_history {
                let view = std::sync::Arc::make_mut(entry);
                if let ViewKind::PlaylistView(reference) = &mut view.kind {
                    if reference.provider == target.provider && reference.id == target.id {
                        reference.name = name.to_string();
                    }
                }
            }
        }
    }

    /// Replace every page showing the deleted playlist with a search view
    /// (the playlist no longer exists on the server).
    pub(super) fn close_server_playlist_views(
        &mut self,
        target: &ServerPlaylistId,
    ) -> Task<Message> {
        let panes = self.panes_showing(target);
        let mut task = Task::none();
        for pane in panes {
            let provider = self.pane(pane).search_provider;
            let scope = self.pane(pane).search_scope;
            task = task.chain(
                self.push_new_view(pane, ViewData::new_search(String::new(), provider, scope)),
            );
        }
        task
    }
}

pub(super) fn shows_playlist(view: &ViewData, target: &ServerPlaylistId) -> bool {
    matches!(
        &view.kind,
        ViewKind::PlaylistView(reference)
            if reference.provider == target.provider && reference.id == target.id
    )
}
