//! Lyrics overlay actions: loading, editing, translation and scrolling.
pub(crate) mod view;

use std::sync::Arc;

use iced::{widget::operation, Task};

use crate::{
    infrastructure::{data::JsonFileStore, support::load_state::LoadState},
    presentation::{
        model::{pane::PaneId, LyricsViewMode, Message},
        update::{BackendResult, MusicPlayer},
    },
};

impl MusicPlayer {
    pub fn handle_show_lyrics(&mut self, pane: PaneId) -> Task<Message> {
        if self.pane(pane).lyrics.is_some() {
            self.pane_mut(pane).lyrics = None;
            Task::none()
        } else {
            let provider = self.config.default_lyrics_provider;
            self.pane_mut(pane).lyrics =
                Some(crate::presentation::model::LyricsState::new(provider));
            self.ensure_lyrics_for_current(pane);
            self.scroll_lyrics_to_active(pane)
        }
    }

    /// Keep the lyrics editor in sync with the current lyrics text
    /// (no-op outside `Selectable` mode).
    pub(crate) fn sync_lyrics_editor(&mut self, pane: PaneId) {
        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return;
        };
        Self::sync_editor_content(state);
    }

    pub(crate) fn sync_editor_content(state: &mut crate::presentation::model::LyricsState) {
        state.sync_plain_lines();
        let timed;
        let text = match state.displayed_lyrics() {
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
        if state.mode == LyricsViewMode::Selectable {
            state.editor = iced::widget::text_editor::Content::with_text(text);
        }
    }

    /// Put the pane back into its loading state for `track_id`
    /// (`None` while no track is playing), dropping the previous lyrics and
    /// every editor/translation side effect.
    pub(crate) fn load_lyrics(
        state: &mut crate::presentation::model::LyricsState,
        track_id: Option<String>,
        custom_names: Vec<String>,
    ) {
        state.lyrics = LoadState::Loading;
        state.track_id = track_id;
        state.scrolled_to = None;
        state.viewport = None;
        state.custom_names = custom_names;
        Self::end_custom_edit(state);
        state.selected_custom = None;
        state.reset_translation_state();
        state.reset_note_state();
        Self::sync_editor_content(state);
    }

    /// Install ready lyrics and reset the display state derived from them.
    pub(crate) fn install_lyrics(
        state: &mut crate::presentation::model::LyricsState,
        lyrics: Arc<crate::infrastructure::lyrics::Lyrics>,
    ) {
        state.mode = LyricsViewMode::for_lyrics(&lyrics);
        state.lyrics = LoadState::Ready(lyrics);
        state.scrolled_to = None;
        state.viewport = None;
        state.reset_translation_state();
        state.reset_note_state();
    }

    /// Recompute the view mode and drop scroll/note state after the
    /// displayed lyrics changed (e.g. a translation was selected).
    pub(crate) fn refresh_displayed_lyrics(state: &mut crate::presentation::model::LyricsState) {
        if let Some(lyrics) = state.displayed_lyrics() {
            state.mode = LyricsViewMode::for_lyrics(lyrics);
        }
        state.scrolled_to = None;
        state.viewport = None;
        state.reset_note_state();
    }

    /// Drop everything tied to the current lyrics and wait for a new load.
    pub(crate) fn reset_lyrics(state: &mut crate::presentation::model::LyricsState) {
        Self::load_lyrics(state, None, Vec::new());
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
        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return;
        };
        let Some(idx) = state.note_line else {
            return;
        };
        let text = state.note_editor.text().trim_end().to_string();
        let track_id = state.track_id.clone();
        let custom_name = state.selected_custom.clone();
        let translated = state.selected_translation.is_some();
        let Some(lyrics) = state.displayed_lyrics_mut() else {
            return;
        };
        let Some(line) = lyrics.lines.get_mut(idx) else {
            return;
        };
        if line.description == text {
            return;
        }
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
            .pane(pane)
            .lyrics
            .as_ref()
            .and_then(crate::presentation::model::LyricsState::note_target);
        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return;
        };
        if state.note_line == target {
            return;
        }
        state.note_line = target;
        let text = match (state.displayed_lyrics(), target) {
            (Some(lyrics), Some(idx)) => lyrics.lines.get(idx).map_or("", |line| &line.description),
            _ => "",
        };
        state.note_editor = iced::widget::text_editor::Content::with_text(text);
    }

    pub(crate) fn sync_note_editor(&mut self, pane: PaneId) {
        self.flush_note_draft(pane);
        self.refresh_note_editor(pane);
    }

    pub fn select_lyric_line(&mut self, pane: PaneId, idx: usize) -> Task<Message> {
        self.flush_note_draft(pane);
        let text = if let Some(state) = &mut self.pane_mut(pane).lyrics {
            state.picked_line = Some(idx);
            state.plain_lines.get(idx).cloned().unwrap_or_default()
        } else {
            String::new()
        };
        self.refresh_note_editor(pane);
        self.publish_primary_selection(text)
    }

    pub fn set_lyrics_view_mode(&mut self, pane: PaneId, mode: LyricsViewMode) -> Task<Message> {
        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return Task::none();
        };
        if !state.mode_available(mode) {
            return Task::none();
        }
        state.mode = mode;
        if mode == LyricsViewMode::Synced {
            state.scrolled_to = None;
        }
        state.viewport = None;
        self.sync_lyrics_editor(pane);
        self.sync_note_editor(pane);
        if mode == LyricsViewMode::Synced {
            self.scroll_lyrics_to_active(pane)
        } else {
            Task::none()
        }
    }

    pub(crate) fn lyrics_active(&self, pane: PaneId) -> Option<(usize, usize)> {
        let state = self.pane(pane).lyrics.as_ref()?;
        if state.mode != LyricsViewMode::Synced {
            return None;
        }
        let lyrics = state.displayed_lyrics()?;
        if !lyrics.has_timed() {
            return None;
        }
        let position = self.playback_progress() * self.duration;
        Some((lyrics.active_index(position)?, lyrics.timed_count()))
    }

    pub(crate) fn lyrics_scroll_task(
        &mut self,
        pane: PaneId,
        index: usize,
        total: usize,
    ) -> Task<Message> {
        use crate::presentation::ui::ids::lyrics_scroll_id;
        if let Some(vp) = self.pane(pane).lyrics.as_ref().and_then(|s| s.viewport) {
            let avg = vp.content_h / total.max(1) as f32;
            let max = (vp.content_h - vp.height).max(0.0);
            let y = ((index as f32 + 0.5) * avg - vp.height / 2.0).clamp(0.0, max);
            if let Some(state) = &mut self.pane_mut(pane).lyrics {
                if let Some(v) = &mut state.viewport {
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
        let vp = self.pane(pane).lyrics.as_ref().and_then(|s| s.viewport)?;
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
        if let Some(state) = &mut self.pane_mut(pane).lyrics {
            state.scrolled_to = Some(index);
        }
        self.sync_note_editor(pane);
        self.lyrics_scroll_task(pane, index, total)
    }

    pub(crate) fn maybe_autoscroll_lyrics(&mut self, pane: PaneId) -> Task<Message> {
        let Some((active, total)) = self.lyrics_active(pane) else {
            return Task::none();
        };
        let already = self.pane(pane).lyrics.as_ref().and_then(|s| s.scrolled_to);
        if already == Some(active) {
            return Task::none();
        }
        if let Some(state) = &mut self.pane_mut(pane).lyrics {
            state.scrolled_to = Some(active);
        }
        self.sync_note_editor(pane);
        if self.lyrics_line_visible(pane, active, total) == Some(false) {
            return Task::none();
        }
        self.lyrics_scroll_task(pane, active, total)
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
        if let Some(state) = &mut self.pane_mut(pane).lyrics {
            state.provider = provider;
            Self::reset_lyrics(state);
        }
        self.ensure_lyrics_for_current(pane);
    }

    /// Refetch the selected network provider's lyrics for the current track,
    /// bypassing the cache. Custom entries are edited, not refetched.
    pub fn handle_refresh_lyrics(&mut self, pane: PaneId) {
        let refreshable = self.pane(pane).lyrics.as_ref().is_some_and(|state| {
            state.selected_custom.is_none()
                && state.provider != crate::infrastructure::lyrics::LyricsProvider::Custom
                && self.config.lyrics_provider_enabled(state.provider)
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
            let Some(provider) = self.pane(pane).lyrics.as_ref().map(|state| state.provider) else {
                continue;
            };
            if self.config.lyrics_provider_enabled(provider) {
                continue;
            }
            if let Some(state) = &mut self.pane_mut(pane).lyrics {
                state.provider = default;
                Self::reset_lyrics(state);
            }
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
        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return Task::none();
        };
        let provider = state.provider;
        let ready = matches!(state.lyrics, LoadState::Ready(_));
        if !ready || state.editing || state.selected_custom.is_some() {
            return Task::none();
        }
        if state.selected_translation == language {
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
        Self::refresh_displayed_lyrics(state);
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
        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return;
        };
        Self::begin_custom_edit(
            state,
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
        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return;
        };
        Self::begin_custom_edit(state, track_id, content, Some(name));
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
        if let Some(state) = &mut self.pane_mut(pane).lyrics {
            Self::apply_lyrics(state, &track_id, entry, Some(name), custom_names);
        }
        self.scroll_lyrics_to_active(pane)
    }

    pub fn save_custom_lyrics(&mut self, pane: PaneId) -> Task<Message> {
        let (text, name, track_id, edited) = self
            .pane(pane)
            .lyrics
            .as_ref()
            .map(|s| {
                (
                    s.edit_content.text(),
                    s.edit_name.trim().to_string(),
                    s.track_id.clone(),
                    s.editing_custom_name.clone(),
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
        if let Some(state) = &mut self.pane_mut(pane).lyrics {
            Self::apply_lyrics(state, &track_id, lyrics, Some(name), custom_names);
        }
        self.notify(self.strings.lyrics_saved);
        self.scroll_lyrics_to_active(pane)
    }

    pub fn cancel_custom_lyrics_edit(&mut self, pane: PaneId) {
        if let Some(state) = &mut self.pane_mut(pane).lyrics {
            Self::end_custom_edit(state);
        }
        self.refresh_note_editor(pane);
    }

    pub fn delete_custom_lyrics(&mut self, pane: PaneId) {
        let (Some(track_id), Some(target)) = self
            .pane(pane)
            .lyrics
            .as_ref()
            .map(|s| {
                (
                    s.track_id.clone(),
                    s.editing_custom_name
                        .clone()
                        .or_else(|| s.selected_custom.clone()),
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
        if let Some(state) = &mut self.pane_mut(pane).lyrics {
            Self::reset_lyrics(state);
        }
        self.ensure_lyrics_for_current(pane);
        self.notify(self.strings.lyrics_deleted);
    }

    /// Load (from cache) or fetch lyrics for the current track when we don't
    /// already hold them. Called when the overlay opens or switches provider,
    /// on every track change, and by the tick loop as a safety net.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn ensure_lyrics_for_current(&mut self, pane: PaneId) {
        self.ensure_lyrics_for_current_with(pane, false);
    }

    pub(crate) fn ensure_lyrics_for_current_with(&mut self, pane: PaneId, force: bool) {
        let Some(track) = self.session.queue.current() else {
            self.flush_note_draft(pane);
            if let Some(state) = &mut self.pane_mut(pane).lyrics {
                Self::reset_lyrics(state);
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
            self.pane(pane).lyrics.as_ref().map(|state| {
                (
                    state.provider,
                    state.editing,
                    state.track_id.as_deref() == Some(current_id.as_str()),
                    state.lyrics.is_loading(),
                    state.selected_custom.clone(),
                )
            })
        else {
            return;
        };

        if editing {
            if same_track && !force {
                return;
            }
            if let Some(state) = &mut self.pane_mut(pane).lyrics {
                Self::end_custom_edit(state);
            }
        }
        if same_track && !loading && !force {
            return;
        }
        if same_track
            && self
                .lyrics_requests
                .contains(&(current_id.clone(), provider))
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

        let Some(state) = &mut self.pane_mut(pane).lyrics else {
            return;
        };
        if let Some((name, custom)) = custom {
            Self::apply_lyrics(state, &current_id, custom, Some(name), custom_names);
            return;
        }
        if selected.is_some() {
            state.selected_custom = None;
        }
        if let Some(cached_lyrics) = cached {
            Self::apply_lyrics(state, &current_id, cached_lyrics, None, custom_names);
            return;
        }

        Self::load_lyrics(state, Some(current_id.clone()), custom_names);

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
        state: &mut crate::presentation::model::LyricsState,
        track_id: &str,
        lyrics: crate::infrastructure::lyrics::Lyrics,
        custom_name: Option<String>,
        custom_names: Vec<String>,
    ) {
        state.track_id = Some(track_id.to_owned());
        state.selected_custom = custom_name;
        Self::end_custom_edit(state);
        state.custom_names = custom_names;
        Self::install_lyrics(state, Arc::new(lyrics));
        Self::sync_editor_content(state);
    }

    /// Drop the previous track's lyrics; every open lyrics pane immediately
    /// shows the new track's cached lyrics or starts one fetch for them.
    pub fn clear_lyrics_for_track_change(&mut self) {
        for pane in self.pane_ids() {
            self.flush_note_draft(pane);
            if let Some(state) = &mut self.pane_mut(pane).lyrics {
                Self::reset_lyrics(state);
            }
            self.ensure_lyrics_for_current(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{infrastructure::data::config, presentation::model::LyricsState};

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
        let mut state = LyricsState::new(LyricsProvider::LrcLib);
        state.lyrics = LoadState::Ready(Arc::new(lyrics));
        state.mode = LyricsViewMode::Synced;
        p.pane_mut(pane).lyrics = Some(state);

        let _ = p.update(Message::LyricsLineClicked(pane, 20.0));

        assert!((p.playback_progress() - 0.2).abs() < 0.001);
        let state = p.pane(pane).lyrics.as_ref().unwrap();
        assert_eq!(state.scrolled_to, Some(2));
    }
}
