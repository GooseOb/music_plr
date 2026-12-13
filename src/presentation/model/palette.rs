//! Spotlight-style palette state (`F1` / `?` / `Ctrl+P`): fuzzy search over commands,
//! views, saved library entries and playlists.
//!
//! The same overlay is the `Ctrl+K` playlist picker (`PaletteMode::Playlists`)
//! and the add-to-playlist picker (`PaletteMode::AddToPlaylist`); both narrow
//! the list to playlists, and the latter hands the chosen one to the caller.

use std::borrow::Cow;

use crate::{
    presentation::{
        i18n::Strings,
        model::{
            command::{CommandId, COMMANDS},
            pane::PaneId,
            set_field::{
                clamp_to_bounds, format_number, RowAccent, SetFieldId, SetFieldKind, SET_FIELDS,
            },
            Message, MusicPlayer, ViewData,
        },
    },
    util::FuzzyQuery,
};

/// How many saved library entries the empty-query home screen previews.
const LIBRARY_PREVIEW: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAdd {
    pub indices: Vec<usize>,
    /// Source list: a main pane id, or [`crate::presentation::model::pane::QUEUE_PANE_ID`] /
    /// [`crate::presentation::model::pane::RECENT_PANE_ID`] for the global panel lists.
    pub pane: PaneId,
}

/// What the palette is being used for. `All` is the command/help surface
/// (`F1` / `?` / `Ctrl+P`), `Playlists` is the `Ctrl+K` picker, and `AddToPlaylist` is
/// the context-menu picker that hands the chosen list back to the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum PaletteMode {
    #[default]
    All,
    Playlists,
    AddToPlaylist(PendingAdd),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum PaletteSurface {
    #[default]
    Search,
    Set {
        field: Option<SetFieldId>,
        value: String,
    },
}

impl PaletteSurface {
    /// Whether two surfaces are in the same mode, ignoring the typed value.
    pub(crate) fn same_mode(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Search, Self::Search) => true,
            (Self::Set { field: a, .. }, Self::Set { field: b, .. }) => a == b,
            _ => false,
        }
    }

    pub(crate) fn fields(value: impl Into<String>) -> Self {
        Self::Set {
            field: None,
            value: value.into(),
        }
    }

    pub(crate) fn field(id: SetFieldId, value: impl Into<String>) -> Self {
        Self::Set {
            field: Some(id),
            value: value.into(),
        }
    }

    pub(crate) fn value(&self) -> &str {
        match self {
            Self::Set { value, .. } => value,
            Self::Search => "",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PaletteFilter {
    #[default]
    All,
    Commands,
    Views,
    Library,
    Playlists,
    Set,
}

impl PaletteFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Commands,
        Self::Views,
        Self::Library,
        Self::Playlists,
        Self::Set,
    ];

    pub fn marker(self) -> &'static str {
        match self {
            Self::All => "",
            Self::Commands => ">",
            Self::Views => "^",
            Self::Library => "@",
            Self::Playlists => "#",
            Self::Set => "=",
        }
    }

    pub fn from_marker(marker: char) -> Option<Self> {
        match marker {
            '>' => Some(Self::Commands),
            '^' => Some(Self::Views),
            '@' => Some(Self::Library),
            '#' => Some(Self::Playlists),
            '=' => Some(Self::Set),
            _ => None,
        }
    }

    /// Split a leading mode marker off the query, so the marker is parsed in
    /// exactly one place (the palette input and the row filter both use it).
    pub fn split(text: &str) -> (Option<Self>, &str) {
        text.chars()
            .next()
            .and_then(Self::from_marker)
            .map_or((None, text), |filter| {
                (Some(filter), &text[filter.marker().len()..])
            })
    }

    pub fn group(self) -> Option<PaletteGroup> {
        match self {
            Self::Commands => Some(PaletteGroup::Commands),
            Self::Views => Some(PaletteGroup::Views),
            Self::Library => Some(PaletteGroup::Library),
            Self::Playlists => Some(PaletteGroup::Playlists),
            Self::All | Self::Set => None,
        }
    }

    pub fn title(self, strings: &Strings) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Set => Some(strings.palette_set_fields),
            _ => self.group().map(|group| group.title(strings)),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Palette {
    pub query: String,
    /// Index into the rows [`Palette::rows`] returns; group headers are not
    /// selectable, so this never points at one.
    pub selected: usize,
    pub mode: PaletteMode,
    pub surface: PaletteSurface,
    pub filter: PaletteFilter,
    pub recent: Vec<CommandId>,
    /// Height of the list's viewport, reported by the scrollable. `None` until
    /// the list overflows and the scrollable has laid out, which is exactly
    /// when scrolling is needed.
    pub viewport: Option<f32>,
}

