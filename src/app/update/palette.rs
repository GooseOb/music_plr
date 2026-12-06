//! Palette lifecycle: opening it (full, playlist picker or add-to-playlist),
//! filtering, keyboard stepping and running the selected row.

use iced::widget::operation;

use super::{Message, MusicPlayer, Task};
use crate::{
    app::{
        command::CommandId,
        palette::{
            Palette, PaletteFilter, PaletteItem, PaletteMode, PaletteRow, PaletteSurface,
            PendingAdd,
        },
        set_field::SetFieldId,
        Dialog, ViewKind,
    },
    data::palette_state::PaletteState,
};

impl MusicPlayer {
    pub fn open_palette(&mut self) -> Task<Message> {
        self.open_palette_mode(PaletteMode::All)
    }

    pub fn open_playlist_picker(&mut self) -> Task<Message> {
        self.open_palette_mode(PaletteMode::Playlists)
    }

    fn open_palette_mode(&mut self, mode: PaletteMode) -> Task<Message> {
        let history = self.palette_state.queries().to_vec();
        let recent = self
            .palette_state
            .commands()
            .iter()
            .filter_map(|token| CommandId::from_token(token))
            .collect();

        self.dialog = Some(Dialog::Palette(Palette {
            mode,
            recent,
            history,
            ..Default::default()
        }));
        self.enter_palette_state(PaletteSurface::Search, PaletteFilter::All, String::new())
    }

    fn enter_palette_state(
        &mut self,
        surface: PaletteSurface,
        filter: PaletteFilter,
        query: String,
    ) -> Task<Message> {
        if let Some(Dialog::Palette(palette)) = &mut self.dialog {
            palette.surface = surface;
            palette.filter = filter;
            palette.query = query;
            palette.selected = 0;
        }
        self.drag.claim_keyboard_hover();
        Task::batch([
            self.scroll_palette_to_selected(),
            operation::focus::<Message>(crate::app::ui::palette_input_id()),
        ])
    }

    pub fn open_playlist_add(&mut self, pending: PendingAdd) -> Task<Message> {
        self.open_palette_mode(PaletteMode::AddToPlaylist(pending))
    }

