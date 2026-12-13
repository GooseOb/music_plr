//! Provider identities, capabilities and the result types shared by backends.

use std::{borrow::Cow, collections::HashMap};

use serde::{Deserialize, Deserializer, Serialize};

use super::registry::{cached_list, DISABLED_PROVIDERS};
use crate::data::{
    custom_providers::CustomProviderKind,
    library::{Card, LegacyCardFields, LibraryItem, LibraryKind},
};

/// Identifies a music provider. Stored on tracks (which provider is the source of a
/// result) and in configuration (the default stream+download provider).
///
/// `Local` is reserved for user-imported files and is never shown in the
/// provider picker or the default-provider list.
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
    /// indexes [`custom_providers`](crate::data::custom_providers).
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

/// Capability flags for a [`ProviderId`].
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

impl CustomProviderKind {
    /// What a configured provider of this backend offers. S3 stores playlists
    /// only; Subsonic and Jellyfin support every capability.
    pub fn capabilities(self) -> ProviderCaps {
        match self {
            CustomProviderKind::S3 => ProviderCaps {
                server_playlists: true,
                ..ProviderCaps::NONE
            },
            CustomProviderKind::Subsonic | CustomProviderKind::Jellyfin => ProviderCaps {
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

impl ProviderId {
    /// Whether this provider is switched on. A disabled provider is hidden
    /// from every picker, submenu and server-playlist group, while tracks that
    /// already carry its identity keep playing.
    pub fn enabled(self) -> bool {
        DISABLED_PROVIDERS
            .read()
            .map_or(true, |disabled| !disabled.contains(&self))
    }

    /// Directory name for this provider's cached files (thumbnails, stream
    /// cache) and the prefix of its persisted keys. Lowercase ASCII, safe to
    /// use as a path segment.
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

    /// Key used for `ProviderId` in serialized maps and settings. Built-in
    /// providers keep their historical variant names so existing files parse,
    /// while custom providers get a stable `<kind>-<id>` slug.
    fn serde_key(self) -> String {
        match self {
            ProviderId::LastFm => "LastFm".to_string(),
            ProviderId::Custom(_, _) => self.slug().into_owned(),
            other => other.name().into_owned(),
        }
    }

    /// Inverse of [`slug`](ProviderId::slug); `None` for unknown directory names.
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

    /// Provider-namespaced cache key (`slug:id`) for a song id. Single source
    /// of truth for every cache (stream index, downloads, lyrics,
    /// normalization) so ids from different providers cannot collide.
    pub fn cache_key(self, id: &str) -> String {
        format!("{}:{id}", self.slug())
    }

    /// Inverse of the pre-slug `Debug`-prefixed key segment (e.g. `YouTube`,
    /// `LastFm`); `None` for anything else (including current slugs). Used
    /// only by one-time migrations of persisted keys to [`cache_key`](ProviderId::cache_key).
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

    /// Untranslated brand name (and the `Local` placeholder). Never show this
    /// to the user: display text comes from [`Strings::provider`].
    ///
    /// [`Strings::provider`]: crate::i18n::Strings::provider
    pub fn name(self) -> Cow<'static, str> {
        match self {
            ProviderId::YouTube => Cow::Borrowed("YouTube"),
            ProviderId::SoundCloud => Cow::Borrowed("SoundCloud"),
            ProviderId::MusicBrainz => Cow::Borrowed("MusicBrainz"),
            ProviderId::Bandcamp => Cow::Borrowed("Bandcamp"),
            ProviderId::Audius => Cow::Borrowed("Audius"),
            ProviderId::LastFm => Cow::Borrowed("Last.fm"),
            ProviderId::Local => Cow::Borrowed("Local"),
            ProviderId::Custom(kind, id) => crate::data::custom_providers::display_name(kind, id)
                .map_or_else(|| Cow::Borrowed(kind.label()), Cow::Owned),
        }
    }

    /// Built-in providers only, without consulting the custom-provider
    /// registry. Used by migrations and by [`all`](ProviderId::all).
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

    /// Every provider, enabled or not: the built-ins plus the registered
    /// custom ones. For "which providers exist" questions (cache lookups,
    /// migrations); the pickers use [`all`](ProviderId::all) and friends so
    /// switched-off providers stay out of the UI.
    pub fn known() -> Vec<ProviderId> {
        let mut providers = Self::builtin_all().to_vec();
        providers.extend(ProviderId::custom_servers());
        providers
    }

    /// Every enabled provider, including `Local` and the registered custom
    /// ones. Prefer the narrower lists ([`searchable`](ProviderId::searchable),
    /// [`defaultable`](ProviderId::defaultable),
    /// [`header_providers`](ProviderId::header_providers)) when only capable
    /// providers make sense. Providers the user switched off in Settings are
    /// left out, so this is the "offered" set rather than every known id.
    pub fn all() -> Vec<ProviderId> {
        cached_list(|lists| &lists.all)
    }

    pub fn searchable() -> Vec<ProviderId> {
        cached_list(|lists| &lists.searchable)
    }

    pub fn defaultable() -> Vec<ProviderId> {
        cached_list(|lists| &lists.defaultable)
    }

    pub fn header_providers() -> Vec<ProviderId> {
        cached_list(|lists| &lists.header)
    }

    pub fn custom_servers() -> Vec<ProviderId> {
        cached_list(|lists| &lists.custom_servers)
    }

    pub fn capabilities(self) -> ProviderCaps {
        let a = crate::deps::availability();
        match self {
            ProviderId::YouTube => ProviderCaps {
                search: true,
                stream: a.yt_dlp,
                download: a.yt_dlp,
                radio: true,
                server_playlists: false,
                home: true,
                artist_header: true,
            },
            ProviderId::SoundCloud => ProviderCaps {
                search: true,
                stream: a.yt_dlp,
                download: a.yt_dlp,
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
                // Provided but stats-only with no picture
                artist_header: false,
            },
            ProviderId::Bandcamp | ProviderId::Audius => ProviderCaps {
                search: true,
                stream: true,
                download: true,
                radio: false,
                server_playlists: false,
                home: true,
                artist_header: true,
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
            ProviderId::Local => ProviderCaps {
                search: false,
                stream: false,
                download: false,
                radio: false,
                server_playlists: false,
                home: false,
                artist_header: false,
            },
            ProviderId::Custom(kind, id) => {
                if crate::data::custom_providers::contains(kind, id) {
                    kind.capabilities()
                } else {
                    ProviderCaps::NONE
                }
            }
        }
    }

    /// Scopes a search can be run against for this provider. `YouTube` exposes
    /// the full set; others are reduced to the track list plus whatever card
    /// browsing their API supports.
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

    /// The scopes that return playable tracks rather than cards, restricted to
    /// the ones this provider supports (`Songs` everywhere, `Videos` for
    /// `YouTube`). Picker for pick-one-result searches (the Edit Track popup's
    /// "Manual search"), where an artist/album/playlist scope would yield
    /// nothing selectable.
    pub fn track_scopes(self) -> Vec<SearchScope> {
        [SearchScope::Songs, SearchScope::Videos]
            .into_iter()
            .filter(|scope| self.supported_scopes().contains(scope))
            .collect()
    }

    /// Whether a card tab can page past its first page. Backends whose artist/
    /// album/playlist results come from a one-shot call (`YouTube`'s `InnerTube`
    /// search, Bandcamp's single search page) answer later pages empty instead.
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

    /// Whether this provider streams/ downloads via yt-dlp (`YouTube`,
    /// `SoundCloud`) rather than a direct HTTP file URL.
    pub fn uses_ytdlp(self) -> bool {
        matches!(self, ProviderId::YouTube | ProviderId::SoundCloud)
    }

    /// Whether this provider is a user-configured backend (as opposed to a
    /// built-in source or `Local`).
    pub fn is_custom(self) -> bool {
        matches!(self, ProviderId::Custom(_, _))
    }

    /// Whether this provider's server playlists store whole track snapshots
    /// (tracks from any provider) instead of ids into its own catalogue. Only
    /// the S3 backend does, so its add flow must not filter by
    /// `track.provider_id` and its writes can keep a position.
    pub fn playlists_store_snapshots(self) -> bool {
        matches!(self, ProviderId::Custom(CustomProviderKind::S3, _))
    }

    /// The public web page for the artist this provider identifies by `id`.
    /// Providers whose artist ids *are* public addresses (channel ids, MBIDs,
    /// Last.fm artist names) resolve from the id alone; the rest only advertise
    /// a page on their cards, so a track carrying just the id has none.
    pub fn artist_page_url(self, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        match self {
            ProviderId::YouTube => Some(format!("https://music.youtube.com/channel/{id}")),
            ProviderId::MusicBrainz => Some(format!("https://musicbrainz.org/artist/{id}")),
            // Last.fm identifies artists by name, which is the last path
            // segment of their page.
            ProviderId::LastFm => Some(format!(
                "https://www.last.fm/music/{}",
                crate::util::urlencode(id)
            )),
            // SoundCloud and Bandcamp address artists by numeric user/band id;
            // `Local` has no artist at all. Custom servers each have their own
            // web UI, so no page can be derived from the API id.
            ProviderId::SoundCloud
            | ProviderId::Bandcamp
            | ProviderId::Audius
            | ProviderId::Local
            | ProviderId::Custom(_, _) => None,
        }
    }

    /// The public web page for the album this provider identifies by `id` —
    /// the id a track carries in its `TrackAlbum`. Only providers whose album
    /// ids *are* public addresses resolve; the rest advertise a page on their
    /// cards alone. `MusicBrainz` tracks name a release group while its album
    /// cards name a release, so the two spellings differ.
    pub fn album_page_url(self, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        match self {
            // The same browse id the album cards carry, so a track's album page
            // and an album card's page are one address.
            ProviderId::YouTube => Some(format!("https://music.youtube.com/browse/{id}")),
            ProviderId::MusicBrainz => Some(format!("https://musicbrainz.org/release-group/{id}")),
            // SoundCloud and Bandcamp carry numeric ids; Last.fm tracks carry
            // no album at all.
            ProviderId::SoundCloud
            | ProviderId::Bandcamp
            | ProviderId::Audius
            | ProviderId::LastFm
            | ProviderId::Local
            | ProviderId::Custom(_, _) => None,
        }
    }

    /// The public web page for one of this provider's tracks, when one can be
    /// derived from the data the provider handed us. `None` when the stored
    /// `url` is a media file or a local path and no page address is
    /// reconstructible from the id.
    pub fn track_page_url(self, pt: &ProviderTrack) -> Option<String> {
        match self {
            // These already store the page address: YouTube's watch page,
            // SoundCloud's permalink, Last.fm's track page.
            ProviderId::YouTube | ProviderId::SoundCloud | ProviderId::LastFm => {
                (!pt.url.is_empty()).then(|| pt.url.clone())
            }
            ProviderId::MusicBrainz => {
                (!pt.id.is_empty()).then(|| format!("https://musicbrainz.org/track/{}", pt.id))
            }
            // Bandcamp's `url` is a direct MP3 and Audius's a stream
            // endpoint; neither page slug is derivable from the stored id.
            // `Local` has no web page, and a custom provider's `url` is a
            // token-authenticated stream endpoint.
            ProviderId::Bandcamp
            | ProviderId::Audius
            | ProviderId::Local
            | ProviderId::Custom(_, _) => None,
        }
    }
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

/// Provider-agnostic search result: the playable tracks plus the active tab
/// describing which scopes produced card lists. Only `YouTube` currently
/// produces card tabs; other providers return a flat track list under
/// `SearchTab::Songs`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchTab {
    #[default]
    Songs,
    Videos,
    Artists(Vec<CardData>),
    Albums(Vec<CardData>),
    Playlists(Vec<CardData>),
}

impl From<SearchScope> for SearchTab {
    fn from(scope: SearchScope) -> Self {
        match scope {
            SearchScope::Songs => SearchTab::Songs,
            SearchScope::Videos => SearchTab::Videos,
            SearchScope::Artists => SearchTab::Artists(Vec::new()),
            SearchScope::Albums => SearchTab::Albums(Vec::new()),
            SearchScope::Playlists => SearchTab::Playlists(Vec::new()),
        }
    }
}

impl From<&SearchTab> for SearchScope {
    fn from(tab: &SearchTab) -> Self {
        match tab {
            SearchTab::Songs => SearchScope::Songs,
            SearchTab::Videos => SearchScope::Videos,
            SearchTab::Artists(_) => SearchScope::Artists,
            SearchTab::Albums(_) => SearchScope::Albums,
            SearchTab::Playlists(_) => SearchScope::Playlists,
        }
    }
}

impl SearchTab {
    /// Whether this tab shows the playable track list (vs. card results).
    pub fn is_track_tab(&self) -> bool {
        matches!(self, SearchTab::Songs | SearchTab::Videos)
    }

    /// Number of card results shown by this tab (artists/albums/playlists).
    /// Returns `None` for the track tabs (`Songs`/`Videos`), whose result
    /// count lives in the sibling `Vec<Track>` returned alongside the tab.
    pub fn card_count(&self) -> Option<usize> {
        match self {
            SearchTab::Songs | SearchTab::Videos => None,
            SearchTab::Artists(items) | SearchTab::Albums(items) | SearchTab::Playlists(items) => {
                Some(items.len())
            }
        }
    }

    /// Append the next page of card results. A page of a different kind (a
    /// provider that answered a card query with tracks) is dropped, so the
    /// visible tab always stays a single coherent list.
    pub fn append_cards(&mut self, page: Self) {
        match (self, page) {
            (SearchTab::Artists(items), SearchTab::Artists(more))
            | (SearchTab::Albums(items), SearchTab::Albums(more))
            | (SearchTab::Playlists(items), SearchTab::Playlists(more)) => items.extend(more),
            _ => {}
        }
    }
}

/// Drill down into a card (artist/album/playlist) for `provider`. Returns the
/// browsed tracks; empty for providers that don't support browsing.
/// Album metadata shown in the album view header (type + release year).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlbumMeta {
    pub badge: String,
    pub date: String,
    pub thumbnail: String,
}

/// One playlist that lives on a user-configured server, as the server's own
/// playlist list reports it. The contents are fetched separately through
/// [`browse`], so this stays a small, cacheable index entry.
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

/// Progress events from the `YouTube` player-client race that precedes
/// streaming/downloading. Emitted on the caller's channel (`BackendResult`
/// for downloads, `PlayerState` for streams) and surfaced as toasts.
#[derive(Debug, Clone)]
pub enum ClientEvent {
    Resolving,
    Resolved(String),
    Unavailable,
}

/// Per-provider identifier/url for a track. A single logical track may carry
/// several of these (one per provider that has resolved it). Provider-specific
/// display metadata (`duration`/`thumbnail`/`album`) lives here so each
/// provider's view of a track is self-contained.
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
    pub album: Option<crate::types::TrackAlbum>,
    #[serde(default)]
    pub play_count: u64,
    #[serde(default)]
    pub genres: Vec<String>,
}

/// Map of provider id -> that provider's identifier/url for a track.
pub type ProviderMap = HashMap<ProviderId, ProviderTrack>;
