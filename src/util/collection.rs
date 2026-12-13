//! Index-based list edits shared by the queue, playlists and downloads.

pub fn sorted_targets(indices: &[usize]) -> std::iter::Peekable<std::vec::IntoIter<usize>> {
    let mut sorted: Vec<usize> = indices.to_vec();
    sorted.sort_unstable();
    sorted.into_iter().peekable()
}

/// Remove the items at `indices` (in any order) from `list`, writing back to the
/// same collection only once. Indices that are out of bounds are silently
/// skipped. Returns the number of items actually removed.
///
/// This is the single canonical "remove by index" routine used by the queue,
/// playlists, and downloads views, so reordering edge-cases are tested in one
/// place.
pub fn remove_at<T>(list: &mut Vec<T>, indices: &[usize]) -> usize {
    if indices.is_empty() {
        return 0;
    }
    let mut targets = sorted_targets(indices);
    let original = list.len();
    let mut i = 0usize;
    list.retain(|_| {
        let drop_it = matches!(targets.peek(), Some(&r) if r == i);
        if drop_it {
            targets.next();
        }
        i += 1;
        !drop_it
    });
    original - list.len()
}

/// Shuffle `items` in place (Fisher–Yates) with a deterministic generator
/// seeded by `seed`. The queue's shuffle button uses it so playback order
/// needs no `rand` dependency; tests pass a fixed seed.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut rng = SplitMix64(seed);
    for i in (1..items.len()).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

/// Seed material for [`shuffle`]: the wall clock in nanoseconds, so each
/// click draws a fresh order.
pub fn random_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64)
}

/// `SplitMix64`: a tiny well-distributed generator, enough for shuffle order.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Move the items at `indices` to `drop_idx`, returning the resolved
/// insertion point and the number of moved items. `indices` must be sorted
/// ascending (removal runs it in reverse; release builds don't check).
/// [`reorder_tracks`] builds on this and additionally remaps a selection;
/// callers that only move (e.g. sidebar rows) use this directly.
pub fn move_items<T: Clone>(
    items: &mut Vec<T>,
    drop_idx: usize,
    indices: &[usize],
) -> (usize, usize) {
    debug_assert!(
        indices.windows(2).all(|w| w[0] <= w[1]),
        "move_items expects sorted indices"
    );
    let extracted: Vec<T> = indices
        .iter()
        .filter_map(|&i| items.get(i).cloned())
        .collect();
    let mut targets = indices.iter().peekable();
    let mut i = 0usize;
    let mut removed_before = 0;
    items.retain(|_| {
        let drop_it = matches!(targets.peek(), Some(&&r) if r == i);
        if drop_it {
            targets.next();
            removed_before += usize::from(i < drop_idx);
        }
        i += 1;
        !drop_it
    });
    let adjusted_drop = (drop_idx - removed_before).min(items.len());
    let moved = extracted.len();
    items.splice(adjusted_drop..adjusted_drop, extracted);
    (adjusted_drop, moved)
}

/// Reorder `tracks` by moving the items at `indices` to `drop_idx`.
///
/// `selection` is the current set of selected indices in the list. It is
/// remapped in place so that the returned vector contains the **new**
/// positions of all originally-selected tracks — both the moved ones and
/// those that merely shifted due to the removal/insertion. This ensures
/// `selected_indices` stays correct regardless of whether the dragged tracks
/// were part of the selection. The mapping is 1:1, so the input buffer is
/// reused exactly (no reallocation); pass it via `mem::take` to recycle the
/// live selection's allocation too.
pub fn reorder_tracks<T: Clone>(
    tracks: &mut Vec<T>,
    drop_idx: usize,
    indices: &[usize],
    selection: Vec<usize>,
) -> Vec<usize> {
    let (adjusted_drop, new_count) = move_items(tracks, drop_idx, indices);

    let mut remapped = selection;
    for sel_idx in &mut remapped {
        let prev = *sel_idx;
        *sel_idx = if let Some(pos) = indices.iter().position(|&i| i == prev) {
            adjusted_drop + pos
        } else {
            let removed_before_sel = indices.iter().filter(|&&i| i < prev).count();
            let after_removal = prev - removed_before_sel;
            let insert_shift = if after_removal >= adjusted_drop {
                new_count
            } else {
                0
            };
            after_removal + insert_shift
        };
    }
    remapped.sort_unstable();
    remapped
}

/// Drop the removed `indices` from a sorted `selection` and shift the rest
/// down, so a selection survives a batch removal from a list the caller edits
/// in place (server playlists, which are not store-backed).
pub fn remap_removed_indices(selection: &mut Vec<usize>, indices: &[usize]) {
    selection.retain(|index| indices.binary_search(index).is_err());
    for index in selection.iter_mut() {
        *index -= indices.iter().filter(|&&removed| removed < *index).count();
    }
}

/// The exact inverse of [`remap_removed_indices`]: shift a selection back down
/// after `indices` (ascending, the positions they held before) are put back.
pub fn remap_reinserted_indices(selection: &mut [usize], indices: &[usize]) {
    for index in selection.iter_mut() {
        for &back in indices {
            if back <= *index {
                *index += 1;
            }
        }
    }
}
