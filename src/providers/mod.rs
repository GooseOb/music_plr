//! Pluggable music search/stream/download providers.
//!
//! Every source of music (`YouTube`, `SoundCloud`, `MusicBrainz`, …)
//! is described by a [`ProviderId`] plus a small set of capability flags and
//! per-provider operations. Tracks keep a `crate::types::ProviderMap`-scoped
//! set of provider-specific identifiers, so a single logical track can be
//! played/downloaded from any provider that carries it.
//!
//! The shared types and the dispatch entry points live in this module; the
//! per-provider backends (`musicbrainz`, `soundcloud`, `youtube`)
//! implement the provider-specific search/resolve/download logic and return
//! [`crate::types::Track`]s carrying that provider's id.

mod artist_page;
mod backends;
mod dispatch;
mod error;
pub(crate) mod home;
mod process;
mod registry;
mod types;
pub(crate) mod ytdlp;

pub use artist_page::{
    ArtistAlbumCard, ArtistDataKind, ArtistHeader, ArtistPage, ArtistPageState, ArtistSection,
    ArtistSectionKind, RelatedArtistCard, SectionContent,
};
use backends::{
    audius, bandcamp, jellyfin, lastfm, musicbrainz, s3, soundcloud, subsonic, youtube,
};
pub(crate) use dispatch::playlist_track_ids;
pub use dispatch::{
    add_to_playlist, browse, create_playlist, delete_playlist, download, forget_server_playlists,
    insert_into_playlist, invalidate_server_playlist, list_playlists, radio_artist, radio_song,
    remove_from_playlist, rename_playlist, reorder_playlist, resolve_artist_id, resolve_id, search,
    search_more, snapshot_playlist_tracks, spawn_artist_kinds_fetch, test_custom_provider,
    ArtistKindResult,
};
pub use error::{ErrorKind, ProviderError};
pub use home::{
    fetch_home, home_providers, sort_sections, HomeSection, HomeSectionData, HomeSectionKey,
    HomeSectionKind,
};
pub(crate) use process::{
    block_on, download_file_path, download_to_file, run_command_with_stdin_and_timeout,
    run_command_with_timeout, shared_runtime,
};
pub use registry::{refresh_provider_lists, set_disabled_providers};
pub use types::{
    AlbumMeta, CardData, ClientEvent, PlaylistWrite, ProviderCaps, ProviderId, ProviderMap,
    ProviderTrack, SearchScope, SearchTab, ServerPlaylist,
};

use crate::data::custom_providers::CustomProviderKind;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::library::LibraryKind;

    #[test]
    fn album_pages_resolve_only_where_the_id_is_a_public_address() {
        // The browse id a YouTube track carries is the same one its album
        // cards carry, so both resolve to one address.
        assert_eq!(
            ProviderId::YouTube.album_page_url("MPREb_abc"),
            Some("https://music.youtube.com/browse/MPREb_abc".into())
        );
        // MusicBrainz tracks carry the release group, not the release.
        assert_eq!(
            ProviderId::MusicBrainz.album_page_url("rg-1"),
            Some("https://musicbrainz.org/release-group/rg-1".into())
        );
        for p in [
            ProviderId::SoundCloud,
            ProviderId::Bandcamp,
            ProviderId::LastFm,
            ProviderId::Local,
        ] {
            assert_eq!(p.album_page_url("12345"), None, "{p:?}");
        }
        assert_eq!(ProviderId::YouTube.album_page_url(""), None);
    }

    #[test]
    fn artist_pages_resolve_only_where_the_id_is_a_public_address() {
        assert_eq!(
            ProviderId::YouTube.artist_page_url("UCabc"),
            Some("https://music.youtube.com/channel/UCabc".into())
        );
        assert_eq!(
            ProviderId::MusicBrainz.artist_page_url("mbid-1"),
            Some("https://musicbrainz.org/artist/mbid-1".into())
        );
        // Last.fm identifies artists by name, so the id needs encoding.
        assert_eq!(
            ProviderId::LastFm.artist_page_url("Sigur Rós"),
            Some("https://www.last.fm/music/Sigur+R%C3%B3s".into())
        );
        // Numeric user/band ids address nothing on the web.
        assert_eq!(ProviderId::SoundCloud.artist_page_url("12345"), None);
        assert_eq!(ProviderId::Bandcamp.artist_page_url("12345"), None);
        assert_eq!(ProviderId::Local.artist_page_url("12345"), None);
        assert_eq!(ProviderId::YouTube.artist_page_url(""), None);
    }

    fn card(id: &str) -> CardData {
        CardData::new(LibraryKind::Artist, ProviderId::YouTube, id, id, "", "", "")
    }

    #[test]
    fn a_card_page_only_extends_its_own_tab() {
        let mut tab = SearchTab::Artists(vec![card("a")]);
        tab.append_cards(SearchTab::Artists(vec![card("b")]));
        assert_eq!(tab.card_count(), Some(2));

        // A page of another kind cannot land in this list.
        tab.append_cards(SearchTab::Albums(vec![card("c")]));
        tab.append_cards(SearchTab::Songs);
        assert_eq!(tab.card_count(), Some(2));
        assert!(matches!(tab, SearchTab::Artists(_)));
    }

    #[test]
    fn card_pagination_is_limited_to_backends_that_can_offset_it() {
        for p in [
            ProviderId::SoundCloud,
            ProviderId::MusicBrainz,
            ProviderId::LastFm,
            ProviderId::Custom(CustomProviderKind::Subsonic, 1),
            ProviderId::Custom(CustomProviderKind::Jellyfin, 1),
        ] {
            assert!(p.pages_cards(), "{p:?}");
        }
        for p in [ProviderId::YouTube, ProviderId::Bandcamp, ProviderId::Local] {
            assert!(!p.pages_cards(), "{p:?}");
        }

        // YouTube's card tabs come from a one-shot InnerTube search, so asking
        // for another page answers empty (which terminates the paging) without
        // reaching yt-dlp.
        let (tracks, tab) =
            search_more(ProviderId::YouTube, "night drive", SearchScope::Artists, 10).unwrap();
        assert!(tracks.is_empty());
        assert_eq!(tab.card_count(), Some(0));
        assert_eq!(SearchScope::from(&tab), SearchScope::Artists);
    }
}
