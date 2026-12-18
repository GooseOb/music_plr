//! Root application state: the single source of truth for the whole player.
//!
//! `MusicPlayer` owns every piece of mutable state; `view()` is a pure
//! function over `&self` (delegating to `ui`), and `update`/`subscription`
//! live in `presentation/update` so this file stays focused on construction and the
//! active-view accessors.
use std::{sync::mpsc, time::Instant};

use iced::Task;

use crate::{
    domain::{catalog::ProviderId, library::Track, listening::ListeningHistory},
    infrastructure::{
        audio::AudioPlayer,
        data::{
            cache::StreamCache, config::Config, custom_providers::CustomProviderStore,
            downloads::DownloadRegistry, library::LibraryStore, palette_state::PaletteState,
            playlists::PlaylistStore, search_history::SearchHistory, thumbnails::ThumbnailIndex,
            JsonFileStore,
        },
        support::{
            load_state::LoadState,
            media_controls::{MediaControlEvent, MediaUpdate},
        },
    },
    presentation::{
        features::operation::CaptureBounds,
        i18n::{Strings, StringsFor},
        model::{
            custom_provider::CustomProviderForm,
            date::DatePattern,
            dependency_dialog::{DepOpState, DependencyDialog},
            dialog::Dialog,
            interaction::{DragState, TrackListSearch, TrackPos},
            message::{BackendResult, Message},
            pane::{Pane, PaneId},
            session::SessionState,
            stats::PendingListen,
            translate_dialog::TranslationRequest,
            view_data::{RequestIdGenerator, ViewData},
        },
        theme::{AppTheme, Palette},
        ui,
    },
};

#[derive(Clone)]
pub struct Toast {
    pub message: std::borrow::Cow<'static, str>,
    pub until: std::time::Instant,
    pub is_error: bool,
}

#[derive(Clone, Debug)]
pub struct PendingCache {
    pub provider_id: ProviderId,
    pub id: String,
}

/// The inverse of one optimistic server-playlist write, so a failed write can
/// undo exactly what it changed instead of restoring a state captured before a
/// whole burst of them.
#[derive(Clone, Debug)]
pub enum ServerPlaylistUndo {
    /// Rows the write added to every page showing the playlist, with the
    /// position each took and the track it was, so an insertion can be undone
    /// exactly even if the page moved underneath it.
    Added {
        count: usize,
        rows: Vec<(PaneId, Vec<(usize, Track)>)>,
    },
    /// Rows the write took out, with the position each held in its page.
    Removed {
        /// How many rows the cached count lost.
        count: usize,
        rows: Vec<(PaneId, Vec<(usize, Track)>)>,
    },
    /// The rows and selection the reordered page had before the write.
    Reordered {
        pane: PaneId,
        tracks: Vec<Track>,
        selection: Vec<usize>,
    },
    /// The name the rename replaced.
    Renamed { previous: String },
}

/// A write that is in flight: the playlist it targets, for the row's busy
/// marker, and the inverse of the change it already made.
#[derive(Clone, Debug)]
pub struct PendingPlaylistWrite {
    pub target: crate::infrastructure::data::server_playlists::ServerPlaylistId,
    pub undo: Option<ServerPlaylistUndo>,
}

/// A server-playlist rename being typed: the name the server still holds
/// (`previous`, a failed write's undo), the live name, and the instant from
/// which the write may go out. Successive keystrokes only re-arm `due`, so
/// a burst of typing coalesces into one server call.
#[derive(Clone, Debug)]
pub struct PendingServerRename {
    pub previous: String,
    pub name: String,
    pub due: Instant,
}

#[allow(clippy::struct_excessive_bools)]
pub struct MusicPlayer {
    pub audio: AudioPlayer,
    pub config: Config,
    pub custom_providers: CustomProviderStore,
    pub custom_provider_form: Option<CustomProviderForm>,
    pub strings: &'static Strings,
    pub date_pattern: DatePattern,
    /// The materialized session: tiled panes, queue, playback settings and the
    /// now-playing snapshot. It is the live state, not a save-time copy, so
    /// `flush_session` only has to persist it.
    pub session: SessionState,
    pub next_pane_id: PaneId,
    pub request_ids: RequestIdGenerator,

