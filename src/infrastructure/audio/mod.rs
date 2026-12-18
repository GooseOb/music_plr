use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

use rodio::cpal::traits::HostTrait;
use tracing::{debug, warn};

use crate::infrastructure::{providers::ClientEvent, support::net};

mod decoder;
mod growing;
mod normalization;
mod probe;
mod symphonia_source;

use growing::GrowingMediaSource;
pub use normalization::{compute_normalization_gain, load_gains, save_gains};
pub use probe::probe_duration;
use symphonia_source::SymphoniaStreamingSource;

#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct PlayerState {
    pub is_playing: bool,
    pub duration: f32,
    pub progress: f32,
    pub volume: f32,
    pub stream_finished: bool,
    pub cache_ready: bool,
    pub has_output: bool,
    pub error: Option<String>,
    pub client_event: Option<ClientEvent>,
    pub outdated_hint: bool,
}

pub struct AudioPlayer {
    cmd_tx: Sender<PlayerCommand>,
    state: Arc<Mutex<PlayerState>>,
}

enum PlayerCommand {
    StreamAndCache {
        url: String,
        duration: f32,
        cache_path: PathBuf,
        gain: f32,
    },
    StreamHttp {
        url: String,
        duration: f32,
        cache_path: PathBuf,
        gain: f32,
    },
    PlayCached {
        cache_path: PathBuf,
        duration: f32,
        gain: f32,
    },
    Pause,
    Resume,
    SetVolume(f32),
    Seek(Duration),
}

