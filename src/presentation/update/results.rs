use std::sync::Arc;

use tracing::debug;

use super::{error, warn, BackendResult, Message, MusicPlayer, Task, PREPEND};
use crate::{
    domain::library::Track,
    infrastructure::{data::JsonFileStore, providers, providers::SearchTab},
    presentation::model::{
        dependency_dialog::DepStatus,
        pane::{is_main_pane, PaneId},
        Dialog, ViewKind,
    },
};

impl MusicPlayer {
    /// Fill in missing badge/date/thumbnail on the browsed album view once
    /// metadata arrives from the backend.
    fn apply_album_meta(
        &mut self,
        pane: PaneId,
        idx: usize,
        meta: crate::domain::catalog::AlbumMeta,
    ) {
        let crate::domain::catalog::AlbumMeta {
            badge,
            date,
            thumbnail,
        } = meta;
        let seed = match &self.pane(pane).nav_history.get(idx).map(|v| &v.kind) {
            Some(ViewKind::Album(r)) if r.meta.thumbnail.is_empty() && !thumbnail.is_empty() => {
                Some((r.provider, r.id.clone()))
            }
            _ => None,
        };
        if let Some((provider, id)) = seed {
            self.thumbnail_index.ensure(provider, &id, &thumbnail);
        }
        if let ViewKind::Album(r) = &mut self.pane_mut(pane).history_entry_mut(idx).kind {
            if r.meta.badge.is_empty() {
                r.meta.badge = badge;
            }
            if r.meta.date.is_empty() {
                r.meta.date = date;
            }
            if r.meta.thumbnail.is_empty() && !thumbnail.is_empty() {
                r.meta.thumbnail = thumbnail;
            }
        }
    }

    fn install_results(
        &mut self,
        pane: PaneId,
        idx: usize,
        tracks: Vec<crate::domain::library::Track>,
    ) {
        let slot = self.pane_mut(pane).history_entry_mut(idx);
        slot.set_tracks(tracks);
        slot.selection.clear();
        slot.request_id = 0;
        self.finalize_view(pane, idx);
    }

    pub(crate) fn finalize_view(&mut self, pane: PaneId, idx: usize) {
        self.save_session();
        self.seed_view_thumbnails(pane, idx);
    }

