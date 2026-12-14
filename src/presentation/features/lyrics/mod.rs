//! Lyrics view actions: loading, editing, translation and scrolling.
pub(crate) mod view;

use std::sync::Arc;

use iced::{widget::operation, Task};

use crate::{
    infrastructure::{data::JsonFileStore, support::load_state::LoadState},
    presentation::{
        model::{pane::PaneId, LyricsData, LyricsViewMode, Message, ViewData, ViewKind},
        update::{BackendResult, MusicPlayer},
    },
};

impl MusicPlayer {
    pub fn handle_show_lyrics(&mut self, pane: PaneId) -> Task<Message> {
        if matches!(self.view_data_in(pane).kind, ViewKind::Lyrics(_)) {
            return self.handle_navigate_back(pane);
        }
        // Back from a lyrics view leaves it in forward history; reopening
        // returns to it instead of pushing a duplicate, so provider and mode
        // survive the toggle.
        let pos = self.pane(pane).nav_history_pos;
        let forward_is_lyrics = self
            .pane(pane)
            .nav_history
            .get(pos + 1)
            .is_some_and(|view| matches!(view.kind, ViewKind::Lyrics(_)));
        if forward_is_lyrics {
            return self.handle_navigate_forward(pane);
        }
        let provider = self.config.default_lyrics_provider;
        self.handle_navigate_to(
            pane,
            ViewData::new_lyrics(provider, LyricsViewMode::Selectable),
        )
    }

    /// The active lyrics view for `pane`, if the pane shows one.
    pub fn lyrics_in(&self, pane: PaneId) -> Option<&LyricsData> {
        self.pane(pane).lyrics()
    }

    pub fn lyrics_in_mut(&mut self, pane: PaneId) -> Option<&mut LyricsData> {
        self.pane_mut(pane).lyrics_mut()
    }

    /// Start loading the current track's lyrics for an active lyrics view.
    pub(crate) fn enter_lyrics_view(&mut self, pane: PaneId) -> Task<Message> {
        let Some(provider) = self.lyrics_in(pane).map(|data| data.provider) else {
            return Task::none();
        };
        let default = self.config.default_lyrics_provider;
        if !self.config.lyrics_provider_enabled(provider) {
            self.reset_lyrics_provider(pane, default);
        } else if let Some(data) = self.lyrics_in_mut(pane) {
            // A lazy translation can't deliver into a view that was hidden
            // when its reply arrived; clearing the markers lets the
            // language be picked again.
            if data.state.loading_translation.take().is_some() {
                data.state.selected_translation = None;
            }
        }
        self.restore_custom_lyrics(pane);
        self.ensure_lyrics_for_current(pane);
        self.scroll_lyrics_to_active(pane)
    }

    /// Reopen the custom entry a restored view was showing, when it still exists
    /// for the current track. Views navigated back to keep their runtime state
    /// and are left alone.
    fn restore_custom_lyrics(&mut self, pane: PaneId) {
        let Some(track) = self.session.queue.current() else {
            return;
        };
        let track_id = track.cache_key();
        let Some(name) = self
            .lyrics_in(pane)
            .filter(|data| data.state.track_id.is_none())
            .and_then(|data| data.selected_custom.clone())
        else {
            return;
        };
        let Some(lyrics) = self.lyrics_cache.get_custom(&track_id, &name) else {
            if let Some(data) = self.lyrics_in_mut(pane) {
                data.selected_custom = None;
            }
            return;
        };
        let custom_names = self.lyrics_cache.custom_names(&track_id);
        if let Some(data) = self.lyrics_in_mut(pane) {
            Self::apply_lyrics(data, &track_id, lyrics, Some(name), custom_names);
        }
    }

    /// Keep the lyrics editor in sync with the current lyrics text
    /// (no-op outside `Selectable` mode).
    pub(crate) fn sync_lyrics_editor(&mut self, pane: PaneId) {
        let Some(data) = self.lyrics_in_mut(pane) else {
            return;
        };
        Self::sync_editor_content(data);
    }

    pub(crate) fn sync_editor_content(data: &mut LyricsData) {
        data.state.sync_plain_lines();
        let timed;
        let text = match data.state.displayed_lyrics() {
            Some(lyrics) if lyrics.has_timed() => {
                timed = lyrics
                    .lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                &timed
            }
            Some(lyrics) => &lyrics.plain,
            None => "",
        };
        if data.mode == LyricsViewMode::Selectable {
            data.state.editor = iced::widget::text_editor::Content::with_text(text);
        }
    }