    pub is_playing: bool,
    /// Playback anchor: fraction at `progress_at`. The live position is
    /// `playback_progress()` (anchor + wall clock while playing), drawn by
    /// the progress bar straight from the clock — no polling needed.
    pub progress: f32,
    pub progress_at: Instant,
    pub duration: f32,
    pub track_loading: bool,

    pub download_registry: DownloadRegistry,

    pub notification: Option<Toast>,

    pub artist_error_dedup: Option<(u64, ProviderId)>,

    pub thumbnail_index: ThumbnailIndex,
    /// Cached home-feed rows, painted immediately on open and refreshed in
    /// the background.
    pub home_cache: crate::infrastructure::data::home_cache::HomeCache,
    pub playlists: PlaylistStore,
    /// Index of the playlists that live on user-configured servers. Contents
    /// are always fetched through the provider, so nothing here goes stale.
    pub server_playlists: crate::infrastructure::data::server_playlists::ServerPlaylistStore,
    /// Providers whose playlist index was requested, with the moment the
    /// request went out, so a boot refresh and a manual one don't double up
    /// while the stale entries can still expire (see
    /// [`MusicPlayer::server_playlist_index_busy`]).
    pub server_playlists_requested: std::collections::HashMap<ProviderId, std::time::Instant>,
    /// Writes that are in flight, keyed by write id, so the row's busy marker
    /// and a failed write's undo travel with the write itself (a burst of drops
    /// can overlap).
    pub server_playlist_writes: std::collections::HashMap<u64, PendingPlaylistWrite>,
    /// Renames being typed on a server-playlist page, keyed by playlist, so
    /// the write to the server can wait out a pause in the typing (the tick
    /// flushes the due ones).
    pub pending_server_renames: std::collections::HashMap<
        crate::infrastructure::data::server_playlists::ServerPlaylistId,
        PendingServerRename,
    >,
    /// Browse request ids whose installed tracks should start playing (a
    /// server playlist opened with a double click).
    pub play_after_browse: std::collections::HashSet<u64>,
    pub trashbin: crate::infrastructure::data::trashbin::TrashStore,
    pub playlist_create_name: String,
    /// Exclusive overlay dialog. Only one can be visible at a time; the view
    /// renders it on top of the main layout.
    pub dialog: Option<Dialog>,

    pub library: LibraryStore,
    /// Fetched provider lyrics and user-authored custom entries, keyed by
    /// track. Held in memory like every other store; the view reads it without
    /// touching the disk.
    pub lyrics_cache: crate::infrastructure::data::lyrics_cache::LyricsCache,
    /// Lyrics lookups in flight, keyed by track and provider, so panes showing
    /// the same track share one request and closing/reopening the view
    /// doesn't start another.
    pub lyrics_requests:
        std::collections::HashSet<(String, crate::infrastructure::lyrics::LyricsProvider)>,

    pub search_history: SearchHistory,
    /// Palette's recently run commands, kept in memory and saved on change.
    pub palette_state: PaletteState,
    pub stream_cache: StreamCache,
    pub pending_cache_id: Option<PendingCache>,
    /// Per-track volume-normalization gains, computed in the background and
    /// kept in memory (not persisted) so subsequent plays are normalized.
    pub normalization_cache: std::collections::HashMap<String, f32>,
    /// Provider-namespaced `slug:id` track key whose normalization gain
    /// should be analyzed once its stream cache finishes downloading.
    pub pending_normalization_id: Option<String>,

    pub clipboard: Vec<Track>,
    /// Last text published to the Wayland PRIMARY selection, so repeated
    /// selection events don't re-own it on every mouse move.
    pub last_primary_selection: Option<String>,
    pub last_click: Option<(TrackPos, std::time::Instant)>,
    pub selection_anchor: Option<TrackPos>,
    pub pending_vim_g: Option<Instant>,
    pub muted_volume: Option<f32>,

