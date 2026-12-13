//! Server-side playlists: the sidebar index, opening one, and the writes that
//! go back to the server (add, remove, create, rename, delete).
//!
//! The index ([`ServerPlaylistStore`]) holds identity only; contents always
//! come from the provider's `browse` path, so a playlist edited elsewhere shows
//! the server's state. Every write runs on a background thread and reports
//! back through [`BackendResult::ServerPlaylistWritten`], after which the open
//! view is refetched — the server stays the source of truth. A rename is typed
//! into the page's name input and debounced: every keystroke updates the open
//! views and the cached index, and the write goes out once the typing pauses.
pub(crate) mod view;

use std::time::Duration;

use iced::Task;

use crate::{
    domain::{catalog::ProviderId, library::Track},
    infrastructure::{
        data::{
            library::{Card, LibraryItem, LibraryKind},
            server_playlists::{ServerPlaylistEntry, ServerPlaylistId},
            JsonFileStore,
        },
        providers,
        providers::ProviderError,
        support::load_state::LoadState,
    },
    presentation::{
        model::{pane::PaneId, ViewKind},
        update::{BackendResult, Message, MusicPlayer, TrackPos},
    },
};

/// Rows one write put on one pane's page: the index each took and the track it
/// was, so a failed write can find them again after the page moved.
pub(super) type AddedRows = Vec<(PaneId, Vec<(usize, Track)>)>;

/// How long an index request may stay unanswered before the guard lets a new
/// one through. Every provider call times out well inside this, so an entry
/// that old belongs to a thread that will never report back.
pub(super) const INDEX_REQUEST_TIMEOUT: Duration = Duration::from_mins(2);

/// The quiet period after the last rename keystroke before the write goes
/// out to the server. The tick flushes the due ones, so the real wait is
/// this plus up to a tick.
pub(super) const RENAME_DEBOUNCE: Duration = Duration::from_secs(1);

mod dialogs;
mod results;
#[cfg(test)]
mod tests;
mod writes;

impl MusicPlayer {
    /// Every configured server that has playlists, in provider order so the
    /// sidebar groups and the palette rows agree on what "row 3" means.
    pub fn server_playlist_providers() -> Vec<ProviderId> {
        providers::all()
            .into_iter()
            .filter(|provider| providers::capabilities(*provider).server_playlists)
            .collect()
    }

    /// The sidebar's server rows in render order: each provider's playlists,
    /// grouped by provider. The captured row geometry indexes into this, so
    /// the rendered order and this list must be built the same way.
    pub fn server_playlist_rows(&self) -> Vec<(ProviderId, &ServerPlaylistEntry)> {
        Self::server_playlist_providers()
            .into_iter()
            .flat_map(|provider| {
                self.server_playlists
                    .for_provider(provider)
                    .map(move |entry| (provider, entry))
            })
            .collect()
    }

    /// The `index`-th row of [`server_playlist_rows`](Self::server_playlist_rows),
    /// resolved without building the list: drop hit-testing reads one row per
    /// pointer move.
    pub fn server_playlist_row(&self, index: usize) -> Option<(ProviderId, &ServerPlaylistEntry)> {
        let mut skip = index;
        for provider in Self::server_playlist_providers() {
            for entry in self.server_playlists.for_provider(provider) {
                if skip == 0 {
                    return Some((provider, entry));
                }
                skip -= 1;
            }
        }
        None
    }

    pub fn server_playlist_name(&self, target: &ServerPlaylistId) -> String {
        self.server_playlists
            .get(target)
            .map(|entry| entry.name.clone())
            .unwrap_or_default()
    }

    /// A server-playlist row as a card, so dragging it onto the local
    /// playlist list goes through the same "a dropped card becomes a
    /// playlist" path every other card uses.
    pub(crate) fn server_playlist_card(&self, target: &ServerPlaylistId) -> Card {
        std::sync::Arc::new(LibraryItem {
            kind: LibraryKind::Playlist,
            id: target.id.clone(),
            title: self.server_playlist_name(target),
            thumbnail: String::new(),
            provider: target.provider,
            url: String::new(),
        })
    }