    /// Put the view back into its loading state for `track_id`
    /// (`None` while no track is playing), dropping the previous lyrics and
    /// every editor/translation side effect.
    pub(crate) fn load_lyrics(
        data: &mut LyricsData,
        track_id: Option<String>,
        custom_names: Vec<String>,
    ) {
        data.state.lyrics = LoadState::Loading;
        data.state.track_id = track_id;
        data.state.scrolled_to = None;
        data.state.viewport = None;
        data.state.custom_names = custom_names;
        Self::end_custom_edit(&mut data.state);
        data.selected_custom = None;
        data.state.reset_translation_state();
        data.state.reset_note_state();
        Self::sync_editor_content(data);
    }

    /// Install ready lyrics and reset the display state derived from them.
    pub(crate) fn install_lyrics(
        data: &mut LyricsData,
        lyrics: Arc<crate::infrastructure::lyrics::Lyrics>,
    ) {
        data.state.lyrics = LoadState::Ready(lyrics);
        data.state.reset_translation_state();
        Self::refresh_displayed_lyrics(data);
    }

    /// Recompute the view mode and drop scroll/note state after the
    /// displayed lyrics changed (e.g. a translation was selected). An
    /// automatically chosen mode follows the new lyrics; a mode the user
    /// picked survives while the new lyrics can still show it.
    pub(crate) fn refresh_displayed_lyrics(data: &mut LyricsData) {
        if let Some(lyrics) = data.state.displayed_lyrics() {
            if data.mode == LyricsViewMode::Selectable
                || data.state.auto_mode
                || !crate::presentation::model::LyricsState::mode_available_for(lyrics, data.mode)
            {
                data.mode = LyricsViewMode::for_lyrics(lyrics);
                data.state.auto_mode = true;
            }
        }
        data.state.scrolled_to = None;
        data.state.viewport = None;
        data.state.reset_note_state();
    }

    /// Drop everything tied to the current lyrics and wait for a new load.
    pub(crate) fn reset_lyrics(data: &mut LyricsData) {
        Self::load_lyrics(data, None, Vec::new());
    }

    pub(crate) fn end_custom_edit(state: &mut crate::presentation::model::LyricsState) {
        state.editing = false;
        state.editing_custom_name = None;
    }

    pub(crate) fn begin_custom_edit(
        state: &mut crate::presentation::model::LyricsState,
        track_id: String,
        content: iced::widget::text_editor::Content,
        name: Option<String>,
    ) {
        state.track_id = Some(track_id);
        state.edit_name = name.clone().unwrap_or_default();
        state.edit_content = content;
        state.editing = true;
        state.editing_custom_name = name;
        state.viewport = None;
        state.reset_note_state();
    }

    pub(crate) fn flush_note_draft(&mut self, pane: PaneId) {
        // Note drafts on provider lyrics are session-only; custom entries never
        // show a translation, so `lyrics` is the entry itself here. The pane
        // borrow ends before the cache is touched.
        let Some(data) = self.lyrics_in_mut(pane) else {
            return;
        };
        let custom_name = data.selected_custom.clone();
        let state = &mut data.state;
        let Some(idx) = state.note_line else {
            return;
        };
        let text = state.note_editor.text().trim_end().to_string();
        let track_id = state.track_id.clone();
        let translated = state.selected_translation.is_some();
        let Some(lyrics) = state.displayed_lyrics_mut() else {
            return;
        };
        let Some(line) = lyrics
            .lines
            .get_mut(idx)
            .filter(|line| line.description != text)
        else {
            return;
        };
        line.description = text;
        if !translated {
            if let (Some(track_id), Some(name)) = (track_id, custom_name) {
                let lyrics = lyrics.clone();
                self.lyrics_cache.insert_custom(&track_id, &name, &lyrics);
                self.lyrics_cache.save();
            }
        }
    }

