pub(crate) mod view;

use std::path::PathBuf;

use tracing::debug;

use crate::{
    domain::{catalog::ProviderId, library::Track, listening::PlayEndReason},
    infrastructure::{
        data::{cache::StreamCache, JsonFileStore},
        providers,
        support::load_state::LoadState,
    },
    presentation::{
        model::{pane::PaneId, ViewKind},
        update::{
            is_main_pane, Message, MusicPlayer, Task, TrackPos, MANUAL_SEARCH_PANE_ID,
            QUEUE_PANE_ID, RECENT_PANE_ID,
        },
    },
};

/// Where an edited track also has to be written back: the copy inside a local
/// playlist, or the trash bin.
#[derive(Clone, Copy)]
pub(crate) enum TrackHome {
    Playlist(usize),
    Trashbin,
}

pub(crate) fn track_home(kind: &ViewKind) -> Option<TrackHome> {
    match kind {
        ViewKind::Playlist(entry) => Some(TrackHome::Playlist(entry.index)),
        ViewKind::Trashbin => Some(TrackHome::Trashbin),
        _ => None,
    }
}

impl MusicPlayer {
    pub fn handle_play_track(&mut self, pos: TrackPos) {
        let TrackPos { index, pane } = pos;
        let track = self.get_track_at(pos);
        if let Some(track) = &track {
            if self.is_trashed(track) {
                return;
            }
        }
        match pane {
            RECENT_PANE_ID => {
                if let Some(track) = track {
                    self.set_queue(vec![track]);
                }
            }
            QUEUE_PANE_ID => {
                let queue = self.session.queue.tracks.get(index..).unwrap_or(&[]);
                self.set_queue(queue.to_vec());
            }
            // The popup's results are a transient list inside a dialog, so
            // there is no view to record as the origin.
            MANUAL_SEARCH_PANE_ID => {
                let queue = self.view_tracks_in(pane).get(index..).unwrap_or(&[]);
                self.set_queue(queue.to_vec());
            }
            _ => {
                let queue = self.view_tracks_in(pane).get(index..).unwrap_or(&[]);
                self.set_queue(queue.to_vec());
                self.record_now_playing_origin();
            }
        }
    }

    /// Snapshot the current view as the source of the track being played.
    /// History entries are shared, so this is a refcount bump, not a copy.
    pub(crate) fn record_now_playing_origin(&mut self) {
        self.session.now_playing_from = Some(self.focused_pane().view_data_arc().clone());
        self.save_session();
    }

    /// Persist `track` back into the list it came from (`pos`), so a resolved
    /// provider id survives and the source view/queue reflects it.
    pub(crate) fn set_track_at(&mut self, pos: TrackPos, track: Track) {
        let TrackPos { index, pane } = pos;
        if pane == QUEUE_PANE_ID {
            if let Some(t) = self.session.queue.tracks.get_mut(index) {
                *t = track;
            }
        } else if pane == MANUAL_SEARCH_PANE_ID {
            if let Some(manual) = self.edit_manual_mut() {
                if let LoadState::Ready(tracks) = &mut manual.results {
                    if let Some(t) = tracks.get_mut(index) {
                        *t = track;
                    }
                }
            }
        } else if is_main_pane(pane) {
            let home = {
                let view = self.view_data_in_mut(pane);
                if let Some(t) = view.tracks_mut().and_then(|ts| ts.get_mut(index)) {
                    *t = track.clone();
                }
                track_home(&view.kind)
            };
            if let Some(home) = home {
                self.mirror_track_into_store(home, index, track);
            }
        }
    }

    /// Copy `track` into the store backing the view it was edited in.
    pub(crate) fn mirror_track_into_store(&mut self, home: TrackHome, index: usize, track: Track) {
        match home {
            TrackHome::Playlist(playlist) => {
                if let Some(t) = self
                    .playlists
                    .playlists
                    .get_mut(playlist)
                    .and_then(|p| p.tracks.get_mut(index))
                {
                    *t = track;
                }
                self.playlists.save();
            }
            TrackHome::Trashbin => {
                self.trashbin.replace_at(index, track);
                self.trashbin.save();
            }
        }
    }

    /// Play the first non-trashed track (preferring its own source when
    /// streamable, else the default provider), replace the queue with
    /// `tracks`, and persist the session. An empty `tracks` clears the queue
    /// without playing. Trashed tracks stay in the queue and are skipped when
    /// playback reaches them.
    pub fn set_queue(&mut self, tracks: Vec<Track>) {
        self.session
            .queue
            .set_queue(tracks, self.config.max_recently_played);
        self.skip_trashed_and_play_current();
    }