impl AudioPlayer {
    /// Spawn the dedicated output thread and return a handle to it.
    ///
    /// The thread body is one long-lived state machine: it owns the player,
    /// yt-dlp child, and cache-file handles as locals, and each loop iteration
    /// drains a command then polls playback/download progress. Splitting it
    /// further would mean hoisting that state into a struct purely to satisfy
    /// a line count, so the length is deliberate.
    #[allow(unused_assignments, clippy::too_many_lines)]
    pub fn new(initial_volume: f32, on_change: impl Fn() + Send + 'static) -> Self {
        let state = Arc::new(Mutex::new(PlayerState {
            is_playing: false,
            duration: 0.0,
            progress: 0.0,
            volume: initial_volume,
            stream_finished: false,
            cache_ready: false,
            has_output: false,
            error: None,
            client_event: None,
            outdated_hint: false,
        }));

        let (cmd_tx, cmd_rx) = mpsc::channel::<PlayerCommand>();
        let state_clone = state.clone();

        thread::spawn(move || {
            let mut output: Option<rodio::Player> = None;
            let mut output_stream: Option<rodio::MixerDeviceSink> = None;
            let mut ytdlp: Option<std::process::Child> = None;
            let mut ytdlp_stderr: Option<std::sync::Arc<std::sync::Mutex<Vec<u8>>>> = None;
            // Set to `true` while the copy thread is still draining yt-dlp's
            // stdout into the cache file. The native decoder reads the (growing)
            // cache file and blocks at EOF until this flips to `false`, then
            // treats EOF as genuine end-of-track.
            let mut writer_alive: Option<Arc<AtomicBool>> = None;
            // The cache file rodio currently reads. For `StreamAndCache` this
            // is the persistent cache file (written directly from yt-dlp's
            // stdout by a copy thread, then decoded by symphonia); for
            // `PlayCached` it is the already-complete cache file. It is
            // intentionally *never* deleted here — the `StreamCache` owns its
            // lifecycle (LRU eviction) — which also avoids a use-after-unlink
            // race while rodio is still reading.
            let mut playback_file: Option<PathBuf> = None;
            let mut stream_url: Option<String> = None;
            let mut expected_duration: f32 = 0.0;
            let mut stream_active: bool = false;
            // Whether the current stream started on the remembered winner
            // without racing: a client-dependent failure then retries once
            // with a fresh race instead of surfacing an error.
            let mut stream_allow_retry: bool = false;
            // Whether this stream already consumed that retry, so the
            // "yt-dlp may be out of date" hint only fires after a second,
            // post-race failure rather than on the first attempt.
            let mut stream_retried: bool = false;
            // The normalization gain for the currently-streaming track, set
            // when `StreamAndCache` arrives and read by the progressive-decode
            // block below (which runs outside that match arm's scope).
            let mut pending_gain: f32 = 1.0;
            // Whether the current source already reported reaching its end, so
            // the empty player wakes the UI once rather than on every poll.
            let mut finished_reported: bool = false;

            /// Kill yt-dlp, stop playback, and reset pipeline state.
            /// Deliberately leaves cache files alone — those are owned by
            /// `StreamCache` and must persist for future replays.
            macro_rules! reset_pipeline {
                () => {
                    if let Some(mut p) = ytdlp.take() {
                        let _ = p.kill();
                        let _ = p.wait();
                    }
                    ytdlp_stderr.take();
                    // yt-dlp's stdout is drained into the cache file by the copy
                    // thread; killing yt-dlp ends that thread. Drop the
                    // `writer_alive` flag so any in-flight reader stops blocking.
                    writer_alive.take();
                    stream_active = false;
                    stream_allow_retry = false;
                    stream_retried = false;
                    stream_url = None;
                    playback_file = None;
                    output = None;
                    if let Ok(mut st) = state_clone.lock() {
                        st.stream_finished = false;
                        st.cache_ready = false;
                        st.has_output = false;
                        st.is_playing = false;
                        st.progress = 0.0;
                    }
                    finished_reported = false;
                };
            }

            loop {
                match cmd_rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(cmd) => match cmd {
                        PlayerCommand::StreamAndCache {
                            url,
                            duration,
                            cache_path,
                            gain,
                        } => {
                            if let Some(ref current) = stream_url {
                                if current == &url {
                                    debug!("Ignoring duplicate StreamAndCache for same URL");
                                    continue;
                                }
                            }

                            if is_duplicate_stream(stream_url.as_deref(), &url, "StreamAndCache") {
                                continue;
                            }

                            reset_pipeline!();
                            ensure_cache_dir(&cache_path);

                            debug!(
                                "Streaming yt-dlp raw audio to cache file: {} (duration={})",
                                cache_path.display(),
                                duration
                            );

                            // Start streaming right away on yt-dlp's defaults
                            // (best quality for most videos) without blocking
                            // on a race; a client-dependent failure retries
                            // below with the quality-aware race winner. Never
                            // start on the remembered winner: it was the best
                            // client for a *different* video and may only
                            // offer a low-bitrate muxed MP4 here (e.g.
                            // `android` serving format 18 while defaults
                            // serve 140).
                            let Some((child, alive_flag, stderr_buf)) =
                                spawn_stream_to_cache(&url, &cache_path, None)
                            else {
                                continue;
                            };

                            ytdlp = Some(child);
                            ytdlp_stderr = Some(stderr_buf);
                            writer_alive = Some(alive_flag);
                            playback_file = Some(cache_path);
                            stream_allow_retry =
                                crate::infrastructure::providers::ytdlp::is_youtube_url(&url);
                            stream_url = Some(url);
                            expected_duration = duration;
                            stream_active = true;
                            pending_gain = gain;
                        }

                        PlayerCommand::StreamHttp {
                            url,
                            duration,
                            cache_path,
                            gain,
                        } => {
                            if is_duplicate_stream(stream_url.as_deref(), &url, "StreamHttp") {
                                continue;
                            }

                            reset_pipeline!();
                            ensure_cache_dir(&cache_path);

                            debug!(
                                "Streaming HTTP audio to cache file: {} (duration={})",
                                cache_path.display(),
                                duration
                            );

                            let Some(alive_flag) = spawn_http_stream_to_cache(&url, &cache_path)
                            else {
                                continue;
                            };

                            ytdlp = None;
                            writer_alive = Some(alive_flag);
                            playback_file = Some(cache_path);
                            stream_url = Some(url);
                            expected_duration = duration;
                            stream_active = true;
                            pending_gain = gain;
                        }

                        PlayerCommand::PlayCached {
                            cache_path,
                            duration,
                            gain,
                        } => {
                            reset_pipeline!();

                            debug!(
                                "Playing cached file (decoded directly via symphonia): {:?}",
                                cache_path
                            );

                            // Error details already logged inside start_source
                            if let Some(active) = Self::start_source(
                                &cache_path,
                                None,
                                duration,
                                &state_clone,
                                gain,
                                &mut output_stream,
                            ) {
                                output = Some(active);
                                on_change();
                            }

                            // No temp file or streaming state for direct playback;
                            // the cache file is owned by StreamCache and left on disk.
                            playback_file = None;
                            expected_duration = duration;
                            stream_active = false;
                        }

                        PlayerCommand::Pause => {
                            if let Some(s) = &output {
                                s.pause();
                                if let Ok(mut st) = state_clone.lock() {
                                    st.is_playing = false;
                                }
                            }
                        }
                        PlayerCommand::Resume => {
                            if let Some(s) = &output {
                                s.play();
                                if let Ok(mut st) = state_clone.lock() {
                                    st.is_playing = true;
                                }
                            }
                        }
                        PlayerCommand::SetVolume(v) => {
                            if let Some(s) = &output {
                                s.set_volume(v);
                            }
                            if let Ok(mut st) = state_clone.lock() {
                                st.volume = v;
                            }
                        }
                        PlayerCommand::Seek(pos) => {
                            if let Some(s) = &output {
                                let _ = s.try_seek(pos);
                            }
                        }
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }

                let mut report_end = false;
                if let Some(s) = &output {
                    if let Ok(mut st) = state_clone.lock() {
                        st.is_playing = !s.empty() && !s.is_paused();
                        if st.duration > 0.0 && !s.empty() {
                            st.progress = (s.get_pos().as_secs_f32() / st.duration).min(1.0);
                        } else if s.empty() {
                            st.is_playing = false;
                            st.progress = 0.0;
                            st.stream_finished = true;
                            report_end = !finished_reported;
                            finished_reported = true;
                        }
                    }
                }
                if report_end {
                    on_change();
                }

                // Detect download completion: the cache file is whole once
                // yt-dlp has exited *and* the copy thread has drained its
                // stdout into the cache file (`writer_alive` flips to false).
                // This only flips `cache_ready` (for cache registration); it
                // does NOT gate playback — decoding starts as soon as enough
                // of the file has arrived (see below), so the track streams
                // progressively rather than after a full download. `PlayCached`
                // has no streaming state and finishes via the player-empty path.
                if stream_active {
                    // `ytdlp` is `None` for the direct-HTTP path (StreamHttp),
                    // so treat a missing child process as already finished.
                    let child_done = ytdlp
                        .as_mut()
                        .is_none_or(|p| p.try_wait().ok().flatten().is_some());
                    let copy_done = writer_alive
                        .as_ref()
                        .is_none_or(|w| !w.load(Ordering::Acquire));

                    if child_done && copy_done {
                        let mut download_ok = true;
                        if let Some(exit) = ytdlp.as_mut().and_then(|p| p.try_wait().ok().flatten())
                        {
                            if !exit.success() {
                                download_ok = false;
                                let error_msg =
                                    ytdlp_stderr
                                        .as_ref()
                                        .map(|buf| {
                                            String::from_utf8_lossy(&buf.lock().map_or_else(
                                                |e| e.into_inner().clone(),
                                                |b| b.clone(),
                                            ))
                                            .trim()
                                            .to_string()
                                        })
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or_else(|| {
                                            format!("yt-dlp exited with error ({exit})")
                                        });
                                let client_failure =
                                    crate::infrastructure::providers::ytdlp::is_client_failure(
                                        &error_msg,
                                    );
                                let retry = stream_allow_retry
                                    && stream_url.as_deref().is_some_and(
                                        crate::infrastructure::providers::ytdlp::is_youtube_url,
                                    )
                                    && client_failure;
                                stream_allow_retry = false;
                                if client_failure {
                                    crate::infrastructure::providers::ytdlp::forget_client();
                                }
                                if retry {
                                    if let (Some(url), Some(path)) =
                                        (stream_url.clone(), playback_file.clone())
                                    {
                                        let (winner, _) =
                                            crate::infrastructure::providers::ytdlp::resolve_player_client(
                                                &url,
                                                crate::infrastructure::providers::ytdlp::STREAM_FORMAT,
                                                &|event| {
                                                    set_client_event(&state_clone, event);
                                                    on_change();
                                                },
                                            );
                                        // Drop the partial output and truncate
                                        // the cache file so the retry starts
                                        // clean; decoding restarts below once
                                        // enough of the new stream has landed.
                                        let _ = std::fs::File::create(&path);
                                        output = None;
                                        if let Ok(mut st) = state_clone.lock() {
                                            st.has_output = false;
                                            st.is_playing = false;
                                            st.progress = 0.0;
                                        }
                                        if let Some((child, alive, stderr_buf)) =
                                            spawn_stream_to_cache(&url, &path, winner.as_deref())
                                        {
                                            ytdlp = Some(child);
                                            ytdlp_stderr = Some(stderr_buf);
                                            writer_alive = Some(alive);
                                            stream_retried = true;
                                            continue;
                                        }
                                    }
                                }
                                if let Ok(mut st) = state_clone.lock() {
                                    if stream_retried
                                        && crate::infrastructure::providers::ytdlp::is_outdated_failure(&error_msg)
                                    {
                                        st.outdated_hint = true;
                                    }
                                    st.error = Some(error_msg);
                                }
                                on_change();
                            }
                        }
                        ytdlp.take();
                        writer_alive.take();
                        // Download complete: register the cache and end the
                        // streaming state. Playback (already started above)
                        // continues independently of `stream_active`.
                        stream_active = false;
                        // A growing file can be undecodable until its header
                        // is whole, so retry once from the finished file;
                        // otherwise the first play of such a track stays
                        // silent until the user starts it again from cache.
                        if download_ok && output.is_none() {
                            if let Some(path) = playback_file.as_ref() {
                                let ready = std::fs::metadata(path).is_ok_and(|m| m.len() > 8192);
                                if ready {
                                    output = Self::start_source(
                                        path,
                                        None,
                                        expected_duration,
                                        &state_clone,
                                        pending_gain,
                                        &mut output_stream,
                                    );
                                    if output.is_some() {
                                        on_change();
                                    }
                                }
                            }
                        }
                        if let Ok(mut st) = state_clone.lock() {
                            st.cache_ready = true;
                        }
                        on_change();
                    }
                }

                // Begin decoding once the container header has landed (so the
                // sequential probe succeeds) — but only while `output` is
                // still `None`, so we never restart the track mid-playback, and
                // only while `stream_active` (the completion block below relies
                // on it to flip `cache_ready` once the download finishes).
                // symphonia demuxes sequentially from the still-growing file and
                // never seeks during init, so playback starts within a few KB
                // and the reader blocks at EOF until the copy thread is done.
                if stream_active && output.is_none() {
                    if let Some(path) = playback_file.as_ref() {
                        let ready = std::fs::metadata(path).is_ok_and(|m| m.len() > 8192);
                        if ready {
                            // Error details already logged inside start_source
                            if let Some(active) = Self::start_source(
                                path,
                                writer_alive.clone(),
                                expected_duration,
                                &state_clone,
                                pending_gain,
                                &mut output_stream,
                            ) {
                                output = Some(active);
                                on_change();
                            }
                        }
                    }
                }
            }

            // No temp file to remove: the playback file is the cache, owned by
            // `StreamCache`. Leaving it on disk is correct.
        });

        Self { cmd_tx, state }
    }

