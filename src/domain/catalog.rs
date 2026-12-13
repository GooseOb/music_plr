//! Catalog context: provider-neutral value objects.
//!
//! These types carry no process state. Provider discovery, availability and
//! user configuration are runtime facts owned by `infrastructure::providers`,
//! which layers them over these static definitions.

use std::{borrow::Cow, fmt};

use serde::{Deserialize, Deserializer, Serialize};

use super::library::{Card, LegacyCardFields, LibraryItem, LibraryKind};
use crate::util::urlencode;

/// Album metadata shown alongside a track (type + release year).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackAlbum {
    pub name: String,
    pub id: String,
}

/// Capability flags for a provider identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ProviderCaps {
    pub search: bool,
    pub stream: bool,
    pub download: bool,
    pub radio: bool,
    pub server_playlists: bool,
    pub home: bool,
    pub artist_header: bool,
}

impl ProviderCaps {
    pub const NONE: ProviderCaps = ProviderCaps {
        search: false,
        stream: false,
        download: false,
        radio: false,
        server_playlists: false,
        home: false,
        artist_header: false,
    };
}

/// A search scope: which kind of result a provider returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SearchScope {
    #[default]
    Songs,
    Videos,
    Artists,
    Albums,
    Playlists,
}

impl SearchScope {
    pub fn all() -> &'static [SearchScope] {
        &[
            SearchScope::Songs,
            SearchScope::Videos,
            SearchScope::Artists,
            SearchScope::Albums,
            SearchScope::Playlists,
        ]
    }
}

/// Album metadata returned by a provider's browse path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlbumMeta {
    pub badge: String,
    pub date: String,
    pub thumbnail: String,
}

/// One playlist that lives on a user-configured server, as the server's own
/// playlist list reports it. The contents are fetched separately, so this stays
/// a small, cacheable index entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerPlaylist {
    pub id: String,
    pub name: String,
    pub track_count: usize,
    pub thumbnail: String,
}

/// Outcome of writing tracks into a server playlist. `skipped` counts the
/// tracks that carry no id on that server (they stay untouched), so the UI can
/// report honestly instead of pretending everything landed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlaylistWrite {
    pub added: usize,
    pub skipped: usize,
}

/// Per-provider identifier/url for a track. A single logical track may carry
/// several of these (one per provider that has resolved it). Provider-specific
/// display metadata lives here so each provider's view of a track is
/// self-contained.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderTrack {
    pub id: String,
    /// For remote providers, the streamable/playable URL. For the `Local`
    /// provider this is the on-disk path of the imported/downloaded audio
    /// file (a local file has no remote URL).
    pub url: String,
    /// Provider artist ids, index-aligned with the artists they identify. An
    /// empty entry is an artist this provider cannot identify.
    #[serde(
        default,
        alias = "artist_id",
        deserialize_with = "crate::util::deserialize_string_list"
    )]
    pub artist_ids: Vec<String>,
    pub duration: u32,
    pub thumbnail: String,
    pub album: Option<TrackAlbum>,
    #[serde(default)]
    pub play_count: u64,
    #[serde(default)]
    pub genres: Vec<String>,
}

/// The backend kind of a user-configured provider.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum CustomProviderKind {
    #[default]
    Subsonic,
    Jellyfin,
    S3,
}

impl CustomProviderKind {
    pub const ALL: &'static [Self] = &[Self::Subsonic, Self::Jellyfin, Self::S3];

    /// Untranslated backend name; the API type is a brand, like provider names.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Subsonic => "Subsonic",
            Self::Jellyfin => "Jellyfin",
            Self::S3 => "S3",
        }
    }

    /// Lowercase key used in provider slugs, cache keys and saved files.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Subsonic => "subsonic",
            Self::Jellyfin => "jellyfin",
            Self::S3 => "s3",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.slug() == slug)
    }

    /// What a configured provider of this backend offers. S3 stores playlists
    /// only; Subsonic and Jellyfin support every capability.
    pub fn capabilities(self) -> ProviderCaps {
        match self {
            Self::S3 => ProviderCaps {
                server_playlists: true,
                ..ProviderCaps::NONE
            },
            Self::Subsonic | Self::Jellyfin => ProviderCaps {
                search: true,
                stream: true,
                download: true,
                radio: true,
                server_playlists: true,
                home: true,
                artist_header: true,
            },
        }
    }
}

impl fmt::Display for CustomProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Identifies a music provider. Stored on tracks and in configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ProviderId {
    #[default]
    YouTube,
    SoundCloud,
    MusicBrainz,
    Bandcamp,
    Audius,
    LastFm,
    Local,
    /// A user-configured provider; the kind names its backend and the id
    /// indexes the configured servers.
    Custom(CustomProviderKind, u64),
}

