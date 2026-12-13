#![allow(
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

mod app;
mod audio;
mod data;
mod i18n;
mod lyrics;
mod providers;
mod support;
mod theme;
mod translate;
mod types;
mod util;

pub use app::{BackendResult, Message, MusicPlayer};
pub use data::data_path;
pub use providers::ProviderId;
use support::{deps, icons, load_state, media_controls, net};
pub use theme::TEXT_SIZE_MD;
pub use types::{PlayQueue, Track};