    pub result_tx: tokio::sync::mpsc::UnboundedSender<BackendResult>,
    pub result_rx: Option<tokio::sync::mpsc::UnboundedReceiver<BackendResult>>,
    pub media_event_tx: tokio::sync::mpsc::UnboundedSender<MediaControlEvent>,
    pub media_event_rx: Option<tokio::sync::mpsc::UnboundedReceiver<MediaControlEvent>>,
    pub media_update_tx: Option<mpsc::Sender<MediaUpdate>>,
    pub media_controls_dirty: bool,
    /// Guards `init_media_controls` so it runs at most once (the Windows HWND
    /// is resolved asynchronously after the window opens).
    pub media_controls_started: bool,
    pub session_dirty: bool,
    pub last_session_flush: Instant,

    pub drag: DragState,
    /// Set by `SearchInputClicked` so the press-less `LeftButtonReleased`
    /// from the same click doesn't immediately dismiss the history the click
    /// just opened (widget and subscription messages share no ordering
    /// guarantee). Consumed once by the next release.
    pub suppress_history_close: bool,

    /// Live status of dependency install/delete operations triggered from the
    /// Settings view (and mirrored from the startup dialog), keyed by dep.
    pub dep_ops:
        std::collections::HashMap<crate::infrastructure::support::deps::DepKind, DepOpState>,

    pub queue_selected_indices: Vec<usize>,
    pub recent_selected_indices: Vec<usize>,
    /// Model ids fetched from the configured translation server for the
    /// Settings picker. Session-only (`None` until first requested).
    pub translation_models: Option<LoadState<Vec<String>>>,
    /// Session-only substring filter for the fetched translation model list.
    pub translation_models_filter: String,
    /// AI lyrics translations currently running, at most one per pane. Kept
    /// outside the translate popup so hiding it leaves the request running;
    /// each reply is matched by request id.
    pub translation_requests: Vec<TranslationRequest>,

    pub track_list_search: Option<TrackListSearch>,

    pub app_theme: AppTheme,

    pub bounds: CaptureBounds,
    /// Row counts of every track list the last update rendered (see
    /// `list_shape`). A change means the captured geometry predates the
    /// current content, so the update loop schedules one capture pass.
    pub rendered_shape: Vec<(PaneId, usize)>,
    pub window_size: iced::Size,

    pub update_status: crate::presentation::features::updates::UpdateStatus,

    /// Set once per broken-playback streak so the "yt-dlp may be out of date"
    /// hint doesn't repeat for every failing track.
    pub yt_dlp_hint_shown: bool,
    /// A dependency probe (version resolution and release lookup) is in flight,
    /// guarding against duplicate checks.
    pub dep_probe_in_flight: bool,

    pub listen_history: ListeningHistory,
    pub pending_listen: Option<PendingListen>,
    pub listen_tick_at: Option<Instant>,
    pub stats_dirty: bool,
    pub last_stats_flush: Instant,
}

impl Default for MusicPlayer {
    fn default() -> Self {
        let config = Config::load();
        Self::new_with(config)
    }
}

impl MusicPlayer {
    pub fn new() -> (Self, Task<Message>) {
        let mut player = Self::default();
        player.start_home_fetches();
        let boot = Task::batch([
            CaptureBounds::with_panes(player.pane_ids()).into(),
            player.take_media_bridge(),
            player.take_result_bridge(),
            Task::done(Message::RefreshServerPlaylists(None)),
        ]);
        (player, boot)
    }

    /// Move the media-event receiver into a never-ending bridge task that
    /// emits each OS media-control event as a message the moment it arrives.
    /// The task parks on the channel, so media keys stay live with no tick or
    /// poll keeping them warm.
    fn take_media_bridge(&mut self) -> Task<Message> {
        let Some(rx) = self.media_event_rx.take() else {
            return Task::none();
        };
        Task::stream(iced::futures::stream::unfold(rx, |mut rx| async move {
            let event = rx.recv().await?;
            Some((Message::MediaEvent(event), rx))
        }))
    }