    /// Build and start a rodio `Player` decoding `path` via symphonia.
    ///
    /// Uses `SymphoniaStreamingSource` rather than a generic decoder: the file
    /// starts out non-seekable while the download runs and becomes seekable in
    /// place once it completes, muxed MP4s need a retry budget for transient
    /// packet-read errors, and the known `expected_duration` has to stand in
    /// for the container's missing length.
    ///
    /// For a live stream `writer_alive` is `Some` — the reader blocks at EOF
    /// until the copy thread finishes; for a cached file it is `None` (real
    /// EOF, and seekable for replay). Returns `None` if the file can't be
    /// opened or the format can't be probed yet (retry on the streaming path).
    /// The OS audio device (`output_stream`) is created once and reused across
    /// tracks instead of reopening per track.
    fn start_source(
        path: &PathBuf,
        writer_alive: Option<Arc<AtomicBool>>,
        duration: f32,
        state: &Arc<Mutex<PlayerState>>,
        gain: f32,
        output_stream: &mut Option<rodio::MixerDeviceSink>,
    ) -> Option<rodio::Player> {
        let file = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(e) => {
                warn!("Failed to open {:?}: {e}", path);
                return None;
            }
        };
        let source = match SymphoniaStreamingSource::new(
            GrowingMediaSource { file, writer_alive },
            duration,
            gain,
        ) {
            Ok(s) => s,
            Err(e) => {
                warn!("SymphoniaStreamingSource::new failed: {e}");
                return None;
            }
        };
        if output_stream.is_none() {
            match open_output_stream(state) {
                Ok(stream) => {
                    *output_stream = Some(stream);
                }
                Err(e) => {
                    warn!("Failed to open audio output stream: {e}");
                    return None;
                }
            }
        }
        let mixer = output_stream.as_ref()?.mixer();
        let player = rodio::Player::connect_new(mixer);
        let vol = state.lock().map_or(1.0, |st| st.volume);
        player.set_volume(vol);
        player.append(source);
        player.play();
        if let Ok(mut st) = state.lock() {
            st.is_playing = true;
            st.duration = duration;
            st.progress = 0.0;
            st.stream_finished = false;
            st.cache_ready = false;
            st.has_output = true;
        }
        Some(player)
    }

    /// Clear the previous track's playback state as soon as a switch is
    /// requested, before the output thread picks the command up, so a tick
    /// landing in between reads a pending switch.
    fn mark_switch(&self, duration: f32) {
        if let Ok(mut st) = self.state.lock() {
            st.is_playing = false;
            st.progress = 0.0;
            st.duration = duration;
            st.stream_finished = false;
        }
    }

    pub fn play_stream_cache(&self, url: &str, duration: f32, cache_path: PathBuf, gain: f32) {
        self.mark_switch(duration);
        let _ = self.cmd_tx.send(PlayerCommand::StreamAndCache {
            url: url.to_string(),
            duration,
            cache_path,
            gain,
        });
    }

    pub fn play_stream_http(&self, url: &str, duration: f32, cache_path: PathBuf, gain: f32) {
        self.mark_switch(duration);
        let _ = self.cmd_tx.send(PlayerCommand::StreamHttp {
            url: url.to_string(),
            duration,
            cache_path,
            gain,
        });
    }

    pub fn play_cached(&self, cache_path: PathBuf, duration: f32, gain: f32) {
        self.mark_switch(duration);
        let _ = self.cmd_tx.send(PlayerCommand::PlayCached {
            cache_path,
            duration,
            gain,
        });
    }

    pub fn pause(&self) {
        let _ = self.cmd_tx.send(PlayerCommand::Pause);
    }

    pub fn resume(&self) {
        let _ = self.cmd_tx.send(PlayerCommand::Resume);
    }

    pub fn set_volume(&self, vol: f32) {
        let _ = self.cmd_tx.send(PlayerCommand::SetVolume(vol));
    }

    pub fn seek(&self, pos: Duration) {
        // Publish the target immediately: the audio thread only refreshes the
        // shared position after the mixer has served the seek order (a buffer
        // period later), and a tick landing in that gap would otherwise read
        // the pre-seek position and re-anchor the UI to it.
        if let Ok(mut st) = self.state.lock() {
            if st.duration > 0.0 {
                st.progress = (pos.as_secs_f32() / st.duration).min(1.0);
            }
        }
        let _ = self.cmd_tx.send(PlayerCommand::Seek(pos));
    }

    /// Clear the `stream_finished` flag in the shared state. Used by the tick
    /// loop to avoid busy-looping the auto-advance when there is no next track
    /// (e.g. a corrupt cached file that emptied without more queue items).
    pub fn clear_stream_finished(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.stream_finished = false;
        }
    }

    pub fn get_state(&self) -> PlayerState {
        self.state
            .lock()
            .map_or_else(|e| e.into_inner().clone(), |st| st.clone())
    }

    pub fn take_error(&self) -> Option<String> {
        self.state.lock().ok().and_then(|mut st| st.error.take())
    }

    /// Take the "yt-dlp may be out of date" signal raised by the last failed
    /// stream, if any.
    pub fn take_outdated_hint(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|mut st| std::mem::take(&mut st.outdated_hint))
    }

    pub fn take_client_event(&self) -> Option<ClientEvent> {
        self.state
            .lock()
            .ok()
            .and_then(|mut st| st.client_event.take())
    }

    pub fn has_output(&self) -> bool {
        self.state.lock().is_ok_and(|st| st.has_output)
    }
}

