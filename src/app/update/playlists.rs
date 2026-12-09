use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{
    Message, MusicPlayer, Task, Track, TrackPos, ViewData, PREPEND, QUEUE_PANE_ID, RECENT_PANE_ID,
};
use crate::{
    app::{pane::PaneId, Dialog, ImportMethod, ImportPlaylistDialog, ViewKind},
    data::{server_playlists::ServerPlaylistId, JsonStore},
};

/// Which list a reorder applies to: a local playlist's stored tracks, or the
/// tracks of a playlist that lives on a server.
enum ReorderTarget {
    Local(usize),
    Server(ServerPlaylistId),
}

impl MusicPlayer {
    pub(crate) fn navigate_to_playlist(&mut self, index: usize) -> Task<Message> {
        let pane = self.session.focused;
        self.pane_mut(pane).lyrics = None;
        self.clear_selection_in(pane);
        self.drag.cleanup();
        let playlist_name = self.playlists.playlists[index].name.clone();
        let task = self.push_new_view(pane, ViewData::new_playlist(index, playlist_name));
        self.seed_active_view_thumbnails(pane);
        self.save_session();
        task
    }

    fn finish_import(&mut self, name: &str, tracks: &[Track]) -> (bool, Task<Message>) {
        if tracks.is_empty() {
            self.notify(self.strings.import_no_tracks);
            return (false, Task::none());
        }
        let idx = self.playlists.create_with_tracks_at(
            name,
            self.playlists.playlists.len(),
            tracks.to_vec(),
        );
        let label = &self.playlists.playlists[idx].name;
        self.notify((self.strings.import_imported_into)(tracks.len(), label));
        let task = self.open_imported_playlist(idx);
        (true, task)
    }

    pub fn handle_create_playlist(&mut self) {
        if self.playlist_create_name.trim().is_empty() {
            return;
        }
        let name = self.playlist_create_name.trim();
        self.playlists.create(name);
        let msg = (self.strings.playlist_created)(name);
        self.playlist_create_name.clear();
        self.notify(msg);
    }

    pub fn is_track_liked(&self, track: &Track) -> bool {
        self.playlists.playlists.first().is_some_and(|playlist| {
            playlist
                .tracks
                .iter()
                .any(|t| t.source == track.source && t.primary_id() == track.primary_id())
        })
    }

    pub fn is_current_track_liked(&self) -> bool {
        self.session
            .queue
            .current()
            .is_some_and(|track| self.is_track_liked(track))
    }

    pub fn toggle_like_current_track(&mut self) {
        if let Some(track) = self.session.queue.current().cloned() {
            self.toggle_track_like(track);
        }
    }

    pub fn toggle_track_like_at(&mut self, pos: TrackPos) {
        if let Some(track) = self.get_track_at(pos) {
            self.toggle_track_like(track);
        }
    }

    pub fn toggle_track_like(&mut self, track: Track) {
        let (format_message, count) = if self.playlists.playlists.is_empty() {
            self.playlists
                .create_with_tracks_at(self.strings.liked_songs, 0, vec![track]);
            (self.strings.added_to, 1)
        } else if let Some(pos) = self.playlists.playlists[0]
            .tracks
            .iter()
            .position(|t| t.source == track.source && t.primary_id() == track.primary_id())
        {
            self.playlists.remove_tracks_at(0, &[pos]);
            (self.strings.removed_from, 1)
        } else {
            let count = self
                .playlists
                .insert_tracks_at(0, std::iter::once(&track), PREPEND);
            (self.strings.added_to, count)
        };
        self.notify(format_message(count, &self.playlists.playlists[0].name));
    }

    pub fn save_browse_as_playlist(&mut self, pane: PaneId) -> Task<Message> {
        let name = match &self.view_data_in(pane).kind {
            ViewKind::Album(r) => r.name.clone(),
            ViewKind::PlaylistView(r) => r.name.clone(),
            ViewKind::SongRadio(data) | ViewKind::ArtistRadio(data) => data.title.clone(),
            _ => return Task::none(),
        };
        let tracks = self.view_data_in(pane).tracks().to_vec();
        if tracks.is_empty() {
            return Task::none();
        }
        let count = tracks.len();
        let idx =
            self.playlists
                .create_with_tracks_at(&name, self.playlists.playlists.len(), tracks);
        let label = &self.playlists.playlists[idx].name;
        self.notify((self.strings.added_to)(count, label));
        Task::none()
    }

    pub fn cycle_playlist(&mut self, dir: isize) -> Task<Message> {
        if self.playlists.playlists.is_empty() {
            self.notify(self.strings.nothing_here);
            return Task::none();
        }
        let len = self.playlists.playlists.len().cast_signed();
        let cur = match &self.view_data().kind {
            ViewKind::Playlist(p) => p.index.cast_signed(),
            _ => {
                if dir < 0 {
                    0
                } else {
                    -1
                }
            }
        };
        let next = ((cur + dir).rem_euclid(len)) as usize;
        self.handle_select_playlist(next)
    }

