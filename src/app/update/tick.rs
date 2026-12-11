use std::{sync::Arc, time::Duration};

use souvlaki::MediaPlayback;
use tracing::debug;

use super::{
    error, media_controls, mpsc, spawn_thumbnail_download, warn, BackendResult, MediaControlEvent,
    MediaUpdate, Message, MusicPlayer, Task, PREPEND,
};
use crate::{
    app::{
        dependency_dialog::DepStatus,
        pane::{is_main_pane, PaneId},
        Dialog, ViewKind,
    },
    data::{
        cache::StreamCache, listening_history::PlayEndReason, thumbnails::ThumbnailIndex, JsonStore,
    },
    providers::SearchTab,
    types::Track,
};

/// How long a toast notification stays visible before auto-dismissing.
pub(crate) const NOTIFICATION_DURATION: Duration = Duration::from_secs(4);

impl MusicPlayer {
    /// Start OS media controls (MPRIS/SMTC/Now Playing via souvlaki). `hwnd` is
    /// the window handle, required on Windows and ignored elsewhere. Idempotent:
    /// the first successful call wins, so the deferred Windows HWND resolution
    /// can't double-initialize.
    pub fn init_media_controls(&mut self, hwnd: Option<*mut std::ffi::c_void>) {
        if self.media_controls_started {
            return;
        }
        let (media_update_tx, media_update_rx) = mpsc::channel();
        media_controls::start(self.media_event_tx.clone(), media_update_rx, hwnd);
        self.media_update_tx = Some(media_update_tx);
        self.media_controls_started = true;
    }

    pub fn handle_tick(&mut self) -> Task<Message> {
        let mut task = Task::none();

        // A "play when the list arrives" is only meaningful while its request
        // is still the one its view is waiting for; navigating away from that
        // view drops the request, and the entry with it.
        if !self.play_after_browse.is_empty() {
            let orphaned: Vec<u64> = self
                .play_after_browse
                .iter()
                .copied()
                .filter(|rid| self.slot_for_request(*rid).is_none())
                .collect();
            for rid in orphaned {
                self.play_after_browse.remove(&rid);
            }
        }

        self.expire_notification();
        // Reconcile currently visible thumbnails: queue any missing ones for
        // download and flush the queue to a background thread.
        self.seed_home_row_thumbnails();
        self.update_thumbnails();

        let s = self.audio.get_state();
        self.drain_audio_events();
        self.sync_playback_state(&s);
        self.tick_listen(self.is_playing);
        self.register_pending_cache(&s);
        self.auto_advance(&s);

        self.update_media_controls_if_dirty();
        self.flush_session();
        self.flush_stats(false);
        self.flush_server_playlist_renames();

        for pane in self.pane_ids_unsorted() {
            self.refresh_stats_snapshot(pane);
            if self.pane(pane).lyrics.is_some() {
                self.ensure_lyrics_for_current(pane);
                self.flush_note_draft(pane);
                task = task.chain(self.maybe_autoscroll_lyrics(pane));
            }
        }
        task
    }

    fn expire_notification(&mut self) {
        if let Some(toast) = &self.notification {
            if std::time::Instant::now() >= toast.until {
                self.notification = None;
            }
        }
    }

    fn drain_audio_events(&mut self) {
        let outdated = self.audio.take_outdated_hint();
        if let Some(err) = self.audio.take_error() {
            // A failed load never reports playing, so drop the spinner here.
            self.track_loading = false;
            if outdated && !self.yt_dlp_hint_shown {
                self.yt_dlp_hint_shown = true;
                warn!("yt-dlp client failure: {err}");
                self.notify(self.strings.deps_outdated_hint);
            } else {
                self.notify_error(err);
            }
        }
        if let Some(event) = self.audio.take_client_event() {
            self.notify_client_event(event);
        }
    }

    fn sync_playback_state(&mut self, s: &crate::audio::PlayerState) {
        if self.is_playing != s.is_playing || (self.duration - s.duration).abs() > 0.001 {
            self.media_controls_dirty = true;
        }
        self.is_playing = s.is_playing;
        self.progress = s.progress;
        self.progress_at = std::time::Instant::now();
        self.duration = s.duration;
        if self.track_loading && s.is_playing {
            self.track_loading = false;
            self.yt_dlp_hint_shown = false;
        }
    }