fn is_duplicate_stream(stream_url: Option<&str>, url: &str, kind: &str) -> bool {
    if stream_url == Some(url) {
        debug!("Ignoring duplicate {kind} for same URL");
        return true;
    }
    false
}

fn ensure_cache_dir(cache_path: &std::path::Path) {
    if let Some(dir) = cache_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
}

/// Open the OS output stream, falling back to the other available devices if
/// the default one refuses to open. Fatal stream errors are forwarded to
/// `PlayerState.error` once per stream (cpal invokes the callback again on
/// every retry, so without the guard an unrecoverable device would flood the
/// shared state and the UI).
fn open_output_stream(
    state: &Arc<Mutex<PlayerState>>,
) -> Result<rodio::MixerDeviceSink, rodio::DeviceSinkError> {
    fn callback(state: Arc<Mutex<PlayerState>>) -> impl FnMut(rodio::CpalError) + Clone + Send {
        let reported = Arc::new(AtomicBool::new(false));
        move |err: rodio::CpalError| {
            if !matches!(
                err.kind(),
                rodio::CpalErrorKind::DeviceNotAvailable
                    | rodio::CpalErrorKind::HostUnavailable
                    | rodio::CpalErrorKind::StreamInvalidated
            ) {
                return;
            }
            if reported.swap(true, Ordering::Relaxed) {
                return;
            }
            if let Ok(mut st) = state.lock() {
                st.error = Some(format!("Audio output error: {err}"));
            }
        }
    }

    let callback = callback(state.clone());
    let open = |device| {
        rodio::DeviceSinkBuilder::from_device(device)
            .ok()
            .and_then(|builder| {
                builder
                    .with_error_callback(callback.clone())
                    .open_sink_or_fallback()
                    .ok()
            })
    };

    let mut sink = rodio::DeviceSinkBuilder::from_default_device()
        .and_then(|builder| {
            builder
                .with_error_callback(callback.clone())
                .open_sink_or_fallback()
        })
        .or_else(|err| {
            rodio::cpal::default_host()
                .output_devices()
                .ok()
                .and_then(|mut devices| devices.find_map(open))
                .ok_or(err)
        })?;
    sink.log_on_drop(false);
    Ok(sink)
}