    /// Move the backend-result receiver into a never-ending bridge task that
    /// emits each thread's result as a message the moment it arrives, instead
    /// of leaving them queued for the next tick.
    fn take_result_bridge(&mut self) -> Task<Message> {
        let Some(rx) = self.result_rx.take() else {
            return Task::none();
        };
        Task::stream(iced::futures::stream::unfold(rx, |mut rx| async move {
            let result = rx.recv().await?;
            Some((Message::BackendResult(result), rx))
        }))
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn new_with(config: Config) -> Self {
        let (result_tx, result_rx) = tokio::sync::mpsc::unbounded_channel();
        let (media_event_tx, media_event_rx) = tokio::sync::mpsc::unbounded_channel();
        crate::infrastructure::support::deps::set_cookie_browser(config.cookie_browser.clone());
        // Tests drive the mirror through `set_disabled_providers` (the Settings
        // toggle path); a reset from every `new_with` would race the tests that
        // switch a provider off and inspect the lists.
        #[cfg(not(test))]
        crate::infrastructure::providers::set_disabled_providers(
            config.disabled_providers.iter().copied().collect(),
        );

        let custom_providers = CustomProviderStore::load();
        crate::infrastructure::data::custom_providers::set_registry(&custom_providers.providers);
        let strings = config.language.strings();
        let app_theme = AppTheme::new(&Palette::from(config.theme_kind));
        let missing_deps = crate::infrastructure::support::deps::detect_missing();
        let found_deps: Vec<crate::infrastructure::support::deps::DepKind> =
            crate::infrastructure::support::deps::DepKind::all()
                .iter()
                .copied()
                .filter(|k| {
                    crate::infrastructure::support::deps::is_available(*k)
                        && !crate::infrastructure::support::deps::installed_via_app(*k)
                })
                .collect();
        let audio = AudioPlayer::new(0.8, {
            let result_tx = result_tx.clone();
            move || {
                let _ = result_tx.send(BackendResult::AudioChanged);
            }
        });
        let normalization_cache = crate::infrastructure::audio::load_gains();
        let mut player = Self {
            audio,
            search_history: SearchHistory::load(),
            palette_state: PaletteState::load(),
            stream_cache: StreamCache::new(config.cache_max_size_mb),
            pending_cache_id: None,
            normalization_cache,
            pending_normalization_id: None,
            config,
            custom_providers,
            custom_provider_form: None,
            session: SessionState::default(),
            next_pane_id: 1,
            is_playing: false,
            progress: 0.0,
            progress_at: Instant::now(),
            duration: 0.0,
            download_registry: DownloadRegistry::load_migrated(),
            listen_history: ListeningHistory::load(),
            pending_listen: None,
            listen_tick_at: None,
            stats_dirty: false,
            last_stats_flush: Instant::now()
                .checked_sub(std::time::Duration::from_mins(1))
                .unwrap_or_else(Instant::now),
            notification: None,
            artist_error_dedup: None,
            track_loading: false,
            playlists: PlaylistStore::load(),
            server_playlists:
                crate::infrastructure::data::server_playlists::ServerPlaylistStore::load(),
            server_playlists_requested: std::collections::HashMap::new(),
            server_playlist_writes: std::collections::HashMap::new(),
            pending_server_renames: std::collections::HashMap::new(),
            play_after_browse: std::collections::HashSet::new(),
            trashbin: crate::infrastructure::data::trashbin::TrashStore::load(),
            playlist_create_name: String::new(),
            thumbnail_index: ThumbnailIndex::load(),
            home_cache: crate::infrastructure::data::home_cache::HomeCache::load(),
            dialog: (!missing_deps.is_empty())
                .then(|| Dialog::Dependencies(DependencyDialog::new(missing_deps, found_deps))),
            library: LibraryStore::load(),
            lyrics_cache: crate::infrastructure::data::lyrics_cache::LyricsCache::load_migrated(),
            lyrics_requests: std::collections::HashSet::new(),
            request_ids: RequestIdGenerator::default(),
            result_tx,
            result_rx: Some(result_rx),
            media_event_tx,
            media_event_rx: Some(media_event_rx),
            media_update_tx: None,
            media_controls_dirty: true,
            media_controls_started: false,
            session_dirty: true,
            // Backdate so the first `flush_session` isn't throttled.
            last_session_flush: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            drag: DragState::default(),
            suppress_history_close: false,
            queue_selected_indices: Vec::new(),
            recent_selected_indices: Vec::new(),
            translation_models: None,
            translation_models_filter: String::new(),
            translation_requests: Vec::new(),
            track_list_search: None,
            app_theme,
            bounds: CaptureBounds::default(),
            rendered_shape: Vec::new(),
            window_size: iced::Size::default(),
            clipboard: Vec::new(),
            last_primary_selection: None,
            last_click: None,
            selection_anchor: None,
            pending_vim_g: None,
            muted_volume: None,
            strings,
            date_pattern: DatePattern::new(strings.date_format),
            dep_ops: crate::infrastructure::support::deps::DepKind::all()
                .iter()
                .map(|&kind| (kind, DepOpState::detected(kind)))
                .collect(),
            update_status: crate::presentation::features::updates::UpdateStatus::default(),
            yt_dlp_hint_shown: false,
            dep_probe_in_flight: false,
        };

        // Linux and macOS need no window handle, so start immediately. Windows
        // requires the HWND, which arrives later via the window-opened
        // subscription (see `media_hwnd_subscription` in dispatch).
        #[cfg(not(target_os = "windows"))]
        player.init_media_controls(None);
        player.restore_session();
        player.drop_unregistered_server_playlists();
        player.reconcile_provider_refs();
        player.reconcile_lyrics_provider_refs();
        for item in &player.library.items {
            if !item.thumbnail.is_empty() {
                player
                    .thumbnail_index
                    .ensure(item.provider, &item.id, &item.thumbnail);
            }
        }
        crate::presentation::features::updates::cleanup_stale_update();
        if player.config.check_updates_on_startup {
            player.check_for_updates();
        }
        player.start_dep_probe(player.config.check_dep_updates_on_startup);
        player
    }

    #[inline]
    pub fn pane(&self, id: PaneId) -> &Pane {
        &self.session.panes[&id]
    }

    #[inline]
    pub fn pane_mut(&mut self, id: PaneId) -> &mut Pane {
        self.session.panes.get_mut(&id).expect("unknown pane")
    }

    #[inline]
    pub fn focused_pane(&self) -> &Pane {
        self.pane(self.session.focused)
    }

    /// Reset to a deterministic single pane for tests. `new_with` restores
    /// the real on-disk session, so tests must not assume its shape.
    #[cfg(test)]
    pub(crate) fn reset_test_pane(&mut self, history: Vec<ViewData>) {
        let mut pane = Pane::new(0);
        pane.nav_history = history.into_iter().map(std::sync::Arc::new).collect();
        pane.nav_history_pos = 0;
        self.session.panes = std::collections::HashMap::from([(0, pane)]);
        self.session.root = crate::presentation::model::pane::SplitNode::Leaf(0);
        self.session.focused = 0;
        self.next_pane_id = 1;
    }

    pub fn pane_ids(&self) -> Vec<PaneId> {
        let mut ids: Vec<PaneId> = self.pane_ids_unsorted();
        ids.sort_unstable();
        ids
    }

    /// Pane ids in arbitrary (hash-map) order, for order-insensitive loops
    /// that only need an owned snapshot (so `self` can be mutated while
    /// iterating).
    pub fn pane_ids_unsorted(&self) -> Vec<PaneId> {
        self.session.panes.keys().copied().collect()
    }

    /// Borrow a pane's active view state (its live
    /// `nav_history[nav_history_pos]`).
    #[inline]
    pub fn view_data_in(&self, id: PaneId) -> &ViewData {
        self.pane(id).view_data()
    }

    #[inline]
    pub fn view_data_in_mut(&mut self, id: PaneId) -> &mut ViewData {
        self.pane_mut(id).view_data_mut()
    }

    /// Borrow the focused pane's active view state. This is the single source
    /// of truth for the current view; there is no separate `view_data` field,
    /// so all reads go through here. Prefer [`Self::view_data_in`] when a
    /// pane id is already at hand.
    #[inline]
    pub fn view_data(&self) -> &ViewData {
        self.focused_pane().view_data()
    }

    /// Mutably borrow the focused pane's active view state. Prefer
    /// [`Self::view_data_in_mut`] when a pane id is already at hand.
    #[inline]
    pub fn view_data_mut(&mut self) -> &mut ViewData {
        let id = self.session.focused;
        self.view_data_in_mut(id)
    }

    pub fn view(&self) -> iced::Element<'_, Message, AppTheme> {
        ui::view(self)
    }
}
