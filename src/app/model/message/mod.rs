//! Messages produced by the UI and results produced by background work.

mod backend;
mod ui;

pub use backend::{BackendResult, ServerPlaylistChange};
pub use ui::{EditTrackField, Message};