/// Record a player-client race event for the tick loop to surface as a toast.
fn set_client_event(state: &Arc<Mutex<PlayerState>>, event: ClientEvent) {
    if let Ok(mut st) = state.lock() {
        st.client_event = Some(event);
    }
}

fn copy_loop(reader: &mut (dyn Read + '_), file: &mut std::fs::File, label: &str) {
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if file.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
            Err(e) => {
                warn!("{label} read error: {e}");
                break;
            }
        }
    }
}

fn copy_reader_to_file(
    mut reader: impl Read + Send + 'static,
    path: std::path::PathBuf,
    flag: Arc<AtomicBool>,
    label: &'static str,
) {
    thread::spawn(move || {
        let mut file = match std::fs::File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                warn!("Failed to create cache file: {e}");
                flag.store(false, Ordering::Release);
                return;
            }
        };
        copy_loop(&mut reader, &mut file, label);
        debug!(
            "{label} copy thread done: {} ({} bytes)",
            path.display(),
            file.metadata().map_or(0, |m| m.len())
        );
        flag.store(false, Ordering::Release);
    });
}

/// Spawn a direct HTTP stream of `url` into `cache_path` (used by non-yt-dlp
/// providers). The response body is
/// written straight to the cache file; symphonia decodes the growing file
/// during playback, so there is no transmux step.
fn spawn_http_stream_to_cache(url: &str, cache_path: &std::path::Path) -> Option<Arc<AtomicBool>> {
    let Ok(mut resp) = net::stream_agent().get(url).call() else {
        warn!("Failed to start HTTP stream: {url}");
        return None;
    };

    let alive_flag = Arc::new(AtomicBool::new(true));
    let path = cache_path.to_path_buf();
    let flag = alive_flag.clone();
    thread::spawn(move || {
        let mut file = match std::fs::File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                warn!("Failed to create cache file: {e}");
                flag.store(false, Ordering::Release);
                return;
            }
        };
        let mut reader = resp.body_mut().as_reader();
        copy_loop(&mut reader, &mut file, "HTTP stream");
        debug!(
            "HTTP stream copy thread done: {} ({} bytes)",
            path.display(),
            file.metadata().map_or(0, |m| m.len())
        );
        flag.store(false, Ordering::Release);
    });

    Some(alive_flag)
}

