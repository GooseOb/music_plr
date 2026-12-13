use std::{sync::mpsc, thread};

use iced::Task;
use tracing::{error, warn};

use crate::{
    app::{
        interaction::TrackPos,
        message::{BackendResult, Message},
        pane::{
            is_main_pane, pane_first_index, MANUAL_SEARCH_PANE_ID, QUEUE_PANE_ID, RECENT_PANE_ID,
        },
        view_data::ViewData,
        MusicPlayer,
    },
    media_controls::{self, MediaControlEvent, MediaUpdate},
    types::Track,
};

mod actions;
mod artist;
mod dependencies;
mod dispatch;
mod drag;
mod edit_track;
mod home;
mod input;
mod media;
mod navigation;
pub mod operation;
mod palette;
mod playback;
mod playlists;
mod primary_selection;
mod results;
mod search;
mod selection;
mod server_playlists;
mod session;
pub mod settings;
mod stats;
pub use settings::SettingsChange;
mod subscriptions;
mod thumbnails;
mod tick;
mod translate;

mod updates;
pub use updates::{
    cleanup_stale_update, spawn_update_download, spawn_version_check, UpdateStatus,
    VersionCheckOutcome, APP_VERSION,
};

const DOUBLE_CLICK_MS: u128 = 300;

pub(crate) const PREPEND: usize = 0;

/// Download thumbnails for the given `(provider, id, url)` triples. `id`
/// names the cache file inside the provider's directory; `url` is the source
/// (empty falls back to the default `YouTube` still).
pub fn spawn_thumbnail_download(
    entries: Vec<(crate::providers::ProviderId, String, String)>,
    tx: &tokio::sync::mpsc::UnboundedSender<BackendResult>,
) {
    tracing::debug!(
        "Spawning thumbnail download threads for {} entries",
        entries.len()
    );
    for (provider, id, thumb) in entries {
        let tx = tx.clone();
        thread::spawn(move || {
            crate::data::thumbnails::download(provider, &id, &thumb);
            let _ = tx.send(BackendResult::ThumbnailDownloaded(provider, id));
        });
    }
}
