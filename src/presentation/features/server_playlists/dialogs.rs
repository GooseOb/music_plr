//! The rename and delete dialogs, including debounced rename writes.

use iced::Task;

use super::RENAME_DEBOUNCE;
use crate::{
    domain::catalog::ProviderId,
    infrastructure::{data::server_playlists::ServerPlaylistId, providers},
    presentation::{
        model::{
            pane::PaneId, Dialog, PendingServerRename, ServerPlaylistChange,
            ServerPlaylistNameDialog, ServerPlaylistUndo, ViewKind,
        },
        update::{Message, MusicPlayer},
    },
};

impl MusicPlayer {
    pub fn open_new_server_playlist(&mut self, provider: ProviderId) {
        self.dialog = Some(Dialog::ServerPlaylistName(
            ServerPlaylistNameDialog::new_playlist(provider),
        ));
    }

    /// Rename the server playlist `pane` shows while the user types. Every
    /// open view and the local index pick the name up at once (optimistic,
    /// like every other write); the write to the server waits out a pause in
    /// the typing.
    pub fn handle_server_playlist_rename(&mut self, pane: PaneId, name: &str) {
        let target = match &self.view_data_in(pane).kind {
            ViewKind::PlaylistView(reference)
                if providers::capabilities(reference.provider).server_playlists
                    && !name.trim().is_empty() =>
            {
                ServerPlaylistId {
                    provider: reference.provider,
                    id: reference.id.clone(),
                }
            }
            _ => return,
        };
        let name = name.trim();

        // Arm or re-arm the debounce. An already-typed rename only updates
        // its own record; a first one must snapshot what the server still
        // holds, so a rejected write can restore it.
        let had_pending = self
            .pending_server_renames
            .get_mut(&target)
            .map(|pending| {
                pending.name = name.to_string();
                pending.due = std::time::Instant::now() + RENAME_DEBOUNCE;
            })
            .is_some();

        // The new name shows up in the sidebar and every open page header at
        // once; a rejected rename puts the old one back.
        let previous = self.server_playlist_name(&target);
        self.server_playlists.rename(&target, name);
        self.rename_server_playlist_views(&target, name);

        if !had_pending {
            self.pending_server_renames.insert(
                target,
                PendingServerRename {
                    previous,
                    name: name.to_string(),
                    due: std::time::Instant::now() + RENAME_DEBOUNCE,
                },
            );
        }
    }

    /// Send the renames whose quiet period has lapsed. Called from the tick,
    /// so the write can be up to one tick late.
    pub(crate) fn flush_server_playlist_renames(&mut self) {
        let due: Vec<ServerPlaylistId> = self
            .pending_server_renames
            .iter()
            .filter(|(_, pending)| pending.due <= std::time::Instant::now())
            .map(|(target, _)| target.clone())
            .collect();
        for target in due {
            let Some(pending) = self.pending_server_renames.remove(&target) else {
                continue;
            };
            self.write_server_playlist_rename(target, pending);
        }
    }

    /// Send one rename the user finished typing, through the ordinary write
    /// pipeline (its undo was recorded when the typing started).
    pub(super) fn write_server_playlist_rename(
        &mut self,
        target: ServerPlaylistId,
        pending: PendingServerRename,
    ) {
        let name = pending.name;
        let provider = target.provider;
        let playlist_id = target.id.clone();
        self.spawn_playlist_write(
            target,
            Some(ServerPlaylistUndo::Renamed {
                previous: pending.previous,
            }),
            move || {
                providers::rename_playlist(provider, &playlist_id, &name)?;
                Ok(ServerPlaylistChange::Renamed(name))
            },
        );
    }

    pub fn open_delete_server_playlist(&mut self, target: ServerPlaylistId, name: &str) {
        self.dialog = Some(Dialog::ServerPlaylistDelete(
            crate::presentation::model::ServerPlaylistDeleteDialog {
                target,
                name: name.to_string(),
            },
        ));
    }

    /// Create the playlist on its server (no id yet — the write is reported
    /// against an empty one and the entry lands once the server answers).
    pub fn submit_server_playlist_name(&mut self) -> Task<Message> {
        let Some(Dialog::ServerPlaylistName(dialog)) = &self.dialog else {
            return Task::none();
        };
        let name = dialog.name.trim().to_string();
        if name.is_empty() {
            return Task::none();
        }
        let provider = dialog.provider;
        self.dialog = None;
        self.spawn_playlist_write(
            ServerPlaylistId {
                provider,
                id: String::new(),
            },
            None,
            move || {
                providers::create_playlist(provider, &name, &[]).map(|created| {
                    ServerPlaylistChange::Created {
                        id: created.id,
                        name: created.name,
                        track_count: created.track_count,
                        thumbnail: created.thumbnail,
                    }
                })
            },
        );
        Task::none()
    }

    pub fn confirm_delete_server_playlist(&mut self) -> Task<Message> {
        let Some(Dialog::ServerPlaylistDelete(dialog)) = &self.dialog else {
            return Task::none();
        };
        let target = dialog.target.clone();
        self.dialog = None;
        let provider = target.provider;
        let playlist_id = target.id.clone();
        self.spawn_playlist_write(target, None, move || {
            providers::delete_playlist(provider, &playlist_id)?;
            Ok(ServerPlaylistChange::Deleted)
        });
        Task::none()
    }
}