    fn process_search_results(
        &mut self,
        rid: u64,
        tracks: Vec<crate::domain::library::Track>,
        tab: SearchTab,
    ) {
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            if let ViewKind::Search(s) = &mut self.pane_mut(pane).history_entry_mut(idx).kind {
                let count = if tab.is_track_tab() {
                    tracks.len()
                } else {
                    tab.card_count().unwrap_or(0)
                };
                // A blank query is a one-shot browse (charts/trending) with no
                // pagination, so it is always exhausted; so is a card tab whose
                // provider only ever serves one page of cards.
                s.exhausted = s.query.trim().is_empty()
                    || count < crate::application::limits::SEARCH_PAGE_SIZE
                    || (!tab.is_track_tab() && !s.provider.pages_cards());
                s.tab = tab;
                self.install_results(pane, idx, tracks);
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    pub fn process_result(&mut self, result: BackendResult) -> Task<Message> {
        match result {
            BackendResult::DependencyProgress(kind, downloaded, total) => {
                if let Some(op) = self.dep_ops.get_mut(&kind) {
                    op.set_progress(downloaded, total);
                }
                Task::none()
            }
            BackendResult::DependencyInstalled(kind, status) => {
                let installed = status.is_ok();
                if let Some(op) = self.dep_ops.get_mut(&kind) {
                    op.status = match status {
                        Ok(()) => DepStatus::Installed,
                        Err(e) => DepStatus::InstallFailed(e),
                    };
                    op.refresh(kind);
                    if installed {
                        op.update_available = None;
                    }
                }
                // The startup dialog reads its completion/toast state from the
                // shared `dep_ops` map rather than keeping its own copies.
                if let Some(Dialog::Dependencies(dialog)) = &self.dialog {
                    let any_ok = dialog.selected.iter().any(|k| {
                        self.dep_ops
                            .get(k)
                            .is_some_and(|o| o.status == DepStatus::Installed)
                    });
                    if dialog.all_resolved(&self.dep_ops) && any_ok {
                        self.notify(self.strings.deps_installed_toast);
                    }
                }
                Task::none()
            }
            BackendResult::DependencyDeleted(kind, status) => {
                let deleted = status.is_ok();
                if let Some(op) = self.dep_ops.get_mut(&kind) {
                    op.status = match status {
                        Ok(()) => DepStatus::Idle,
                        Err(e) => DepStatus::DeleteFailed(e),
                    };
                    op.refresh(kind);
                    if deleted {
                        op.update_available = None;
                    }
                }
                Task::none()
            }
            BackendResult::DependencyProbed { remote, results } => {
                if remote {
                    self.dep_probe_in_flight = false;
                }
                for (kind, probe) in results {
                    let Some(op) = self.dep_ops.get_mut(&kind) else {
                        continue;
                    };
                    op.version = probe.version;
                    match probe.update {
                        Some(Ok(tag)) => op.update_available = tag,
                        Some(Err(e)) => debug!("{} update check failed: {e}", kind.name()),
                        None => {}
                    }
                }
                Task::none()
            }
            BackendResult::SearchResults(rid, tracks, tab) => {
                self.process_search_results(rid, tracks, tab);
                Task::none()
            }
            BackendResult::SearchResultsAppend(rid, tracks, tab) => {
                self.process_search_results_append(rid, tracks, tab);
                Task::none()
            }
            BackendResult::BrowseResults(rid, tracks, meta) => {
                self.process_browse_results(rid, tracks, meta);
                self.capture_bounds_task()
            }
            BackendResult::ArtistIdResolved {
                rid,
                provider,
                resolved_id,
            } => {
                self.apply_artist_id_resolved(rid, provider, &resolved_id);
                Task::none()
            }
            BackendResult::ArtistSectionLoaded {
                rid,
                provider,
                kind,
                data,
            } => {
                self.apply_artist_section(rid, provider, kind, *data);
                self.capture_bounds_task()
            }
            BackendResult::CardPlaylistReady(name, tracks) => {
                self.process_card_playlist_ready(&name, &tracks);
                self.capture_bounds_task()
            }
            BackendResult::RadioResults(rid, tracks) => {
                self.process_radio_results(rid, tracks);
                Task::none()
            }
            BackendResult::DownloadComplete(track, _provider) => {
                self.process_download_complete(track);
                Task::none()
            }
            BackendResult::DownloadError(provider, error) => {
                error!("Download error: {}", error.detail);
                self.notify_error(self.strings.error_reason_on(provider, &error));
                Task::none()
            }
            BackendResult::PlayerClientEvent(event) => {
                self.notify_client_event(event);
                Task::none()
            }
            BackendResult::SearchError(rid, provider, error) => {
                self.play_after_browse.remove(&rid);
                self.process_search_error(rid, provider, &error);
                Task::none()
            }
            BackendResult::EditTrackProviderResolved(provider, resolved) => {
                self.apply_edit_track_provider_resolution(provider, resolved);
                Task::none()
            }
            BackendResult::EditTrackProviderError(provider, error) => {
                if let Some(Dialog::Edit(edit)) = &mut self.dialog {
                    edit.finding = None;
                }
                warn!("Edit track lookup failed: {}", error.detail);
                self.notify_error(self.strings.error_reason_on(provider, &error));
                Task::none()
            }
            BackendResult::ManualSearchResults { rid, results } => {
                self.apply_manual_search_results(rid, results)
            }
            BackendResult::ProviderResolved {
                original,
                provider,
                resolved,
                rid,
                pos,
                play,
            } => {
                self.apply_provider_resolution(original, provider, resolved, rid, pos, play);
                Task::none()
            }
            BackendResult::ProviderResolveError {
                title,
                provider,
                message,
            } => {
                warn!("Resolving \"{title}\" failed: {}", message.detail);
                let reason = self.strings.error_reason(&message).to_string();
                self.notify_error((self.strings.failed_resolve_on)(
                    &title,
                    &self.strings.provider(provider),
                    &reason,
                ));
                Task::none()
            }
            BackendResult::ThumbnailDownloaded(provider, id) => {
                self.thumbnail_index.mark_downloaded(provider, &id);
                Task::none()
            }
            BackendResult::NormalizationComputed(id, gain) => {
                if self.pending_normalization_id.as_deref() == Some(id.as_str()) {
                    self.pending_normalization_id = None;
                }
                self.normalization_cache.insert(id, gain);
                crate::infrastructure::audio::save_gains(&self.normalization_cache);
                Task::none()
            }
            BackendResult::AudioChanged => {
                self.reconcile_audio();
                Task::none()
            }
            BackendResult::LocalFilesPicked(paths) => {
                if !paths.is_empty() {
                    self.handle_add_local_music(&paths);
                }
                Task::none()
            }
            BackendResult::LyricsFetched(result, track_id, provider) => {
                self.process_lyrics_fetched(result, &track_id, provider)
            }
            BackendResult::LyricsTranslationFetched(result, track_id, provider) => {
                self.process_lyrics_translation_fetched(&result, &track_id, provider)
            }
            BackendResult::TranslationDone {
                rid,
                pane,
                track_id,
                language,
                text,
            } => self.process_translation_done(rid, pane, &track_id, &language, &text),
            BackendResult::TranslationError { rid, message } => {
                self.process_translation_error(rid, &message)
            }
            BackendResult::TranslationModels(models) => {
                self.process_translation_models(models);
                Task::none()
            }
            BackendResult::TranslationModelsError(message) => {
                self.process_translation_models_error(&message);
                Task::none()
            }
            BackendResult::CustomProviderTested { rid, result } => {
                self.process_custom_provider_tested(rid, result);
                Task::none()
            }
            BackendResult::ServerPlaylists { provider, result } => {
                self.apply_server_playlists(provider, result)
            }
            BackendResult::ServerPlaylistWritten {
                write_id,
                target,
                result,
            } => self.apply_server_playlist_write(write_id, &target, result),
            BackendResult::HomeLoaded {
                rid,
                provider,
                result,
            } => self.handle_home_loaded(rid, provider, result),
            BackendResult::ImportPathsPicked { method, paths } => {
                if paths.is_empty() {
                    Task::none()
                } else {
                    self.handle_import_paths(method, &paths)
                }
            }
            BackendResult::VersionChecked(result) => self.process_version_checked(result),
            BackendResult::UpdateProgress(downloaded, total) => {
                if let crate::presentation::features::updates::UpdateStatus::Updating { progress } =
                    &mut self.update_status
                {
                    *progress = (downloaded, total);
                }
                Task::none()
            }
            BackendResult::UpdateComplete(result) => {
                self.process_update_complete(result);
                Task::none()
            }
        }
    }

    /// A failed search/browse/radio fetch: surface the error on the
    /// requesting pane's view only while it is still waiting (never wiping
    /// loaded results), plus a toast. The reason names the backend the
    /// request went to, since the failing view can be a radio or browse page
    /// whose header says nothing about it.
    fn process_search_error(
        &mut self,
        rid: u64,
        provider: crate::domain::catalog::ProviderId,
        error: &crate::infrastructure::providers::ProviderError,
    ) {
        error!("Search request {rid} failed: {}", error.detail);
        let reason = self.strings.error_reason_on(provider, error);
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            let slot = self.pane_mut(pane).history_entry_mut(idx);
            slot.request_id = 0;
            if matches!(
                slot.kind,
                ViewKind::Search(_)
                    | ViewKind::SongRadio(_)
                    | ViewKind::ArtistRadio(_)
                    | ViewKind::Album(_)
                    | ViewKind::PlaylistView(_)
            ) {
                slot.set_failed(reason.clone());
                if let ViewKind::Search(s) = &mut slot.kind {
                    s.append_in_flight = false;
                }
            }
        }
        self.notify_error((self.strings.search_failed)(&reason));
    }

    fn process_download_complete(&mut self, track: crate::domain::library::Track) {
        let path = track.local_path().unwrap_or_default();
        self.notify((self.strings.download_complete)(&path));
        self.thumbnail_index
            .mark_downloaded(track.source, track.primary_id());
        let panes: Vec<PaneId> = self.pane_ids_unsorted();
        for pane in panes {
            if matches!(self.view_data_in(pane).kind, ViewKind::Downloads) {
                if let Some(tracks) = self.view_data_in_mut(pane).tracks_mut() {
                    tracks.push(track.clone());
                }
            }
        }
        self.download_registry.register(track);
    }

    /// A lyrics fetch finished: apply it to every pane waiting on lyrics
    /// for that track from that provider. Panes are independent — a pane
    /// showing another provider keeps its own state and fetch.
    fn process_lyrics_fetched(
        &mut self,
        result: Result<crate::infrastructure::lyrics::Lyrics, String>,
        track_id: &str,
        provider: crate::infrastructure::lyrics::LyricsProvider,
    ) -> Task<Message> {
        self.lyrics_requests
            .remove(&(track_id.to_owned(), provider));
        if track_id.is_empty() {
            return Task::none();
        }
        let shared = match result {
            Ok(lyrics) => Ok(Arc::new(lyrics)),
            Err(e) => Err(e),
        };
        let mut tasks = Vec::new();
        let panes: Vec<PaneId> = self.pane_ids_unsorted();
        for pane in panes {
            let waiting = self.lyrics_in(pane).is_some_and(|data| {
                data.state.track_id.as_deref() == Some(track_id)
                    && data.provider == provider
                    && !data.state.editing
            });
            if !waiting {
                continue;
            }
            self.flush_note_draft(pane);
            let Some(data) = self.lyrics_in_mut(pane) else {
                continue;
            };
            match &shared {
                Ok(lyrics) => Self::install_lyrics(data, Arc::clone(lyrics)),
                Err(e) => {
                    data.state.lyrics =
                        crate::infrastructure::support::load_state::LoadState::Failed(e.clone());
                    data.state.reset_translation_state();
                    data.state.reset_note_state();
                }
            }
            data.state.track_id = Some(track_id.to_owned());
            self.sync_lyrics_editor(pane);
            tasks.push(self.scroll_lyrics_to_active(pane));
        }
        if let Ok(lyrics) = &shared {
            self.lyrics_cache.insert(track_id, lyrics.as_ref().clone());
            self.lyrics_cache.save();
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            tasks.insert(0, self.capture_bounds_task());
            Task::batch(tasks)
        }
    }

    /// A lazy translation finished: merge it into every pane holding ready
    /// lyrics for that track from that provider. Only panes still waiting on
    /// this language switch to it; the rest keep their selection and pick the
    /// content up from the cache.
    fn process_lyrics_translation_fetched(
        &mut self,
        result: &Result<crate::infrastructure::lyrics::TranslatedLyrics, String>,
        track_id: &str,
        provider: crate::infrastructure::lyrics::LyricsProvider,
    ) -> Task<Message> {
        if track_id.is_empty() {
            return Task::none();
        }
        let mut tasks = Vec::new();
        let mut cache_write: Option<crate::infrastructure::lyrics::Lyrics> = None;
        let panes: Vec<PaneId> = self.pane_ids_unsorted();
        for pane in panes {
            let waiting = self.lyrics_in(pane).is_some_and(|data| {
                data.state.track_id.as_deref() == Some(track_id)
                    && data.provider == provider
                    && !data.state.editing
                    && matches!(
                        data.state.lyrics,
                        crate::infrastructure::support::load_state::LoadState::Ready(_)
                    )
            });
            if !waiting {
                continue;
            }
            let language = match &result {
                Ok(t) => t.language.clone(),
                Err(_) => match self
                    .lyrics_in(pane)
                    .and_then(|data| data.state.loading_translation.clone())
                {
                    Some(language) => language,
                    None => continue,
                },
            };
            let wants_it = self.lyrics_in(pane).is_some_and(|data| {
                data.state.loading_translation.as_deref() == Some(language.as_str())
            });
            if !wants_it {
                continue;
            }
            self.flush_note_draft(pane);
            let mut failure = None;
            {
                let Some(data) = self.lyrics_in_mut(pane) else {
                    continue;
                };
                data.state.loading_translation = None;
                match &result {
                    Ok(translation) => {
                        let crate::infrastructure::support::load_state::LoadState::Ready(lyrics) =
                            &mut data.state.lyrics
                        else {
                            continue;
                        };
                        let lyrics = Arc::make_mut(lyrics);
                        if let Some(slot) = lyrics
                            .translations
                            .iter_mut()
                            .find(|t| t.language == language)
                        {
                            *slot = translation.clone();
                        } else {
                            lyrics.translations.push(translation.clone());
                        }
                        cache_write.get_or_insert_with(|| lyrics.clone());
                        data.state.selected_translation = Some(language.clone());
                        Self::refresh_displayed_lyrics(data);
                    }
                    Err(e) => {
                        failure = Some(e.clone());
                        data.state.reset_note_state();
                    }
                }
                data.state.track_id = Some(track_id.to_owned());
            }
            self.sync_lyrics_editor(pane);
            tasks.push(self.scroll_lyrics_to_active(pane));
            if let Some(message) = failure {
                self.notify_error(message);
            }
        }
        if let Some(lyrics) = cache_write {
            self.lyrics_cache.insert(track_id, lyrics);
            self.lyrics_cache.save();
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            tasks.insert(0, self.capture_bounds_task());
            Task::batch(tasks)
        }
    }

    fn slot_tracks(&self, pane: PaneId, idx: usize) -> &[crate::domain::library::Track] {
        match self.pane(pane).nav_history.get(idx).map(|v| &v.kind) {
            Some(ViewKind::Playlist(entry)) => self
                .playlists
                .playlists
                .get(entry.index)
                .map_or(&[], |p| &p.tracks),
            Some(ViewKind::Trashbin) => &self.trashbin.tracks,
            _ => self
                .pane(pane)
                .nav_history
                .get(idx)
                .map_or(&[], |v| v.tracks()),
        }
    }

    fn set_track_at_slot(
        &mut self,
        pane: PaneId,
        history_idx: usize,
        track_idx: usize,
        track: crate::domain::library::Track,
    ) {
        let home = {
            let Some(entry) = self.pane_mut(pane).nav_history.get_mut(history_idx) else {
                return;
            };
            let slot = std::sync::Arc::make_mut(entry);
            if let Some(t) = slot.tracks_mut().and_then(|ts| ts.get_mut(track_idx)) {
                *t = track.clone();
            }
            crate::presentation::features::playback::track_home(&slot.kind)
        };
        if let Some(home) = home {
            self.mirror_track_into_store(home, track_idx, track);
        }
    }

    /// Append the next page of search results to the view that asked for it.
    fn process_search_results_append(&mut self, rid: u64, tracks: Vec<Track>, tab: SearchTab) {
        // Both kinds page by at most one page at a time, so a short page (or an
        // empty one) means the search has nothing left.
        let page = if tab.is_track_tab() {
            tracks.len()
        } else {
            tab.card_count().unwrap_or(0)
        };
        let exhausted = page < crate::application::limits::SEARCH_PAGE_SIZE;
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            {
                let slot = self.pane_mut(pane).history_entry_mut(idx);
                if tab.is_track_tab() {
                    if let Some(existing) = slot.tracks_mut() {
                        existing.extend(tracks);
                    }
                }
                if let ViewKind::Search(s) = &mut slot.kind {
                    s.tab.append_cards(tab);
                    s.exhausted = exhausted;
                    s.append_in_flight = false;
                }
                // New cards carry thumbnails the last seeding pass never saw.
                slot.thumbnails_seeded = false;
                slot.request_id = 0;
            }
            self.finalize_view(pane, idx);
        }
    }