    pub(crate) fn refresh_note_editor(&mut self, pane: PaneId) {
        let target = self
            .lyrics_in(pane)
            .and_then(|data| data.state.note_target(data.mode));
        let Some(state) = self.lyrics_in_mut(pane).map(|data| &mut data.state) else {
            return;
        };
        if state.note_line == target {
            return;
        }
        state.note_line = target;
        let text = state
            .displayed_lyrics()
            .zip(target)
            .and_then(|(lyrics, idx)| lyrics.lines.get(idx))
            .map_or("", |line| line.description.as_str());
        state.note_editor = iced::widget::text_editor::Content::with_text(text);
    }

    pub(crate) fn sync_note_editor(&mut self, pane: PaneId) {
        self.flush_note_draft(pane);
        self.refresh_note_editor(pane);
    }

    pub fn select_lyric_line(&mut self, pane: PaneId, idx: usize) -> Task<Message> {
        self.flush_note_draft(pane);
        let text = if let Some(data) = self.lyrics_in_mut(pane) {
            data.state.picked_line = Some(idx);
            data.state.plain_lines.get(idx).cloned().unwrap_or_default()
        } else {
            String::new()
        };
        self.refresh_note_editor(pane);
        self.publish_primary_selection(text)
    }

    pub fn set_lyrics_view_mode(&mut self, pane: PaneId, mode: LyricsViewMode) -> Task<Message> {
        let Some(data) = self.lyrics_in_mut(pane) else {
            return Task::none();
        };
        if !data.state.mode_available(mode) {
            return Task::none();
        }
        data.mode = mode;
        data.state.auto_mode = false;
        if mode == LyricsViewMode::Synced {
            data.state.scrolled_to = None;
        }
        data.state.viewport = None;
        self.sync_lyrics_editor(pane);
        self.sync_note_editor(pane);
        if mode == LyricsViewMode::Synced {
            self.scroll_lyrics_to_active(pane)
        } else {
            Task::none()
        }
    }

    pub(crate) fn lyrics_active(&self, pane: PaneId) -> Option<(usize, usize)> {
        self.lyrics_in(pane)
            .filter(|data| data.mode == LyricsViewMode::Synced)
            .and_then(|data| data.state.displayed_lyrics())
            .filter(|lyrics| lyrics.has_timed())
            .and_then(|lyrics| {
                Some((
                    lyrics.active_index(self.playback_progress() * self.duration)?,
                    lyrics.timed_count(),
                ))
            })
    }

    pub(crate) fn lyrics_scroll_task(
        &mut self,
        pane: PaneId,
        index: usize,
        total: usize,
    ) -> Task<Message> {
        use crate::presentation::ui::ids::lyrics_scroll_id;
        if let Some(vp) = self.lyrics_in(pane).and_then(|data| data.state.viewport) {
            let avg = vp.content_h / total.max(1) as f32;
            let max = (vp.content_h - vp.height).max(0.0);
            let y = ((index as f32 + 0.5) * avg - vp.height / 2.0).clamp(0.0, max);
            if let Some(data) = self.lyrics_in_mut(pane) {
                if let Some(v) = &mut data.state.viewport {
                    v.offset_y = y;
                }
            }
            return operation::scroll_to::<Message>(
                lyrics_scroll_id(pane),
                operation::AbsoluteOffset { x: 0.0, y },
            );
        }
        let frac = if total > 1 {
            index as f32 / (total - 1) as f32
        } else {
            0.0
        };
        operation::snap_to::<Message>(
            lyrics_scroll_id(pane),
            operation::RelativeOffset { x: 0.0, y: frac },
        )
    }

    /// Whether the lyrics line at `index` overlaps the viewport, using
    /// the average line pitch from the last `on_scroll` viewport.
    /// `None` when no viewport is known yet.
    pub(crate) fn lyrics_line_visible(
        &self,
        pane: PaneId,
        index: usize,
        total: usize,
    ) -> Option<bool> {
        const EPS: f32 = 1.0;
        let vp = self.lyrics_in(pane).and_then(|data| data.state.viewport)?;
        if total == 0 {
            return None;
        }
        let avg = vp.content_h / total as f32;
        let top = index as f32 * avg;
        let bottom = top + avg;
        Some(top < vp.offset_y + vp.height + EPS && bottom > vp.offset_y - EPS)
    }

    pub(crate) fn scroll_lyrics_to_active(&mut self, pane: PaneId) -> Task<Message> {
        let Some((index, total)) = self.lyrics_active(pane) else {
            return Task::none();
        };
        if let Some(data) = self.lyrics_in_mut(pane) {
            data.state.scrolled_to = Some(index);
        }
        self.sync_note_editor(pane);
        self.lyrics_scroll_task(pane, index, total)
    }

