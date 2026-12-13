//! Results produced by background work and delivered through the push bridge.

use crate::{
    app::{import::ImportMethod, interaction::TrackPos, pane::PaneId, update::VersionCheckOutcome},
    deps::DepKind,
    lyrics::Lyrics,
    providers::ProviderId,
    types::Track,
};

#[derive(Debug, Clone)]
pub enum BackendResult {
    SearchResults(u64, Vec<Track>, crate::providers::SearchTab),
    SearchResultsAppend(u64, Vec<Track>, crate::providers::SearchTab),
    RadioResults(u64, Vec<Track>),
    BrowseResults(u64, Vec<Track>, Option<crate::providers::AlbumMeta>),
    DownloadComplete(Track, String),
    /// Failed download from a specific provider; carries it so the toast can
    /// name the source.
    DownloadError(ProviderId, crate::providers::ProviderError),
    /// A `YouTube` player-client race event from a download thread; the tick
    /// loop surfaces it as a toast.
    PlayerClientEvent(crate::providers::ClientEvent),
    /// A failed search/browse/radio fetch. `provider` names the backend the
    /// request was dispatched to, so the routed failure toast can too.
    SearchError(u64, ProviderId, crate::providers::ProviderError),
    ThumbnailDownloaded(ProviderId, String),
    LyricsFetched(
        Result<Lyrics, String>,
        String,
        crate::lyrics::LyricsProvider,
    ),
    /// One lazy translation finished loading for the provider-namespaced
    /// `slug:id` track key from `provider`; merged into the ready lyrics of
    /// waiting panes.
    LyricsTranslationFetched(
        Result<crate::lyrics::TranslatedLyrics, String>,
        String,
        crate::lyrics::LyricsProvider,
    ),
    NormalizationComputed(String, f32),
    CardPlaylistReady(String, Vec<Track>),
    /// An artist id was resolved on `provider` (by name) for the page that
    /// issued request `rid`; cached into the page's known provider ids.
    ArtistIdResolved {
        rid: u64,
        provider: ProviderId,
        resolved_id: String,
    },
    /// One artist-page section (`kind`) finished fetching for `provider`;
    /// the payload is exactly that kind's data. The error fails just its
    /// section.
    ArtistSectionLoaded {
        rid: u64,
        provider: ProviderId,
        kind: crate::providers::ArtistDataKind,
        data: Box<Result<crate::providers::SectionContent, crate::providers::ProviderError>>,
    },
    LocalFilesPicked(Vec<std::path::PathBuf>),
    /// Playlist import: the user picked a source (single file for Native/CSV,
    /// a folder for File-list) and the dialog's current settings should be
    /// applied. `method` is captured so the result stays correct even if the
    /// dialog was closed before the picker thread replied.
    ImportPathsPicked {
        method: ImportMethod,
        paths: Vec<std::path::PathBuf>,
    },
    DependencyInstalled(DepKind, Result<(), String>),
    DependencyProgress(DepKind, u64, u64),
    DependencyDeleted(DepKind, Result<(), String>),
    /// Result of the background dependency probe: resolved versions and, when
    /// a release lookup ran, the newer tag or its error. `remote` reports
    /// whether the network half ran, so only that probe clears the in-flight
    /// guard.
    DependencyProbed {
        remote: bool,
        results: Vec<(DepKind, crate::deps::DepProbe)>,
    },
    ProviderResolved {
        original: Track,
        provider: ProviderId,
        resolved: Option<Track>,
        rid: u64,
        /// Where the track was selected from, so the resolved provider id can
        /// be written back into the source list (search/playlist/queue).
        pos: TrackPos,
        /// Whether the resolved track should be played (true) or downloaded
        /// (false) once its id is known.
        play: bool,
    },
    ProviderResolveError {
        title: String,
        provider: ProviderId,
        message: crate::providers::ProviderError,
    },
    EditTrackProviderResolved(ProviderId, Option<Track>),
    /// The Edit Track "Find" action failed to resolve `provider`.
    EditTrackProviderError(ProviderId, crate::providers::ProviderError),
    /// An Edit Track "Manual search" query finished; the payload is its
    /// track results. It applies to the popup only while it still awaits this
    /// request id, so a superseded query's late reply is dropped.
    ManualSearchResults {
        rid: u64,
        results: Result<Vec<Track>, crate::providers::ProviderError>,
    },
    VersionChecked(Result<VersionCheckOutcome, String>),
    /// `(downloaded, total)` in bytes for an in-flight self-update.
    UpdateProgress(u64, u64),
    /// The update download/extract/staged-apply finished.
    UpdateComplete(Result<String, String>),
    /// An AI lyrics translation finished; the text opens in the custom-lyrics
    /// editor of `pane` under `language` when the pane still shows `track_id`.
    /// `rid` must match the request still tracked for that pane, so a
    /// cancelled or superseded translation is dropped.
    TranslationDone {
        rid: u64,
        pane: PaneId,
        track_id: String,
        language: String,
        text: String,
    },
    TranslationError {
        rid: u64,
        message: String,
    },
    TranslationModels(Vec<String>),
    TranslationModelsError(String),
    /// A Settings custom-provider "test connection" probe finished for the
    /// form holding `rid`.
    CustomProviderTested {
        rid: u64,
        result: Result<String, String>,
    },
    /// A provider's server-playlist index finished loading. `Err` keeps the
    /// cached rows and only stops the request, so a transient failure doesn't
    /// blank the sidebar.
    ServerPlaylists {
        provider: ProviderId,
        result: Result<Vec<crate::providers::ServerPlaylist>, crate::providers::ProviderError>,
    },
    ServerPlaylistWritten {
        write_id: u64,
        target: crate::data::server_playlists::ServerPlaylistId,
        result: Result<ServerPlaylistChange, crate::providers::ProviderError>,
    },
    /// One provider's home feed rows finished fetching (or failed).
    HomeLoaded {
        rid: u64,
        provider: ProviderId,
        result: Result<Vec<crate::providers::HomeSection>, crate::providers::ProviderError>,
    },
}

/// What a server-playlist write asked the server to do, so the tick handler
/// can update the cached index and report the outcome.
#[derive(Debug, Clone)]
pub enum ServerPlaylistChange {
    /// Tracks were appended; `skipped` counts those without an id on the
    /// server.
    Added {
        added: usize,
        skipped: usize,
    },
    Removed(usize),
    Reordered,
    /// A new playlist appeared on the server; `track_count` is what the
    /// server reported for it, so a playlist created from a card shows its
    /// real size before the next index refresh.
    Created {
        id: String,
        name: String,
        track_count: usize,
        thumbnail: String,
    },
    Renamed(String),
    Deleted,
}
