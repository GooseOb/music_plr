//! The playback queue and the recently-played history.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum QueueTab {
    #[default]
    Queue,
    RecentlyPlayed,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlayQueue {
    pub tracks: Vec<Track>,
    pub recently_played: VecDeque<Track>,
    pub queue_tab: QueueTab,
}

impl PlayQueue {
    pub const fn new() -> Self {
        Self {
            tracks: Vec::new(),
            recently_played: VecDeque::new(),
            queue_tab: QueueTab::Queue,
        }
    }

    pub fn current(&self) -> Option<&Track> {
        self.tracks.first()
    }

    /// Pop the current (first) track off the front of the queue after it has
    /// finished playing, making the next track the new current.
    pub fn advance(&mut self) -> bool {
        if self.tracks.is_empty() {
            false
        } else {
            self.tracks.remove(0);
            true
        }
    }

    /// Shuffle the tracks after the current one, leaving the current track at
    /// the front so shuffling the queue never interrupts playback. `seed`
    /// keeps the result reproducible for tests.
    pub fn shuffle_upcoming(&mut self, seed: u64) {
        if let Some(upcoming) = self.tracks.get_mut(1..) {
            crate::util::shuffle(upcoming, seed);
        }
    }

    /// Record a track as just-played and push it onto `recently_played`.
    /// Deduplicates by dedup key, keeping most-recent-first. Trims to `max_len`.
    pub fn record_played(&mut self, track: &Track, max_len: usize) {
        let key = track.dedup_key();
        self.recently_played.retain(|t| t.dedup_key() != key);
        self.recently_played.push_front(track.clone());
        while self.recently_played.len() > max_len {
            self.recently_played.pop_back();
        }
    }

    pub fn previous_pos_filtered(&self, filter: impl Fn(&Track) -> bool) -> Option<usize> {
        self.recently_played.iter().position(filter)
    }

    /// Restore the track at `pos` in `recently_played` to the front of the
    /// queue (becomes the new current track), dropping everything before it.
    /// `pos` comes from [`Self::previous_pos_filtered`] and must be in bounds.
    pub fn restore_previous(&mut self, pos: usize) {
        debug_assert!(pos < self.recently_played.len());
        if let Some(track) = self.recently_played.drain(..=pos).next_back() {
            self.tracks.insert(0, track);
        }
    }

    pub fn remove_recent_at(&mut self, indices: &[usize]) -> usize {
        if indices.is_empty() {
            return 0;
        }
        let mut targets = crate::util::sorted_targets(indices);
        let original = self.recently_played.len();
        let mut i = 0usize;
        self.recently_played.retain(|_| {
            let drop_it = matches!(targets.peek(), Some(&r) if r == i);
            if drop_it {
                targets.next();
            }
            i += 1;
            !drop_it
        });
        original - self.recently_played.len()
    }

    pub fn set_queue(&mut self, tracks: Vec<Track>, max_len: usize) {
        let old = self.current().cloned();
        let new_key = tracks.first().map(Track::cache_key);
        if let (Some(old), Some(new_key)) = (old, new_key) {
            if old.cache_key() != new_key {
                self.record_played(&old, max_len);
            }
        }
        self.tracks = tracks;
    }
}
