//! Playlist import: native, CSV and file-list sources.
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    infrastructure::data::JsonFileStore,
    presentation::{
        model::{Dialog, ImportMethod, ImportPlaylistDialog},
        update::{Message, MusicPlayer, Task, ViewData},
    },
};

impl MusicPlayer {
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
            let _ = tx.send(
                crate::presentation::model::message::BackendResult::ImportPathsPicked {
                    method,
                    paths,
                },
            );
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

    pub(super) fn import_native(&mut self, path: &Path) -> (bool, Task<Message>) {
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                self.notify_error(format!("{}: {e}", self.strings.import_bad_file));
                return (false, Task::none());
            }
        };
        let imported: crate::infrastructure::data::playlists::PlaylistStore =
            match serde_json::from_str(&content) {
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

    pub(super) fn import_csv(
        &mut self,
        path: &Path,
        dialog: &ImportPlaylistDialog,
    ) -> (bool, Task<Message>) {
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
            tracks.push(crate::presentation::model::import::build_reference_track(
                title, artist, album,
            ));
        }
        let name = Self::import_playlist_name(dialog, path.file_stem().and_then(|s| s.to_str()));
        self.finish_import(&name, &tracks)
    }

    pub(super) fn import_file_list(
        &mut self,
        dir: &Path,
        dialog: &ImportPlaylistDialog,
    ) -> (bool, Task<Message>) {
        let mut files = Vec::new();
        crate::presentation::model::import::gather_audio_files(dir, &mut files);
        if files.is_empty() {
            self.notify(self.strings.import_no_tracks);
            return (false, Task::none());
        }
        let mut tracks = Vec::new();
        for file in &files {
            let filename = file.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if let Some((name, artist, album)) =
                crate::presentation::model::import::parse_filename(&dialog.patterns, filename)
            {
                let duration =
                    crate::infrastructure::audio::probe_duration(&file.to_string_lossy())
                        .unwrap_or(0);
                tracks.push(crate::presentation::model::import::build_file_track(
                    file, name, artist, album, duration,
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
    pub(super) fn import_playlist_name(
        dialog: &ImportPlaylistDialog,
        stem: Option<&str>,
    ) -> String {
        let playlist_name = dialog.playlist_name.trim();
        if playlist_name.is_empty() {
            stem.filter(|s| !s.is_empty()).unwrap_or("Imported")
        } else {
            playlist_name
        }
        .to_string()
    }

    pub(super) fn open_imported_playlist(&mut self, index: usize) -> Task<Message> {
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
