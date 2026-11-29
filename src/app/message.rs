//! Messages produced by the UI and results produced by background work.

use iced::{Point, Rectangle};

use super::{
    custom_provider::CustomProviderField,
    pane::{is_main_pane, PaneId},
    shortcut::Shortcut,
    ViewData,
};
use crate::{
    app::{
        interaction::{self, ContextMenuFocus, DefaultCtxAction, TrackPos},
        update::{
            operation::{CaptureBounds, ScrollTarget},
            VersionCheckOutcome,
        },
        CsvPreset, ImportCsvField, ImportMethod, ViewKind,
    },
    data::{custom_providers::CustomProviderKind, library},
    deps::DepKind,
    lyrics::Lyrics,
    media_controls::MediaControlEvent,
    providers::ProviderId,
    types::{QueueTab, Track},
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
    CardPlaylistReady(usize, String, Vec<Track>),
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
    /// Background install of a dependency finished (success or error).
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
        /// Track title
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
    /// A background version-check completed.
    VersionChecked(Result<VersionCheckOutcome, String>),
    /// Download progress for an in-flight self-update.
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
    /// A write on a server playlist finished.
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
    /// The playlist's tracks were put in a new order.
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

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    WindowClose,
    WindowResized(iced::Size),
    /// A window was opened; carries its id so the Windows HWND can be resolved.
    WindowOpened(iced::window::Id),
    /// The OS window handle (HWND on Windows) resolved for media controls.
    MediaHwnd(Option<u64>),
    /// An OS media-control event (media keys, MPRIS/SMTC), bridged from the
    /// controls thread as it arrives — no tick polling involved.
    MediaEvent(MediaControlEvent),
    /// A result from a background backend thread, bridged from `result_rx` as
    /// it arrives — no tick polling involved.
    BackendResult(BackendResult),
    CursorMoved(Point),
    LeftButtonReleased,
    ListBoundsCaptured(Box<CaptureBounds>),
    SearchHistoryBoundsCaptured(PaneId, crate::app::update::operation::ListGeometry),
    ContextMenuBoundsCaptured {
        panel: Rectangle,
        row_offsets: Vec<f32>,
    },
    /// A scrollable moved. Reported live because the capture pass only runs on
    /// navigation, results and resize (see [`CaptureBounds`]), so an offset
    /// that changes in between has to arrive here to stay fresh.
    Scrolled(crate::app::update::operation::ScrollTarget, iced::Vector),
    LyricsScrolled {
        pane: PaneId,
        translation_y: f32,
        viewport_h: f32,
        content_h: f32,
    },
    Shortcut(Shortcut),

    SearchInputChanged(PaneId, String),
    SearchInputClicked(PaneId),
    SearchExecute(PaneId),
    SearchScopeChanged(PaneId, crate::providers::SearchScope),
    SearchProviderChanged(PaneId, ProviderId),
    SearchLoadMore(PaneId),
    SearchHistorySelected(PaneId, usize),
    DeleteSearchHistory(PaneId, usize),
    Browse(PaneId, ViewKind, ProviderId),
    /// Re-run the Home feed's provider fetches (cache still paints first).
    HomeRefresh(PaneId),
    /// Play a track from a home rail (recent, downloads or a provider row).
    PlayHomeTrack {
        pane: PaneId,
        source: crate::app::HomeTrackSource,
        index: usize,
    },
    OpenArtist {
        pane: PaneId,
        id: String,
        name: String,
        source: ProviderId,
        /// Public page for the artist, empty when the provider advertises none.
        url: String,
    },
    ArtistSectionProviderChanged(PaneId, crate::providers::ArtistSectionKind, ProviderId),
    ArtistHeaderProviderChanged(PaneId, ProviderId),
    DragPress(interaction::Pressed),
    HoverStart(interaction::HoverTarget),
    HoverEnd(interaction::HoverTarget),
    ToggleLibrarySave(library::Card),
    ToggleLibraryExpanded,

    TrackRightClicked(TrackPos, Point),
    PlayTrackAt(TrackPos),
    TogglePlayPause,
    NextTrack,
    PreviousTrack,
    SetVolume(f32),
    Seek(f32),

    CreatePlaylist,
    ToggleCurrentTrackLike,
    ToggleTrackLike(TrackPos),
    SaveBrowseAsPlaylist(PaneId),
    OpenPalette,
    PaletteInput(String),
    PaletteRun(usize),
    PaletteHover(usize),
    PaletteRunPlay(usize),
    /// The palette list's viewport height, reported by the scrollable.
    PaletteViewport(f32),
    NewPlaylistNameChanged(String),
    /// The inline name input of a local playlist page (`usize`: which
    /// playlist); the sync of every open view happens at once.
    RenamePlaylist(usize, String),
    AddLocalMusic,
    OpenPlaylistAdd(Vec<usize>),
    ShowDeleteConfirm(usize),
    ConfirmDeletePlaylist,
    OpenAndPlayPlaylist(usize),

    /// Reload one server's playlist index (`None`: every configured server).
    RefreshServerPlaylists(Option<ProviderId>),
    /// Open a playlist that lives on a server; the contents are fetched.
    OpenServerPlaylist(crate::data::server_playlists::ServerPlaylistId, String),
    /// Same, and start playing once the fetched tracks arrive.
    OpenAndPlayServerPlaylist(crate::data::server_playlists::ServerPlaylistId, String),
    /// Refetch the server playlist the pane is showing.
    RefreshServerPlaylistView(PaneId),
    /// Open the create-playlist dialog for one server.
    OpenNewServerPlaylist(ProviderId),
    /// The inline name input of a server-playlist page (`PaneId`: which pane
    /// shows it); the write to the server is debounced.
    RenameServerPlaylist(PaneId, String),
    ServerPlaylistNameChanged(String),
    SubmitServerPlaylistName,
    ShowDeleteServerPlaylist(crate::data::server_playlists::ServerPlaylistId, String),
    ConfirmDeleteServerPlaylist,

    OpenImportPlaylist,
    ImportMethodChanged(ImportMethod),
    ImportCsvColChanged(ImportCsvField, String),
    ImportCsvPresetChanged(CsvPreset),
    ImportPlaylistNameChanged(String),
    ImportPatternChanged(usize, String),
    ImportAddPattern,
    ImportRemovePattern(usize),
    ImportSelectFiles,

    TrackListSearchInput(String),
    TrackListSearchNext,
    TrackListSearchPrev,
    TrackListSearchClose,

    ToggleQueue,
    SwitchQueueTab(QueueTab),
    RevealNowPlaying,
    ToggleRepeat,
    ShuffleQueue,
    ShowLyrics(PaneId),
    SetLyricsViewMode(PaneId, crate::app::LyricsViewMode),
    LyricsLineClicked(PaneId, f32),
    SelectLyricsProvider(PaneId, crate::lyrics::LyricsProvider),
    RefreshLyrics(PaneId),
    SelectLyricsTranslation(PaneId, Option<String>),
    LyricsEditorAction(PaneId, iced::widget::text_editor::Action),
    CopyLyrics(PaneId),
    SelectLyricLine(PaneId, usize),
    LyricNoteAction(PaneId, iced::widget::text_editor::Action),
    StartCustomLyricsEdit(PaneId),
    EditCustomLyrics(PaneId, String),
    SelectCustomLyrics(PaneId, String),
    CustomLyricsNameChanged(PaneId, String),
    CustomLyricsEditorAction(PaneId, iced::widget::text_editor::Action),
    SaveCustomLyrics(PaneId),
    CancelCustomLyricsEdit(PaneId),
    DeleteCustomLyrics(PaneId),
    OpenTranslateDialog(PaneId),
    TranslateLanguageChanged(String),
    TranslateLanguageSubmit,
    TranslatePromptAction(iced::widget::text_editor::Action),
    TranslateResetPrompt,
    TranslateSubmit,
    TranslateCancel,
    TranslateHide,
    RequestTranslationModels,
    TranslationModelsFilterChanged(String),

    NavigateTo(PaneId, ViewData),
    NavigateBack(PaneId),
    NavigateForward(PaneId),
    SplitHorizontal(PaneId),
    SplitVertical(PaneId),
    ClosePane(PaneId),
    FocusPane(PaneId),

    SettingsChanged(crate::app::update::SettingsChange),
    SettingsResetDefaults,
    CustomProviderAdd,
    CustomProviderEdit(u64),
    CustomProviderField(CustomProviderField, String),
    CustomProviderKindChanged(CustomProviderKind),
    CustomProviderPathStyle(bool),
    CustomProviderPublicBucket(bool),
    CustomProviderTest,
    CustomProviderSave,
    CustomProviderCancel,
    CustomProviderDelete(u64),

    ContextMenuPlayTrack(TrackPos),
    ContextMenuHover(Option<ContextMenuFocus>),
    ContextMenuGoToArtist,
    ContextMenuGoToArtistProvider(ProviderId),
    ContextMenuDefault(DefaultCtxAction),
    ContextMenuPlayViaProvider(ProviderId, TrackPos),
    ContextMenuDownloadViaProvider(ProviderId),
    ContextMenuSongRadioProvider(ProviderId),
    ContextMenuArtistRadioProvider(ProviderId),
    ContextMenuClearCache,
    ContextMenuClearCacheProvider(ProviderId),
    ContextMenuAddToQueue(PaneId, Vec<usize>),
    ContextMenuAddToTrashbin(PaneId, Vec<usize>),
    ContextMenuRemoveFromTrashbin(PaneId, Vec<usize>),
    ContextMenuRemoveFromList(PaneId, Vec<usize>),
    ContextMenuEditTrack,
    ContextMenuOpenInBrowser,
    CardRightClicked {
        /// The scrollable the card sits in, whose offset shifted `point`.
        host: ScrollTarget,
        pane: PaneId,
        /// The card's identity, from which the menu's "Open" rebuilds the
        /// exact view the click opens.
        target: crate::app::view_data::CardMenuTarget,
        /// The card shelf the card sits in, when it has one (artist-page
        /// section or Home rail — that one scrolls sideways).
        rail: Option<crate::app::update::operation::RailKey>,
        point: Point,
    },
    CardMenuOpen,
    CardMenuOpenInBrowser,
    CardMenuSaveAsPlaylist,
    CardMenuToggleLibrary,
    /// Open a page in the desktop's default browser (the browse-page header
    /// button); the card and track menus resolve their own page instead.
    OpenInBrowser(String),
    EditTrackField(EditTrackField, String),
    EditTrackSelectProvider(ProviderId),
    EditTrackFindProvider(ProviderId),
    /// Open the Edit Track popup's "Manual search" step for one provider.
    EditTrackManualSearch(ProviderId),
    EditTrackManualQuery(String),
    EditTrackManualScope(crate::providers::SearchScope),
    EditTrackManualRun,
    EditTrackManualConfirm,
    EditTrackManualCancel,
    SaveEditTrack,
    CloseContextMenu,
    CloseDialog,

    DepToggle(DepKind),
    DepInstall,
    DepDismiss,
    DepSettingsInstall(DepKind),
    DepSettingsDelete(DepKind),
    DepSettingsUpdate(DepKind),

    /// Trigger a background version check (GitHub releases API).
    CheckForUpdates,
    /// Download and stage the available update, then restart.
    UpdateApp,
}

