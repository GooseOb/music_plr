//! Runtime dependency detection and self-installation.
//!
//! `goosemusic` shells out to `yt-dlp` (streaming, downloads, search fallback).
//! It ships standalone per-OS binaries on its GitHub releases, so the app can
//! download and update one itself into the data directory.
//!
//! Managed copies live under the data directory (`~/.local/share/goosemusic`);
//! older cache-directory copies (`~/.cache/goosemusic`) are migrated on
//! startup by [`migrate_managed_deps_to_data`].
//!
//! Installs resolve the latest upstream tag and verify the binary against that
//! release's `SHA2-256SUMS`. Resolution prefers whichever of the managed copy
//! and a `PATH` install is newer, so a system-managed yt-dlp is never shadowed
//! by a stale managed one.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock, RwLock},
};

use anyhow::{Context, Result};

use crate::{
    infrastructure::support::net,
    util::{version_gt, version_key},
};

/// GitHub release page base, used for the `latest` redirect (tag lookup).
const YT_DLP_RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";

/// GitHub release download endpoint for yt-dlp assets and checksums.
const YT_DLP_DOWNLOADS: &str = "https://github.com/yt-dlp/yt-dlp/releases/download";

/// External tools the app may need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DepKind {
    YtDlp,
}

impl DepKind {
    pub fn name(self) -> &'static str {
        match self {
            DepKind::YtDlp => "yt-dlp",
        }
    }

    pub fn auto_installable(self) -> bool {
        match self {
            DepKind::YtDlp => true,
        }
    }

    /// All dependency kinds, for iteration in the Settings / startup dialogs.
    pub fn all() -> &'static [DepKind] {
        &[DepKind::YtDlp]
    }
}

/// The `yt-dlp` release asset for the current target (standalone binary).
fn yt_dlp_asset() -> &'static str {
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "yt-dlp_linux_aarch64"
    }
    #[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
    {
        "yt-dlp_linux"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "yt-dlp_arm64.exe"
    }
    #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
    {
        "yt-dlp.exe"
    }
    #[cfg(target_os = "macos")]
    {
        "yt-dlp_macos"
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        "yt-dlp"
    }
}

/// Root of the app-managed installs, one subdirectory per release tag.
fn managed_root() -> PathBuf {
    crate::infrastructure::data::data_path("yt-dlp")
}

/// Pre-migration cache root of the app-managed installs.
fn legacy_root() -> PathBuf {
    crate::infrastructure::data::cache_path("yt-dlp")
}

/// Version directories under `root` that contain the platform asset.
fn versions_in(root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let asset = yt_dlp_asset();
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path().join(asset);
            if !path.is_file() {
                return None;
            }
            Some((entry.file_name().to_str()?.to_string(), path))
        })
        .collect()
}

fn newest_in(root: &Path) -> Option<(String, PathBuf)> {
    versions_in(root)
        .into_iter()
        .max_by(|a, b| version_key(&a.0).cmp(&version_key(&b.0)))
}

fn newest_managed() -> Option<(String, PathBuf)> {
    match (newest_in(&managed_root()), newest_in(&legacy_root())) {
        (Some(managed), Some(legacy)) => {
            Some(if version_key(&legacy.0) > version_key(&managed.0) {
                legacy
            } else {
                managed
            })
        }
        (managed, legacy) => managed.or(legacy),
    }
}

/// Version of the app-managed copy, if one is installed.
pub fn managed_version(kind: DepKind) -> Option<String> {
    match kind {
        DepKind::YtDlp => newest_managed().map(|(version, _)| version),
    }
}

static VERSION_CACHE: OnceLock<Mutex<HashMap<PathBuf, Option<String>>>> = OnceLock::new();

/// `--version` of `path`, cached: yt-dlp is a large binary, and resolution
/// runs on every search, stream and download otherwise.
fn probe_version(path: &Path) -> Option<String> {
    let cache = VERSION_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(cached) = cache.lock().ok().and_then(|cache| cache.get(path).cloned()) {
        return cached;
    }
    let version = Command::new(path)
        .arg("--version")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|version| !version.is_empty());
    if let Ok(mut cache) = cache.lock() {
        cache.insert(path.to_path_buf(), version.clone());
    }
    version
}