    fn process_browse_results(
        &mut self,
        rid: u64,
        tracks: Vec<Track>,
        meta: Option<crate::domain::catalog::AlbumMeta>,
    ) {
        let play = self.play_after_browse.remove(&rid);
        let Some((pane, idx)) = self.slot_for_request(rid) else {
            return;
        };
        // A server playlist's stored count is refreshed from the fetched list,
        // so the sidebar row agrees with what the page shows.
        let server_playlist = match &self.pane(pane).nav_history[idx].kind {
            ViewKind::PlaylistView(reference)
                if providers::capabilities(reference.provider).server_playlists =>
            {
                Some(
                    crate::infrastructure::data::server_playlists::ServerPlaylistId {
                        provider: reference.provider,
                        id: reference.id.clone(),
                    },
                )
            }
            _ => None,
        };
        let count = tracks.len();
        self.install_results(pane, idx, tracks);
        if let Some(target) = server_playlist {
            self.server_playlists.set_count(&target, count);
        }
        if let Some(meta) = meta {
            self.apply_album_meta(pane, idx, meta);
        }
        if play && count > 0 {
            self.handle_play_track(crate::presentation::model::interaction::TrackPos::new(
                0, pane,
            ));
        }
    }

    fn process_card_playlist_ready(&mut self, name: &str, tracks: &[Track]) {
        let Some(idx) = self
            .playlists
            .playlists
            .iter()
            .position(|playlist| playlist.name == name)
        else {
            return;
        };
        let count = self.playlists.insert_tracks_at(idx, tracks.iter(), PREPEND);
        Self::seed_tracks_thumbnails(&mut self.thumbnail_index, tracks);
        self.notify((self.strings.added_to)(count, name));
    }