type StreamParts = (std::process::Child, Arc<AtomicBool>, Arc<Mutex<Vec<u8>>>);

/// Spawn `yt-dlp` streaming `url` to stdout plus a thread copying its
/// stdout into `cache_path`, using `client` as the `youtube:player_client`
/// (or yt-dlp's defaults when `None`).
///
/// Returns the child process, a "writer alive" flag that the copy thread
/// clears once the download finishes, and a concurrently-drained stderr
/// buffer (so a chatty yt-dlp can't deadlock on a full pipe). Returns `None`
/// if yt-dlp could not be spawned or exposed no stdout.
fn spawn_stream_to_cache(
    url: &str,
    cache_path: &std::path::Path,
    client: Option<&str>,
) -> Option<StreamParts> {
    // Request AAC-in-M4A (see `STREAM_FORMAT`): symphonia can decode AAC
    // (Opus/WebM has no decoder), and YouTube serves it as a fast-start DASH
    // stream (moov at the front) that demuxes sequentially — ideal for
    // streaming. The muxed tail of the selector covers age-restricted tracks
    // that only offer a 360p MP4.
    let Some(path) = crate::infrastructure::support::deps::resolve_yt_dlp() else {
        warn!(
            "yt-dlp not found; install it from the Dependencies dialog (or place yt-dlp on PATH)"
        );
        return None;
    };
    let mut cmd = Command::new(path);
    cmd.args([
        "-f",
        crate::infrastructure::providers::ytdlp::STREAM_FORMAT,
        "-o",
        "-",
        "--no-warnings",
        "--no-check-formats",
    ])
    .args(crate::infrastructure::support::deps::cookie_args());
    if let Some(arg) = client {
        cmd.args(["--extractor-args", &format!("youtube:player_client={arg}")]);
    }
    cmd.arg(url)
        .current_dir(
            cache_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new(".")),
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            warn!("Failed to spawn yt-dlp: {}", e);
            return None;
        }
    };

    let Some(stdout) = child.stdout.take() else {
        warn!("yt-dlp stdout not available");
        return None;
    };

    let stderr_buf = Arc::new(Mutex::new(Vec::new()));
    if let Some(stderr) = child.stderr.take() {
        let buf = stderr_buf.clone();
        thread::spawn(move || {
            use std::io::Read as _;
            let mut out = Vec::new();
            let _ = std::io::BufReader::new(stderr).read_to_end(&mut out);
            if let Ok(mut b) = buf.lock() {
                *b = out;
            }
        });
    }

    // yt-dlp emits raw `bestaudio` bytes on stdout; write them straight to the
    // cache file. symphonia decodes that growing file directly during
    // playback, so there is no transmux step — exactly one copy on disk.
    let alive_flag = Arc::new(AtomicBool::new(true));
    let path = cache_path.to_path_buf();
    copy_reader_to_file(stdout, path, alive_flag.clone(), "yt-dlp");

    Some((child, alive_flag, stderr_buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starting_a_track_switch_drops_the_previous_state() {
        let (cmd_tx, _cmd_rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(PlayerState {
            is_playing: true,
            duration: 200.0,
            progress: 0.5,
            volume: 1.0,
            stream_finished: true,
            cache_ready: true,
            has_output: true,
            error: None,
            client_event: None,
            outdated_hint: false,
        }));
        let audio = AudioPlayer {
            cmd_tx,
            state: state.clone(),
        };

        audio.mark_switch(120.0);

        let st = state.lock().unwrap();
        assert!(!st.is_playing);
        assert!(st.progress.abs() < f32::EPSILON);
        assert!((st.duration - 120.0).abs() < f32::EPSILON);
        assert!(!st.stream_finished);
    }
}