    pub fn handle_select_playlist(&mut self, index: usize) -> Task<Message> {
        let already_selected =
            matches!(&self.view_data().kind, ViewKind::Playlist(p) if p.index == index);
        if index < self.playlists.playlists.len() && !already_selected {
            self.dialog = None;
            return self.navigate_to_playlist(index);
        }
        Task::none()
    }

    pub fn handle_open_and_play_playlist(&mut self, index: usize) -> Task<Message> {
        let task = self.handle_select_playlist(index);
        if let Some(playlist) = self.playlists.playlists.get(index) {
            if playlist.tracks.is_empty() {
                return task;
            }
            let tracks = playlist.tracks.clone();
            self.set_queue(tracks);
            self.record_now_playing_origin();
        }
        task
    }

    pub fn handle_rename_playlist(&mut self, index: usize, new_name: &str) {
        let new_name = new_name.trim();
        if new_name.is_empty() || index >= self.playlists.playlists.len() {
            return;
        }
        self.playlists.playlists[index].name = new_name.to_string();
        self.playlists.save();
        for pane in self.pane_ids() {
            for entry in &mut self.pane_mut(pane).nav_history {
                let view = std::sync::Arc::make_mut(entry);
                if let ViewKind::Playlist(entry) = &mut view.kind {
                    if entry.index == index {
                        // The name input reads this snapshot, so Back/Forward
                        // must not show a stale one either.
                        entry.name = new_name.to_string();
                    }
                }
            }
        }
    }

    pub fn handle_delete_playlist(&mut self, index: usize) -> Task<Message> {
        self.playlists.delete(index);

        // Every pane viewing a playlist must stay valid: the deleted one
        // moves to an adjacent selection (or a safe view when none remain),
        // and views below it shift down by one. `push_new_view` focuses its
        // pane, so restore the previous focus afterwards.
        let prev_focus = self.session.focused;
        let mut nav_task = Task::none();
        for pane in self.pane_ids() {
            let action = match &self.view_data_in(pane).kind {
                ViewKind::Playlist(entry) if entry.index == index => {
                    if self.playlists.playlists.is_empty() {
                        let provider = self.pane(pane).search_provider;
                        let scope = self.pane(pane).search_scope;
                        Some((
                            true,
                            0,
                            ViewData::new_search(String::new(), provider, scope),
                        ))
                    } else {
                        Some((
                            false,
                            index.min(self.playlists.playlists.len() - 1),
                            ViewData::new_playlist(0, String::new()),
                        ))
                    }
                }
                ViewKind::Playlist(entry) if entry.index > index => Some((
                    false,
                    entry.index - 1,
                    ViewData::new_playlist(0, String::new()),
                )),
                _ => None,
            };
            let Some((navigate_away, new_idx, blank)) = action else {
                continue;
            };
            if navigate_away {
                nav_task = nav_task.chain(self.push_new_view(pane, blank));
            } else {
                let new_name = self.playlists.playlists[new_idx].name.clone();
                if let ViewKind::Playlist(entry) = &mut self.view_data_in_mut(pane).kind {
                    entry.index = new_idx;
                    entry.name = new_name;
                }
                nav_task = nav_task.chain(self.capture_bounds_task());
            }
        }
        if self.session.panes.contains_key(&prev_focus) {
            self.session.focused = prev_focus;
        }

        self.dialog = None;
        nav_task
    }

    pub fn handle_add_local_music(&mut self, paths: &[PathBuf]) {
        let mut new_tracks = Vec::new();

        for path in paths {
            let path_str = path.to_string_lossy().to_string();
            if let Some(filename) = path.file_stem().and_then(|s| s.to_str()) {
                let duration = crate::util::try_probe_duration(&path_str).unwrap_or(0);
                let mut providers = std::collections::HashMap::new();
                providers.insert(
                    crate::providers::ProviderId::Local,
                    crate::types::ProviderTrack {
                        id: filename.to_string(),
                        url: path_str,
                        artist_ids: Vec::new(),
                        duration,
                        thumbnail: String::new(),
                        album: None,
                        play_count: 0,
                        genres: Vec::new(),
                    },
                );
                new_tracks.push(Track {
                    title: filename.to_string(),
                    artists: vec!["Unknown Artist".to_string()],
                    genres: Vec::new(),
                    source: crate::providers::ProviderId::Local,
                    providers,
                });
            }
        }

        let active = match &self.view_data().kind {
            ViewKind::Playlist(p) => Some(p.index),
            _ => None,
        };
        let Some(idx) = active else {
            self.notify((self.strings.added_local)(new_tracks.len()));
            return;
        };

        let count = self
            .playlists
            .insert_tracks_at(idx, new_tracks.iter(), PREPEND);
        self.notify((self.strings.added)(count));
    }

