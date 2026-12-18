use std::time::Duration;

use tracing::debug;

use super::{mpsc, warn, Message, MusicPlayer, Task};
use crate::{
    domain::listening::PlayEndReason,
    infrastructure::{data::cache::StreamCache, support::media_controls},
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

        self.reconcile_audio();
        self.tick_listen(self.is_playing);

        self.flush_session();
        self.flush_stats(false);
        self.flush_server_playlist_renames();

        for pane in self.pane_ids_unsorted() {
            self.refresh_stats_snapshot(pane);
            if self.lyrics_in(pane).is_some() {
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

    /// Apply everything the output thread has published to the shared audio
    /// state. Every step is idempotent and guarded by that state, so the
    /// pushed change signal and the tick run the same path: the push applies
    /// a change immediately, the tick re-anchors progress and picks up state
    /// written without a signal (the device error callback).
    pub(crate) fn reconcile_audio(&mut self) {
        let s = self.audio.get_state();
        self.drain_audio_events();
        self.sync_playback_state(&s);
        self.register_pending_cache(&s);
        self.auto_advance(&s);
        self.update_media_controls_if_dirty();
    }

    fn sync_playback_state(&mut self, s: &crate::infrastructure::audio::PlayerState) {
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

    fn register_pending_cache(&mut self, s: &crate::infrastructure::audio::PlayerState) {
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

    fn auto_advance(&mut self, s: &crate::infrastructure::audio::PlayerState) {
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

    pub(crate) fn capture_bounds_task(&self) -> Task<Message> {
        crate::presentation::features::operation::CaptureBounds::with_panes(self.pane_ids()).into()
    }

    fn update_media_controls_if_dirty(&mut self) {
        if self.media_controls_dirty {
            self.send_media_update();
            self.media_controls_dirty = false;
        }
    }
}
