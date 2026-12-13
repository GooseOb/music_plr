//! Pure domain model: entities, value objects, aggregates and domain services.
//!
//! This layer depends only on `std`, `serde` and other domain modules. See
//! `docs/ai/layers.md` for the layer rules.

pub mod catalog;
pub mod library;
pub mod listening;
pub mod playback;
pub mod playlists;
