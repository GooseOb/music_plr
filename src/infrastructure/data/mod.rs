//! Persistence layer: every on-disk store the app owns.
//!
//! All stores share the same shape — read a JSON file out of a platform base
//! directory, mutate it in memory, write it back. The [`JsonStore`] contract
//! lives in the application layer; this module supplies platform paths.

use std::path::{Path, PathBuf};

use crate::application::ports::{JsonStore, StoreLocation};

pub mod cache;
pub mod config;
pub mod custom_providers;
pub mod downloads;
pub mod home_cache;
pub mod library;
pub mod listening_history;
pub mod lyrics_cache;
pub mod palette_state;
pub mod playlists;
pub mod s3_playlists;
pub mod search_history;
pub mod server_playlists;
pub mod thumbnails;
pub mod trashbin;

/// The app's platform directories. Falls back to the current directory when
/// the OS can't provide them (e.g. a stripped-down container).
fn project_dirs() -> Option<&'static directories::ProjectDirs> {
    static DIRS: std::sync::OnceLock<Option<directories::ProjectDirs>> = std::sync::OnceLock::new();
    DIRS.get_or_init(|| directories::ProjectDirs::from("", "", "goosemusic"))
        .as_ref()
}

/// Absolute path to a store's file in the directory its location selects.
pub fn store_path(location: StoreLocation, file: &str) -> PathBuf {
    match location {
        StoreLocation::Config => config_path(file),
        StoreLocation::Data => data_path(file),
        StoreLocation::Cache => cache_path(file),
    }
}

/// Absolute path to `file` inside the config directory, or a bare relative
/// path when the platform directories are unavailable.
pub fn config_path(file: &str) -> PathBuf {
    project_dirs().map_or_else(|| PathBuf::from(file), |d| d.config_dir().join(file))
}

/// Absolute path to `sub` inside the cache directory, or a bare relative path
/// when the platform directories are unavailable.
pub fn cache_path(sub: &str) -> PathBuf {
    project_dirs().map_or_else(|| PathBuf::from(sub), |d| d.cache_dir().join(sub))
}

/// Absolute path to `file` inside the data directory, or a bare relative path
/// when the platform directories are unavailable.
pub fn data_path(file: &str) -> PathBuf {
    project_dirs().map_or_else(|| PathBuf::from(file), |d| d.data_local_dir().join(file))
}

/// File-backed implementation of [`JsonStore`].
///
/// The application port only describes a store's identity; the platform path
/// and the JSON read/write policy are infrastructure concerns, so the default
/// methods live here. A store with a non-standard path overrides [`Self::path`].
/// Under `cfg(test)` `load` returns the default value and `save` is a no-op, so
/// tests never touch real user directories.
pub trait JsonFileStore: JsonStore {
    fn path() -> PathBuf {
        store_path(Self::LOCATION, Self::FILE)
    }

    #[cfg(not(test))]
    fn load() -> Self {
        let mut store: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        store.after_load();
        store
    }

    #[cfg(test)]
    fn load() -> Self {
        let mut store = Self::default();
        store.after_load();
        store
    }

    #[cfg(not(test))]
    fn save(&self) {
        write_json(&Self::path(), self);
    }

    #[cfg(test)]
    fn save(&self) {}
}

impl<T: JsonStore> JsonFileStore for T {}

/// Raw text of a store's file, for callers that migrate legacy formats before
/// deserializing. Missing or unreadable files are `None`.
pub fn read_store_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[cfg(not(test))]
fn write_json<T: serde::Serialize>(path: &Path, value: &T) {
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            tracing::warn!("Failed to create {}: {e}", dir.display());
            return;
        }
    }
    let Ok(s) = serde_json::to_string_pretty(value) else {
        tracing::warn!("Failed to serialize {}", path.display());
        return;
    };
    let tmp = path.with_extension("tmp");
    if let Err(e) = std::fs::write(&tmp, s) {
        tracing::warn!("Failed to write {}: {e}", tmp.display());
        return;
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        tracing::warn!("Failed to rename {}: {e}", path.display());
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Push `item` to the front of a newest-first list, moving duplicates up and
/// capping the length. Returns whether anything changed, so stores only save
/// when it did.
fn push_recent(list: &mut Vec<String>, item: String, max: usize) -> bool {
    if list.first() == Some(&item) {
        return false;
    }
    list.retain(|existing| existing != &item);
    list.insert(0, item);
    list.truncate(max);
    true
}