/// Result groups, declared in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PaletteGroup {
    Recent,
    Commands,
    Views,
    Library,
    Playlists,
    SetFields,
    SetValues,
}

impl PaletteGroup {
    pub fn title(self, strings: &Strings) -> &'static str {
        match self {
            Self::Commands => strings.palette_commands,
            Self::Views => strings.palette_views,
            Self::Library => strings.library,
            Self::Playlists => strings.playlists,
            Self::SetFields => strings.palette_set_fields,
            Self::SetValues => strings.palette_set_values,
            Self::Recent => strings.palette_recent,
        }
    }
}

/// The sidebar destinations, offered by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteView {
    Home,
    Downloads,
    Trashbin,
    Settings,
    Stats,
}

impl PaletteView {
    pub const ALL: [PaletteView; 5] = [
        PaletteView::Home,
        PaletteView::Downloads,
        PaletteView::Trashbin,
        PaletteView::Settings,
        PaletteView::Stats,
    ];

    pub fn label(self, strings: &Strings) -> &'static str {
        match self {
            Self::Home => strings.home,
            Self::Downloads => strings.downloads,
            Self::Trashbin => strings.trashbin,
            Self::Settings => strings.settings,
            Self::Stats => strings.stats,
        }
    }

    /// Untranslated synonyms, matched in addition to the localized label.
    pub fn keywords(self) -> &'static str {
        match self {
            Self::Home => "home start landing feed discovery",
            Self::Downloads => "downloads offline saved",
            Self::Trashbin => "trash bin deleted removed",
            Self::Settings => "settings preferences options config",
            Self::Stats => "statistics stats listening plays history charts",
        }
    }

    pub fn message(self, pane: PaneId) -> Message {
        match self {
            Self::Home => Message::NavigateTo(pane, ViewData::new_home()),
            Self::Downloads => Message::NavigateTo(pane, ViewData::new_downloads(Vec::new())),
            Self::Trashbin => Message::NavigateTo(pane, ViewData::new_trashbin()),
            Self::Settings => Message::NavigateTo(pane, ViewData::new_settings()),
            Self::Stats => Message::NavigateTo(pane, ViewData::new_stats()),
        }
    }
}

/// What a row does. Playlists and library entries carry their index into the
/// owning store; the rest resolve to a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteItem {
    Command(CommandId),
    View(PaletteView),
    Library(usize),
    Playlist(usize),
    /// Index into [`MusicPlayer::server_playlist_rows`].
    ServerPlaylist(usize),
    SetField(SetFieldId),
    /// Index into the field's generated options.
    SetValue(SetFieldId, usize),
    SetFree(SetFieldId),
}

impl PaletteItem {
    /// The message that runs this row, for the rows that are plain dispatches.
    /// Playlists and library cards depend on navigation state, so they return
    /// `None` and are resolved by the update handler.
    pub fn message(self, player: &MusicPlayer) -> Option<Message> {
        match self {
            Self::Command(id) => Some(id.message(player)),
            Self::View(view) => Some(view.message(player.session.focused)),
            Self::Library(_)
            | Self::Playlist(_)
            | Self::ServerPlaylist(_)
            | Self::SetField(_)
            | Self::SetValue(_, _)
            | Self::SetFree(_) => None,
        }
    }
}

/// One rendered row: the action plus the text the filter matched. The text
/// borrows from the player or the palette query it was built from.
#[derive(Debug, Clone)]
pub struct PaletteRow<'a> {
    pub item: PaletteItem,
    pub label: Cow<'a, str>,
    /// Trailing hint: the key chord for commands, the provider for saved
    /// library entries, the track count for playlists.
    pub detail: Option<Cow<'a, str>>,
    pub group: PaletteGroup,
    pub score: i32,
    pub accent: Option<RowAccent>,
}

impl<'a> PaletteRow<'a> {
    pub fn new(
        item: PaletteItem,
        label: Cow<'a, str>,
        detail: Option<Cow<'a, str>>,
        group: PaletteGroup,
        score: i32,
    ) -> Self {
        Self {
            item,
            label,
            detail,
            group,
            score,
            accent: None,
        }
    }
}