/// Version of the `yt-dlp` found on `PATH`.
fn system_version() -> Option<String> {
    probe_version(Path::new("yt-dlp"))
}

/// Version the app would actually run: the resolved binary's release tag, or
/// the `PATH` install's `--version`.
pub fn installed_version(kind: DepKind) -> Option<String> {
    match kind {
        DepKind::YtDlp => {
            let path = resolve_yt_dlp()?;
            if path == Path::new("yt-dlp") {
                system_version()
            } else {
                managed_tag(&path).or_else(|| probe_version(&path))
            }
        }
    }
}

/// Release tag of a managed copy, taken from its version directory name so
/// reading it never spawns the binary.
fn managed_tag(path: &Path) -> Option<String> {
    let dir = path.parent()?;
    let managed = managed_root();
    let legacy = legacy_root();
    if dir.parent() != Some(managed.as_path()) && dir.parent() != Some(legacy.as_path()) {
        return None;
    }
    dir.file_name()?.to_str().map(str::to_string)
}

fn move_path(old: &Path, new: &Path) -> Result<()> {
    if let Err(e) = std::fs::rename(old, new) {
        tracing::debug!("rename {} failed ({e}); copying instead", old.display());
        if old.is_dir() {
            copy_dir_all(old, new)?;
            std::fs::remove_dir_all(old)
                .with_context(|| format!("Failed to remove {}", old.display()))?;
        } else {
            std::fs::copy(old, new).with_context(|| format!("Failed to copy {}", old.display()))?;
            std::fs::remove_file(old)
                .with_context(|| format!("Failed to remove {}", old.display()))?;
        }
    }
    Ok(())
}

fn copy_dir_all(old: &Path, new: &Path) -> Result<()> {
    std::fs::create_dir_all(new).with_context(|| format!("Failed to create {}", new.display()))?;
    for entry in
        std::fs::read_dir(old).with_context(|| format!("Failed to read {}", old.display()))?
    {
        let entry = entry?;
        let dest = new.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), &dest)
                .with_context(|| format!("Failed to copy {}", entry.path().display()))?;
        }
    }
    Ok(())
}

pub(crate) fn migrate_one(old: &Path, new: &Path) {
    if !old.exists() || new.exists() {
        return;
    }
    if let Some(parent) = new.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    if let Err(e) = move_path(old, new) {
        tracing::warn!("Failed to migrate {}: {e}", old.display());
    } else {
        tracing::info!("Migrated {} to {}", old.display(), new.display());
    }
}

/// Move managed copies from the legacy cache directory into the data directory.
/// Idempotent and best-effort: moves only when the source exists and the
/// destination doesn't, never deletes user data, never fails startup.
///
/// Also removes unused app-created Python/`ytmusicapi` directories. Only paths
/// the app itself created are touched, and failures are logged.
#[cfg(not(test))]
pub fn migrate_managed_deps_to_data() {
    migrate_one(&legacy_root(), &managed_root());
    for orphan in [
        crate::infrastructure::data::data_path("python"),
        crate::infrastructure::data::data_path("venv"),
        crate::infrastructure::data::cache_path("python"),
    ] {
        if orphan.exists() {
            match std::fs::remove_dir_all(&orphan) {
                Ok(()) => tracing::info!("Removed orphaned {}", orphan.display()),
                Err(e) => tracing::warn!("Failed to remove {}: {e}", orphan.display()),
            }
        }
    }
}

/// Return the `yt-dlp` executable to use, preferring (in order):
///
/// 1. an explicit `GOOSEMUSIC_YT_DLP` override;
/// 2. whichever of the managed copy and the `PATH` install is newer
///    (the managed copy wins ties).
///
/// `None` means `yt-dlp` is not available and must be installed.
pub fn resolve_yt_dlp() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("GOOSEMUSIC_YT_DLP") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    let managed = newest_managed();
    let system = system_version();
    match (managed, system) {
        (Some((managed_version, path)), Some(system_version)) => {
            Some(if version_gt(&system_version, &managed_version) {
                PathBuf::from("yt-dlp")
            } else {
                path
            })
        }
        (Some((_, path)), None) => Some(path),
        (None, Some(_)) => Some(PathBuf::from("yt-dlp")),
        (None, None) => None,
    }
}