    fn process_radio_results(&mut self, rid: u64, tracks: Vec<Track>) {
        if let Some((pane, idx)) = self.slot_for_request(rid) {
            self.install_results(pane, idx, tracks);
        }
    }

    fn apply_provider_resolution(
        &mut self,
        mut original: crate::domain::library::Track,
        provider: crate::domain::catalog::ProviderId,
        resolved: Option<crate::domain::library::Track>,
        rid: u64,
        pos: crate::presentation::model::interaction::TrackPos,
        play: bool,
    ) {
        if let Some(resolved_track) = resolved {
            if let Some(pt) = resolved_track.providers.get(&provider) {
                original.set_provider(provider, pt.clone());
            }
            original.source = provider;
            self.thumbnail_index
                .ensure(provider, original.primary_id(), original.thumbnail());

            let slot = if is_main_pane(pos.pane) {
                self.slot_for_request(rid)
            } else {
                None
            };

            if let Some((pane, slot)) = slot {
                self.set_track_at_slot(pane, slot, pos.index, original.clone());
            } else if !is_main_pane(pos.pane) {
                self.set_track_at(pos, original.clone());
            }

            if play {
                if let Some((pane, slot)) = slot {
                    let queue = self
                        .slot_tracks(pane, slot)
                        .get(pos.index..)
                        .unwrap_or(&[])
                        .to_vec();
                    self.set_queue(queue);
                    self.record_now_playing_origin();
                } else {
                    self.handle_play_track(pos);
                }
            } else {
                self.spawn_download_thread_for(provider, original);
            }
        } else {
            self.notify_error((self.strings.could_not_find_on)(
                &original.title,
                &self.strings.provider(provider),
            ));
        }
    }