    /// Randomize the order of the tracks after the current one, keeping the
    /// track that is playing in place. The queue is itself the playback order,
    /// so there is no separate shuffled order to track or restore, and the
    /// rows visibly move to show the new order. A list search open on the
    /// queue is re-run because its matched indices moved.
    pub fn shuffle_queue(&mut self) -> Task<Message> {
        self.session.queue.shuffle_upcoming(random_seed());
        self.queue_selected_indices.clear();
        self.save_session();
        self.track_list_search
            .as_ref()
            .filter(|search| search.pane == QUEUE_PANE_ID)
            .map(|search| search.query.clone())
            .map_or_else(Task::none, |query| {
                self.handle_track_list_search_input(query)
            })
    }

    /// Advance past trashed tracks at the queue front without recording them
    /// as played, then start the new current track if any. The single choke
    /// point for (re)starting playback on a queue that may begin with
    /// trashed tracks.
    fn skip_trashed_and_play_current(&mut self) {
        self.session
            .queue
            .skip_while(|track| self.trashbin.contains(track));
        if let Some(first) = self.session.queue.current().cloned() {
            let preferred = if first
                .best_stream_provider(first.source, providers::capabilities)
                .is_some()
            {
                first.source
            } else {
                self.config.default_provider
            };
            self.play_track_internal(&first, preferred);
        }
        self.save_session();
        self.media_controls_dirty = true;
    }

    /// Play `pos` through `provider`. If the track already carries that
    /// provider's id, switch its source and play directly; otherwise resolve
    /// the id on `provider` in the background, then stream. Either way the
    /// track's `source` becomes `provider` so the chosen provider's metadata
    /// is what displays and drives playback.
    pub fn play_track_via_provider(&mut self, provider: ProviderId, pos: TrackPos) {
        let Some(track) = self.get_track_at(pos) else {
            return;
        };
        if self.is_trashed(&track) {
            return;
        }
        if track.has_provider(provider) {
            let mut t = track;
            t.source = provider;
            // Persist the source switch back into the list it came from (a
            // playlist is written to disk; the queue is saved via the session)
            // so the chosen provider survives a restart.
            self.set_track_at(pos, t);
            self.handle_play_track(pos);
        } else {
            self.resolve_provider(provider, track, pos, true);
        }
    }

    /// Download the context menu's target tracks from `provider`. Tracks
    /// lacking the provider id are resolved first (best-effort; the resolve
    /// flow stores the id and then downloads).
    pub fn download_track_via_provider(&mut self, provider: ProviderId) {
        let Some(menu) = self.take_context_menu() else {
            return;
        };
        let pane = menu.pos.pane;
        let indices = menu.target_indices;
        let mut to_download: Vec<Track> = Vec::new();
        for &idx in &indices {
            if let Some(track) = self.get_track_at(TrackPos::new(idx, pane)) {
                if track.can_download_from(provider, providers::capabilities(provider)) {
                    to_download.push(track);
                } else {
                    let pos = TrackPos::new(idx, pane);
                    self.resolve_provider(provider, track, pos, false);
                }
            }
        }
        if !to_download.is_empty() {
            self.notify((self.strings.downloading_n)(to_download.len()));
            for track in to_download {
                self.spawn_download_thread_for(provider, track);
            }
        }
    }

