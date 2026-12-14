use serde::{Deserialize, Serialize};

use crate::{
    domain::{catalog::ProviderId, library::Track},
    infrastructure::{
        data::library::{CardRef, LibraryItem, LibraryKind},
        lyrics::LyricsProvider,
        support::load_state::LoadState,
    },
    presentation::model::{
        home::HomeData,
        stats::{SnapshotKey, StatsPeriod, StatsSnapshot},
        DatePickerOpen, DateSide, LyricsData, LyricsViewMode,
    },
};

#[derive(Debug, Default)]
pub struct RequestIdGenerator(u64);

impl RequestIdGenerator {
    pub fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ViewData {
    pub kind: ViewKind,
    pub content: LoadState<Vec<Track>>,
    pub selection: Vec<usize>,
    pub scroll: f32,
    #[serde(skip)]
    pub request_id: u64,
    #[serde(skip)]
    pub thumbnails_seeded: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchData {
    pub query: String,
    pub provider: ProviderId,
    pub tab: crate::infrastructure::providers::SearchTab,
    pub exhausted: bool,
    #[serde(skip)]
    pub append_in_flight: bool,
}

/// The Statistics page's own state. The period, its custom-range drafts and
/// the derived snapshot live here rather than in the config: choosing a period
/// is an action on the page, not a setting.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StatsData {
    pub period: StatsPeriod,
    pub date_from: String,
    pub date_to: String,
    #[serde(skip)]
    pub date_picker: Option<DatePickerOpen>,
    #[serde(skip)]
    pub clear_confirm: bool,
    #[serde(skip)]
    pub hover: Option<usize>,
    /// Time span of the activity bar the user focused, if any.
    #[serde(skip)]
    pub bucket_selection: Option<(u64, u64)>,
    #[serde(skip)]
    pub snapshot: Option<StatsSnapshot>,
    #[serde(skip)]
    pub snapshot_key: Option<SnapshotKey>,
}

impl StatsData {
    pub fn date(&self, side: DateSide) -> &str {
        match side {
            DateSide::From => &self.date_from,
            DateSide::To => &self.date_to,
        }
    }

