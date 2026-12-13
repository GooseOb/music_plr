//! Cross-cutting platform and helper modules.
//!
//! Re-exported at the crate root in `main.rs`, so call sites keep their
//! `crate::infrastructure::support::deps` / `crate::infrastructure::support::net` / … paths.

pub mod deps;
pub mod external;
pub mod load_state;
pub mod media_controls;
pub mod net;