    /// Resolve a track's id on `provider` in the background. If `play` is true
    /// the resolved track is streamed; otherwise it is downloaded.
    fn resolve_provider(&mut self, provider: ProviderId, track: Track, pos: TrackPos, play: bool) {
        self.notify((self.strings.resolving_on)(
            &track.title,
            &self.strings.provider(provider),
        ));
        let rid = if is_main_pane(pos.pane) && self.session.panes.contains_key(&pos.pane) {
            self.slot_request_id(pos.pane)
        } else {
            0
        };
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let resolved = crate::infrastructure::providers::resolve_id(provider, &track);
            let _ = tx.send(match resolved {
                Ok(resolved) => crate::presentation::model::BackendResult::ProviderResolved {
                    original: track,
                    provider,
                    resolved,
                    rid,
                    pos,
                    play,
                },
                Err(e) => crate::presentation::model::BackendResult::ProviderResolveError {
                    title: track.title,
                    provider,
                    message: e.into(),
                },
            });
        });
    }

    pub fn play_track_internal(&mut self, track: &Track, preferred: ProviderId) {
        self.begin_listen(track);
        self.track_loading = true;
        self.progress = 0.0;
        self.progress_at = std::time::Instant::now();
        self.duration = track.duration() as f32;
        // The active track changed: drop any cached lyrics so the overlay
        // re-fetches for the new track when reopened.
        self.clear_lyrics_for_track_change();

        // Look up any cached normalization gain (1.0 when disabled or unknown).
        let gain = self.normalization_gain_for(track);

        // The file to analyze for loudness: complete for downloaded/local/
        // cached tracks, still downloading for a fresh stream.
        let mut streaming = false;

        // Prefer an on-disk local file (downloaded or imported) over
        // streaming; a track can carry a local path while also being
        // streamable from another provider.
        let mut analysis_path = self.play_local_file(track, gain);

        if analysis_path.is_none() {
            match track.best_stream_provider(preferred, providers::capabilities) {
                None => {
                    // No stream-capable provider right now (e.g. yt-dlp is
                    // missing). A track that was previously streamed may still
                    // have a complete copy in the stream cache, and
                    // downloaded/imported tracks carry a local path — both play
                    // without yt-dlp, so try them before giving up.
                    let cached = track.providers.keys().find_map(|p| {
                        let id = track.provider_id(*p)?;
                        (self.stream_cache.contains(*p, id)).then(|| StreamCache::path_for(*p, id))
                    });
                    if let Some(path) = cached.filter(|p| p.exists()) {
                        debug!("Playing cached copy (no yt-dlp needed): {}", path.display());
                        self.audio
                            .play_cached(path.clone(), track.duration() as f32, gain);
                        self.pending_cache_id = None;
                        analysis_path = Some(path);
                    }
                    if analysis_path.is_none() {
                        // Truly nothing playable: explain why and drop the
                        // spinner — nothing downstream will clear it.
                        self.track_loading = false;
                        self.finish_listen(PlayEndReason::Stopped);
                        if track.providers.keys().any(|p| p.uses_ytdlp()) {
                            self.notify(self.strings.deps_play_requires_yt_dlp);
                        } else {
                            self.notify(self.strings.deps_source_not_playable);
                        }
                        return;
                    }
                }
                Some(provider) => {
                    let id = track.provider_id(provider).unwrap_or_default().to_string();

                    if self.stream_cache.contains(provider, &id) {
                        let path = StreamCache::path_for(provider, &id);
                        debug!("Playing from cache: {}", path.display());
                        self.audio
                            .play_cached(path.clone(), track.duration() as f32, gain);
                        self.pending_cache_id = None;
                        analysis_path = Some(path);
                    } else {
                        let url = track
                            .provider_url(provider)
                            .map(str::to_string)
                            .unwrap_or_default();
                        self.pending_cache_id = Some(crate::presentation::model::PendingCache {
                            provider_id: provider,
                            id: id.clone(),
                        });
                        let cache_path = StreamCache::path_for(provider, &id);
                        debug!(
                            "Streaming ({}): {}",
                            crate::infrastructure::providers::display_name(provider),
                            cache_path.display()
                        );
                        if provider.uses_ytdlp() {
                            self.audio.play_stream_cache(
                                &url,
                                track.duration() as f32,
                                cache_path.clone(),
                                gain,
                            );
                        } else {
                            self.audio.play_stream_http(
                                &url,
                                track.duration() as f32,
                                cache_path.clone(),
                                gain,
                            );
                        }
                        streaming = true;
                        analysis_path = Some(cache_path);
                    }
                }
            }
        }

        // Kick off background loudness analysis so subsequent plays are
        // normalized. A streaming track's cache is incomplete until it
        // finishes downloading, so defer analysis to the tick loop.
        if self.config.volume_normalization
            && !self.normalization_cache.contains_key(&track.cache_key())
        {
            if streaming {
                self.pending_normalization_id = Some(track.cache_key());
            } else if let Some(path) = analysis_path {
                let key = track.cache_key();
                self.pending_normalization_id = Some(key.clone());
                self.request_normalization_analysis(&key, path);
            }
        }
    }

    /// Play `track` from an on-disk local copy (downloaded or imported) when
    /// one exists, returning the path for loudness analysis. A track may carry
    /// its own local path on its `Local` provider entry even while also being
    /// streamable from another provider, so this runs before stream resolution.
    fn play_local_file(&mut self, track: &Track, gain: f32) -> Option<PathBuf> {
        let dl_key = track.cache_key();
        let local_path = track
            .local_path()
            .or_else(|| self.download_registry.path_for(&dl_key))?;
        let path = PathBuf::from(local_path);
        if !path.exists() {
            return None;
        }
        debug!("Playing local file: {}", path.display());
        self.audio
            .play_cached(path.clone(), track.duration() as f32, gain);
        self.pending_cache_id = None;
        Some(path)
    }

    /// Normalization gain for `track`: the cached value when normalization is
    /// enabled and known, otherwise 1.0 (no change).
    fn normalization_gain_for(&self, track: &Track) -> f32 {
        if self.config.volume_normalization {
            self.normalization_cache
                .get(&track.cache_key())
                .copied()
                .unwrap_or(1.0)
        } else {
            1.0
        }
    }

    /// Decode `path` in the background to compute its normalization gain and
    /// report it back via the result channel for caching.
    pub(crate) fn request_normalization_analysis(&self, track_id: &str, path: PathBuf) {
        let tx = self.result_tx.clone();
        let id = track_id.to_string();
        std::thread::spawn(move || {
            if let Some(gain) = crate::infrastructure::audio::compute_normalization_gain(&path) {
                let _ = tx.send(
                    crate::presentation::model::BackendResult::NormalizationComputed(id, gain),
                );
            }
        });
    }

    pub fn handle_reorder_queue(&mut self, drop_idx: usize, indices: &[usize]) -> Vec<usize> {
        let selection = std::mem::take(&mut self.queue_selected_indices);
        let new_positions = crate::util::reorder_tracks(
            &mut self.session.queue.tracks,
            drop_idx,
            indices,
            selection,
        );
        self.save_session();
        new_positions
    }

    pub fn handle_add_to_queue(&mut self, pane: PaneId, indices: &[usize]) {
        let tracks = self.get_tracks_at(indices, pane);
        if tracks.is_empty() {
            return;
        }
        let inserted = tracks.len();
        let insert_at = self.session.queue.tracks.len().min(1);
        self.session
            .queue
            .tracks
            .splice(insert_at..insert_at, tracks);
        self.save_session();
        let tr = self.strings;
        self.notify((tr.added_to)(inserted, tr.queue));
        self.clear_selection_if_touched_in(pane, indices);
    }

    pub fn handle_remove_from_queue_batch(&mut self, indices: &[usize]) {
        let removed = crate::util::remove_at(&mut self.session.queue.tracks, indices);
        self.media_controls_dirty = true;
        self.save_session();
        let tr = self.strings;
        self.notify((tr.removed_from)(removed, tr.queue));
        self.clear_selection_if_touched_in(QUEUE_PANE_ID, indices);
    }

    pub fn handle_remove_from_recent_batch(&mut self, indices: &[usize]) {
        let removed = self.session.queue.remove_recent_at(indices);
        self.save_session();
        let tr = self.strings;
        self.notify((tr.removed_from)(removed, tr.recently_played));
        self.clear_selection_if_touched_in(RECENT_PANE_ID, indices);
    }

    pub fn toggle_play_pause(&mut self) {
        if let Some(track) = self.session.queue.current().cloned() {
            if self.is_playing {
                self.progress = self.playback_progress();
                self.is_playing = false;
                self.audio.pause();
                self.track_loading = false;
            } else if self.is_trashed(&track) {
                self.skip_trashed_and_play_current();
            } else if self.audio.has_output() {
                self.progress_at = std::time::Instant::now();
                self.is_playing = true;
                self.audio.resume();
            } else {
                self.play_track_internal(&track, track.source);
            }
        }
        self.media_controls_dirty = true;
    }

    pub fn next_track(&mut self) {
        self.finish_listen(PlayEndReason::Skipped);
        self.session
            .queue
            .advance_after_play(self.config.max_recently_played);
        self.session
            .queue
            .skip_while(|track| self.trashbin.contains(track));

        if let Some(t) = self.session.queue.current() {
            self.track_loading = true;
            let t = t.clone();
            self.play_track_internal(&t, t.source);
            self.save_session();
            self.media_controls_dirty = true;
        }
    }

    pub fn previous_track(&mut self) {
        self.finish_listen(PlayEndReason::Skipped);
        let Some(prev_pos) = self
            .session
            .queue
            .previous_pos_filtered(|t| !self.is_trashed(t))
        else {
            return;
        };
        self.session.queue.restore_previous(prev_pos);
        self.track_loading = true;
        if let Some(t) = self.session.queue.current() {
            let t = t.clone();
            self.play_track_internal(&t, t.source);
        }
        self.save_session();
        self.media_controls_dirty = true;
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.session.volume = crate::domain::playback::clamp_fraction(vol);
        self.audio.set_volume(self.session.volume);
        self.save_session();
        self.media_controls_dirty = true;
    }

    pub fn adjust_volume(&mut self, delta: f32) {
        if delta > 0.0 {
            self.muted_volume = None;
        }
        self.set_volume(self.session.volume + delta);
    }

    pub fn toggle_mute(&mut self) {
        if self.session.volume > 0.0 {
            self.muted_volume = Some(self.session.volume);
            self.set_volume(0.0);
        } else {
            let restore = self.muted_volume.take().unwrap_or(0.8);
            self.set_volume(restore);
        }
    }

    pub fn seek_by_seconds(&mut self, delta: f32) {
        if self.duration <= 0.0 {
            return;
        }
        let pos = self.playback_progress() * self.duration + delta;
        self.seek(pos / self.duration);
    }

    pub fn seek(&mut self, frac: f32) {
        let frac = crate::domain::playback::clamp_fraction(frac);
        self.progress = frac;
        self.progress_at = std::time::Instant::now();
        self.audio
            .seek(std::time::Duration::from_secs_f32(frac * self.duration));
        self.media_controls_dirty = true;
    }

    /// Live playback position as a fraction: the anchor advanced by the wall
    /// clock while playing. The progress bar draws from this without polling;
    /// slow ticks re-anchor it against the audio thread to correct drift.
    pub fn playback_progress(&self) -> f32 {
        crate::domain::playback::clamp_fraction(
            if self.is_playing && !self.track_loading && self.duration > 0.0 {
                self.progress + self.progress_at.elapsed().as_secs_f32() / self.duration
            } else {
                self.progress
            },
        )
    }

    /// Seek to an absolute playback position in seconds (used by clicking a
    /// synced lyrics line).
    pub fn seek_to_seconds(&mut self, secs: f32) {
        if self.duration <= 0.0 {
            return;
        }
        let frac = (secs / self.duration).clamp(0.0, 1.0);
        self.seek(frac);
    }
}

