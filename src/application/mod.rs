//! Application layer: shared use-case vocabulary, settings values and the
//! ports that infrastructure implements.
//!
//! Depends only on the domain. The iced update loop lives in `presentation`.
//! See `docs/ai/layers.md` for the layer rules.

pub(crate) mod language;
pub(crate) mod limits;
pub(crate) mod ports;
pub(crate) mod settings;