    pub fn handle_add_to_playlist(&mut self, pane: PaneId, playlist_idx: usize, indices: &[usize]) {
        if playlist_idx >= self.playlists.playlists.len() {
            return;
        }

        let tracks = self.get_tracks_at(indices, pane);
        let count = self
            .playlists
            .insert_tracks_at(playlist_idx, tracks.iter(), PREPEND);
        self.dialog = None;
        let name = &self.playlists.playlists[playlist_idx].name;
        self.notify((self.strings.added_to)(count, name));
    }

    pub fn handle_remove_from_playlist_batch(&mut self, pane: PaneId, indices: &[usize]) {
        match &self.view_data_in(pane).kind {
            ViewKind::Playlist(p) => {
                let removed = self.playlists.remove_tracks_at(p.index, indices);
                self.notify((self.strings.removed_n)(removed));
                self.clear_selection_if_touched_in(pane, indices);
            }
            // A server playlist is written on the server, and its rows leave
            // every open page right away; a failed write puts them back.
            ViewKind::PlaylistView(reference)
                if reference.provider.capabilities().server_playlists =>
            {
                self.remove_from_server_playlist(pane, indices);
            }
            _ => {}
        }
    }

    pub fn handle_add_to_trashbin(&mut self, pane: PaneId, indices: &[usize]) {
        let tracks = self.get_tracks_at(indices, pane);
        if tracks.is_empty() {
            return;
        }
        let count = self.trashbin.add_tracks(tracks.iter());
        self.notify((self.strings.added_to)(count, self.strings.trashbin));
        self.clear_selection_if_touched_in(pane, indices);
    }

    /// Un-trash the target tracks by identity, so it works from any view
    /// showing them — not just the trashbin view.
    pub fn handle_remove_from_trashbin(&mut self, pane: PaneId, indices: &[usize]) {
        let keys: std::collections::HashSet<String> = indices
            .iter()
            .filter_map(|&i| self.get_track_at(TrackPos::new(i, pane)))
            .map(|t| t.cache_key())
            .collect();
        let removed = self.trashbin.remove_keys(&keys);
        self.notify((self.strings.removed_from)(removed, self.strings.trashbin));
        self.clear_selection_if_touched_in(pane, indices);
    }