    pub fn date_mut(&mut self, side: DateSide) -> &mut String {
        match side {
            DateSide::From => &mut self.date_from,
            DateSide::To => &mut self.date_to,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AlbumRef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub provider: ProviderId,
    #[serde(flatten)]
    pub meta: crate::domain::catalog::AlbumMeta,
    /// Public page for the album, empty when the provider advertises none.
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaylistRef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub provider: ProviderId,
    #[serde(default)]
    pub thumbnail: String,
    /// Public page for the playlist, empty when the provider advertises none.
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub index: usize,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtistEntry {
    pub id: String,
    pub name: String,
    /// The provider that owns `id` (the page's entry point).
    pub source: ProviderId,
    /// Public page for the artist, empty when the provider advertises none.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub thumbnail: String,
    /// Per-section selected providers, loaded content and known
    /// per-provider artist ids — all persisted so Back/Forward restores
    /// the page exactly as it was.
    pub page: Box<crate::infrastructure::providers::ArtistPageState>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "RadioDataCompat")]
pub struct RadioData {
    pub title: String,
    pub thumb_provider: ProviderId,
    pub thumb_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RadioDataCompat {
    Full(RadioFields),
    Legacy(String),
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RadioFields {
    title: String,
    thumb_provider: ProviderId,
    thumb_id: String,
}

impl From<RadioDataCompat> for RadioData {
    fn from(data: RadioDataCompat) -> Self {
        match data {
            RadioDataCompat::Full(fields) => Self {
                title: fields.title,
                thumb_provider: fields.thumb_provider,
                thumb_id: fields.thumb_id,
            },
            RadioDataCompat::Legacy(label) => Self {
                title: label,
                ..Default::default()
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ViewKind {
    Home(HomeData),
    Search(SearchData),
    SongRadio(RadioData),
    ArtistRadio(RadioData),
    Artist(ArtistEntry),
    Album(AlbumRef),
    PlaylistView(PlaylistRef),
    Playlist(PlaylistEntry),
    Downloads,
    Trashbin,
    Settings,
    Stats(Box<StatsData>),
    Lyrics(LyricsData),
}

impl From<&LibraryItem> for ViewKind {
    fn from(item: &LibraryItem) -> Self {
        match item.kind {
            LibraryKind::Artist => {
                // A placeholder, not a fetch state: every path that opens a
                // card rebuilds the page through `open_artist`, so seeding it
                // here would be discarded. Card hosts run this per frame.
                let page = Box::new(crate::infrastructure::providers::ArtistPageState::default());
                ViewKind::Artist(ArtistEntry {
                    url: item.url.clone(),
                    id: item.id.clone(),
                    name: item.title.clone(),
                    source: item.provider,
                    thumbnail: item.thumbnail.clone(),
                    page,
                })
            }
            LibraryKind::Album => ViewKind::Album(AlbumRef {
                url: item.url.clone(),
                id: item.id.clone(),
                name: item.title.clone(),
                provider: item.provider,
                meta: crate::domain::catalog::AlbumMeta {
                    thumbnail: item.thumbnail.clone(),
                    ..Default::default()
                },
            }),
            LibraryKind::Playlist => ViewKind::PlaylistView(PlaylistRef {
                url: item.url.clone(),
                id: item.id.clone(),
                name: item.title.clone(),
                thumbnail: item.thumbnail.clone(),
                provider: item.provider,
            }),
        }
    }
}

impl Default for ViewKind {
    fn default() -> Self {
        ViewKind::Search(SearchData {
            query: String::new(),
            provider: ProviderId::YouTube,
            tab: crate::infrastructure::providers::SearchTab::Songs,
            ..Default::default()
        })
    }
}

/// The identity a card press or right-click carries. It holds the shared
/// library card (an `Arc`, so cloning is a refcount bump) plus the album
/// badge/date that only an album page header needs; the `ViewKind` a click
/// opens is built from it on demand, not once per redraw.
#[derive(Debug, Clone)]
pub struct CardMenuTarget {
    pub card: crate::infrastructure::data::library::Card,
    pub badge: String,
    pub date: String,
}

impl CardMenuTarget {
    pub fn new(card: crate::infrastructure::data::library::Card) -> Self {
        Self {
            card,
            badge: String::new(),
            date: String::new(),
        }
    }

    pub fn album(
        card: crate::infrastructure::data::library::Card,
        badge: &str,
        date: &str,
    ) -> Self {
        Self {
            card,
            badge: badge.to_string(),
            date: date.to_string(),
        }
    }

    pub fn card_ref(&self) -> crate::infrastructure::data::library::CardRef<'_> {
        self.card.card_ref()
    }

    /// The view a click on this card opens.
    pub fn view(&self) -> ViewKind {
        let mut view = ViewKind::from(self.card.as_ref());
        if let ViewKind::Album(album) = &mut view {
            album.meta.badge.clone_from(&self.badge);
            album.meta.date.clone_from(&self.date);
        }
        view
    }
}

pub struct BrowseParams<'a> {
    pub id: &'a str,
    pub kind: &'static str,
    pub name: &'a str,
}

impl ViewKind {
    /// The borrowed card identity of an artist/album/playlist view; `None` for
    /// views that aren't a card. Every read of "what card is this" (the card
    /// menu, `open_card`, the header bookmark/browser buttons) goes through
    /// here, so a page and the card it came from never disagree.
    pub fn card_ref(&self) -> Option<CardRef<'_>> {
        match self {
            ViewKind::Artist(a) => Some(CardRef {
                kind: LibraryKind::Artist,
                provider: a.source,
                id: &a.id,
                title: &a.name,
                thumbnail: &a.thumbnail,
                url: &a.url,
            }),
            ViewKind::Album(r) => Some(CardRef {
                kind: LibraryKind::Album,
                provider: r.provider,
                id: &r.id,
                title: &r.name,
                thumbnail: &r.meta.thumbnail,
                url: &r.url,
            }),
            ViewKind::PlaylistView(r) => Some(CardRef {
                kind: LibraryKind::Playlist,
                provider: r.provider,
                id: &r.id,
                title: &r.name,
                thumbnail: &r.thumbnail,
                url: &r.url,
            }),
            _ => None,
        }
    }

    /// The owned library entry for this view, for saving it to the library or
    /// creating a playlist from it.
    pub fn library_item(&self) -> Option<LibraryItem> {
        self.card_ref().map(LibraryItem::from)
    }

    pub fn browse_params(&self) -> Option<BrowseParams<'_>> {
        match self {
            // Artist pages have their own load path (`open_artist`) and are
            // not served by the generic browse flow.
            ViewKind::Album(r) => Some(BrowseParams {
                id: &r.id,
                kind: "album",
                name: &r.name,
            }),
            ViewKind::PlaylistView(r) => Some(BrowseParams {
                id: &r.id,
                kind: "playlist",
                name: &r.name,
            }),
            _ => None,
        }
    }
}

impl ViewData {
    /// True for Search and Radio views (the scrollable text lists).
    pub fn is_search_like(&self) -> bool {
        matches!(
            self.kind,
            ViewKind::Search(_)
                | ViewKind::SongRadio(_)
                | ViewKind::ArtistRadio(_)
                | ViewKind::Artist(_)
                | ViewKind::Album(_)
                | ViewKind::PlaylistView(_)
        )
    }

    /// True if this and `other` are the same view kind. Used by navigation to
    /// detect a no-op self-navigation. Compares variant identity and the
    /// fields that distinguish views. For `Search` the `query` is included so
    /// that re-running a search for the same query is a no-op (and distinct
    /// queries are separate history entries), preventing the nav history from
    /// flooding with duplicate-query `Search` snapshots.
    pub fn same_kind(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            // Compare identity fields only: `exhausted`/`append_in_flight`
            // are transient UI state, not what distinguishes views.
            (ViewKind::Search(a), ViewKind::Search(b)) => {
                a.query == b.query && a.provider == b.provider && a.tab == b.tab
            }
            // Distinct variants despite identical bodies: a SongRadio and an
            // ArtistRadio with the same label are different views.
            (ViewKind::SongRadio(a), ViewKind::SongRadio(b))
            | (ViewKind::ArtistRadio(a), ViewKind::ArtistRadio(b)) => a == b,
            (ViewKind::Artist(a), ViewKind::Artist(b)) => a.id == b.id && a.source == b.source,
            (ViewKind::Playlist(a), ViewKind::Playlist(b)) => a == b,
            (ViewKind::Album(a), ViewKind::Album(b)) => a.id == b.id && a.provider == b.provider,
            (ViewKind::PlaylistView(a), ViewKind::PlaylistView(b)) => {
                a.id == b.id && a.provider == b.provider
            }
            // The display mode is transient state of one lyrics view, not what
            // distinguishes it from another.
            (ViewKind::Lyrics(a), ViewKind::Lyrics(b)) => a.provider == b.provider,
            (ViewKind::Downloads, ViewKind::Downloads)
            | (ViewKind::Trashbin, ViewKind::Trashbin)
            | (ViewKind::Settings, ViewKind::Settings)
            | (ViewKind::Stats(_), ViewKind::Stats(_))
            | (ViewKind::Home(_), ViewKind::Home(_)) => true,
            _ => false,
        }
    }

    /// Create a `Home` view. The provider rows and quick picks are filled by
    /// the home fetcher (cache first, then a background refresh).
    pub fn new_home() -> Self {
        Self {
            kind: ViewKind::Home(HomeData::default()),
            content: LoadState::Loading,
            ..Default::default()
        }
    }

    /// Create a fresh `Search` view for `query` on `provider` at the given
    /// `scope`.
    pub fn new_search(
        query: String,
        provider: ProviderId,
        scope: crate::domain::catalog::SearchScope,
    ) -> Self {
        Self {
            kind: ViewKind::Search(SearchData {
                query,
                provider,
                tab: scope.into(),
                ..Default::default()
            }),
            content: LoadState::Loading,
            ..Default::default()
        }
    }

    /// Create a `Radio` view from the given kind (which already holds the
    /// label), initially loading.
    pub fn new_radio(kind: ViewKind) -> Self {
        Self {
            kind,
            content: LoadState::Loading,
            ..Default::default()
        }
    }

    pub fn new_playlist(index: usize, name: String) -> Self {
        Self {
            kind: ViewKind::Playlist(PlaylistEntry { index, name }),
            ..Default::default()
        }
    }

    pub fn new_downloads(tracks: Vec<Track>) -> Self {
        Self {
            kind: ViewKind::Downloads,
            content: LoadState::Ready(tracks),
            ..Default::default()
        }
    }

    /// Create a `Trashbin` view. Tracks are read live from the trash store,
    /// so no content snapshot is needed.
    pub fn new_trashbin() -> Self {
        Self {
            kind: ViewKind::Trashbin,
            ..Default::default()
        }
    }

    pub fn new_settings() -> Self {
        Self {
            kind: ViewKind::Settings,
            ..Default::default()
        }
    }

    pub fn new_stats() -> Self {
        Self {
            kind: ViewKind::Stats(Box::<StatsData>::default()),
            ..Default::default()
        }
    }

    pub fn new_lyrics(provider: LyricsProvider, mode: LyricsViewMode) -> Self {
        Self {
            kind: ViewKind::Lyrics(LyricsData {
                provider,
                mode,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    pub fn stats(&self) -> Option<&StatsData> {
        match &self.kind {
            ViewKind::Stats(data) => Some(data.as_ref()),
            _ => None,
        }
    }

    pub fn stats_mut(&mut self) -> Option<&mut StatsData> {
        match &mut self.kind {
            ViewKind::Stats(data) => Some(data.as_mut()),
            _ => None,
        }
    }

    pub fn show_album(&self) -> bool {
        !matches!(self.kind, ViewKind::Album(_))
    }

    pub fn show_plays(&self) -> bool {
        matches!(
            self.kind,
            ViewKind::Search(_)
                | ViewKind::SongRadio(_)
                | ViewKind::ArtistRadio(_)
                | ViewKind::Artist(_)
                | ViewKind::Album(_)
                | ViewKind::PlaylistView(_)
        )
    }

    /// The view's track list; empty while loading or after a failure.
    pub fn tracks(&self) -> &[Track] {
        match &self.content {
            LoadState::Ready(tracks) => tracks.as_slice(),
            _ => &[],
        }
    }

    pub fn set_tracks(&mut self, tracks: Vec<Track>) {
        self.content = LoadState::Ready(tracks);
        self.thumbnails_seeded = false;
    }

    pub fn set_failed(&mut self, msg: String) {
        self.content = LoadState::Failed(msg);
    }

    pub fn tracks_mut(&mut self) -> Option<&mut Vec<Track>> {
        match &mut self.content {
            LoadState::Ready(tracks) => Some(tracks),
            _ => None,
        }
    }
}
