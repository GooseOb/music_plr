#![allow(
    clippy::arc_with_non_send_sync,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::must_use_candidate,
    clippy::missing_panics_doc
)]

//! Library root. `main.rs` only sets up logging and hands off to iced; keeping
//! the application in a library target lets integration tests import it.

/// Display name of the application (window title, settings header, media-control
/// identity). The short lowercase identifier used for internal identifiers
/// (package name, D-Bus service name, config/data/cache directories, iced
/// theme name) is `"goosemusic"`.
pub const APP_NAME: &str = "GooseOb's Music Player";

mod application;
mod domain;
mod infrastructure;
mod presentation;
mod util;

pub use domain::{catalog::ProviderId, library::Track, playback::PlayQueue};
pub use infrastructure::data::data_path;
pub use presentation::{
    model::{BackendResult, Message, MusicPlayer},
    theme::TEXT_SIZE_MD,
};