impl Serialize for ProviderId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.serde_key())
    }
}

impl<'de> Deserialize<'de> for ProviderId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        Self::from_slug(&key)
            .or_else(|| Self::from_legacy_key(&key))
            .ok_or_else(|| serde::de::Error::custom(format!("unknown provider \"{key}\"")))
    }
}

impl ProviderId {
    /// Directory name for cached files and the prefix of persisted keys.
    pub fn slug(self) -> Cow<'static, str> {
        match self {
            ProviderId::YouTube => Cow::Borrowed("youtube"),
            ProviderId::SoundCloud => Cow::Borrowed("soundcloud"),
            ProviderId::MusicBrainz => Cow::Borrowed("musicbrainz"),
            ProviderId::Bandcamp => Cow::Borrowed("bandcamp"),
            ProviderId::Audius => Cow::Borrowed("audius"),
            ProviderId::LastFm => Cow::Borrowed("lastfm"),
            ProviderId::Local => Cow::Borrowed("local"),
            ProviderId::Custom(kind, id) => Cow::Owned(format!("{}-{id}", kind.slug())),
        }
    }

    fn serde_key(self) -> Cow<'static, str> {
        match self {
            ProviderId::LastFm => Cow::Borrowed("LastFm"),
            ProviderId::Custom(_, _) => self.slug(),
            other => other.name(),
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "youtube" => Some(ProviderId::YouTube),
            "soundcloud" => Some(ProviderId::SoundCloud),
            "musicbrainz" => Some(ProviderId::MusicBrainz),
            "bandcamp" => Some(ProviderId::Bandcamp),
            "audius" => Some(ProviderId::Audius),
            "lastfm" => Some(ProviderId::LastFm),
            "local" => Some(ProviderId::Local),
            _ => {
                let (kind, id) = slug.rsplit_once('-')?;
                Some(ProviderId::Custom(
                    CustomProviderKind::from_slug(kind)?,
                    id.parse().ok()?,
                ))
            }
        }
    }

    /// Provider-namespaced cache key (`slug:id`), so ids from different
    /// providers cannot collide.
    pub fn cache_key(self, id: &str) -> String {
        format!("{}:{id}", self.slug())
    }

    /// Inverse of the pre-slug `Debug`-prefixed key segment, used only by
    /// one-time migrations of persisted keys.
    pub fn from_legacy_key(prefix: &str) -> Option<Self> {
        match prefix {
            "YouTube" => Some(ProviderId::YouTube),
            "SoundCloud" => Some(ProviderId::SoundCloud),
            "MusicBrainz" => Some(ProviderId::MusicBrainz),
            "Bandcamp" => Some(ProviderId::Bandcamp),
            "Audius" => Some(ProviderId::Audius),
            "LastFm" => Some(ProviderId::LastFm),
            "Local" => Some(ProviderId::Local),
            _ => None,
        }
    }

    /// Untranslated brand name. Display text comes from the locale strings;
    /// a custom server's configured name is a runtime fact and is resolved by
    /// the provider registry.
    pub fn name(self) -> Cow<'static, str> {
        match self {
            ProviderId::YouTube => Cow::Borrowed("YouTube"),
            ProviderId::SoundCloud => Cow::Borrowed("SoundCloud"),
            ProviderId::MusicBrainz => Cow::Borrowed("MusicBrainz"),
            ProviderId::Bandcamp => Cow::Borrowed("Bandcamp"),
            ProviderId::Audius => Cow::Borrowed("Audius"),
            ProviderId::LastFm => Cow::Borrowed("Last.fm"),
            ProviderId::Local => Cow::Borrowed("Local"),
            ProviderId::Custom(kind, _) => Cow::Borrowed(kind.label()),
        }
    }

    pub fn builtin_all() -> &'static [ProviderId] {
        &[
            ProviderId::YouTube,
            ProviderId::SoundCloud,
            ProviderId::MusicBrainz,
            ProviderId::Bandcamp,
            ProviderId::Audius,
            ProviderId::LastFm,
            ProviderId::Local,
        ]
    }

    /// Capabilities as defined by the provider itself. Whether a tool or a
    /// custom server is actually available is a runtime fact applied by the
    /// provider registry.
    pub fn base_capabilities(self) -> ProviderCaps {
        match self {
            ProviderId::YouTube => ProviderCaps {
                search: true,
                stream: true,
                download: true,
                radio: true,
                server_playlists: false,
                home: true,
                artist_header: true,
            },
            ProviderId::SoundCloud | ProviderId::Bandcamp | ProviderId::Audius => ProviderCaps {
                search: true,
                stream: true,
                download: true,
                radio: false,
                server_playlists: false,
                home: true,
                artist_header: true,
            },
            ProviderId::MusicBrainz => ProviderCaps {
                search: true,
                stream: false,
                download: false,
                radio: false,
                server_playlists: false,
                home: false,
                artist_header: false,
            },
            ProviderId::LastFm => ProviderCaps {
                search: true,
                stream: false,
                download: false,
                radio: true,
                server_playlists: false,
                home: true,
                artist_header: true,
            },
            ProviderId::Local => ProviderCaps::NONE,
            ProviderId::Custom(kind, _) => kind.capabilities(),
        }
    }

    pub fn supported_scopes(self) -> &'static [SearchScope] {
        match self {
            ProviderId::YouTube => SearchScope::all(),
            ProviderId::Custom(CustomProviderKind::S3, _) => &[],
            ProviderId::SoundCloud | ProviderId::Audius | ProviderId::Custom(_, _) => &[
                SearchScope::Songs,
                SearchScope::Artists,
                SearchScope::Albums,
                SearchScope::Playlists,
            ],
            ProviderId::MusicBrainz | ProviderId::Bandcamp | ProviderId::LastFm => &[
                SearchScope::Songs,
                SearchScope::Artists,
                SearchScope::Albums,
            ],
            ProviderId::Local => &[SearchScope::Songs],
        }
    }

    pub fn track_scopes(self) -> Vec<SearchScope> {
        [SearchScope::Songs, SearchScope::Videos]
            .into_iter()
            .filter(|scope| self.supported_scopes().contains(scope))
            .collect()
    }

    pub fn pages_cards(self) -> bool {
        matches!(
            self,
            ProviderId::SoundCloud
                | ProviderId::Audius
                | ProviderId::MusicBrainz
                | ProviderId::LastFm
                | ProviderId::Custom(_, _)
        )
    }

    pub fn uses_ytdlp(self) -> bool {
        matches!(self, ProviderId::YouTube | ProviderId::SoundCloud)
    }

    pub fn is_custom(self) -> bool {
        matches!(self, ProviderId::Custom(_, _))
    }

    pub fn playlists_store_snapshots(self) -> bool {
        matches!(self, ProviderId::Custom(CustomProviderKind::S3, _))
    }

    pub fn artist_page_url(self, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        match self {
            ProviderId::YouTube => Some(format!("https://music.youtube.com/channel/{id}")),
            ProviderId::MusicBrainz => Some(format!("https://musicbrainz.org/artist/{id}")),
            ProviderId::LastFm => Some(format!("https://www.last.fm/music/{}", urlencode(id))),
            ProviderId::SoundCloud
            | ProviderId::Bandcamp
            | ProviderId::Audius
            | ProviderId::Local
            | ProviderId::Custom(_, _) => None,
        }
    }

    pub fn album_page_url(self, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        match self {
            ProviderId::YouTube => Some(format!("https://music.youtube.com/browse/{id}")),
            ProviderId::MusicBrainz => Some(format!("https://musicbrainz.org/release-group/{id}")),
            ProviderId::SoundCloud
            | ProviderId::Bandcamp
            | ProviderId::Audius
            | ProviderId::LastFm
            | ProviderId::Local
            | ProviderId::Custom(_, _) => None,
        }
    }

    pub fn track_page_url(self, pt: &ProviderTrack) -> Option<String> {
        match self {
            ProviderId::YouTube | ProviderId::SoundCloud | ProviderId::LastFm => {
                (!pt.url.is_empty()).then(|| pt.url.clone())
            }
            ProviderId::MusicBrainz => {
                (!pt.id.is_empty()).then(|| format!("https://musicbrainz.org/track/{}", pt.id))
            }
            ProviderId::Bandcamp
            | ProviderId::Audius
            | ProviderId::Local
            | ProviderId::Custom(_, _) => None,
        }
    }
}

