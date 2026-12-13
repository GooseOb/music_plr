//! Shared HTTP plumbing: the app's `ureq` agents, `User-Agent`, body helpers
//! and digest functions.
//!
//! Every module that talks to a server goes through here, so connect/overall
//! timeouts, redirect handling and identification are defined once instead of
//! once per backend. The agents differ only in their deadline and options;
//! callers pick the profile that matches how long the response may take.

use std::{io::Read, sync::OnceLock, time::Duration};

/// Connect timeout for every agent: a dead host fails fast instead of parking
/// a background thread.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// `User-Agent` identifying the app; several APIs reject requests without one.
/// `concat!` folds it into a string literal at compile time, so sending it
/// never allocates.
pub fn user_agent() -> &'static str {
    concat!(
        "goosemusic/",
        env!("CARGO_PKG_VERSION"),
        " (",
        env!("CARGO_PKG_REPOSITORY"),
        ")"
    )
}

fn build(global: Option<Duration>, max_redirects: u32, status_as_error: bool) -> ureq::Agent {
    ureq::config::Config::builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(global)
        .max_redirects(max_redirects)
        .http_status_as_error(status_as_error)
        .build()
        .new_agent()
}

/// Agent for API calls and small metadata fetches: providers, lyrics,
/// thumbnails, checksums and version lookups.
pub fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| build(Some(Duration::from_secs(30)), 10, true))
}

/// Agent for release lookups and asset/object downloads, where a whole binary
/// or S3 object may legitimately take longer than an API call.
pub fn download_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| build(Some(Duration::from_mins(1)), 10, true))
}

/// Like [`download_agent`], but never follows redirects so a `releases/latest`
/// lookup can read the `Location` header instead of downloading the tag page.
pub fn redirect_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| build(Some(Duration::from_mins(1)), 0, true))
}

/// Agent for whole-track streaming: the connect must fail fast, but there is no
/// overall deadline because the body is read while the track plays.
pub fn stream_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| build(None, 10, true))
}

/// Agent for chat completions: generous timeout, and non-2xx statuses arrive as
/// `Ok` so the server's error body can be surfaced instead of a bare code.
pub fn translation_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| build(Some(Duration::from_mins(3)), 10, false))
}

/// GET `url` with the app `User-Agent` and `Accept`, treating a `404` as "no
/// record" (`Ok(None)`).
pub fn get_body(url: &str, accept: &str) -> Result<Option<ureq::Body>, ureq::Error> {
    match agent()
        .get(url)
        .header("Accept", accept)
        .header("User-Agent", user_agent())
        .call()
    {
        Ok(response) => Ok(Some(response.into_body())),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// A `Read` adapter that reports download progress (bytes fetched / total)
/// through `cb`, throttled to ~2% steps so the UI isn't flooded with updates.
struct ProgressReader<R, F> {
    inner: R,
    downloaded: u64,
    total: u64,
    last_sent: u64,
    cb: F,
}

impl<R: Read, F: Fn(u64, u64)> Read for ProgressReader<R, F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.downloaded += n as u64;
            let step = if self.total == 0 {
                1 << 16
            } else {
                (self.total / 50).max(1)
            };
            if self.downloaded - self.last_sent >= step || self.downloaded >= self.total {
                self.last_sent = self.downloaded;
                (self.cb)(self.downloaded, self.total);
            }
        }
        Ok(n)
    }
}

/// Drain a response body into memory, reporting `(downloaded, total)` as it
/// arrives.
pub fn read_body(
    resp: ureq::http::Response<ureq::Body>,
    progress: impl Fn(u64, u64),
) -> std::io::Result<Vec<u8>> {
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let mut body = resp.into_body();
    let mut reader = ProgressReader {
        inner: body.as_reader(),
        downloaded: 0,
        total,
        last_sent: 0,
        cb: progress,
    };
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Whether `value` is a 64-character hex SHA-256 digest.
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Raw SHA-256 digest, for callers that sign or compare bytes.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};

    Sha256::digest(data).into()
}

/// Lowercase hex encoding of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Lowercase hex SHA-256 digest, used to verify downloads.
pub fn sha256(data: &[u8]) -> String {
    hex(&sha256_bytes(data))
}

#[cfg(test)]
mod tests {
    use super::{hex, sha256};

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"The quick brown fox jumps over the lazy dog"),
            "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        );
    }

    #[test]
    fn hex_encodes_lowercase() {
        assert_eq!(hex(&[0x00, 0x0f, 0xff]), "000fff");
    }
}