    pub(crate) fn maybe_autoscroll_lyrics(&mut self, pane: PaneId) -> Task<Message> {
        let Some((active, total)) = self.lyrics_active(pane) else {
            return Task::none();
        };
        let already = self.lyrics_in(pane).and_then(|data| data.state.scrolled_to);
        if already == Some(active) {
            return Task::none();
        }
        if let Some(data) = self.lyrics_in_mut(pane) {
            data.state.scrolled_to = Some(active);
        }
        self.sync_note_editor(pane);
        if self.lyrics_line_visible(pane, active, total) == Some(false) {
            return Task::none();
        }
        self.lyrics_scroll_task(pane, active, total)
    }

    /// Point the pane's lyrics view at `provider` and drop the lyrics it was
    /// showing; callers load the current track afterwards.
    fn reset_lyrics_provider(
        &mut self,
        pane: PaneId,
        provider: crate::infrastructure::lyrics::LyricsProvider,
    ) {
        if let Some(data) = self.lyrics_in_mut(pane) {
            data.provider = provider;
            Self::reset_lyrics(data);
        }
    }

    /// Switch the lyrics provider of one pane and force it to refetch.
    pub fn handle_select_lyrics_provider(
        &mut self,
        pane: PaneId,
        provider: crate::infrastructure::lyrics::LyricsProvider,
    ) {
        if !self.config.lyrics_provider_enabled(provider) {
            return;
        }
        self.flush_note_draft(pane);
        self.reset_lyrics_provider(pane, provider);
        self.ensure_lyrics_for_current(pane);
    }

    /// Refetch the selected network provider's lyrics for the current track,
    /// bypassing the cache. Custom entries are edited, not refetched.
    pub fn handle_refresh_lyrics(&mut self, pane: PaneId) {
        let refreshable = self.lyrics_in(pane).is_some_and(|data| {
            data.selected_custom.is_none()
                && data.provider != crate::infrastructure::lyrics::LyricsProvider::Custom
                && self.config.lyrics_provider_enabled(data.provider)
        });
        if !refreshable {
            return;
        }
        self.flush_note_draft(pane);
        self.ensure_lyrics_for_current_with(pane, true);
    }

    /// Switch every open lyrics pane off a provider that was just disabled,
    /// then load the configured default (or the first enabled) one.
    pub(crate) fn reconcile_open_lyrics_providers(&mut self) {
        let default = self.config.default_lyrics_provider;
        for pane in self.pane_ids() {
            if self
                .lyrics_in(pane)
                .is_none_or(|data| self.config.lyrics_provider_enabled(data.provider))
            {
                continue;
            }
            self.reset_lyrics_provider(pane, default);
            self.ensure_lyrics_for_current(pane);
        }
    }

    /// Switch the displayed lyrics of one pane between the original and a
    /// loaded translation. Unloaded translations are fetched in the
    /// background; the pane keeps showing the original meanwhile.
    pub fn handle_select_lyrics_translation(
        &mut self,
        pane: PaneId,
        language: Option<String>,
    ) -> Task<Message> {
        let Some(track) = self.session.queue.current() else {
            return Task::none();
        };
        let track_id = track.cache_key();
        let tx = self.result_tx.clone();
        let no_lyrics = self.strings.no_lyrics_found;
        self.flush_note_draft(pane);
        let Some(data) = self.lyrics_in_mut(pane) else {
            return Task::none();
        };
        let provider = data.provider;
        let state = &mut data.state;
        let ready = matches!(state.lyrics, LoadState::Ready(_));
        if !ready
            || state.editing
            || data.selected_custom.is_some()
            || state.selected_translation == language
        {
            return Task::none();
        }
        let source = language.as_deref().and_then(|lang| {
            let LoadState::Ready(lyrics) = &state.lyrics else {
                return None;
            };
            lyrics
                .translations
                .iter()
                .find(|t| t.language == lang)
                .and_then(|t| t.source.clone())
        });
        if let Some(source) = source {
            let Some(language) = language else {
                return Task::none();
            };
            state.selected_translation = Some(language.clone());
            state.loading_translation = Some(language.clone());
            let id = track_id.clone();
            std::thread::spawn(move || {
                let result = match provider.fetch_translation(&language, &source) {
                    Ok(Some(translation)) => Ok(translation),
                    Ok(None) => Err(no_lyrics.to_string()),
                    Err(e) => {
                        tracing::warn!("Lyrics translation lookup failed: {e}");
                        Err(e.to_string())
                    }
                };
                let _ = tx.send(BackendResult::LyricsTranslationFetched(
                    result, id, provider,
                ));
            });
            return Task::none();
        }
        state.selected_translation = language;
        state.loading_translation = None;
        Self::refresh_displayed_lyrics(data);
        self.sync_lyrics_editor(pane);
        self.scroll_lyrics_to_active(pane)
    }

