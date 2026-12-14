//! Lyrics view state: which track's lyrics are shown, the loaded lyrics, the
//! active view mode, and the edit buffer.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::infrastructure::{
    lyrics::{Lyrics, LyricsProvider},
    support::load_state::LoadState,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsViewMode {
    #[default]
    Selectable,
    Synced,
    Plain,
}

/// One lyrics view: the persisted provider, display mode and selected custom
/// entry plus the runtime state behind them. Only those fields reach the
/// session file; the state is rebuilt empty on restore.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LyricsData {
    pub provider: LyricsProvider,
    pub mode: LyricsViewMode,
    /// Name of the custom entry shown instead of the provider's lyrics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_custom: Option<String>,
    #[serde(skip)]
    pub state: Box<LyricsState>,
}

impl PartialEq for LyricsData {
    fn eq(&self, other: &Self) -> bool {
        self.provider == other.provider && self.mode == other.mode
    }
}

impl Eq for LyricsData {}

#[derive(Debug, Clone, Copy)]
pub struct LyricsViewport {
    pub offset_y: f32,
    pub height: f32,
    pub content_h: f32,
}

#[derive(Debug, Clone)]
pub struct LyricsState {
    /// Provider-namespaced `slug:id` track key (see [`crate::domain::library::Track::cache_key`]).
    pub track_id: Option<String>,
    pub lyrics: LoadState<Arc<Lyrics>>,
    /// `displayed_lyrics().plain` split into rows. Refreshed in update code
    /// via [`Self::sync_plain_lines`], never in `view` (which runs every tick).
    pub plain_lines: Vec<String>,
    pub editor: iced::widget::text_editor::Content,
    pub scrolled_to: Option<usize>,
    pub viewport: Option<LyricsViewport>,
    /// True while `LyricsData::mode` was chosen from the displayed lyrics
    /// rather than picked by the user, so a reload may choose again.
    pub auto_mode: bool,
    pub editing: bool,
    pub edit_content: iced::widget::text_editor::Content,
    pub edit_name: String,
    pub editing_custom_name: Option<String>,
    pub selected_translation: Option<String>,
    pub loading_translation: Option<String>,
    pub custom_names: Vec<String>,
    pub picked_line: Option<usize>,
    pub note_editor: iced::widget::text_editor::Content,
    pub note_line: Option<usize>,
}

impl LyricsViewMode {
    pub fn for_lyrics(lyrics: &Lyrics) -> Self {
        if lyrics.has_timed() {
            Self::Synced
        } else {
            Self::Plain
        }
    }
}

impl Default for LyricsState {
    fn default() -> Self {
        Self {
            track_id: None,
            lyrics: LoadState::Loading,
            plain_lines: Vec::new(),
            editor: iced::widget::text_editor::Content::default(),
            scrolled_to: None,
            viewport: None,
            auto_mode: false,
            editing: false,
            edit_content: iced::widget::text_editor::Content::default(),
            edit_name: String::new(),
            editing_custom_name: None,
            selected_translation: None,
            loading_translation: None,
            custom_names: Vec::new(),
            picked_line: None,
            note_editor: iced::widget::text_editor::Content::default(),
            note_line: None,
        }
    }
}

impl LyricsState {
    /// Index of the translation standing in for `language` — the selected one,
    /// once it is loaded. An index (not a reference) because
    /// [`LyricsState::displayed_lyrics_mut`] has to re-borrow it mutably.
    fn displayed_translation_index(lyrics: &Lyrics, language: Option<&str>) -> Option<usize> {
        let language = language?;
        lyrics
            .translations
            .iter()
            .position(|t| t.language == language && t.is_loaded())
    }

    /// The lyrics currently on screen: the selected translation when it is
    /// loaded, otherwise the original. `None` while loading or failed.
    pub fn displayed_lyrics(&self) -> Option<&Lyrics> {
        let LoadState::Ready(lyrics) = &self.lyrics else {
            return None;
        };
        let lyrics = lyrics.as_ref();
        let Some(idx) =
            Self::displayed_translation_index(lyrics, self.selected_translation.as_deref())
        else {
            return Some(lyrics);
        };
        Some(&lyrics.translations[idx].lyrics)
    }

    pub fn displayed_lyrics_mut(&mut self) -> Option<&mut Lyrics> {
        let LoadState::Ready(lyrics) = &mut self.lyrics else {
            return None;
        };
        let lyrics = Arc::make_mut(lyrics);
        let Some(idx) =
            Self::displayed_translation_index(lyrics, self.selected_translation.as_deref())
        else {
            return Some(lyrics);
        };
        Some(&mut lyrics.translations[idx].lyrics)
    }

    pub fn reset_translation_state(&mut self) {
        self.selected_translation = None;
        self.loading_translation = None;
    }

    pub fn sync_plain_lines(&mut self) {
        if let Some(lyrics) = self.displayed_lyrics() {
            self.plain_lines = lyrics.plain.lines().map(str::to_string).collect();
        } else {
            self.plain_lines.clear();
        }
    }

    pub fn mode_available(&self, mode: LyricsViewMode) -> bool {
        self.displayed_lyrics()
            .is_some_and(|lyrics| Self::mode_available_for(lyrics, mode))
    }

    pub fn mode_available_for(lyrics: &Lyrics, mode: LyricsViewMode) -> bool {
        match mode {
            LyricsViewMode::Selectable => lyrics.has_timed() || !lyrics.plain.is_empty(),
            LyricsViewMode::Synced => lyrics.has_timed(),
            LyricsViewMode::Plain => !lyrics.plain.is_empty(),
        }
    }

    pub fn note_target(&self, mode: LyricsViewMode) -> Option<usize> {
        let lyrics = self.displayed_lyrics()?;
        let idx = match mode {
            LyricsViewMode::Synced => self.scrolled_to.or(self.picked_line),
            LyricsViewMode::Plain => self.picked_line,
            LyricsViewMode::Selectable => None,
        }?;
        lyrics.lines.get(idx).map(|_| idx)
    }

    pub fn reset_note_state(&mut self) {
        self.picked_line = None;
        self.note_editor = iced::widget::text_editor::Content::default();
        self.note_line = None;
    }
}