/// Map of provider id to that provider's identifier/url for a track.
pub type ProviderMap = std::collections::HashMap<ProviderId, ProviderTrack>;

/// One kind of home row. The (provider, kind) pair identifies a row across
/// refreshes and in the on-disk cache. Declaration order is row order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HomeSectionKind {
    QuickPicks,
    ForYou,
    NewReleases,
    Trending,
    TopArtists,
    RecentlyAdded,
    RecentlyPlayed,
    MostPlayed,
    Starred,
    Discover,
    Artists,
}

impl HomeSectionKind {
    /// Stable key for the on-disk cache and the provider fetch.
    pub fn key(self) -> &'static str {
        match self {
            HomeSectionKind::QuickPicks => "quick_picks",
            HomeSectionKind::NewReleases => "new_releases",
            HomeSectionKind::Trending => "trending",
            HomeSectionKind::TopArtists => "top_artists",
            HomeSectionKind::ForYou => "for_you",
            HomeSectionKind::RecentlyAdded => "recently_added",
            HomeSectionKind::RecentlyPlayed => "recently_played",
            HomeSectionKind::MostPlayed => "most_played",
            HomeSectionKind::Starred => "starred",
            HomeSectionKind::Discover => "discover",
            HomeSectionKind::Artists => "artists",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "quick_picks" => HomeSectionKind::QuickPicks,
            "new_releases" => HomeSectionKind::NewReleases,
            "trending" => HomeSectionKind::Trending,
            "top_artists" => HomeSectionKind::TopArtists,
            "for_you" => HomeSectionKind::ForYou,
            "recently_added" => HomeSectionKind::RecentlyAdded,
            "recently_played" => HomeSectionKind::RecentlyPlayed,
            "most_played" => HomeSectionKind::MostPlayed,
            "starred" => HomeSectionKind::Starred,
            "discover" => HomeSectionKind::Discover,
            "artists" => HomeSectionKind::Artists,
            _ => return None,
        })
    }
}

