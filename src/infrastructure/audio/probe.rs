//! Audio metadata probing.

/// Returns the duration of the audio file at `path` in seconds, or `None`
/// on any failure (missing file, unsupported codec, corrupt header, zero rate).
pub fn probe_duration(path: &str) -> Option<u32> {
    use std::fs::File;

    use symphonia::core::{
        formats::{probe::Hint, FormatOptions, TrackType},
        io::{MediaSourceStream, MediaSourceStreamOptions},
        meta::MetadataOptions,
    };

    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());

    let mut hint = Hint::new();
    if let Some(ext) = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
    {
        hint.with_extension(ext);
    }

    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .ok()?;

    let track = format.default_track(TrackType::Audio)?;
    let params = track.codec_params.as_ref()?.audio()?;

    // Prefer the exact frame count when the container provides one (its
    // demuxers scale codec frames up to PCM frames); otherwise fall back to
    // the track duration in its own timebase, which also covers containers
    // whose timescale differs from the sample rate.
    let seconds = if let Some(n_frames) = track.num_frames {
        // `sample_rate == 0` would mean a corrupt header, which we treat as
        // undeterminable.
        let sample_rate = params.sample_rate.filter(|&r| r != 0)?;
        n_frames / u64::from(sample_rate)
    } else {
        let time = track.time_base?.calc_duration(track.duration?)?;
        time.as_secs_f64() as u64
    };

    u32::try_from(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::probe_duration;

    #[test]
    fn probing_a_missing_file_yields_nothing() {
        assert_eq!(probe_duration("/nonexistent/path/file.mp3"), None);
    }
}