/// Build a `Command` pre-targeted at the resolved `yt-dlp`, or an error
/// directing the user to the dependency dialog. Includes the configured
/// `--cookies-from-browser` args (if any) so every `yt-dlp` call shares them.
pub fn yt_dlp_command() -> Result<Command> {
    let path = resolve_yt_dlp().context(
        "yt-dlp not found. Install it from the Dependencies dialog, or place yt-dlp on PATH.",
    )?;
    let mut cmd = Command::new(path);
    cmd.args(cookie_args());
    Ok(cmd)
}

/// Browsers `yt-dlp --cookies-from-browser` can read cookies from. Offered in
/// the Settings picker; stored lowercase in [`crate::infrastructure::data::config::Config`].
pub const COOKIE_BROWSERS: &[&str] = &[
    "brave", "chrome", "chromium", "edge", "firefox", "opera", "safari", "vivaldi",
];

static COOKIE_BROWSER: OnceLock<std::sync::Mutex<Option<String>>> = OnceLock::new();

/// Record which browser `yt-dlp` should read cookies from (`None` disables).
/// Unknown names are rejected defensively. Synced from the config at startup
/// and on every settings change; background threads read it via
/// [`cookie_args`] so no plumbing is needed at each call site.
pub fn set_cookie_browser(browser: Option<String>) {
    let normalized = browser.and_then(|b| {
        let lower = b.to_ascii_lowercase();
        COOKIE_BROWSERS.contains(&lower.as_str()).then_some(lower)
    });
    if let Ok(mut guard) = COOKIE_BROWSER
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
    {
        *guard = normalized;
    }
}

/// Extra `yt-dlp` args for the configured cookie browser, or empty when
/// disabled. Used by call sites that build their `Command` manually (stream,
/// probes, batch metadata); [`yt_dlp_command`] already includes them.
pub(crate) fn cookie_args() -> Vec<String> {
    COOKIE_BROWSER
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .map(|b| vec!["--cookies-from-browser".to_string(), b])
        .unwrap_or_default()
}

/// Runtime availability of the external tools, cached from the last detection
/// (or updated as the user installs them from the startup dialog). The OS
/// environment is process-global, so this is a global cache read by
/// [`crate::domain::catalog::ProviderId::capabilities`] to decide whether a source is
/// searchable / streamable / downloadable right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct DepAvailability {
    pub yt_dlp: bool,
}

static AVAILABILITY: RwLock<DepAvailability> = RwLock::new(DepAvailability { yt_dlp: false });

