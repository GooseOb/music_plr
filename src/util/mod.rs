//! Small helpers shared across the app.

mod audio;
mod collection;
mod fuzzy;
mod text;

#[cfg(test)]
mod tests;

pub use audio::try_probe_duration;
pub use collection::{
    move_items, random_seed, remap_reinserted_indices, remap_removed_indices, remove_at,
    reorder_tracks, shuffle, sorted_targets,
};
pub use fuzzy::FuzzyQuery;
pub use text::{
    deserialize_string_list, file_segment, format_bytes, format_count, format_duration,
    open_external, split_artist_names, urlencode, version_gt, version_key,
};
