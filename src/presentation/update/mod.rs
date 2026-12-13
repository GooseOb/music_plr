use std::{sync::mpsc, thread};

pub(crate) use iced::Task;
use tracing::{error, warn};

pub(crate) use crate::presentation::model::{
    interaction::TrackPos,
    message::{BackendResult, Message},
    pane::{is_main_pane, pane_first_index, MANUAL_SEARCH_PANE_ID, QUEUE_PANE_ID, RECENT_PANE_ID},
    view_data::ViewData,
    MusicPlayer,
};

mod dispatch;
mod results;
mod subscriptions;
pub(crate) mod tick;

pub(crate) const DOUBLE_CLICK_MS: u128 = 300;

pub(crate) const PREPEND: usize = 0;

/// Download thumbnails for the given `(provider, id, url)` triples. `id`
/// names the cache file inside the provider's directory; `url` is the source
/// (empty falls back to the default `YouTube` still).
pub fn spawn_thumbnail_download(
    entries: Vec<(crate::domain::catalog::ProviderId, String, String)>,
    tx: &tokio::sync::mpsc::UnboundedSender<BackendResult>,
) {
    tracing::debug!(
        "Spawning thumbnail download threads for {} entries",
        entries.len()
    );
    for (provider, id, thumb) in entries {
        let tx = tx.clone();
        thread::spawn(move || {
            crate::infrastructure::data::thumbnails::download(provider, &id, &thumb);
            let _ = tx.send(BackendResult::ThumbnailDownloaded(provider, id));
        });
    }
}

impl MusicPlayer {
    /// Spawn a download for `track` specifically from `provider` (used by the
    /// "download from [provider]" context-menu flow).
    pub(crate) fn spawn_download_thread_for(
        &self,
        provider: crate::domain::catalog::ProviderId,
        track: crate::domain::library::Track,
    ) {
        let download_dir = self.config.download_dir.clone();
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let emit = |event| drop(tx.send(BackendResult::PlayerClientEvent(event)));
            let result = crate::infrastructure::providers::download(
                provider,
                &track,
                std::path::Path::new(&download_dir),
                &emit,
            );
            match result {
                Ok(path) => {
                    let mut downloaded = track;
                    downloaded.set_download_path(path);
                    let _ = tx.send(BackendResult::DownloadComplete(
                        downloaded,
                        crate::infrastructure::providers::display_name(provider).into_owned(),
                    ));
                }
                Err(e) => {
                    let _ = tx.send(BackendResult::DownloadError(provider, e.into()));
                }
            }
        });
    }
}