    pub fn handle_reorder_tracks_selected(
        &mut self,
        pane: PaneId,
        drop_idx: usize,
        indices: &[usize],
    ) -> Vec<usize> {
        let target = match &self.view_data_in(pane).kind {
            ViewKind::Playlist(p) => ReorderTarget::Local(p.index),
            ViewKind::PlaylistView(reference)
                if reference.provider.capabilities().server_playlists =>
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
                let undo = crate::app::ServerPlaylistUndo::Reordered {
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

    fn resolve_selected_indices(&self) -> Option<(PaneId, Vec<usize>)> {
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
                if reference.provider.capabilities().server_playlists {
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
            ViewKind::PlaylistView(r) => r.provider.capabilities().server_playlists,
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
                    .filter_map(|&i| tracks.get(i).map(crate::types::Track::cache_key))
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
                    ViewKind::PlaylistView(r) => r.provider.capabilities().server_playlists,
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

    /// Open the file/folder picker for the current import method. The picked
    /// path is delivered back through `BackendResult::ImportPathsPicked`.
    pub fn handle_import_pick(&mut self) {
        let Some(Dialog::Import(dialog)) = &self.dialog else {
            return;
        };
        let method = dialog.method;
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let paths = match method {
                ImportMethod::Native => rfd::FileDialog::new()
                    .add_filter("Playlists", &["json"])
                    .pick_file()
                    .map(|p| vec![p]),
                ImportMethod::Csv => rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .pick_file()
                    .map(|p| vec![p]),
                ImportMethod::FileList => rfd::FileDialog::new().pick_folder().map(|p| vec![p]),
            };
            let paths = paths.filter(|p| !p.is_empty()).unwrap_or_default();
            let _ =
                tx.send(crate::app::message::BackendResult::ImportPathsPicked { method, paths });
        });
    }

    /// Apply an import once the user has picked a source. Returns whether the
    /// dialog should close (true on success, false on a readable error so the
    /// user can correct and retry).
    pub fn handle_import_paths(
        &mut self,
        method: ImportMethod,
        paths: &[PathBuf],
    ) -> Task<Message> {
        let dialog = self.dialog.take();
        let Some(Dialog::Import(import)) = dialog else {
            self.dialog = dialog;
            return Task::none();
        };
        let (ok, task) = match method {
            ImportMethod::Native => self.import_native(&paths[0]),
            ImportMethod::Csv => self.import_csv(&paths[0], &import),
            ImportMethod::FileList => self.import_file_list(&paths[0], &import),
        };
        if !ok {
            self.dialog = Some(Dialog::Import(import));
        }
        task
    }

    fn import_native(&mut self, path: &Path) -> (bool, Task<Message>) {
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                self.notify_error(format!("{}: {e}", self.strings.import_bad_file));
                return (false, Task::none());
            }
        };
        let imported: crate::data::playlists::PlaylistStore = match serde_json::from_str(&content) {
            Ok(s) => s,
            Err(e) => {
                self.notify_error(format!("{}: {e}", self.strings.import_bad_file));
                return (false, Task::none());
            }
        };
        if imported.playlists.is_empty() {
            self.notify(self.strings.import_no_tracks);
            return (false, Task::none());
        }
        let count = imported.playlists.len();
        for pl in imported.playlists {
            self.playlists.create_with_tracks_at_unsaved(
                &pl.name,
                self.playlists.playlists.len(),
                pl.tracks,
            );
        }
        self.playlists.save();
        self.notify((self.strings.import_playlists_imported)(count));
        (true, Task::none())
    }

    fn import_csv(&mut self, path: &Path, dialog: &ImportPlaylistDialog) -> (bool, Task<Message>) {
        let mut rdr = match csv::Reader::from_path(path) {
            Ok(r) => r,
            Err(e) => {
                self.notify_error(format!("{}: {e}", self.strings.import_bad_file));
                return (false, Task::none());
            }
        };
        let headers: Vec<String> = match rdr.headers() {
            Ok(h) => h.iter().map(|s| s.trim().to_lowercase()).collect(),
            Err(e) => {
                self.notify_error(format!("{}: {e}", self.strings.import_bad_file));
                return (false, Task::none());
            }
        };
        let col_index = |name: &str| -> Option<usize> {
            if name.trim().is_empty() {
                return None;
            }
            let n = name.trim().to_lowercase();
            headers.iter().position(|h| h == &n)
        };
        let name_i = col_index(&dialog.csv_name_col);
        let artist_i = col_index(&dialog.csv_artist_col);
        let album_i = col_index(&dialog.csv_album_col);
        let mut tracks = Vec::new();
        for rec in rdr.records() {
            let Ok(rec) = rec else { continue };
            let get = |i: Option<usize>| -> String {
                i.and_then(|i| rec.get(i)).unwrap_or("").trim().to_string()
            };
            let title = get(name_i);
            let artist = get(artist_i);
            let album = get(album_i);
            if title.is_empty() && artist.is_empty() && album.is_empty() {
                continue;
            }
            tracks.push(crate::app::import::build_reference_track(
                title, artist, album,
            ));
        }
        let name = Self::import_playlist_name(dialog, path.file_stem().and_then(|s| s.to_str()));
        self.finish_import(&name, &tracks)
    }

    fn import_file_list(
        &mut self,
        dir: &Path,
        dialog: &ImportPlaylistDialog,
    ) -> (bool, Task<Message>) {
        let mut files = Vec::new();
        crate::app::import::gather_audio_files(dir, &mut files);
        if files.is_empty() {
            self.notify(self.strings.import_no_tracks);
            return (false, Task::none());
        }
        let mut tracks = Vec::new();
        for file in &files {
            let filename = file.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if let Some((name, artist, album)) =
                crate::app::import::parse_filename(&dialog.patterns, filename)
            {
                tracks.push(crate::app::import::build_file_track(
                    file, name, artist, album,
                ));
            }
        }
        if tracks.is_empty() {
            self.notify(self.strings.import_no_match);
            return (false, Task::none());
        }
        let name = Self::import_playlist_name(dialog, dir.file_name().and_then(|s| s.to_str()));
        self.finish_import(&name, &tracks)
    }

    /// Resolve the playlist name: the user's override if set, else the source
    /// file/folder stem, else a generic fallback.
    fn import_playlist_name(dialog: &ImportPlaylistDialog, stem: Option<&str>) -> String {
        let playlist_name = dialog.playlist_name.trim();
        if playlist_name.is_empty() {
            stem.filter(|s| !s.is_empty()).unwrap_or("Imported")
        } else {
            playlist_name
        }
        .to_string()
    }

    fn open_imported_playlist(&mut self, index: usize) -> Task<Message> {
        if index >= self.playlists.playlists.len() {
            return Task::none();
        }
        let pane = self.session.focused;
        let name = self.playlists.playlists[index].name.clone();
        self.clear_selection_in(pane);
        self.drag.cleanup();
        let task = self.push_new_view(pane, ViewData::new_playlist(index, name));
        self.save_session();
        task
    }
}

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
