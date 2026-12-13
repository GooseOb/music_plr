//! Shared domain types: tracks and the play queue.

mod queue;
mod track;

#[cfg(test)]
mod tests;

pub use queue::{PlayQueue, QueueTab};
pub use track::{Track, TrackAlbum};

pub use crate::providers::ProviderTrack;
