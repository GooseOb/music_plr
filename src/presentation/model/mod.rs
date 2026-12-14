//! The application's state and value types.
//!
//! `MusicPlayer` (the single source of truth) lives in `state`; messages in
//! `message`. Update handlers live in the sibling `update` module and the pure
//! view in `ui`. This index re-exports the types so callers keep using
//! `crate::presentation::model::*`.

pub mod command;
pub mod custom_provider;
pub mod date;
pub mod dependency_dialog;
pub mod dialog;
pub mod edit_track;
pub mod home;
pub mod import;
pub mod interaction;
pub mod lyrics_state;
pub mod message;
pub mod palette;
pub mod pane;
pub mod session;
pub mod set_field;
pub mod shortcut;
pub mod state;
pub mod stats;
pub mod translate_dialog;
pub mod view_data;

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
pub use lyrics_state::{LyricsData, LyricsState, LyricsViewMode, LyricsViewport};
pub use message::{BackendResult, EditTrackField, Message, ServerPlaylistChange};
pub use palette::{Palette, PaletteMode, PendingAdd};
pub use pane::{Pane, SplitDir, SplitNode};
pub use session::SessionState;
pub use shortcut::Shortcut;
pub use state::{
    MusicPlayer, PendingCache, PendingPlaylistWrite, PendingServerRename, ServerPlaylistUndo, Toast,
};
pub use stats::{StatsAction, StatsSnapshot};
pub use translate_dialog::{TranslateDialog, TranslationRequest};
pub use view_data::{RadioData, StatsData, ViewData, ViewKind};