    fn register_pending_cache(&mut self, s: &crate::audio::PlayerState) {
        let Some(pending) = self.pending_cache_id.clone() else {
            return;
        };
        if !s.cache_ready {
            return;
        }
        if self.stream_cache.insert(pending.provider_id, &pending.id) {
            debug!(
                "Registered cached track: {:?}:{:?}",
                pending.provider_id, pending.id
            );
        }
        self.pending_cache_id = None;
        let pending_key = pending.provider_id.cache_key(&pending.id);
        if self.pending_normalization_id.as_deref() == Some(pending_key.as_str()) {
            let path = StreamCache::path_for(pending.provider_id, &pending.id);
            self.request_normalization_analysis(&pending_key, path);
        }
    }

    fn auto_advance(&mut self, s: &crate::audio::PlayerState) {
        if !(s.stream_finished && !s.is_playing && !self.track_loading) {
            return;
        }
        self.finish_listen(PlayEndReason::Completed);
        if self.session.repeat {
            if let Some(track) = self.session.queue.current().cloned() {
                self.play_track_internal(&track, track.source);
            }
            self.audio.clear_stream_finished();
        } else if self.session.queue.current().is_some() {
            self.next_track();
        } else {
            self.audio.clear_stream_finished();
        }
    }

    pub(super) fn capture_bounds_task(&self) -> Task<Message> {
        super::operation::CaptureBounds::with_panes(self.pane_ids()).into()
    }