/// Seed for the queue shuffle: the wall clock, so every shuffle differs.
fn random_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::data::config;

    fn player() -> MusicPlayer {
        MusicPlayer::new_with(config::Config::default())
    }

    #[test]
    fn unplayable_track_does_not_stick_loading() {
        let mut p = player();
        p.play_track_internal(&Track::default(), ProviderId::YouTube);
        assert!(!p.track_loading);
    }

    fn titled_tracks(count: usize) -> Vec<Track> {
        (0..count)
            .map(|i| Track {
                title: format!("Track {i}"),
                ..Track::default()
            })
            .collect()
    }

    #[test]
    fn shuffling_the_queue_keeps_the_current_track_first_and_clears_selection() {
        let mut p = player();
        p.session.queue.tracks = titled_tracks(10);
        p.queue_selected_indices = vec![3];

        let _ = p.shuffle_queue();

        assert_eq!(
            p.session.queue.current().map(|t| t.title.as_str()),
            Some("Track 0")
        );
        assert!(p.queue_selected_indices.is_empty());
    }

    #[test]
    fn progress_interpolates_from_the_anchor_while_playing() {
        let mut p = player();
        p.duration = 100.0;
        p.progress = 0.5;
        p.progress_at = std::time::Instant::now();
        p.is_playing = true;
        assert!((p.playback_progress() - 0.5).abs() < 0.02);
        p.is_playing = false;
        assert!((p.playback_progress() - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn progress_does_not_advance_while_a_track_loads() {
        let mut p = player();
        p.duration = 100.0;
        p.progress = 0.25;
        p.progress_at = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(10))
            .unwrap();
        p.is_playing = true;
        p.track_loading = true;
        assert!((p.playback_progress() - 0.25).abs() < f32::EPSILON);
        p.track_loading = false;
        assert!(p.playback_progress() > 0.34);
    }
}