impl Message {
    /// The pane this message targets, if any. The dispatcher drops messages
    /// for panes that no longer exist (e.g. an action sent before a close was
    /// processed). `Queue`/`Recent` positions live in the global panel and
    /// carry no pane.
    pub fn pane(&self) -> Option<PaneId> {
        let active_pane = |pos: &TrackPos| is_main_pane(pos.pane).then_some(pos.pane);
        match self {
            Message::SearchInputChanged(pane, _)
            | Message::SearchInputClicked(pane)
            | Message::SearchExecute(pane)
            | Message::SearchScopeChanged(pane, _)
            | Message::SearchProviderChanged(pane, _)
            | Message::SearchLoadMore(pane)
            | Message::SearchHistorySelected(pane, _)
            | Message::DeleteSearchHistory(pane, _)
            | Message::Browse(pane, _, _)
            | Message::ArtistSectionProviderChanged(pane, _, _)
            | Message::ArtistHeaderProviderChanged(pane, _)
            | Message::ShowLyrics(pane)
            | Message::SetLyricsViewMode(pane, _)
            | Message::SelectLyricsProvider(pane, _)
            | Message::RefreshLyrics(pane)
            | Message::SelectLyricsTranslation(pane, _)
            | Message::LyricsEditorAction(pane, _)
            | Message::CopyLyrics(pane)
            | Message::SelectLyricLine(pane, _)
            | Message::LyricNoteAction(pane, _)
            | Message::StartCustomLyricsEdit(pane)
            | Message::EditCustomLyrics(pane, _)
            | Message::SelectCustomLyrics(pane, _)
            | Message::CustomLyricsNameChanged(pane, _)
            | Message::CustomLyricsEditorAction(pane, _)
            | Message::SaveCustomLyrics(pane)
            | Message::CancelCustomLyricsEdit(pane)
            | Message::DeleteCustomLyrics(pane)
            | Message::OpenTranslateDialog(pane)
            | Message::NavigateTo(pane, _)
            | Message::HomeRefresh(pane)
            | Message::PlayHomeTrack { pane, .. }
            | Message::SaveBrowseAsPlaylist(pane)
            | Message::NavigateBack(pane)
            | Message::NavigateForward(pane)
            | Message::SplitHorizontal(pane)
            | Message::SplitVertical(pane)
            | Message::ClosePane(pane)
            | Message::FocusPane(pane)
            | Message::OpenArtist { pane, .. }
            | Message::CardRightClicked { pane, .. }
            | Message::SearchHistoryBoundsCaptured(pane, _)
            | Message::LyricsScrolled { pane, .. }
            | Message::Scrolled(ScrollTarget::Cards(pane) | ScrollTarget::CardRow(pane, _), _) => {
                Some(*pane)
            }
            // The queue/recent virtual ids aren't panes, and the sidebar's
            // library list belongs to no pane.
            Message::Scrolled(ScrollTarget::Tracks(pane), _) => {
                is_main_pane(*pane).then_some(*pane)
            }
            Message::DragPress(interaction::Pressed::Track(pos))
            | Message::TrackRightClicked(pos, _)
            | Message::PlayTrackAt(pos)
            | Message::ToggleTrackLike(pos)
            | Message::ContextMenuPlayTrack(pos)
            | Message::HoverStart(interaction::HoverTarget::Track(pos))
            | Message::HoverEnd(interaction::HoverTarget::Track(pos))
            | Message::ContextMenuPlayViaProvider(_, pos) => active_pane(pos),
            _ => None,
        }
    }
}