    /// The live rows, recomputed from the palette's query and the stores it
    /// searches. The view and the keyboard handlers both go through here so
    /// the selection index can't drift from what is drawn.
    pub(crate) fn palette_rows(&self) -> Vec<PaletteRow<'_>> {
        match &self.dialog {
            Some(Dialog::Palette(palette)) => palette.rows(self),
            _ => Vec::new(),
        }
    }

    pub fn step_palette(&mut self, dir: isize) -> Task<Message> {
        let len = self.palette_rows().len();
        if len == 0 {
            return Task::none();
        }
        self.drag.claim_keyboard_hover();
        let mut recalled = false;
        if let Some(Dialog::Palette(palette)) = &mut self.dialog {
            if palette.surface == PaletteSurface::Search && palette.filter == PaletteFilter::All {
                let next_pos = if dir < 0
                    && palette.selected == 0
                    && palette.history_pos < palette.history.len()
                {
                    Some(palette.history_pos + 1)
                } else if dir > 0 && palette.selected + 1 == len && palette.history_pos > 0 {
                    Some(palette.history_pos - 1)
                } else {
                    None
                };
                if let Some(pos) = next_pos {
                    let query = if pos == 0 {
                        String::new()
                    } else {
                        palette.history[pos - 1].clone()
                    };
                    let (surface, filter) =
                        parse_query(&query, &palette.surface, palette.filter, &palette.mode);
                    palette.query = query;
                    palette.surface = surface;
                    palette.filter = filter;
                    palette.history_pos = pos;
                    palette.selected = 0;
                    recalled = true;
                }
            }
        }
        if recalled {
            return self.scroll_palette_to_selected();
        }
        if let Some(Dialog::Palette(palette)) = &mut self.dialog {
            palette.selected = ((palette.selected.cast_signed() + dir)
                .rem_euclid(len.cast_signed()))
            .cast_unsigned();
        }
        self.scroll_palette_to_selected()
    }

    pub fn move_palette_to(&mut self, first: bool) -> Task<Message> {
        let len = self.palette_rows().len();
        if len == 0 {
            return Task::none();
        }
        self.drag.claim_keyboard_hover();
        if let Some(Dialog::Palette(palette)) = &mut self.dialog {
            palette.selected = if first { 0 } else { len - 1 };
        }
        self.scroll_palette_to_selected()
    }

    /// Replace the query and reset the selection to the first row. Typing owns
    /// the selection, so scroll echoes under the stationary cursor can't move
    /// it.
    pub fn palette_input(&mut self, query: String) -> Task<Message> {
        self.drag.claim_keyboard_hover();
        let mut refocus = Task::none();
        if let Some(Dialog::Palette(palette)) = &mut self.dialog {
            let (surface, filter) =
                parse_query(&query, &palette.surface, palette.filter, &palette.mode);
            if !palette.surface.same_mode(&surface) || palette.filter != filter {
                refocus = operation::focus::<Message>(crate::app::ui::palette_input_id());
            }
            palette.query = query;
            palette.surface = surface;
            palette.filter = filter;
            palette.selected = 0;
            palette.history_pos = 0;
        }
        Task::batch([self.scroll_palette_to_selected(), refocus])
    }

    /// Back out of the `=` set mode one level before closing the dialog.
    /// Returns `None` when the dialog should fall through to normal Escape.
    pub fn palette_escape(&mut self) -> Option<Task<Message>> {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return None;
        };
        match &palette.surface {
            PaletteSurface::Set { field: Some(_), .. } => {
                Some((PaletteSurface::fields(""), PaletteFilter::Set, "=".into()))
            }
            PaletteSurface::Set { field: None, .. } => {
                Some((PaletteSurface::Search, PaletteFilter::All, String::new()))
            }
            PaletteSurface::Search if palette.filter != PaletteFilter::All => {
                Some((PaletteSurface::Search, PaletteFilter::All, String::new()))
            }
            PaletteSurface::Search => None,
        }
        .map(|(surface, filter, query)| self.enter_palette_state(surface, filter, query))
    }

    /// Tab completion: commit the selected field, or fill the selected option's
    /// value without applying it.
    pub fn complete_palette(&mut self) -> Task<Message> {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return Task::none();
        };
        let Some(row) = self.palette_rows().into_iter().nth(palette.selected) else {
            return Task::none();
        };
        match row.item {
            PaletteItem::SetField(id) => self.commit_set_field(id, ""),
            PaletteItem::SetValue(id, index) => {
                let Some(option) = id.options(self).into_iter().nth(index) else {
                    return Task::none();
                };
                let surface = PaletteSurface::field(id, option.value.clone());
                let query = format!("={} {}", id.id(), option.value);
                self.enter_palette_state(surface, PaletteFilter::Set, query)
            }
            PaletteItem::SetFree(id) => {
                let value = palette.surface.value().to_string();
                self.apply_set_value(id, &value)
            }
            _ => Task::none(),
        }
    }

    fn commit_set_field(&mut self, id: SetFieldId, value: &str) -> Task<Message> {
        let surface = PaletteSurface::field(id, value);
        let query = format!("={} ", id.id());
        self.enter_palette_state(surface, PaletteFilter::Set, query)
    }

    fn apply_set_value(&mut self, id: SetFieldId, value: &str) -> Task<Message> {
        let Some(message) = id.message(value, self) else {
            self.notify_error(self.strings.palette_set_invalid);
            return Task::none();
        };
        self.dialog = None;
        Task::done(message)
    }

    pub fn palette_tab(&mut self, dir: isize) -> Task<Message> {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return Task::none();
        };
        if palette.mode != PaletteMode::All {
            return Task::none();
        }
        match &palette.surface {
            PaletteSurface::Search => self.cycle_palette_filter(dir),
            PaletteSurface::Set { field: None, value } if dir < 0 || value.is_empty() => {
                self.cycle_palette_filter(dir)
            }
            PaletteSurface::Set { .. } => self.complete_palette(),
        }
    }

    pub fn cycle_palette_filter(&mut self, dir: isize) -> Task<Message> {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return Task::none();
        };
        let modes = PaletteFilter::ALL;
        let pos = modes
            .iter()
            .position(|&mode| mode == palette.filter)
            .unwrap_or(0);
        let next = modes[(pos.cast_signed() + dir).rem_euclid(modes.len().cast_signed()) as usize];
        let surface = if next == PaletteFilter::Set {
            PaletteSurface::fields("")
        } else {
            PaletteSurface::Search
        };
        let query = next.marker().into();
        self.enter_palette_state(surface, next, query)
    }

    /// Record the list's viewport height, reported by the scrollable once the
    /// content overflows (the only time scrolling is possible).
    pub fn palette_viewport(&mut self, height: f32) {
        if let Some(Dialog::Palette(palette)) = &mut self.dialog {
            palette.viewport = Some(height);
        }
    }

    /// Center the selected row in the list. Called wherever the selection
    /// moves by keyboard, and when a new query resets it to the first row.
    pub(crate) fn scroll_palette_to_selected(&self) -> Task<Message> {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return Task::none();
        };
        let Some(viewport) = palette.viewport else {
            return Task::none();
        };
        let Some(y) = palette.scroll_target(&palette.rows(self), viewport) else {
            return Task::none();
        };
        operation::scroll_to::<Message>(
            crate::app::ui::palette_list_id(),
            operation::AbsoluteOffset { x: 0.0, y },
        )
    }

    /// Move the selection to the row under the mouse, unless keyboard
    /// navigation owns it.
    pub fn hover_palette(&mut self, pos: usize) {
        if !self.drag.accept_mouse_hover() {
            return;
        }
        if let Some(Dialog::Palette(palette)) = &mut self.dialog {
            palette.selected = pos;
        }
    }

    pub fn confirm_palette(&mut self, play: bool) -> Task<Message> {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return Task::none();
        };
        let selected = palette.selected;
        self.run_palette_row(selected, play)
    }

    fn remember_palette_query(&mut self) {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return;
        };
        if palette.surface == PaletteSurface::Search && !palette.effective_query().trim().is_empty()
        {
            let query = palette.query.clone();
            let max = self.config.max_search_history_stored;
            self.palette_state.push_query(query, max);
        }
    }

    /// Run row `index`: commands and views close the palette and re-enter the
    /// update loop with the message that does the work, playlists and saved
    /// cards go through the navigation paths that already exist.
    pub fn run_palette_row(&mut self, index: usize, play: bool) -> Task<Message> {
        let Some(Dialog::Palette(palette)) = &self.dialog else {
            return Task::none();
        };
        let Some(row) = palette.rows(self).into_iter().nth(index) else {
            return Task::none();
        };
        let item = row.item;
        let mode = palette.mode.clone();
        let value = palette.surface.value().to_string();
        if let PaletteMode::AddToPlaylist(add) = mode {
            match item {
                PaletteItem::Playlist(playlist) => {
                    self.remember_palette_query();
                    self.dialog = None;
                    self.handle_add_to_playlist(add.pane, playlist, &add.indices);
                }
                PaletteItem::ServerPlaylist(index) => {
                    if let Some(entry) = self
                        .server_playlist_rows()
                        .get(index)
                        .map(|(_, entry)| entry.target())
                    {
                        self.remember_palette_query();
                        self.dialog = None;
                        let tracks = self.get_tracks_at(&add.indices, add.pane);
                        return self.add_tracks_to_server_playlist(entry, tracks);
                    }
                }
                _ => return Task::none(),
            }
            return Task::none();
        }

        match item {
            PaletteItem::Playlist(playlist) => {
                self.remember_palette_query();
                self.dialog = None;
                if play {
                    self.handle_open_and_play_playlist(playlist)
                } else {
                    self.handle_select_playlist(playlist)
                }
            }
            PaletteItem::ServerPlaylist(index) => {
                let Some((target, name)) = self
                    .server_playlist_rows()
                    .get(index)
                    .map(|(_, entry)| (entry.target(), entry.name.clone()))
                else {
                    return Task::none();
                };
                self.remember_palette_query();
                self.dialog = None;
                let pane = self.session.focused;
                self.open_server_playlist(pane, target, &name, play)
            }
            PaletteItem::Library(index) => {
                let Some(item) = self.library.items.get(index).cloned() else {
                    return Task::none();
                };
                self.remember_palette_query();
                self.dialog = None;
                let pane = self.session.focused;
                let target = ViewKind::from(item.as_ref());
                self.open_card(pane, &target)
            }
            PaletteItem::SetField(id) => self.commit_set_field(id, ""),
            PaletteItem::SetValue(id, index) => {
                let Some(option) = id.options(self).into_iter().nth(index) else {
                    return Task::none();
                };
                self.apply_set_value(id, &option.value)
            }
            PaletteItem::SetFree(id) => self.apply_set_value(id, &value),
            PaletteItem::Command(id) => {
                self.remember_palette_query();
                self.palette_state
                    .push_command(id.token().to_string(), PaletteState::MAX_COMMANDS);
                self.dialog = None;
                Task::done(id.message(self))
            }
            item @ PaletteItem::View(_) => {
                let Some(message) = item.message(self) else {
                    return Task::none();
                };
                self.remember_palette_query();
                self.dialog = None;
                Task::done(message)
            }
        }
    }
}