    /// Open a blank editor for a new named custom entry.
    pub fn start_custom_lyrics_edit(&mut self, pane: PaneId) {
        let Some(track) = self.session.queue.current() else {
            return;
        };
        let track_id = track.cache_key();
        self.flush_note_draft(pane);
        let Some(data) = self.lyrics_in_mut(pane) else {
            return;
        };
        Self::begin_custom_edit(
            &mut data.state,
            track_id,
            iced::widget::text_editor::Content::default(),
            None,
        );
    }

    /// Open the editor prefilled with the named custom entry.
    pub fn edit_custom_lyrics(&mut self, pane: PaneId, name: String) {
        let Some(track) = self.session.queue.current() else {
            return;
        };
        let track_id = track.cache_key();
        let Some(entry) = self.lyrics_cache.get_custom(&track_id, &name) else {
            return;
        };
        let content = iced::widget::text_editor::Content::with_text(&entry.to_edit_text());
        self.flush_note_draft(pane);
        let Some(data) = self.lyrics_in_mut(pane) else {
            return;
        };
        Self::begin_custom_edit(&mut data.state, track_id, content, Some(name));
    }

    /// Show the named custom entry for the current track.
    pub fn select_custom_lyrics(&mut self, pane: PaneId, name: String) -> Task<Message> {
        let Some(track) = self.session.queue.current() else {
            return Task::none();
        };
        let track_id = track.cache_key();
        let Some(entry) = self.lyrics_cache.get_custom(&track_id, &name) else {
            return Task::none();
        };
        let custom_names = self.lyrics_cache.custom_names(&track_id);
        self.flush_note_draft(pane);
        if let Some(data) = self.lyrics_in_mut(pane) {
            Self::apply_lyrics(data, &track_id, entry, Some(name), custom_names);
        }
        self.scroll_lyrics_to_active(pane)
    }

    pub fn save_custom_lyrics(&mut self, pane: PaneId) -> Task<Message> {
        let (text, name, track_id, edited) = self
            .lyrics_in(pane)
            .map(|data| {
                (
                    data.state.edit_content.text(),
                    data.state.edit_name.trim().to_string(),
                    data.state.track_id.clone(),
                    data.state.editing_custom_name.clone(),
                )
            })
            .unwrap_or_default();
        if name.is_empty() {
            self.notify_error(self.strings.lyrics_name_empty);
            return Task::none();
        }
        let Some(lyrics) = crate::infrastructure::lyrics::Lyrics::from_custom_text(&text) else {
            self.notify_error(self.strings.lyrics_empty);
            return Task::none();
        };
        let Some(track_id) = track_id else {
            return Task::none();
        };
        self.lyrics_cache.insert_custom(&track_id, &name, &lyrics);
        if let Some(old) = &edited {
            if old != &name {
                self.lyrics_cache.remove_custom(&track_id, old);
            }
        }
        self.lyrics_cache.save();
        let custom_names = self.lyrics_cache.custom_names(&track_id);
        if let Some(data) = self.lyrics_in_mut(pane) {
            Self::apply_lyrics(data, &track_id, lyrics, Some(name), custom_names);
        }
        self.notify(self.strings.lyrics_saved);
        self.scroll_lyrics_to_active(pane)
    }

    pub fn cancel_custom_lyrics_edit(&mut self, pane: PaneId) {
        if let Some(data) = self.lyrics_in_mut(pane) {
            Self::end_custom_edit(&mut data.state);
        }
        self.refresh_note_editor(pane);
    }

