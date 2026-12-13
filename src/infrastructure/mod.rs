//! Infrastructure: adapters for providers, audio, persistence and the OS.
//!
//! Implements application ports. See `docs/ai/layers.md` for the layer rules.

pub(crate) mod audio;
pub(crate) mod data;
pub(crate) mod lyrics;
pub(crate) mod providers;
pub(crate) mod support;
pub(crate) mod translate;
