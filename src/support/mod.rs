//! Cross-cutting platform and helper modules.
//!
//! Re-exported at the crate root in `main.rs`, so call sites keep their
//! `crate::deps` / `crate::net` / … paths.

pub mod deps;
pub mod icons;
pub mod load_state;
pub mod media_controls;
pub mod net;