    /// Reload one server's playlist index, or every configured server's.
    /// A provider with a request already in flight is skipped, so the boot
    /// refresh and a manual one share a single call.
    pub fn refresh_server_playlists(&mut self, provider: Option<ProviderId>) -> Task<Message> {
        let providers =
            provider.map_or_else(Self::server_playlist_providers, |provider| vec![provider]);
        for provider in providers {
            if self.server_playlist_index_busy(provider) {
                continue;
            }
            self.server_playlists_requested
                .insert(provider, std::time::Instant::now());
            let tx = self.result_tx.clone();
            std::thread::spawn(move || {
                let result = providers::list_playlists(provider).map_err(ProviderError::from);
                let _ = tx.send(BackendResult::ServerPlaylists { provider, result });
            });
        }
        Task::none()
    }

    /// Whether a write for `target` is in flight, which is what the sidebar row
    /// and the playlist header show in place of the track count.
    pub fn server_playlist_write_pending(&self, target: &ServerPlaylistId) -> bool {
        self.server_playlist_writes
            .values()
            .any(|write| &write.target == target)
    }

    /// Whether `provider`'s index is still being fetched, which is what the
    /// sidebar's refresh glyph shows. An entry older than
    /// [`INDEX_REQUEST_TIMEOUT`] is treated as gone.
    pub fn server_playlist_index_busy(&self, provider: ProviderId) -> bool {
        self.server_playlists_requested
            .get(&provider)
            .is_some_and(|sent| sent.elapsed() < INDEX_REQUEST_TIMEOUT)
    }

    /// Index entries for servers that no longer exist: a playlist created on a
    /// server deleted between the write and its reply has no group to show in,
    /// and the server's own removal normally handled it before it could land.
    pub(crate) fn drop_unregistered_server_playlists(&mut self) {
        let before = self.server_playlists.entries.len();
        self.server_playlists
            .entries
            .retain(|entry| match entry.provider {
                ProviderId::Custom(kind, id) => {
                    crate::infrastructure::data::custom_providers::contains(kind, id)
                }
                _ => true,
            });
        if self.server_playlists.entries.len() != before {
            self.server_playlists.save();
        }
    }

    /// Open a server playlist in `pane`, fetching its contents. `play` starts
    /// playback once the tracks arrive (the sidebar's double click).
    pub fn open_server_playlist(
        &mut self,
        pane: PaneId,
        target: ServerPlaylistId,
        name: &str,
        play: bool,
    ) -> Task<Message> {
        let already_open = matches!(
            &self.view_data_in(pane).kind,
            ViewKind::PlaylistView(reference)
                if reference.provider == target.provider && reference.id == target.id
        );
        if already_open {
            return if play {
                self.play_first_track(pane)
            } else {
                Task::none()
            };
        }
        let provider = target.provider;
        let thumbnail = self
            .server_playlists
            .get(&target)
            .map(|entry| entry.thumbnail.clone())
            .unwrap_or_default();
        let kind = ViewKind::PlaylistView(crate::presentation::model::view_data::PlaylistRef {
            id: target.id,
            name: name.to_string(),
            provider,
            thumbnail,
            url: String::new(),
        });
        let task = self.handle_browse(pane, &kind, provider);
        if play {
            let rid = self.view_data_in(pane).request_id;
            self.play_after_browse.insert(rid);
        }
        task
    }

    /// Refetch the server playlist `pane` is showing, keeping the page (and
    /// its history entry) in place.
    pub fn refresh_open_server_playlist(&mut self, pane: PaneId) -> Task<Message> {
        let ViewKind::PlaylistView(reference) = &self.view_data_in(pane).kind else {
            return Task::none();
        };
        let provider = reference.provider;
        if !providers::capabilities(provider).server_playlists {
            return Task::none();
        }
        let id = reference.id.clone();
        let rid = self.request_ids.next();
        providers::invalidate_server_playlist(provider, &id);
        let view = self.view_data_in_mut(pane);
        view.content = LoadState::Loading;
        view.request_id = rid;
        let tx = self.result_tx.clone();
        std::thread::spawn(move || match providers::browse(provider, &id, "playlist") {
            Ok((tracks, meta)) => {
                let _ = tx.send(BackendResult::BrowseResults(rid, tracks, meta));
            }
            Err(error) => {
                let _ = tx.send(BackendResult::SearchError(rid, provider, error.into()));
            }
        });
        Task::none()
    }

    /// Start playing the list the pane shows, when it has anything in it.
    fn play_first_track(&mut self, pane: PaneId) -> Task<Message> {
        if self.track_count_in(pane) == 0 {
            return Task::none();
        }
        self.handle_play_track(TrackPos::new(0, pane));
        Task::none()
    }
}