/// Identity of a home row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HomeSectionKey {
    pub provider: ProviderId,
    pub kind: HomeSectionKind,
}

impl Default for HomeSectionKey {
    fn default() -> Self {
        Self {
            provider: ProviderId::YouTube,
            kind: HomeSectionKind::QuickPicks,
        }
    }
}

impl HomeSectionKey {
    pub fn new(provider: ProviderId, kind: HomeSectionKind) -> Self {
        Self { provider, kind }
    }

    pub fn cache_key(self) -> String {
        format!("{}:{}", self.provider.slug(), self.kind.key())
    }

    pub fn from_cache_key(key: &str) -> Option<Self> {
        let (slug, kind) = key.split_once(':')?;
        Some(Self {
            provider: ProviderId::from_slug(slug)?,
            kind: HomeSectionKind::from_key(kind)?,
        })
    }
}

/// What a home row renders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HomeSectionData {
    Tracks(Vec<super::library::Track>),
    Cards(Vec<CardData>),
}

impl HomeSectionData {
    pub fn len(&self) -> usize {
        match self {
            HomeSectionData::Tracks(tracks) => tracks.len(),
            HomeSectionData::Cards(cards) => cards.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A fetched row, before it is merged into a pane's home state. `data` is
/// shared so the cache, the pane and the cache write never copy its rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeSection {
    /// Runtime identity; rebuilt from the map key after loading the cache.
    #[serde(skip)]
    pub key: HomeSectionKey,
    pub title: String,
    pub data: std::sync::Arc<HomeSectionData>,
    /// When the row was fetched; runtime rows carry 0.
    pub fetched_at: u64,
}

impl HomeSection {
    pub fn new(
        key: HomeSectionKey,
        title: String,
        data: impl Into<std::sync::Arc<HomeSectionData>>,
    ) -> Self {
        Self {
            key,
            title,
            data: data.into(),
            fetched_at: 0,
        }
    }
}

/// Provider-agnostic card result (artist/album/playlist drill-down). The
/// [`Card`] is the identity; `subtitle` is the only display-only extra.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CardData {
    pub card: Card,
    pub subtitle: String,
}

impl<'de> Deserialize<'de> for CardData {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct CardDataCompat {
            card: Option<Card>,
            subtitle: String,
            #[serde(flatten)]
            legacy: LegacyCardFields,
        }

        let compat = CardDataCompat::deserialize(deserializer)?;
        Ok(match compat.card {
            Some(card) => Self {
                card,
                subtitle: compat.subtitle,
            },
            // v1.5.4-style cards without an identity get their kind and
            // provider from the owning view during the session migration.
            None => Self::new(
                LibraryKind::Album,
                ProviderId::default(),
                compat.legacy.id,
                compat.legacy.title,
                compat.subtitle,
                compat.legacy.thumbnail,
                compat.legacy.url,
            ),
        })
    }
}

impl CardData {
    pub fn new(
        kind: LibraryKind,
        provider: ProviderId,
        id: impl Into<String>,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        thumbnail: impl Into<String>,
        url: impl Into<String>,
    ) -> Self {
        Self {
            card: Card::new(LibraryItem {
                kind,
                provider,
                id: id.into(),
                title: title.into(),
                thumbnail: thumbnail.into(),
                url: url.into(),
            }),
            subtitle: subtitle.into(),
        }
    }
}
