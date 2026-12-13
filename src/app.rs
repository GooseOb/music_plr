//! Module index for the application core.
//!
//! `MusicPlayer` (the single source of truth) lives in `state`; its `update`
//! dispatcher and per-domain handlers live in `update`; the pure `view` lives
//! in `ui`. This file only declares the submodules and re-exports the public
//! types so callers can keep using `crate::app::*`.

pub mod command;
mod custom_provider;
mod date;
mod dependency_dialog;
mod dialog;
mod edit_track;
mod home;
mod import;
mod interaction;
mod lyrics_state;
mod message;
pub mod palette;
pub mod pane;
pub mod set_field;
mod shortcut;
mod state;
pub mod stats;
mod translate_dialog;
mod ui;
mod update;
mod view_data;

pub use custom_provider::{CustomProviderField, CustomProviderForm};
pub use date::{
    CustomDateRange, DateInputAction, DatePattern, DatePickerOpen, DatePickerView, DateRange,
    DateSide,
};
pub use dependency_dialog::DependencyDialog;
pub use dialog::{Dialog, ServerPlaylistDeleteDialog, ServerPlaylistNameDialog};
pub use edit_track::{EditManualSearch, EditTrackState};
pub use home::HomeTrackSource;
pub use import::{CsvPreset, ImportCsvField, ImportMethod, ImportPlaylistDialog};
pub use interaction::{CardMenuState, ContextMenuState, TrackListSearch};
pub use lyrics_state::{LyricsState, LyricsViewMode, LyricsViewport};
pub use message::{BackendResult, EditTrackField, Message, ServerPlaylistChange};
pub use palette::{Palette, PaletteMode, PendingAdd};
pub use pane::{Pane, SplitDir, SplitNode};
pub use shortcut::Shortcut;
pub use state::{
    MusicPlayer, PendingCache, PendingPlaylistWrite, PendingServerRename, ServerPlaylistUndo, Toast,
};
pub use stats::{StatsAction, StatsSnapshot};
pub use translate_dialog::{TranslateDialog, TranslationRequest};
pub use view_data::{RadioData, StatsData, ViewData, ViewKind};