fn parse_query(
    text: &str,
    previous: &PaletteSurface,
    previous_filter: PaletteFilter,
    mode: &PaletteMode,
) -> (PaletteSurface, PaletteFilter) {
    if *mode != PaletteMode::All {
        return (PaletteSurface::Search, PaletteFilter::All);
    }
    match PaletteFilter::split(text).0 {
        Some(PaletteFilter::Set) => (parse_surface(text, previous), PaletteFilter::Set),
        Some(filter) => (PaletteSurface::Search, filter),
        None => (
            PaletteSurface::Search,
            if text.is_empty() || previous_filter == PaletteFilter::Set {
                PaletteFilter::All
            } else {
                previous_filter
            },
        ),
    }
}

fn parse_surface(text: &str, previous: &PaletteSurface) -> PaletteSurface {
    let Some(rest) = text.strip_prefix('=') else {
        return PaletteSurface::Search;
    };
    let trimmed = rest.trim();
    if let PaletteSurface::Set {
        field: Some(id), ..
    } = previous
    {
        if let Some(value) = trimmed
            .strip_prefix(id.id())
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            return PaletteSurface::field(*id, value.trim());
        }
    }
    if let Some(id) = SetFieldId::parse(trimmed) {
        return PaletteSurface::field(id, "");
    }
    if let Some((head, tail)) = trimmed
        .split_once(char::is_whitespace)
        .filter(|_| !SetFieldId::is_partial(trimmed))
    {
        if let Some(id) = SetFieldId::parse(head) {
            return PaletteSurface::field(id, tail.trim());
        }
    }
    PaletteSurface::fields(trimmed)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::data::{config, playlists::Playlist};

    fn player() -> MusicPlayer {
        let mut p = MusicPlayer::new_with(config::Config::default());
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
        p
    }

    fn dialog_palette(p: &MusicPlayer) -> &Palette {
        match &p.dialog {
            Some(Dialog::Palette(palette)) => palette,
            _ => panic!("the palette stays open"),
        }
    }

    fn selected(p: &MusicPlayer) -> usize {
        match &p.dialog {
            Some(Dialog::Palette(palette)) => palette.selected,
            _ => panic!("the palette is open"),
        }
    }

    fn expire_hover_guard(p: &mut MusicPlayer) {
        p.drag.hover_guard_until = Some(
            Instant::now()
                .checked_sub(Duration::from_millis(1))
                .unwrap(),
        );
    }

    #[test]
    fn keyboard_stepping_owns_the_selection_until_the_mouse_reclaims_it() {
        let mut p = player();
        let _ = p.open_playlist_picker();
        p.drag.claim_mouse();

        let _ = p.step_palette(1);
        assert_eq!(selected(&p), 1);
        assert!(p.drag.is_hover_controlled);

        // A scroll echo reports the row that slid under the cursor; it must
        // not undo the keyboard step.
        p.hover_palette(0);
        assert_eq!(selected(&p), 1);

        // Once the grace window has passed, a real mouse report wins.
        expire_hover_guard(&mut p);
        p.hover_palette(0);
        assert_eq!(selected(&p), 0);
        assert!(!p.drag.is_hover_controlled);
    }

    #[test]
    fn prefixes_choose_a_mode() {
        let mut p = player();
        let _ = p.open_palette();
        for (query, expected) in [
            (">", PaletteFilter::Commands),
            ("^", PaletteFilter::Views),
            ("#", PaletteFilter::Playlists),
            ("@", PaletteFilter::Library),
        ] {
            let _ = p.palette_input(query.into());
            assert_eq!(dialog_palette(&p).filter, expected, "{query}");
        }
        let _ = p.palette_input("=".into());
        let palette = dialog_palette(&p);
        assert_eq!(palette.filter, PaletteFilter::Set);
        assert!(matches!(
            palette.surface,
            PaletteSurface::Set { field: None, .. }
        ));
    }

    #[test]
    fn tab_cycles_every_mode_including_set() {
        let mut p = player();
        let _ = p.open_palette();
        let expected = [
            (PaletteFilter::Commands, ">"),
            (PaletteFilter::Views, "^"),
            (PaletteFilter::Library, "@"),
            (PaletteFilter::Playlists, "#"),
            (PaletteFilter::Set, "="),
            (PaletteFilter::All, ""),
        ];
        for (mode, marker) in expected {
            let _ = p.palette_tab(1);
            let palette = dialog_palette(&p);
            assert_eq!(palette.filter, mode);
            assert_eq!(palette.query, marker);
        }
    }

    #[test]
    fn up_at_the_top_recalls_palette_queries() {
        let mut p = player();
        let _ = p.open_palette();
        if let Some(Dialog::Palette(palette)) = &mut p.dialog {
            palette.history = vec!["chill".into(), "focus".into()];
        }
        let _ = p.step_palette(-1);
        let palette = dialog_palette(&p);
        assert_eq!(palette.query, "chill");
        assert_eq!(palette.history_pos, 1);
        let _ = p.step_palette(-1);
        let palette = dialog_palette(&p);
        assert_eq!(palette.query, "focus");
        assert_eq!(palette.history_pos, 2);
        let _ = p.move_palette_to(false);
        let _ = p.step_palette(1);
        let palette = dialog_palette(&p);
        assert_eq!(palette.query, "chill");
        assert_eq!(palette.history_pos, 1);
        let _ = p.move_palette_to(false);
        let _ = p.step_palette(1);
        let palette = dialog_palette(&p);
        assert_eq!(palette.query, "");
        assert_eq!(palette.history_pos, 0);
    }

    #[test]
    fn palette_queries_follow_the_configured_history_cap() {
        let mut p = player();
        p.config.max_search_history_stored = 1;
        for query in ["chil", "focus"] {
            let _ = p.open_palette();
            let _ = p.palette_input(query.into());
            let _ = p.confirm_palette(false);
        }
        assert_eq!(p.palette_state.queries(), &["focus"]);
    }

    #[test]
    fn typing_resets_history_recall_to_the_newest_query() {
        let mut p = player();
        let _ = p.open_palette();
        if let Some(Dialog::Palette(palette)) = &mut p.dialog {
            palette.history = vec!["chill".into()];
            palette.history_pos = 1;
        }
        let _ = p.palette_input("focus".into());
        let _ = p.step_palette(-1);
        assert_eq!(dialog_palette(&p).query, "chill");
    }

    #[test]
    fn escape_clears_the_filter_marker() {
        let mut p = player();
        let _ = p.open_palette();
        let _ = p.palette_input("#chil".into());
        assert!(p.palette_escape().is_some());
        let palette = dialog_palette(&p);
        assert_eq!(palette.query, "");
        assert_eq!(palette.filter, PaletteFilter::All);
    }

    #[test]
    fn picker_modes_ignore_markers_and_tab() {
        let mut p = player();
        let _ = p.open_playlist_picker();
        let _ = p.palette_input("#chil".into());
        let palette = dialog_palette(&p);
        assert_eq!(palette.filter, PaletteFilter::All);
        assert_eq!(palette.query, "#chil");
        let _ = p.palette_tab(1);
        assert_eq!(dialog_palette(&p).filter, PaletteFilter::All);
    }

    #[test]
    fn partial_set_field_is_recognized_and_committed() {
        let mut p = player();
        let _ = p.open_palette();
        let _ = p.palette_input("= vol".into());
        let rows = p.palette_rows();
        assert!(
            rows.iter()
                .any(|row| row.item == PaletteItem::SetField(SetFieldId::Volume)),
            "{rows:?}"
        );
        let _ = p.confirm_palette(false);
        let palette = dialog_palette(&p);
        assert_eq!(
            palette.surface,
            PaletteSurface::Set {
                field: Some(SetFieldId::Volume),
                value: String::new()
            }
        );
        assert_eq!(palette.query, "=volume ");
    }

    #[test]
    fn typed_text_is_never_rewritten() {
        let mut p = player();
        let _ = p.open_palette();
        for query in ["=", "=vol", "=volume", "= volume 50", ">chil"] {
            let _ = p.palette_input(query.into());
            assert_eq!(dialog_palette(&p).query, query);
        }
    }

    #[test]
    fn a_partially_typed_multiword_field_stays_a_field_query() {
        let mut p = player();
        let _ = p.open_palette();
        let _ = p.palette_input("= volume norm".into());
        let palette = dialog_palette(&p);
        assert!(matches!(
            palette.surface,
            PaletteSurface::Set { field: None, .. }
        ));
        assert!(p
            .palette_rows()
            .iter()
            .any(|row| row.item == PaletteItem::SetField(SetFieldId::VolumeNormalization)));
    }

    #[test]
    fn tab_completes_a_field_and_an_option_value() {
        let mut p = player();
        let _ = p.open_palette();
        let _ = p.palette_input("= them".into());
        let _ = p.complete_palette();
        let palette = dialog_palette(&p);
        assert_eq!(
            palette.surface,
            PaletteSurface::Set {
                field: Some(SetFieldId::Theme),
                value: String::new()
            }
        );

        let _ = p.palette_input("= theme lig".into());
        let _ = p.complete_palette();
        let palette = dialog_palette(&p);
        assert_eq!(
            palette.surface,
            PaletteSurface::Set {
                field: Some(SetFieldId::Theme),
                value: "light".into()
            }
        );
        assert_eq!(palette.query, "=theme light");
    }

    #[test]
    fn escape_backs_out_of_a_set_field_before_closing() {
        let mut p = player();
        let _ = p.open_palette();
        let _ = p.palette_input("= volume".into());
        assert!(p.palette_escape().is_some());
        let palette = dialog_palette(&p);
        assert_eq!(palette.query, "=");
        assert_eq!(
            palette.surface,
            PaletteSurface::Set {
                field: None,
                value: String::new()
            }
        );
        assert!(p.palette_escape().is_some());
        let palette = dialog_palette(&p);
        assert_eq!(palette.surface, PaletteSurface::Search);
        assert_eq!(palette.filter, PaletteFilter::All);
        assert!(p.palette_escape().is_none());
    }

    #[test]
    fn invalid_set_value_keeps_the_palette_open_and_notifies() {
        let mut p = player();
        let _ = p.open_palette();
        let _ = p.palette_input("= volume abc".into());
        let _ = p.confirm_palette(false);
        assert!(p.dialog.is_some());
        assert!(p.notification.is_some());
    }

    #[test]
    fn opening_and_typing_own_the_selection() {
        let mut p = player();
        let _ = p.open_palette();
        assert!(p.drag.is_hover_controlled);
        p.drag.claim_mouse();

        let _ = p.palette_input(String::new());
        assert!(p.drag.is_hover_controlled);
        p.hover_palette(1);
        assert_eq!(selected(&p), 0);
    }
}