/// Current external-tool availability (drives per-provider capabilities).
pub fn availability() -> DepAvailability {
    *AVAILABILITY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Replace the cached availability (called by [`detect_missing`]).
pub fn set_availability(a: DepAvailability) {
    if let Ok(mut slot) = AVAILABILITY.write() {
        *slot = a;
    }
}

/// Record that `kind` is now present (e.g. after a successful install), updating
/// the cached availability that drives per-provider capabilities.
pub fn set_available(kind: DepKind) {
    let mut a = availability();
    match kind {
        DepKind::YtDlp => a.yt_dlp = true,
    }
    set_availability(a);
}

/// Whether `kind` is currently available (on PATH / importable), regardless of
/// whether the app manages its own copy.
pub fn is_available(kind: DepKind) -> bool {
    let a = availability();
    match kind {
        DepKind::YtDlp => a.yt_dlp,
    }
}

/// Whether the app has installed its own managed copy of `kind` (as opposed to
/// relying on a system-provided one). The app can only remove deps it manages
/// itself, so this doubles as the uninstall guard.
pub fn installed_via_app(kind: DepKind) -> bool {
    match kind {
        DepKind::YtDlp => {
            !versions_in(&managed_root()).is_empty() || !versions_in(&legacy_root()).is_empty()
        }
    }
}

/// Remove the app-managed copy of `kind` (falls back to any system-provided
/// one).
pub fn uninstall(kind: DepKind) -> Result<()> {
    match kind {
        DepKind::YtDlp => {
            for dir in [managed_root(), legacy_root()] {
                if dir.exists() {
                    std::fs::remove_dir_all(&dir)
                        .with_context(|| format!("Failed to remove {}", dir.display()))?;
                }
            }
            let mut a = availability();
            a.yt_dlp = resolve_yt_dlp().is_some();
            set_availability(a);
            Ok(())
        }
    }
}

/// Detect which dependencies are missing, returning them for the startup
/// dialog. Avoids the `--version` probe when a managed copy already guarantees
/// availability, so startup doesn't spawn a process on the main thread; the
/// version comparison happens later, in the background probe.
pub fn detect_missing() -> Vec<DepKind> {
    #[cfg(not(test))]
    migrate_managed_deps_to_data();
    let yt_dlp = newest_managed().is_some() || system_version().is_some();
    set_availability(DepAvailability { yt_dlp });

    let mut missing = Vec::new();
    if !yt_dlp {
        missing.push(DepKind::YtDlp);
    }
    missing
}

/// Install a single dependency, resolving the latest release first.
pub fn install(kind: DepKind, progress: impl Fn(u64, u64) + 'static) -> Result<()> {
    match kind {
        DepKind::YtDlp => install_yt_dlp(progress),
    }
}

/// Install a specific release tag (the manual update path).
pub fn install_version(
    kind: DepKind,
    tag: &str,
    progress: impl Fn(u64, u64) + 'static,
) -> Result<()> {
    match kind {
        DepKind::YtDlp => install_yt_dlp_version(tag, progress),
    }
}

/// One dependency's probe result: the version the app would run, plus the
/// newer managed release tag when a lookup ran.
#[derive(Debug, Default, Clone)]
pub struct DepProbe {
    pub version: Option<String>,
    /// `Some(Err(_))` when the release lookup failed; `None` when it was
    /// skipped.
    pub update: Option<Result<Option<String>, String>>,
}

/// Probe every dependency off the main thread: resolve versions (local) and,
/// when `remote`, look for a newer managed release.
pub fn probe(remote: bool) -> Vec<(DepKind, DepProbe)> {
    DepKind::all()
        .iter()
        .map(|&kind| {
            let update = remote.then(|| check_update(kind));
            (
                kind,
                DepProbe {
                    version: installed_version(kind),
                    update,
                },
            )
        })
        .collect()
}

/// The newer release tag when the managed copy is out of date, or `None` when
/// it is current (or nothing is managed by the app).
pub fn check_update(kind: DepKind) -> Result<Option<String>, String> {
    match kind {
        DepKind::YtDlp => {
            let Some(current) = managed_version(kind) else {
                return Ok(None);
            };
            let latest = latest_tag().map_err(|e| e.to_string())?;
            Ok(version_gt(&latest, &current).then_some(latest))
        }
    }
}

/// Latest release tag, read from the `releases/latest` redirect. The REST API
/// is rate-limited (unauthenticated bursts get a 403), while this redirect is
/// not.
fn latest_tag() -> Result<String> {
    let resp = net::redirect_agent()
        .get(&format!("{YT_DLP_RELEASES}/latest"))
        .header("User-Agent", net::user_agent())
        .call()
        .context("Failed to look up the latest yt-dlp release")?;
    let location = resp
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .context("yt-dlp release lookup returned no redirect")?;
    tag_from_location(location)
        .map(str::to_string)
        .with_context(|| format!("Unexpected yt-dlp release URL: {location}"))
}

/// Tag from a `.../releases/tag/<tag>` URL.
fn tag_from_location(location: &str) -> Option<&str> {
    let (_, tag) = location.rsplit_once("/releases/tag/")?;
    (!tag.is_empty() && !tag.contains('/')).then_some(tag)
}

fn fetch_sums(tag: &str) -> Result<String> {
    let url = format!("{YT_DLP_DOWNLOADS}/{tag}/SHA2-256SUMS");
    let resp = net::agent()
        .get(&url)
        .header("User-Agent", net::user_agent())
        .call()
        .with_context(|| format!("Failed to download {url}"))?;
    let bytes = net::read_body(resp, |_, _| {}).context("Failed to read yt-dlp checksums")?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Expected SHA-256 for `asset` from a release's `SHA2-256SUMS` body.
fn parse_sums(body: &str, asset: &str) -> Option<String> {
    body.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        (name == asset && net::is_sha256_hex(hash)).then(|| hash.to_ascii_lowercase())
    })
}