    pub fn delete_custom_lyrics(&mut self, pane: PaneId) {
        let (Some(track_id), Some(target)) = self
            .lyrics_in(pane)
            .map(|data| {
                (
                    data.state.track_id.clone(),
                    data.state
                        .editing_custom_name
                        .clone()
                        .or_else(|| data.selected_custom.clone()),
                )
            })
            .unwrap_or_default()
        else {
            return;
        };
        if self.lyrics_cache.remove_custom(&track_id, &target) {
            self.lyrics_cache.save();
        }
        self.flush_note_draft(pane);
        if let Some(data) = self.lyrics_in_mut(pane) {
            Self::reset_lyrics(data);
        }
        self.ensure_lyrics_for_current(pane);
        self.notify(self.strings.lyrics_deleted);
    }

    /// Load (from cache) or fetch lyrics for the current track when we don't
    /// already hold them. Called when the view opens or switches provider,
    /// on every track change, and by the tick loop as a safety net.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn ensure_lyrics_for_current(&mut self, pane: PaneId) {
        self.ensure_lyrics_for_current_with(pane, false);
    }

    pub(crate) fn ensure_lyrics_for_current_with(&mut self, pane: PaneId, force: bool) {
        let Some(track) = self.session.queue.current() else {
            self.flush_note_draft(pane);
            if let Some(data) = self.lyrics_in_mut(pane) {
                Self::reset_lyrics(data);
            }
            return;
        };
        let current_id = track.cache_key();
        let artist = track.artist_text();
        let title = track.title.clone();
        let album = track.album().map(|a| a.name.clone());
        let duration = track.duration();
        let no_lyrics = self.strings.no_lyrics_found;
        self.flush_note_draft(pane);
        let Some((provider, editing, same_track, loading, selected)) =
            self.lyrics_in(pane).map(|data| {
                (
                    data.provider,
                    data.state.editing,
                    data.state.track_id.as_deref() == Some(current_id.as_str()),
                    data.state.lyrics.is_loading(),
                    data.selected_custom.clone(),
                )
            })
        else {
            return;
        };

        if editing {
            if same_track && !force {
                return;
            }
            if let Some(data) = self.lyrics_in_mut(pane) {
                Self::end_custom_edit(&mut data.state);
            }
        }
        if (same_track && !loading && !force)
            || (same_track
                && self
                    .lyrics_requests
                    .contains(&(current_id.clone(), provider)))
        {
            return;
        }
        let selected = if same_track && !force { selected } else { None };
        let custom_names = self.lyrics_cache.custom_names(&current_id);
        let custom = selected.as_ref().and_then(|name| {
            self.lyrics_cache
                .get_custom(&current_id, name)
                .map(|lyrics| (name.clone(), lyrics))
        });
        let cached = if !force && custom.is_none() {
            self.lyrics_cache.get_for(&current_id, provider)
        } else {
            None
        };

        let Some(data) = self.lyrics_in_mut(pane) else {
            return;
        };
        if let Some((name, custom)) = custom {
            Self::apply_lyrics(data, &current_id, custom, Some(name), custom_names);
            return;
        }
        if selected.is_some() {
            data.selected_custom = None;
        }
        if let Some(cached_lyrics) = cached {
            Self::apply_lyrics(data, &current_id, cached_lyrics, None, custom_names);
            return;
        }

        Self::load_lyrics(data, Some(current_id.clone()), custom_names);

        // One request per track/provider: other panes (and a close/reopen)
        // wait for its result instead of starting their own.
        if !self.lyrics_requests.insert((current_id.clone(), provider)) {
            return;
        }
        let req = crate::infrastructure::lyrics::LyricsRequest {
            artist,
            title,
            album: album.unwrap_or_default(),
            duration,
        };
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let result = match provider.fetch(&req) {
                Ok(Some(lyrics)) => Ok(lyrics),
                Ok(None) => Err(no_lyrics.to_string()),
                Err(e) => {
                    tracing::warn!("Lyrics lookup failed: {e}");
                    Err(e.to_string())
                }
            };
            let _ = tx.send(BackendResult::LyricsFetched(result, current_id, provider));
        });
    }

    pub(crate) fn apply_lyrics(
        data: &mut LyricsData,
        track_id: &str,
        lyrics: crate::infrastructure::lyrics::Lyrics,
        custom_name: Option<String>,
        custom_names: Vec<String>,
    ) {
        data.state.track_id = Some(track_id.to_owned());
        data.selected_custom = custom_name;
        Self::end_custom_edit(&mut data.state);
        data.state.custom_names = custom_names;
        Self::install_lyrics(data, Arc::new(lyrics));
        Self::sync_editor_content(data);
    }

    /// Drop the previous track's lyrics; every open lyrics pane immediately
    /// shows the new track's cached lyrics or starts one fetch for them.
    pub fn clear_lyrics_for_track_change(&mut self) {
        for pane in self.pane_ids() {
            self.flush_note_draft(pane);
            if let Some(data) = self.lyrics_in_mut(pane) {
                Self::reset_lyrics(data);
            }
            self.ensure_lyrics_for_current(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        infrastructure::data::config,
        presentation::model::{ViewData, ViewKind},
    };

    fn player() -> MusicPlayer {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.reset_test_pane(vec![ViewData::new_playlist(0, "Mine".into())]);
        p
    }

    #[test]
    fn lyrics_button_opens_a_lyrics_view_and_toggles_back() {
        let mut p = player();
        let pane = p.session.focused;

        let _ = p.handle_show_lyrics(pane);
        assert!(matches!(p.view_data_in(pane).kind, ViewKind::Lyrics(_)));
        assert!(p.lyrics_in(pane).is_some());

        let _ = p.handle_show_lyrics(pane);
        assert!(matches!(p.view_data_in(pane).kind, ViewKind::Playlist(_)));
        assert!(p.lyrics_in(pane).is_none());
    }

    #[test]
    fn lyrics_provider_and_mode_survive_navigation() {
        use crate::infrastructure::lyrics::LyricsProvider;

        let mut p = player();
        let pane = p.session.focused;
        let _ = p.handle_show_lyrics(pane);
        {
            let data = p.lyrics_in_mut(pane).unwrap();
            data.provider = LyricsProvider::NetEase;
            data.mode = LyricsViewMode::Plain;
        }

        let _ = p.handle_navigate_to(pane, ViewData::new_playlist(1, "Other".into()));
        assert!(p.lyrics_in(pane).is_none());

        let _ = p.handle_navigate_back(pane);
        let data = p.lyrics_in(pane).unwrap();
        assert_eq!(data.provider, LyricsProvider::NetEase);
        assert_eq!(data.mode, LyricsViewMode::Plain);
    }

    #[test]
    fn an_automatic_mode_follows_the_lyrics_while_a_picked_one_sticks() {
        use crate::infrastructure::lyrics::{LyricLine, Lyrics, LyricsProvider};

        fn lyrics(timed: bool) -> Arc<Lyrics> {
            Arc::new(Lyrics {
                lines: vec![LyricLine {
                    time: timed.then_some(1.0),
                    text: "line".into(),
                    description: String::new(),
                }],
                plain: "line".into(),
                provider: LyricsProvider::LrcLib,
                translations: Vec::new(),
            })
        }

        let mut p = player();
        let pane = p.session.focused;
        p.view_data_in_mut(pane).kind = ViewKind::Lyrics(LyricsData::default());

        MusicPlayer::install_lyrics(p.lyrics_in_mut(pane).unwrap(), lyrics(false));
        assert_eq!(p.lyrics_in(pane).unwrap().mode, LyricsViewMode::Plain);
        MusicPlayer::install_lyrics(p.lyrics_in_mut(pane).unwrap(), lyrics(true));
        assert_eq!(p.lyrics_in(pane).unwrap().mode, LyricsViewMode::Synced);

        let _ = p.set_lyrics_view_mode(pane, LyricsViewMode::Plain);
        MusicPlayer::install_lyrics(p.lyrics_in_mut(pane).unwrap(), lyrics(true));
        assert_eq!(p.lyrics_in(pane).unwrap().mode, LyricsViewMode::Plain);

        let _ = p.set_lyrics_view_mode(pane, LyricsViewMode::Synced);
        MusicPlayer::install_lyrics(p.lyrics_in_mut(pane).unwrap(), lyrics(false));
        assert_eq!(p.lyrics_in(pane).unwrap().mode, LyricsViewMode::Plain);
        MusicPlayer::install_lyrics(p.lyrics_in_mut(pane).unwrap(), lyrics(true));
        assert_eq!(p.lyrics_in(pane).unwrap().mode, LyricsViewMode::Synced);
    }

    #[test]
    fn reopening_after_back_returns_to_the_same_lyrics_view() {
        use crate::infrastructure::lyrics::LyricsProvider;

        let mut p = player();
        let pane = p.session.focused;
        let _ = p.handle_show_lyrics(pane);
        p.handle_select_lyrics_provider(pane, LyricsProvider::NetEase);

        let _ = p.handle_show_lyrics(pane);
        assert!(matches!(p.view_data_in(pane).kind, ViewKind::Playlist(_)));
        let _ = p.handle_show_lyrics(pane);

        assert!(matches!(p.view_data_in(pane).kind, ViewKind::Lyrics(_)));
        assert_eq!(p.lyrics_in(pane).unwrap().provider, LyricsProvider::NetEase);
    }

    #[test]
    fn lyrics_view_persists_provider_mode_and_custom_entry() {
        use crate::infrastructure::lyrics::LyricsProvider;

        let mut view = ViewData::new_lyrics(LyricsProvider::NetEase, LyricsViewMode::Synced);
        if let ViewKind::Lyrics(data) = &mut view.kind {
            data.state.edit_name = "runtime only".into();
        }
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(
            json["kind"]["Lyrics"],
            serde_json::json!({"provider": "netease", "mode": "Synced"})
        );

        if let ViewKind::Lyrics(data) = &mut view.kind {
            data.selected_custom = Some("Mine".into());
        }
        let json = serde_json::to_value(&view).unwrap();
        let back: ViewData = serde_json::from_value(json).unwrap();
        let ViewKind::Lyrics(data) = back.kind else {
            panic!("expected a lyrics view");
        };
        assert_eq!(data.selected_custom.as_deref(), Some("Mine"));
    }

    #[test]
    fn a_restored_view_reopens_its_custom_entry() {
        use crate::{
            domain::{catalog::ProviderId, library::Track, playback::PlayQueue},
            infrastructure::lyrics::{Lyrics, LyricsProvider},
        };

        let mut p = player();
        let pane = p.session.focused;
        p.session.queue = PlayQueue::new();
        p.session.queue.set_queue(
            vec![Track::from_provider(
                ProviderId::YouTube,
                "track1".into(),
                "https://example.com/track1".into(),
                "Track 1",
                "Artist",
                10,
                String::new(),
                None,
                None,
            )],
            1000,
        );
        let track_id = p.session.queue.current().unwrap().cache_key();
        p.lyrics_cache.insert_custom(
            &track_id,
            "Mine",
            &Lyrics::from_custom_text("mine").unwrap(),
        );
        p.view_data_in_mut(pane).kind = ViewKind::Lyrics(LyricsData {
            provider: LyricsProvider::LrcLib,
            selected_custom: Some("Mine".into()),
            ..Default::default()
        });

        let _ = p.enter_lyrics_view(pane);

        let data = p.lyrics_in(pane).unwrap();
        assert_eq!(data.selected_custom.as_deref(), Some("Mine"));
        assert_eq!(data.state.track_id.as_deref(), Some(track_id.as_str()));
    }

    /// Clicking a synced line seeks there *and* moves the highlight in the
    /// same update, rather than leaving it to the next 1Hz tick.
    #[test]
    fn clicking_a_synced_line_moves_the_highlight_at_once() {
        use crate::infrastructure::lyrics::{LyricLine, Lyrics, LyricsProvider};

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.duration = 100.0;
        p.is_playing = true;
        let lyrics = Lyrics {
            lines: [0.0, 10.0, 20.0]
                .into_iter()
                .zip(["a", "b", "c"])
                .map(|(time, text)| LyricLine {
                    time: Some(time),
                    text: text.into(),
                    description: String::new(),
                })
                .collect(),
            plain: String::new(),
            provider: LyricsProvider::LrcLib,
            translations: Vec::new(),
        };
        p.view_data_in_mut(pane).kind = ViewKind::Lyrics(LyricsData {
            provider: LyricsProvider::LrcLib,
            mode: LyricsViewMode::Synced,
            ..Default::default()
        });
        p.lyrics_in_mut(pane).unwrap().state.lyrics = LoadState::Ready(Arc::new(lyrics));

        let _ = p.update(Message::LyricsLineClicked(pane, 20.0));

        assert!((p.playback_progress() - 0.2).abs() < 0.001);
        assert_eq!(p.lyrics_in(pane).unwrap().state.scrolled_to, Some(2));
    }
}
