# Audio pipeline

Read this when touching playback, seeking, stream caching or normalization.

`AudioPlayer` (`infrastructure/audio/mod.rs`) owns a dedicated output thread driven by an mpsc
command channel; decoding is fully native via symphonia.

- **Stream + cache**: `yt-dlp -f bestaudio[ext=m4a]/bestaudio/best[ext=mp4]/best
  -o -` writes AAC audio (the muxed MP4 fallback covers age-restricted tracks,
  whose AAC symphonia still decodes) into the cache file (`.cache`, owned by
  `StreamCache`). A copy thread drains stdout and flips `writer_alive` when done.
  Once yt-dlp and that thread both finish, the tick registers the cache; track end
  empties the player and auto-advances.
- **Decoding**: `SymphoniaStreamingSource` (a rodio `Source` + `Iterator<Item =
  f32>`) wraps `GrowingMediaSource`, whose seekability flips when the download
  completes — so symphonia probes/demuxes sequentially while live, and in-place
  seeks work on replay. The reader blocks at EOF while `writer_alive`, so playback
  starts within a few KB.
- **HE-AAC**: `infrastructure/audio/decoder.rs` retries HE-AAC as LC-core-only because symphonia
  0.6 rejects SBR outright; this keeps the muxed MP4 fallbacks playable.
- **Volume normalization** (optional, `config.volume_normalization`): a per-track
  RMS/peak gain from `compute_normalization_gain`, applied per sample inside
  `SymphoniaStreamingSource` (so it composes with `set_volume` and survives
  seeking). First play uses gain 1.0; `request_normalization_analysis` fills the
  in-memory cache afterwards.
- **Progress** is a `(fraction, Instant)` anchor interpolated with the wall clock;
  the progress bar draws straight from it, which is why the 1Hz tick is enough.
  While a track switch is in flight (`track_loading`) the play control shows the
  spinner and the anchor stays fixed, so the bar shows the new track at zero.
  The output thread reports change through the callback given to `AudioPlayer`
  (a source starting or ending, a stream cache completing, an error being
  recorded), so the UI reconciles at once.