    fn process_version_checked(
        &mut self,
        result: Result<crate::presentation::features::updates::VersionCheckOutcome, String>,
    ) -> Task<Message> {
        match result {
            Ok(crate::presentation::features::updates::VersionCheckOutcome::PackageManaged) => {
                self.update_status =
                    crate::presentation::features::updates::UpdateStatus::PackageManaged;
                self.notify_error(self.strings.package_managed);
            }
            Ok(crate::presentation::features::updates::VersionCheckOutcome::UpToDate) => {
                self.update_status = crate::presentation::features::updates::UpdateStatus::UpToDate;
            }
            Ok(crate::presentation::features::updates::VersionCheckOutcome::Available {
                version,
                release_url,
                asset_url,
            }) => {
                self.notify_for(
                    (self.strings.update_available)(&version),
                    std::time::Duration::from_secs(6),
                );
                self.update_status =
                    crate::presentation::features::updates::UpdateStatus::Available {
                        version,
                        release_url,
                        asset_url,
                    };
            }
            Err(err) => {
                self.update_status =
                    crate::presentation::features::updates::UpdateStatus::Error(err.clone());
                self.notify_error(err);
            }
        }
        Task::none()
    }

    fn process_update_complete(&mut self, result: Result<String, String>) {
        match result {
            Ok(version) => {
                self.notify((self.strings.update_applied)(&version));
                self.update_status =
                    crate::presentation::features::updates::UpdateStatus::UpdateApplied { version };
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    std::process::exit(0);
                });
            }
            Err(e) => {
                self.update_status =
                    crate::presentation::features::updates::UpdateStatus::Error(e.clone());
                self.notify_error(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::data::config;

    #[test]
    fn pause_drops_an_abandoned_load() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.track_loading = true;
        p.process_media_event(&souvlaki::MediaControlEvent::Pause);
        assert!(!p.track_loading);
    }

    #[test]
    fn card_playlist_results_follow_the_name_not_the_original_index() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.playlists.create_at("Target", 0);
        p.playlists.create_at("Other", 0);

        let track = Track {
            title: "Fetched".into(),
            ..Track::default()
        };
        p.process_card_playlist_ready("Target", std::slice::from_ref(&track));

        assert!(p.playlists.playlists[1]
            .tracks
            .iter()
            .any(|t| t.title == "Fetched"));
        assert!(p.playlists.playlists[0].tracks.is_empty());
    }

    #[test]
    fn an_orphaned_play_after_browse_entry_is_dropped() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.play_after_browse.insert(7);
        let _ = p.handle_tick();
        assert!(p.play_after_browse.is_empty());
    }
}