/// Download `url` into memory, reporting `(downloaded, total)` as it arrives.
fn download_bytes(url: &str, progress: impl Fn(u64, u64)) -> Result<Vec<u8>> {
    let resp = net::download_agent()
        .get(url)
        .header("User-Agent", net::user_agent())
        .call()
        .with_context(|| format!("Failed to download {url}"))?;
    net::read_body(resp, progress).context("Failed to read yt-dlp download")
}

fn install_yt_dlp(progress: impl Fn(u64, u64) + 'static) -> Result<()> {
    let tag = latest_tag()?;
    install_yt_dlp_version(&tag, progress)
}

fn install_yt_dlp_version(tag: &str, progress: impl Fn(u64, u64) + 'static) -> Result<()> {
    let asset = yt_dlp_asset();
    let sums = fetch_sums(tag)?;
    let expected = parse_sums(&sums, asset)
        .with_context(|| format!("No SHA-256 for {asset} in the {tag} yt-dlp release"))?;
    let url = format!("{YT_DLP_DOWNLOADS}/{tag}/{asset}");
    let bytes = download_bytes(&url, progress)?;
    if net::sha256(&bytes) != expected {
        anyhow::bail!("yt-dlp checksum mismatch — download may be corrupted or tampered.");
    }

    let root = managed_root();
    let dir_name = crate::util::file_segment(tag);
    let dir = root.join(&dir_name);
    std::fs::create_dir_all(&dir).with_context(|| format!("Failed to create {}", dir.display()))?;
    let path = dir.join(asset);
    let tmp = dir.join(format!("{asset}.part"));
    std::fs::write(&tmp, &bytes).context("Failed to write yt-dlp")?;
    #[cfg(unix)]
    std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .context("Failed to mark yt-dlp executable")?;
    std::fs::rename(&tmp, &path).context("Failed to install yt-dlp")?;
    prune_versions(&root, &dir_name);
    set_available(DepKind::YtDlp);
    Ok(())
}

