//! Shared HTTP plumbing for the app updater and the dependency installer.
//!
//! Both download a release asset from GitHub and verify it against a published
//! SHA-256, so the agents, the `User-Agent`, the throttled body reader and the
//! digest helper live here instead of once per caller.

use std::{io::Read, time::Duration};

/// Agent for release lookups and asset downloads. The global timeout covers a
/// whole call including the body, so it has to fit a multi-megabyte binary on
/// a slow link.
pub fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::config::Config::builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_mins(1)))
            .build()
            .new_agent()
    })
}

/// Like [`agent`], but never follows redirects so a `releases/latest` lookup
/// can read the `Location` header instead of downloading the tag page.
pub fn redirect_agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::config::Config::builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_mins(1)))
            .max_redirects(0)
            .build()
            .new_agent()
    })
}

/// `User-Agent` identifying the app; GitHub rejects requests without one.
pub fn user_agent() -> String {
    format!("goosemusic/{}", env!("CARGO_PKG_VERSION"))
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

/// SHA-256 hex digest, used to verify downloads.
pub fn sha256(data: &[u8]) -> String {
    use std::fmt::Write as _;

    use sha2::{Digest, Sha256};

    let mut out = String::with_capacity(64);
    for b in Sha256::digest(data) {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::sha256;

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
}
