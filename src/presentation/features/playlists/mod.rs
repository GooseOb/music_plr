use crate::infrastructure::data::server_playlists::ServerPlaylistId;

/// Which list a reorder applies to: a local playlist's stored tracks, or the
/// tracks of a playlist that lives on a server.
pub(super) enum ReorderTarget {
    Local(usize),
    Server(ServerPlaylistId),
}

mod crud;
mod import;
mod selection;
pub(crate) mod view;

#[cfg(test)]
mod tests;