fn match_score(needle: &FuzzyQuery, label: &str, keywords: &str) -> i32 {
    needle
        .score(label)
        .max(needle.score(keywords).map(|score| score - 1))
        .unwrap_or(0)
}

fn sort_rows(rows: &mut [PaletteRow<'_>]) {
    rows.sort_by_key(|row| (row.group, std::cmp::Reverse(row.score)));
}

impl Palette {
    /// Rows matching the live query, in group order. The view and the keyboard
    /// handlers both read this, so the selection index stays aligned.
    pub fn set_hint(&self, player: &MusicPlayer) -> Cow<'static, str> {
        let strings = player.strings;
        if let PaletteSurface::Set {
            field: Some(id),
            value,
        } = &self.surface
        {
            if id.kind() == SetFieldKind::Numeric {
                let bounds = id.bounds().expect("numeric fields have bounds");
                if let Ok(typed) = value.trim().parse::<f64>() {
                    if typed < bounds.min || bounds.max.is_some_and(|max| typed > max) {
                        let clamped = format_number(clamp_to_bounds(typed, bounds));
                        return Cow::Owned((strings.palette_set_clamped)(&clamped));
                    }
                }
                let min = format_number(bounds.min);
                return Cow::Owned(match bounds.max {
                    Some(max) => (strings.palette_set_range)(&min, &format_number(max)),
                    None => (strings.palette_set_range_open)(&min),
                });
            }
        }
        Cow::Borrowed(strings.palette_set_hint)
    }

    pub fn effective_query(&self) -> &str {
        if self.filter == PaletteFilter::All {
            return &self.query;
        }
        PaletteFilter::split(&self.query).1
    }

    pub fn rows<'a>(&'a self, player: &'a MusicPlayer) -> Vec<PaletteRow<'a>> {
        let mut rows = match &self.surface {
            PaletteSurface::Set { field, value } => Self::set_rows(player, *field, value),
            PaletteSurface::Search => self.search_rows(player),
        };
        sort_rows(&mut rows);
        rows
    }

    #[allow(clippy::too_many_lines)]
    fn search_rows<'a>(&'a self, player: &'a MusicPlayer) -> Vec<PaletteRow<'a>> {
        let strings = player.strings;
        let needle = &FuzzyQuery::new(self.effective_query());
        let home = self.effective_query().trim().is_empty()
            && self.mode == PaletteMode::All
            && self.filter == PaletteFilter::All;
        let recent = if home { &self.recent[..] } else { &[] };
        // The home screen caps the saved library so a large one cannot bury the
        // commands; typed queries keep every match.
        let limit = if self.effective_query().trim().is_empty() {
            LIBRARY_PREVIEW
        } else {
            usize::MAX
        };

        let recent_rows = recent
            .iter()
            .enumerate()
            .filter_map(move |(position, &id)| {
                let command = COMMANDS.iter().find(|command| command.id == id)?;
                Some(PaletteRow::new(
                    PaletteItem::Command(id),
                    Cow::Borrowed((command.label)(strings)),
                    (!command.keys.is_empty()).then_some(Cow::Borrowed(command.keys)),
                    PaletteGroup::Recent,
                    i32::try_from(recent.len() - position).unwrap_or(i32::MAX),
                ))
            });
        let commands = COMMANDS.iter().filter_map(move |command| {
            if recent.contains(&command.id) {
                return None;
            }
            let label = (command.label)(strings);
            if !needle.matches(label) && !needle.matches(command.keywords) {
                return None;
            }
            Some(PaletteRow::new(
                PaletteItem::Command(command.id),
                Cow::Borrowed(label),
                (!command.keys.is_empty()).then_some(Cow::Borrowed(command.keys)),
                PaletteGroup::Commands,
                match_score(needle, label, command.keywords),
            ))
        });
        let views = PaletteView::ALL.iter().filter_map(move |&view| {
            let label = view.label(strings);
            if !needle.matches(label) && !needle.matches(view.keywords()) {
                return None;
            }
            Some(PaletteRow::new(
                PaletteItem::View(view),
                Cow::Borrowed(label),
                None,
                PaletteGroup::Views,
                match_score(needle, label, view.keywords()),
            ))
        });
        let library = player
            .library
            .items
            .iter()
            .enumerate()
            .rev()
            .take(limit)
            .filter_map(move |(index, item)| {
                if !needle.matches(&item.title) {
                    return None;
                }
                Some(PaletteRow::new(
                    PaletteItem::Library(index),
                    Cow::Borrowed(&item.title),
                    Some(strings.provider(item.provider)),
                    PaletteGroup::Library,
                    needle.score(&item.title).unwrap_or(0),
                ))
            });
        let playlists =
            player
                .playlists
                .playlists
                .iter()
                .enumerate()
                .filter_map(move |(index, playlist)| {
                    if !needle.matches(&playlist.name) {
                        return None;
                    }
                    Some(PaletteRow::new(
                        PaletteItem::Playlist(index),
                        Cow::Borrowed(&playlist.name),
                        Some(Cow::Owned(playlist.tracks.len().to_string())),
                        PaletteGroup::Playlists,
                        needle.score(&playlist.name).unwrap_or(0),
                    ))
                });
        let server = player
            .server_playlist_rows()
            .into_iter()
            .enumerate()
            .filter_map(move |(index, (provider, entry))| {
                if !needle.matches(&entry.name) {
                    return None;
                }
                Some(PaletteRow::new(
                    PaletteItem::ServerPlaylist(index),
                    Cow::Borrowed(&entry.name),
                    Some(Cow::Owned(format!(
                        "{} \u{00b7} {}",
                        entry.track_count,
                        strings.provider(provider)
                    ))),
                    PaletteGroup::Playlists,
                    needle.score(&entry.name).unwrap_or(0),
                ))
            });

        recent_rows
            .chain(commands)
            .chain(views)
            .chain(library)
            .chain(playlists)
            .chain(server)
            .filter(|row| {
                (self.filter == PaletteFilter::All || self.filter.group() == Some(row.group))
                    && (self.mode == PaletteMode::All
                        || !matches!(
                            row.group,
                            PaletteGroup::Commands | PaletteGroup::Views | PaletteGroup::Library
                        ))
            })
            .collect()
    }

    fn set_rows<'a>(
        player: &'a MusicPlayer,
        field: Option<SetFieldId>,
        value: &'a str,
    ) -> Vec<PaletteRow<'a>> {
        let strings = player.strings;
        let needle = FuzzyQuery::new(value);
        let mut rows = Vec::new();
        match field {
            None => {
                for candidate in SET_FIELDS {
                    let label = (candidate.label)(strings);
                    if needle.matches(label) || needle.matches(candidate.keywords) {
                        rows.push(PaletteRow {
                            item: PaletteItem::SetField(candidate.id),
                            label: Cow::Borrowed(label),
                            detail: candidate.current.and_then(|current| current(player)),
                            accent: candidate.id.accent(player),
                            group: PaletteGroup::SetFields,
                            score: match_score(&needle, label, candidate.keywords),
                        });
                    }
                }
            }
            Some(id) if id.kind() == SetFieldKind::Options => {
                for (index, option) in id.options(player).into_iter().enumerate() {
                    if needle.matches(&option.label) || needle.matches(&option.value) {
                        let score = needle
                            .score(&option.label)
                            .max(needle.score(&option.value))
                            .unwrap_or(0);
                        rows.push(PaletteRow {
                            item: PaletteItem::SetValue(id, index),
                            label: option.label,
                            detail: option.detail,
                            group: PaletteGroup::SetValues,
                            score,
                            accent: option.accent,
                        });
                    }
                }
            }
            Some(id) => {
                if !value.trim().is_empty() {
                    rows.push(PaletteRow {
                        item: PaletteItem::SetFree(id),
                        label: Cow::Borrowed(value),
                        detail: Some(Cow::Borrowed(strings.palette_set_hint)),
                        group: PaletteGroup::SetValues,
                        score: 100,
                        accent: None,
                    });
                }
            }
        }
        rows
    }

    /// Scroll offset that centers the selected row in a `viewport`-tall list,
    /// clamped to the scrollable range. `None` when the selection has no row
    /// (nothing matched) or the viewport height isn't known yet.
    pub fn scroll_target(&self, rows: &[PaletteRow<'_>], viewport: f32) -> Option<f32> {
        if self.selected >= rows.len() {
            return None;
        }
        let row_center =
            row_top(rows, self.selected) + crate::presentation::theme::PALETTE_ROW_HEIGHT / 2.0;
        let max = (content_height(rows) - viewport).max(0.0);
        Some((row_center - viewport / 2.0).clamp(0.0, max))
    }
}