/// Editable text fields of a [`Track`](crate::types::Track) in the track
/// editing popup. `source` is excluded: it is changed only via the provider
/// "select" buttons, never a text input.
#[derive(Debug, Clone, Copy)]
pub enum EditTrackField {
    Title,
    Artist,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::{
            interaction::{HoverTarget, Pressed},
            pane::{QUEUE_PANE_ID, RECENT_PANE_ID},
        },
        providers::{ArtistSectionKind, SearchScope},
    };

    fn card_target() -> crate::app::view_data::CardMenuTarget {
        crate::app::view_data::CardMenuTarget::new(std::sync::Arc::new(
            crate::data::library::LibraryItem {
                kind: crate::data::library::LibraryKind::Playlist,
                id: String::new(),
                title: String::new(),
                thumbnail: String::new(),
                provider: ProviderId::YouTube,
                url: String::new(),
            },
        ))
    }

    /// Every pane-scoped message must report its pane so the dispatcher can
    /// drop actions for closed panes. Extend this list when adding a
    /// `PaneId`-carrying variant.
    #[test]
    fn pane_scoped_messages_report_their_pane() {
        let pane = 7;
        let pos = TrackPos::new(0, pane);
        let editor = || iced::widget::text_editor::Action::SelectAll;
        let scrolled = |target| Message::Scrolled(target, iced::Vector::ZERO);
        let messages = vec![
            Message::SearchInputChanged(pane, String::new()),
            Message::SearchInputClicked(pane),
            Message::SearchExecute(pane),
            Message::SearchScopeChanged(pane, SearchScope::Songs),
            Message::SearchProviderChanged(pane, ProviderId::YouTube),
            Message::SearchLoadMore(pane),
            Message::SearchHistorySelected(pane, 0),
            Message::DeleteSearchHistory(pane, 0),
            Message::Browse(pane, ViewKind::Downloads, ProviderId::YouTube),
            Message::ArtistSectionProviderChanged(
                pane,
                ArtistSectionKind::Popular,
                ProviderId::YouTube,
            ),
            Message::ArtistHeaderProviderChanged(pane, ProviderId::YouTube),
            Message::ShowLyrics(pane),
            Message::SetLyricsViewMode(pane, crate::app::LyricsViewMode::Synced),
            Message::SelectLyricsProvider(pane, crate::lyrics::LyricsProvider::LrcLib),
            Message::RefreshLyrics(pane),
            Message::LyricsEditorAction(pane, editor()),
            Message::CopyLyrics(pane),
            Message::SelectLyricLine(pane, 0),
            Message::LyricNoteAction(pane, editor()),
            Message::StartCustomLyricsEdit(pane),
            Message::EditCustomLyrics(pane, String::new()),
            Message::SelectCustomLyrics(pane, String::new()),
            Message::CustomLyricsNameChanged(pane, String::new()),
            Message::CustomLyricsEditorAction(pane, editor()),
            Message::SaveCustomLyrics(pane),
            Message::CancelCustomLyricsEdit(pane),
            Message::DeleteCustomLyrics(pane),
            Message::OpenTranslateDialog(pane),
            Message::NavigateTo(pane, ViewData::default()),
            Message::SaveBrowseAsPlaylist(pane),
            Message::NavigateBack(pane),
            Message::NavigateForward(pane),
            Message::SplitHorizontal(pane),
            Message::SplitVertical(pane),
            Message::ClosePane(pane),
            Message::FocusPane(pane),
            Message::OpenArtist {
                pane,
                id: String::new(),
                name: String::new(),
                source: ProviderId::YouTube,
                url: String::new(),
            },
            scrolled(ScrollTarget::Tracks(pane)),
            scrolled(ScrollTarget::Cards(pane)),
            scrolled(ScrollTarget::CardRow(
                pane,
                crate::app::update::operation::RailKey::Artist(ArtistSectionKind::Albums),
            )),
            Message::LyricsScrolled {
                pane,
                translation_y: 0.0,
                viewport_h: 0.0,
                content_h: 0.0,
            },
            Message::SearchHistoryBoundsCaptured(
                pane,
                crate::app::update::operation::ListGeometry::default(),
            ),
            Message::DragPress(Pressed::Track(pos)),
            Message::TrackRightClicked(pos, Point::ORIGIN),
            Message::PlayTrackAt(pos),
            Message::ToggleTrackLike(pos),
            Message::ContextMenuPlayTrack(pos),
            Message::HoverStart(HoverTarget::Track(pos)),
            Message::HoverEnd(HoverTarget::Track(pos)),
            Message::ContextMenuPlayViaProvider(ProviderId::YouTube, pos),
            Message::CardRightClicked {
                host: ScrollTarget::Cards(pane),
                pane,
                target: card_target(),
                rail: None,
                point: Point::ORIGIN,
            },
        ];
        assert!(!messages.is_empty());
        for msg in messages {
            assert_eq!(msg.pane(), Some(pane), "{msg:?}");
        }

        // Queue/recent rows live in the global panel and carry no real pane.
        assert_eq!(
            Message::PlayTrackAt(TrackPos::new(0, QUEUE_PANE_ID)).pane(),
            None
        );
        assert_eq!(
            Message::PlayTrackAt(TrackPos::new(0, RECENT_PANE_ID)).pane(),
            None
        );
        assert_eq!(scrolled(ScrollTarget::Tracks(QUEUE_PANE_ID)).pane(), None);
        assert_eq!(Message::Tick.pane(), None);
        // The sidebar's library list is not pane-scoped either.
        assert_eq!(scrolled(ScrollTarget::Library).pane(), None);
    }
}