/// Keep `keep` plus the newest previous version so a bad release can be rolled
/// back by hand; drop anything older.
fn prune_versions(root: &Path, keep: &str) {
    let mut older: Vec<(String, PathBuf)> = versions_in(root)
        .into_iter()
        .filter(|(version, _)| version != keep)
        .collect();
    older.sort_by_key(|(version, _)| std::cmp::Reverse(version_key(version)));
    for (_, path) in older.into_iter().skip(1) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        cookie_args, migrate_one, newest_in, parse_sums, prune_versions, set_cookie_browser,
        tag_from_location,
    };

    fn unique_tmp(name: &str) -> std::path::PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "goosemusic_test_{}_{}_{n}",
            std::process::id(),
            name
        ))
    }

    fn write_version(root: &std::path::Path, version: &str) {
        std::fs::create_dir_all(root.join(version)).unwrap();
        std::fs::write(root.join(version).join(super::yt_dlp_asset()), b"bin").unwrap();
    }

    #[test]
    fn cookie_browser_normalizes_and_rejects_unknown() {
        set_cookie_browser(Some("Firefox".into()));
        assert_eq!(
            cookie_args(),
            vec!["--cookies-from-browser".to_string(), "firefox".to_string()]
        );
        set_cookie_browser(Some("netscape".into()));
        assert!(cookie_args().is_empty());
        set_cookie_browser(None);
        assert!(cookie_args().is_empty());
    }

    #[test]
    fn parses_release_checksums() {
        let hex = "249ddb058234276bc449b9cd9492aad9f133bda5923c61a9e39983ae114ef17d";
        let body = format!("abc123  yt-dlp\n{hex}  yt-dlp_linux\n");
        assert_eq!(parse_sums(&body, "yt-dlp_linux"), Some(hex.to_string()));
        assert_eq!(parse_sums(&body, "yt-dlp_macos"), None);
        assert_eq!(parse_sums("", "yt-dlp_linux"), None);
    }

    #[test]
    fn rejects_malformed_checksums() {
        assert_eq!(
            parse_sums("not-a-hash  yt-dlp_linux\n", "yt-dlp_linux"),
            None
        );
        assert_eq!(parse_sums("abc  yt-dlp_linux\n", "yt-dlp_linux"), None);
        assert_eq!(parse_sums("  yt-dlp_linux\n", "yt-dlp_linux"), None);
    }

    #[test]
    fn extracts_tag_from_release_redirect() {
        assert_eq!(
            tag_from_location("https://github.com/yt-dlp/yt-dlp/releases/tag/2026.11.23"),
            Some("2026.11.23")
        );
        assert_eq!(
            tag_from_location("https://github.com/yt-dlp/yt-dlp/releases/tag/2026.11.23.232746"),
            Some("2026.11.23.232746")
        );
        assert_eq!(
            tag_from_location("https://github.com/yt-dlp/yt-dlp/releases/latest"),
            None
        );
        assert_eq!(
            tag_from_location("https://github.com/yt-dlp/yt-dlp/releases/tag/"),
            None
        );
        assert_eq!(
            tag_from_location("https://github.com/yt-dlp/yt-dlp/releases/tag/a/b"),
            None
        );
    }

    #[test]
    fn newest_version_directory_wins() {
        let base = unique_tmp("ytdlp_versions");
        let root = base.join("root");
        write_version(&root, "2026.08.19");
        write_version(&root, "2026.11.23");
        std::fs::create_dir_all(root.join("staging")).unwrap();
        assert_eq!(
            newest_in(&root).map(|(version, _)| version),
            Some("2026.11.23".to_string())
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn prune_keeps_newest_previous() {
        let base = unique_tmp("ytdlp_prune");
        let root = base.join("root");
        for version in ["2026.08.19", "2026.09.05", "2026.11.23"] {
            write_version(&root, version);
        }
        prune_versions(&root, "2026.11.23");
        assert!(root.join("2026.11.23").exists());
        assert!(root.join("2026.09.05").exists());
        assert!(!root.join("2026.08.19").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migrate_one_moves_dir_when_new_missing() {
        let base = unique_tmp("migrate_dir");
        let old = base.join("old");
        let new = base.join("nested").join("new");
        std::fs::create_dir_all(old.join("sub")).unwrap();
        std::fs::write(old.join("sub").join("f.bin"), b"data").unwrap();
        migrate_one(&old, &new);
        assert!(!old.exists());
        assert_eq!(
            std::fs::read(new.join("sub").join("f.bin")).unwrap(),
            b"data"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migrate_one_moves_file_when_new_missing() {
        let base = unique_tmp("migrate_file");
        let old = base.join("old_marker");
        let new = base.join("new_marker");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(&old, b"").unwrap();
        migrate_one(&old, &new);
        assert!(!old.exists());
        assert!(new.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migrate_one_keeps_both_when_new_exists() {
        let base = unique_tmp("migrate_keep");
        let old = base.join("old");
        let new = base.join("new");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("old.bin"), b"old").unwrap();
        std::fs::write(new.join("new.bin"), b"new").unwrap();
        migrate_one(&old, &new);
        assert!(old.join("old.bin").exists());
        assert!(new.join("new.bin").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migrate_one_is_noop_when_old_missing() {
        let base = unique_tmp("migrate_noop");
        migrate_one(&base.join("nope"), &base.join("new"));
        assert!(!base.exists());
    }
}