/// Top edge of row `index` in list coordinates. Rows and group headers are
/// pinned to the heights the view gives them, so the offset can be computed
/// without measuring the rendered list.
fn row_top(rows: &[PaletteRow<'_>], index: usize) -> f32 {
    let mut y = 0.0;
    let mut group = None;
    for (pos, row) in rows.iter().enumerate() {
        if group != Some(row.group) {
            y += crate::presentation::theme::PALETTE_HEADER_HEIGHT
                + crate::presentation::theme::SPACING_XS;
            group = Some(row.group);
        }
        if pos == index {
            return y;
        }
        y +=
            crate::presentation::theme::PALETTE_ROW_HEIGHT + crate::presentation::theme::SPACING_XS;
    }
    y
}

/// Height of the whole rendered list: headers, rows and the gaps between them.
fn content_height(rows: &[PaletteRow<'_>]) -> f32 {
    let mut y = 0.0;
    let mut group = None;
    for row in rows {
        if group != Some(row.group) {
            y += crate::presentation::theme::PALETTE_HEADER_HEIGHT
                + crate::presentation::theme::SPACING_XS;
            group = Some(row.group);
        }
        y +=
            crate::presentation::theme::PALETTE_ROW_HEIGHT + crate::presentation::theme::SPACING_XS;
    }
    (y - crate::presentation::theme::SPACING_XS).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::catalog::ProviderId,
        infrastructure::data::{config, library::Card, playlists::Playlist},
    };

    fn player() -> MusicPlayer {
        let mut p = MusicPlayer::new_with(config::Config::default());
        p.server_playlists.entries.clear();
        p.playlists.playlists = vec![
            Playlist {
                name: "Chill".into(),
                tracks: Vec::new(),
            },
            Playlist {
                name: "Focus".into(),
                tracks: Vec::new(),
            },
        ];
        p.library.items = vec![Card::new(
            crate::infrastructure::data::library::LibraryItem {
                kind: crate::infrastructure::data::library::LibraryKind::Album,
                id: "a1".into(),
                title: "Blue Train".into(),
                thumbnail: String::new(),
                provider: ProviderId::YouTube,
                url: String::new(),
            },
        )];
        p
    }

    fn palette(query: &str) -> Palette {
        Palette {
            query: query.into(),
            ..Default::default()
        }
    }

    #[test]
    fn empty_query_lists_every_group_in_order() {
        let p = player();
        let pal = palette("");
        let rows = pal.rows(&p);
        let groups: Vec<_> = rows.iter().map(|r| r.group).collect();
        assert_eq!(
            groups.first().copied(),
            Some(PaletteGroup::Commands),
            "{groups:?}"
        );
        assert!(groups.contains(&PaletteGroup::Views));
        assert!(groups.contains(&PaletteGroup::Library));
        assert_eq!(groups.last().copied(), Some(PaletteGroup::Playlists));
        // Groups are contiguous: a later group never reappears after another.
        let mut seen = Vec::new();
        for group in &groups {
            if seen.last() != Some(group) {
                assert!(!seen.contains(group), "group {group:?} is not contiguous");
                seen.push(*group);
            }
        }
    }

    #[test]
    fn on_and_off_states_get_opposite_accents() {
        let mut p = player();
        p.config.volume_normalization = false;
        let mut pal = palette("");
        pal.surface = PaletteSurface::fields("");
        let rows = pal.rows(&p);
        let field = rows
            .iter()
            .find(|row| row.item == PaletteItem::SetField(SetFieldId::VolumeNormalization))
            .expect("the field is listed");
        assert_eq!(field.accent, Some(RowAccent::OffDetail));

        pal.surface = PaletteSurface::field(SetFieldId::VolumeNormalization, "");
        let rows = pal.rows(&p);
        let option = |label: &str| {
            rows.iter()
                .find(|row| row.label == label)
                .and_then(|row| row.accent)
        };
        assert_eq!(option(p.strings.pal_set_on), Some(RowAccent::OnLabel));
        assert_eq!(option(p.strings.pal_set_off), Some(RowAccent::OffLabel));
    }

    #[test]
    fn numeric_hints_show_the_range_and_a_clamp_warning() {
        let p = player();
        let mut pal = palette("");
        pal.surface = PaletteSurface::Set {
            field: Some(SetFieldId::Volume),
            value: String::new(),
        };
        let range = pal.set_hint(&p);
        assert!(range.contains("100"), "{range}");

        pal.surface = PaletteSurface::Set {
            field: Some(SetFieldId::Volume),
            value: "150".into(),
        };
        let warning = pal.set_hint(&p);
        assert!(warning.contains("100"), "{warning}");
        assert_ne!(range, warning);
    }

    #[test]
    fn a_mode_prefix_is_not_part_of_the_search_text() {
        let p = player();
        let mut pal = palette("#chil");
        pal.filter = PaletteFilter::Playlists;
        let rows = pal.rows(&p);
        assert_eq!(
            rows.iter().map(|row| row.item).collect::<Vec<_>>(),
            vec![PaletteItem::Playlist(0)]
        );
    }

    #[test]
    fn rows_are_ranked_within_their_group() {
        let p = player();
        let pal = palette("play");
        let rows = pal.rows(&p);
        let scores: Vec<_> = rows
            .iter()
            .filter(|row| row.group == PaletteGroup::Commands)
            .map(|row| row.score)
            .collect();
        assert!(
            scores.windows(2).all(|pair| pair[0] >= pair[1]),
            "{scores:?}"
        );
    }

    #[test]
    fn recent_commands_get_their_own_group() {
        let p = player();
        let mut pal = palette("");
        pal.recent = vec![CommandId::PlayPause, CommandId::NextTrack];
        let rows = pal.rows(&p);
        assert_eq!(
            rows.first().map(|row| row.group),
            Some(PaletteGroup::Recent)
        );
        let commands: Vec<_> = rows
            .iter()
            .filter(|row| row.group == PaletteGroup::Commands)
            .map(|row| row.item)
            .collect();
        assert!(!commands.contains(&PaletteItem::Command(CommandId::PlayPause)));
    }

    #[test]
    fn filter_narrows_the_offered_groups() {
        let p = player();
        let mut pal = palette("");
        pal.filter = PaletteFilter::Playlists;
        let rows = pal.rows(&p);
        assert!(rows.iter().all(|row| row.group == PaletteGroup::Playlists));
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn keywords_find_a_command_its_label_does_not_name() {
        let p = player();
        let pal = palette("lyrics");
        let rows = pal.rows(&p);
        assert_eq!(
            rows.iter().map(|r| r.item).collect::<Vec<_>>(),
            vec![PaletteItem::Command(CommandId::ShowLyrics)]
        );
    }

    #[test]
    fn playlists_filter_by_name() {
        let p = player();
        let pal = palette("chil");
        let rows = pal.rows(&p);
        assert_eq!(
            rows.iter().map(|r| r.item).collect::<Vec<_>>(),
            vec![PaletteItem::Playlist(0)]
        );
    }

    #[test]
    fn pending_add_offers_only_playlists() {
        let p = player();
        let mut palette = palette("");
        palette.mode = PaletteMode::AddToPlaylist(PendingAdd {
            indices: vec![0],
            pane: p.session.focused,
        });
        let rows = palette.rows(&p);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.group == PaletteGroup::Playlists));
    }

    #[test]
    fn playlist_picker_offers_only_playlists() {
        let p = player();
        let mut palette = palette("");
        palette.mode = PaletteMode::Playlists;
        let rows = palette.rows(&p);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.group == PaletteGroup::Playlists));
    }

    #[test]
    fn scroll_target_centers_the_selected_row() {
        let p = player();
        let source = palette("");
        let rows = source.rows(&p);
        let mut selected = palette("");
        let viewport = 120.0;

        selected.selected = 3;
        let center = row_top(&rows, 3) + crate::presentation::theme::PALETTE_ROW_HEIGHT / 2.0
            - viewport / 2.0;
        let target = selected.scroll_target(&rows, viewport).expect("a row");
        assert!((target - center).abs() < 0.01, "{target} != {center}");

        // The last row can't scroll past the end of the list.
        selected.selected = rows.len() - 1;
        let target = selected.scroll_target(&rows, viewport).expect("a row");
        assert!((target - (content_height(&rows) - viewport)).abs() < 0.01);

        // A list that fits never scrolls, and an empty one has no target.
        selected.selected = 0;
        let target = selected.scroll_target(&rows, 10_000.0).expect("a row");
        assert!(target.abs() < 0.01, "{target} != 0");
        assert!(selected.scroll_target(&[], viewport).is_none());
    }
}