    fn update_media_controls_if_dirty(&mut self) {
        if self.media_controls_dirty {
            self.send_media_update();
            self.media_controls_dirty = false;
        }
    }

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
    fn seed_home_row_thumbnails(&mut self) {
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
                    section.data.seed_thumbnails(thumbnail_index);
                }
            }
        }
    }

    fn update_thumbnails(&mut self) {
        if let Some(entries) = self.thumbnail_index.drain_pending() {
            spawn_thumbnail_download(entries, &self.result_tx);
        }
    }

    pub fn process_media_event(&mut self, event: &MediaControlEvent) {
        use souvlaki::{MediaControlEvent as E, SeekDirection};
        match event {
            E::Toggle => self.toggle_play_pause(),
            E::Next => self.next_track(),
            E::Previous => self.previous_track(),
            E::Stop => {
                self.finish_listen(PlayEndReason::Stopped);
                self.track_loading = false;
                if self.is_playing {
                    self.toggle_play_pause();
                }
            }
            E::Play => {
                if !self.is_playing {
                    self.toggle_play_pause();
                }
            }
            E::Pause => {
                // Pausing abandons any in-flight load along with playback.
                // Freezing the anchor first keeps the bar exact.
                self.progress = self.playback_progress();
                self.is_playing = false;
                self.track_loading = false;
                self.audio.pause();
                self.media_controls_dirty = true;
            }
            E::SetVolume(vol) => self.set_volume(*vol as f32),
            E::SeekBy(direction, delta) => {
                let delta_us = delta.as_micros() as i64;
                let delta_us = match direction {
                    SeekDirection::Forward => delta_us,
                    SeekDirection::Backward => -delta_us,
                };
                let delta_frac = delta_us as f32 / 1_000_000.0 / self.duration.max(0.001);
                let new_frac = (self.playback_progress() + delta_frac).clamp(0.0, 1.0);
                self.seek(new_frac);
            }
            E::Seek(_) | E::SetPosition(_) | E::OpenUri(_) | E::Raise | E::Quit => {}
        }
    }

    /// Fill in missing badge/date/thumbnail on the browsed album view once
    /// metadata arrives from the backend.
    fn apply_album_meta(&mut self, pane: PaneId, idx: usize, meta: crate::providers::AlbumMeta) {
        let crate::providers::AlbumMeta {
            badge,
            date,
            thumbnail,
        } = meta;
        let seed = match &self.pane(pane).nav_history.get(idx).map(|v| &v.kind) {
            Some(ViewKind::Album(r)) if r.meta.thumbnail.is_empty() && !thumbnail.is_empty() => {
                Some((r.provider, r.id.clone()))
            }
            _ => None,
        };
        if let Some((provider, id)) = seed {
            self.thumbnail_index.ensure(provider, &id, &thumbnail);
        }
        if let ViewKind::Album(r) = &mut self.pane_mut(pane).history_entry_mut(idx).kind {
            if r.meta.badge.is_empty() {
                r.meta.badge = badge;
            }
            if r.meta.date.is_empty() {
                r.meta.date = date;
            }
            if r.meta.thumbnail.is_empty() && !thumbnail.is_empty() {
                r.meta.thumbnail = thumbnail;
            }
        }
    }

    fn install_results(&mut self, pane: PaneId, idx: usize, tracks: Vec<crate::types::Track>) {
        let slot = self.pane_mut(pane).history_entry_mut(idx);
        slot.set_tracks(tracks);
        slot.selection.clear();
        slot.request_id = 0;
        self.finalize_view(pane, idx);
    }

    pub(crate) fn finalize_view(&mut self, pane: PaneId, idx: usize) {
        self.save_session();
        self.seed_view_thumbnails(pane, idx);
    }

    fn process_search_results(
        &mut self,
        rid: u64,
        tracks: Vec<crate::types::Track>,
        tab: SearchTab,
    ) {
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            if let ViewKind::Search(s) = &mut self.pane_mut(pane).history_entry_mut(idx).kind {
                let count = if tab.is_track_tab() {
                    tracks.len()
                } else {
                    tab.card_count().unwrap_or(0)
                };
                // A blank query is a one-shot browse (charts/trending) with no
                // pagination, so it is always exhausted; so is a card tab whose
                // provider only ever serves one page of cards.
                s.exhausted = s.query.trim().is_empty()
                    || count < crate::theme::SEARCH_PAGE_SIZE
                    || (!tab.is_track_tab() && !s.provider.pages_cards());
                s.tab = tab;
                self.install_results(pane, idx, tracks);
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    pub fn process_result(&mut self, result: BackendResult) -> Task<Message> {
        match result {
            BackendResult::DependencyProgress(kind, downloaded, total) => {
                if let Some(op) = self.dep_ops.get_mut(&kind) {
                    op.set_progress(downloaded, total);
                }
                Task::none()
            }
            BackendResult::DependencyInstalled(kind, status) => {
                let installed = status.is_ok();
                if let Some(op) = self.dep_ops.get_mut(&kind) {
                    op.status = match status {
                        Ok(()) => DepStatus::Installed,
                        Err(e) => DepStatus::InstallFailed(e),
                    };
                    op.refresh(kind);
                    if installed {
                        op.update_available = None;
                    }
                }
                // The startup dialog reads its completion/toast state from the
                // shared `dep_ops` map rather than keeping its own copies.
                if let Some(Dialog::Dependencies(dialog)) = &self.dialog {
                    let any_ok = dialog.selected.iter().any(|k| {
                        self.dep_ops
                            .get(k)
                            .is_some_and(|o| o.status == DepStatus::Installed)
                    });
                    if dialog.all_resolved(&self.dep_ops) && any_ok {
                        self.notify(self.strings.deps_installed_toast);
                    }
                }
                Task::none()
            }
            BackendResult::DependencyDeleted(kind, status) => {
                let deleted = status.is_ok();
                if let Some(op) = self.dep_ops.get_mut(&kind) {
                    op.status = match status {
                        Ok(()) => DepStatus::Idle,
                        Err(e) => DepStatus::DeleteFailed(e),
                    };
                    op.refresh(kind);
                    if deleted {
                        op.update_available = None;
                    }
                }
                Task::none()
            }
            BackendResult::DependencyProbed { remote, results } => {
                if remote {
                    self.dep_probe_in_flight = false;
                }
                for (kind, probe) in results {
                    let Some(op) = self.dep_ops.get_mut(&kind) else {
                        continue;
                    };
                    op.version = probe.version;
                    match probe.update {
                        Some(Ok(tag)) => op.update_available = tag,
                        Some(Err(e)) => debug!("{} update check failed: {e}", kind.name()),
                        None => {}
                    }
                }
                Task::none()
            }
            BackendResult::SearchResults(rid, tracks, tab) => {
                self.process_search_results(rid, tracks, tab);
                Task::none()
            }
            BackendResult::SearchResultsAppend(rid, tracks, tab) => {
                self.process_search_results_append(rid, tracks, tab);
                Task::none()
            }
            BackendResult::BrowseResults(rid, tracks, meta) => {
                self.process_browse_results(rid, tracks, meta);
                self.capture_bounds_task()
            }
            BackendResult::ArtistIdResolved {
                rid,
                provider,
                resolved_id,
            } => {
                self.apply_artist_id_resolved(rid, provider, &resolved_id);
                Task::none()
            }
            BackendResult::ArtistSectionLoaded {
                rid,
                provider,
                kind,
                data,
            } => {
                self.apply_artist_section(rid, provider, kind, *data);
                self.capture_bounds_task()
            }
            BackendResult::CardPlaylistReady(name, tracks) => {
                self.process_card_playlist_ready(&name, &tracks);
                self.capture_bounds_task()
            }
            BackendResult::RadioResults(rid, tracks) => {
                self.process_radio_results(rid, tracks);
                Task::none()
            }
            BackendResult::DownloadComplete(track, _provider) => {
                self.process_download_complete(track);
                Task::none()
            }
            BackendResult::DownloadError(provider, error) => {
                error!("Download error: {}", error.detail);
                self.notify_error(self.strings.error_reason_on(provider, &error));
                Task::none()
            }
            BackendResult::PlayerClientEvent(event) => {
                self.notify_client_event(event);
                Task::none()
            }
            BackendResult::SearchError(rid, provider, error) => {
                self.play_after_browse.remove(&rid);
                self.process_search_error(rid, provider, &error);
                Task::none()
            }
            BackendResult::EditTrackProviderResolved(provider, resolved) => {
                self.apply_edit_track_provider_resolution(provider, resolved);
                Task::none()
            }
            BackendResult::EditTrackProviderError(provider, error) => {
                if let Some(Dialog::Edit(edit)) = &mut self.dialog {
                    edit.finding = None;
                }
                warn!("Edit track lookup failed: {}", error.detail);
                self.notify_error(self.strings.error_reason_on(provider, &error));
                Task::none()
            }
            BackendResult::ManualSearchResults { rid, results } => {
                self.apply_manual_search_results(rid, results)
            }
            BackendResult::ProviderResolved {
                original,
                provider,
                resolved,
                rid,
                pos,
                play,
            } => {
                self.apply_provider_resolution(original, provider, resolved, rid, pos, play);
                Task::none()
            }
            BackendResult::ProviderResolveError {
                title,
                provider,
                message,
            } => {
                warn!("Resolving \"{title}\" failed: {}", message.detail);
                let reason = self.strings.error_reason(&message).to_string();
                self.notify_error((self.strings.failed_resolve_on)(
                    &title,
                    &self.strings.provider(provider),
                    &reason,
                ));
                Task::none()
            }
            BackendResult::ThumbnailDownloaded(provider, id) => {
                self.thumbnail_index.mark_downloaded(provider, &id);
                Task::none()
            }
            BackendResult::NormalizationComputed(id, gain) => {
                if self.pending_normalization_id.as_deref() == Some(id.as_str()) {
                    self.pending_normalization_id = None;
                }
                self.normalization_cache.insert(id, gain);
                crate::audio::save_gains(&self.normalization_cache);
                Task::none()
            }
            BackendResult::LocalFilesPicked(paths) => {
                if !paths.is_empty() {
                    self.handle_add_local_music(&paths);
                }
                Task::none()
            }
            BackendResult::LyricsFetched(result, track_id, provider) => {
                self.process_lyrics_fetched(result, &track_id, provider)
            }
            BackendResult::LyricsTranslationFetched(result, track_id, provider) => {
                self.process_lyrics_translation_fetched(&result, &track_id, provider)
            }
            BackendResult::TranslationDone {
                rid,
                pane,
                track_id,
                language,
                text,
            } => self.process_translation_done(rid, pane, &track_id, &language, &text),
            BackendResult::TranslationError { rid, message } => {
                self.process_translation_error(rid, &message)
            }
            BackendResult::TranslationModels(models) => {
                self.process_translation_models(models);
                Task::none()
            }
            BackendResult::TranslationModelsError(message) => {
                self.process_translation_models_error(&message);
                Task::none()
            }
            BackendResult::CustomProviderTested { rid, result } => {
                self.process_custom_provider_tested(rid, result);
                Task::none()
            }
            BackendResult::ServerPlaylists { provider, result } => {
                self.apply_server_playlists(provider, result)
            }
            BackendResult::ServerPlaylistWritten {
                write_id,
                target,
                result,
            } => self.apply_server_playlist_write(write_id, &target, result),
            BackendResult::HomeLoaded {
                rid,
                provider,
                result,
            } => self.handle_home_loaded(rid, provider, result),
            BackendResult::ImportPathsPicked { method, paths } => {
                if paths.is_empty() {
                    Task::none()
                } else {
                    self.handle_import_paths(method, &paths)
                }
            }
            BackendResult::VersionChecked(result) => self.process_version_checked(result),
            BackendResult::UpdateProgress(downloaded, total) => {
                if let crate::app::update::UpdateStatus::Updating { progress } =
                    &mut self.update_status
                {
                    *progress = (downloaded, total);
                }
                Task::none()
            }
            BackendResult::UpdateComplete(result) => {
                self.process_update_complete(result);
                Task::none()
            }
        }
    }

    /// A failed search/browse/radio fetch: surface the error on the
    /// requesting pane's view only while it is still waiting (never wiping
    /// loaded results), plus a toast. The reason names the backend the
    /// request went to, since the failing view can be a radio or browse page
    /// whose header says nothing about it.
    fn process_search_error(
        &mut self,
        rid: u64,
        provider: crate::providers::ProviderId,
        error: &crate::providers::ProviderError,
    ) {
        error!("Search request {rid} failed: {}", error.detail);
        let reason = self.strings.error_reason_on(provider, error);
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            let slot = self.pane_mut(pane).history_entry_mut(idx);
            slot.request_id = 0;
            if matches!(
                slot.kind,
                ViewKind::Search(_)
                    | ViewKind::SongRadio(_)
                    | ViewKind::ArtistRadio(_)
                    | ViewKind::Album(_)
                    | ViewKind::PlaylistView(_)
            ) {
                slot.set_failed(reason.clone());
                if let ViewKind::Search(s) = &mut slot.kind {
                    s.append_in_flight = false;
                }
            }
        }
        self.notify_error((self.strings.search_failed)(&reason));
    }

    fn process_download_complete(&mut self, track: crate::types::Track) {
        let path = track.local_path().unwrap_or_default();
        self.notify((self.strings.download_complete)(&path));
        self.thumbnail_index
            .mark_downloaded(track.source, track.primary_id());
        let panes: Vec<PaneId> = self.pane_ids_unsorted();
        for pane in panes {
            if matches!(self.view_data_in(pane).kind, ViewKind::Downloads) {
                if let Some(tracks) = self.view_data_in_mut(pane).tracks_mut() {
                    tracks.push(track.clone());
                }
            }
        }
        self.download_registry.register(track);
    }

    /// A lyrics fetch finished: apply it to every pane waiting on lyrics
    /// for that track from that provider. Panes are independent — a pane
    /// showing another provider keeps its own state and fetch.
    fn process_lyrics_fetched(
        &mut self,
        result: Result<crate::lyrics::Lyrics, String>,
        track_id: &str,
        provider: crate::lyrics::LyricsProvider,
    ) -> Task<Message> {
        self.lyrics_requests
            .remove(&(track_id.to_owned(), provider));
        if track_id.is_empty() {
            return Task::none();
        }
        let shared = match result {
            Ok(lyrics) => Ok(Arc::new(lyrics)),
            Err(e) => Err(e),
        };
        let mut tasks = Vec::new();
        let panes: Vec<PaneId> = self.pane_ids_unsorted();
        for pane in panes {
            let waiting = self.pane(pane).lyrics.as_ref().is_some_and(|state| {
                state.track_id.as_deref() == Some(track_id)
                    && state.provider == provider
                    && !state.editing
            });
            if !waiting {
                continue;
            }
            self.flush_note_draft(pane);
            let Some(state) = self.pane_mut(pane).lyrics.as_mut() else {
                continue;
            };
            match &shared {
                Ok(lyrics) => Self::install_lyrics(state, Arc::clone(lyrics)),
                Err(e) => {
                    state.lyrics = crate::load_state::LoadState::Failed(e.clone());
                    state.reset_translation_state();
                    state.reset_note_state();
                }
            }
            state.track_id = Some(track_id.to_owned());
            self.sync_lyrics_editor(pane);
            tasks.push(self.scroll_lyrics_to_active(pane));
        }
        if let Ok(lyrics) = &shared {
            self.lyrics_cache.insert(track_id, lyrics.as_ref().clone());
            self.lyrics_cache.save();
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            tasks.insert(0, self.capture_bounds_task());
            Task::batch(tasks)
        }
    }

    /// A lazy translation finished: merge it into every pane holding ready
    /// lyrics for that track from that provider. Only panes still waiting on
    /// this language switch to it; the rest keep their selection and pick the
    /// content up from the cache.
    fn process_lyrics_translation_fetched(
        &mut self,
        result: &Result<crate::lyrics::TranslatedLyrics, String>,
        track_id: &str,
        provider: crate::lyrics::LyricsProvider,
    ) -> Task<Message> {
        if track_id.is_empty() {
            return Task::none();
        }
        let mut tasks = Vec::new();
        let mut cache_write: Option<crate::lyrics::Lyrics> = None;
        let panes: Vec<PaneId> = self.pane_ids_unsorted();
        for pane in panes {
            let waiting = self.pane(pane).lyrics.as_ref().is_some_and(|state| {
                state.track_id.as_deref() == Some(track_id)
                    && state.provider == provider
                    && !state.editing
                    && matches!(state.lyrics, crate::load_state::LoadState::Ready(_))
            });
            if !waiting {
                continue;
            }
            let language = match &result {
                Ok(t) => t.language.clone(),
                Err(_) => match self
                    .pane(pane)
                    .lyrics
                    .as_ref()
                    .and_then(|s| s.loading_translation.clone())
                {
                    Some(language) => language,
                    None => continue,
                },
            };
            let wants_it = self.pane(pane).lyrics.as_ref().is_some_and(|state| {
                state.loading_translation.as_deref() == Some(language.as_str())
            });
            if !wants_it {
                continue;
            }
            self.flush_note_draft(pane);
            let mut failure = None;
            {
                let Some(state) = self.pane_mut(pane).lyrics.as_mut() else {
                    continue;
                };
                state.loading_translation = None;
                match &result {
                    Ok(translation) => {
                        let crate::load_state::LoadState::Ready(lyrics) = &mut state.lyrics else {
                            continue;
                        };
                        let lyrics = Arc::make_mut(lyrics);
                        if let Some(slot) = lyrics
                            .translations
                            .iter_mut()
                            .find(|t| t.language == language)
                        {
                            *slot = translation.clone();
                        } else {
                            lyrics.translations.push(translation.clone());
                        }
                        cache_write.get_or_insert_with(|| lyrics.clone());
                        state.selected_translation = Some(language.clone());
                        Self::refresh_displayed_lyrics(state);
                    }
                    Err(e) => {
                        failure = Some(e.clone());
                        state.reset_note_state();
                    }
                }
                state.track_id = Some(track_id.to_owned());
            }
            self.sync_lyrics_editor(pane);
            tasks.push(self.scroll_lyrics_to_active(pane));
            if let Some(message) = failure {
                self.notify_error(message);
            }
        }
        if let Some(lyrics) = cache_write {
            self.lyrics_cache.insert(track_id, lyrics);
            self.lyrics_cache.save();
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            tasks.insert(0, self.capture_bounds_task());
            Task::batch(tasks)
        }
    }

    fn slot_tracks(&self, pane: PaneId, idx: usize) -> &[crate::types::Track] {
        match self.pane(pane).nav_history.get(idx).map(|v| &v.kind) {
            Some(ViewKind::Playlist(entry)) => self
                .playlists
                .playlists
                .get(entry.index)
                .map_or(&[], |p| &p.tracks),
            Some(ViewKind::Trashbin) => &self.trashbin.tracks,
            _ => self
                .pane(pane)
                .nav_history
                .get(idx)
                .map_or(&[], |v| v.tracks()),
        }
    }

    fn set_track_at_slot(
        &mut self,
        pane: PaneId,
        history_idx: usize,
        track_idx: usize,
        track: crate::types::Track,
    ) {
        let home = {
            let Some(entry) = self.pane_mut(pane).nav_history.get_mut(history_idx) else {
                return;
            };
            let slot = std::sync::Arc::make_mut(entry);
            if let Some(t) = slot.tracks_mut().and_then(|ts| ts.get_mut(track_idx)) {
                *t = track.clone();
            }
            super::playback::track_home(&slot.kind)
        };
        if let Some(home) = home {
            self.mirror_track_into_store(home, track_idx, track);
        }
    }

    /// Append the next page of search results to the view that asked for it.
    fn process_search_results_append(&mut self, rid: u64, tracks: Vec<Track>, tab: SearchTab) {
        // Both kinds page by at most one page at a time, so a short page (or an
        // empty one) means the search has nothing left.
        let page = if tab.is_track_tab() {
            tracks.len()
        } else {
            tab.card_count().unwrap_or(0)
        };
        let exhausted = page < crate::theme::SEARCH_PAGE_SIZE;
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            {
                let slot = self.pane_mut(pane).history_entry_mut(idx);
                if tab.is_track_tab() {
                    if let Some(existing) = slot.tracks_mut() {
                        existing.extend(tracks);
                    }
                }
                if let ViewKind::Search(s) = &mut slot.kind {
                    s.tab.append_cards(tab);
                    s.exhausted = exhausted;
                    s.append_in_flight = false;
                }
                // New cards carry thumbnails the last seeding pass never saw.
                slot.thumbnails_seeded = false;
                slot.request_id = 0;
            }
            self.finalize_view(pane, idx);
        }
    }

    fn process_browse_results(
        &mut self,
        rid: u64,
        tracks: Vec<Track>,
        meta: Option<crate::providers::AlbumMeta>,
    ) {
        let play = self.play_after_browse.remove(&rid);
        let Some((pane, idx)) = self.slot_for_request(rid) else {
            return;
        };
        // A server playlist's stored count is refreshed from the fetched list,
        // so the sidebar row agrees with what the page shows.
        let server_playlist = match &self.pane(pane).nav_history[idx].kind {
            ViewKind::PlaylistView(reference)
                if reference.provider.capabilities().server_playlists =>
            {
                Some(crate::data::server_playlists::ServerPlaylistId {
                    provider: reference.provider,
                    id: reference.id.clone(),
                })
            }
            _ => None,
        };
        let count = tracks.len();
        self.install_results(pane, idx, tracks);
        if let Some(target) = server_playlist {
            self.server_playlists.set_count(&target, count);
        }
        if let Some(meta) = meta {
            self.apply_album_meta(pane, idx, meta);
        }
        if play && count > 0 {
            self.handle_play_track(crate::app::interaction::TrackPos::new(0, pane));
        }
    }

    fn process_card_playlist_ready(&mut self, name: &str, tracks: &[Track]) {
        let Some(idx) = self
            .playlists
            .playlists
            .iter()
            .position(|playlist| playlist.name == name)
        else {
            return;
        };
        let count = self.playlists.insert_tracks_at(idx, tracks.iter(), PREPEND);
        Self::seed_tracks_thumbnails(&mut self.thumbnail_index, tracks);
        self.notify((self.strings.added_to)(count, name));
    }

    fn process_radio_results(&mut self, rid: u64, tracks: Vec<Track>) {
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            self.install_results(pane, idx, tracks);
        }
    }

    fn apply_provider_resolution(
        &mut self,
        mut original: crate::types::Track,
        provider: crate::providers::ProviderId,
        resolved: Option<crate::types::Track>,
        rid: u64,
        pos: crate::app::interaction::TrackPos,
        play: bool,
    ) {
        if let Some(resolved_track) = resolved {
            if let Some(pt) = resolved_track.providers.get(&provider) {
                original.set_provider(provider, pt.clone());
            }
            original.source = provider;
            self.thumbnail_index
                .ensure(provider, original.primary_id(), original.thumbnail());

            let slot = if is_main_pane(pos.pane) {
                self.slot_for_request(rid)
            } else {
                None
            };

            if let Some((pane, slot)) = slot {
                self.set_track_at_slot(pane, slot, pos.index, original.clone());
            } else if !is_main_pane(pos.pane) {
                self.set_track_at(pos, original.clone());
            }

            if play {
                if let Some((pane, slot)) = slot {
                    let queue = self
                        .slot_tracks(pane, slot)
                        .get(pos.index..)
                        .unwrap_or(&[])
                        .to_vec();
                    self.set_queue(queue);
                    self.record_now_playing_origin();
                } else {
                    self.handle_play_track(pos);
                }
            } else {
                self.spawn_download_thread_for(provider, original);
            }
        } else {
            self.notify_error((self.strings.could_not_find_on)(
                &original.title,
                &self.strings.provider(provider),
            ));
        }
    }

    pub fn send_media_update(&self) {
        if let Some(ref tx) = self.media_update_tx {
            let track = self.session.queue.current();
            let update = MediaUpdate {
                playback: if self.is_playing {
                    MediaPlayback::Playing { progress: None }
                } else if track.is_some() {
                    MediaPlayback::Paused { progress: None }
                } else {
                    MediaPlayback::Stopped
                },
                title: track.map(|t| t.title.clone()).unwrap_or_default(),
                artist: track
                    .map(crate::types::Track::artist_text)
                    .unwrap_or_default(),
                duration_secs: self.duration,
                has_track: track.is_some(),
            };
            let _ = tx.send(update);
        }
    }

    fn process_version_checked(
        &mut self,
        result: Result<crate::app::update::VersionCheckOutcome, String>,
    ) -> Task<Message> {
        match result {
            Ok(crate::app::update::VersionCheckOutcome::PackageManaged) => {
                self.update_status = crate::app::update::UpdateStatus::PackageManaged;
                self.notify_error(self.strings.package_managed);
            }
            Ok(crate::app::update::VersionCheckOutcome::UpToDate) => {
                self.update_status = crate::app::update::UpdateStatus::UpToDate;
            }
            Ok(crate::app::update::VersionCheckOutcome::Available {
                version,
                release_url,
                asset_url,
            }) => {
                self.notify_for(
                    (self.strings.update_available)(&version),
                    std::time::Duration::from_secs(6),
                );
                self.update_status = crate::app::update::UpdateStatus::Available {
                    version,
                    release_url,
                    asset_url,
                };
            }
            Err(err) => {
                self.update_status = crate::app::update::UpdateStatus::Error(err.clone());
                self.notify_error(err);
            }
        }
        Task::none()
    }

    fn process_update_complete(&mut self, result: Result<String, String>) {
        match result {
            Ok(version) => {
                self.notify((self.strings.update_applied)(&version));
                self.update_status = crate::app::update::UpdateStatus::UpdateApplied { version };
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    std::process::exit(0);
                });
            }
            Err(e) => {
                self.update_status = crate::app::update::UpdateStatus::Error(e.clone());
                self.notify_error(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::config;

    #[test]
    fn pause_drops_an_abandoned_load() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.track_loading = true;
        p.process_media_event(&souvlaki::MediaControlEvent::Pause);
        assert!(!p.track_loading);
    }

    #[test]
    fn card_playlist_results_follow_the_name_not_the_original_index() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.playlists.create_at("Target", 0);
        p.playlists.create_at("Other", 0);

        let track = Track {
            title: "Fetched".into(),
            ..Track::default()
        };
        p.process_card_playlist_ready("Target", std::slice::from_ref(&track));

        assert!(p.playlists.playlists[1]
            .tracks
            .iter()
            .any(|t| t.title == "Fetched"));
        assert!(p.playlists.playlists[0].tracks.is_empty());
    }

    #[test]
    fn an_orphaned_play_after_browse_entry_is_dropped() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.play_after_browse.insert(7);
        let _ = p.handle_tick();
        assert!(p.play_after_browse.is_empty());
    }
}
