//! Feature slices: one module per feature, owning its update handlers, views
//! and tests.
//!
//! Shared vocabulary - `Message`, `MusicPlayer`, `BackendResult`, `Task` and
//! the model types they carry - is re-exported by [`super::update`], which
//! keeps the dispatch core (`dispatch`, `results`, `subscriptions`, `tick`).

pub(crate) mod artist;
pub(crate) mod context_menu;
pub(crate) mod dependencies;
pub(crate) mod drag;
pub(crate) mod edit_track;
pub(crate) mod home;
pub(crate) mod input;
pub(crate) mod lyrics;
pub(crate) mod media;
pub(crate) mod navigation;
pub(crate) mod operation;
pub(crate) mod palette;
pub(crate) mod playback;
pub(crate) mod playlists;
pub(crate) mod primary_selection;
pub(crate) mod search;
pub(crate) mod selection;
pub(crate) mod server_playlists;
pub(crate) mod session;
pub(crate) mod settings;
pub(crate) mod stats;
pub(crate) mod thumbnails;
pub(crate) mod translate;
pub(crate) mod updates;
