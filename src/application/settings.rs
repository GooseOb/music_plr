//! Persisted settings values owned by the application layer.

use serde::{Deserialize, Serialize};

/// Default endpoint for AI lyrics translation (a local OpenAI-compatible server).
pub const DEFAULT_BASE_URL: &str = "http://localhost:11434/v1";
/// Default model for AI lyrics translation.
pub const DEFAULT_MODEL: &str = "llama3.1";
/// Default instruction sent with a translation request.
pub const DEFAULT_PROMPT: &str = "Translate the song lyrics below into the target language for a language learner. Keep every [mm:ss.xx] timestamp exactly as-is at the start of its line if present, keep one lyric per line in the original order, and translate only the lyric text. After any line whose vocabulary, grammar, or cultural reference a learner may find non-obvious, add a `# note` line with a brief explanation in the target language - only where genuinely helpful, not on every line. Output only the translated lyrics with timestamps and `# note` lines, no preamble or commentary.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeKind {
    #[default]
    Dark,
    Light,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 2] = [ThemeKind::Dark, ThemeKind::Light];

    pub fn token(self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.token() == value)
    }
}
