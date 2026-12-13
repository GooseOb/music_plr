//! Module index for the application core.
//!
//! `MusicPlayer` (the single source of truth) and the value types live in
//! `model`; its `update` dispatcher and per-domain handlers live in `update`;
//! the pure `view` lives in `ui`. This file only declares the submodules and
//! re-exports the model so callers keep using `crate::app::*`.

mod model;
mod ui;
mod update;

pub use model::*;
