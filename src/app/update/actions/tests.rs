use std::sync::Arc;

use iced::Point;

use super::MusicPlayer;
use crate::{
    app::{dialog::Dialog, LyricsViewMode, Message, ViewKind},
    load_state::LoadState,
    providers::ProviderId,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::{
            pane::QUEUE_PANE_ID,
            update::operation::{ListGeometry, RailKey},
        },
        data::{
            config,
            library::{Card, LibraryItem},
        },
        providers::ArtistSectionKind,
    };

    /// Clicking a synced line seeks there *and* moves the highlight in the
    /// same update, rather than leaving it to the next 1Hz tick.
    #[test]
    fn clicking_a_synced_line_moves_the_highlight_at_once() {
        use crate::{
            app::LyricsState,
            lyrics::{LyricLine, Lyrics, LyricsProvider},
        };

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.duration = 100.0;
        p.is_playing = true;
        let lyrics = Lyrics {
            lines: [0.0, 10.0, 20.0]
                .into_iter()
                .zip(["a", "b", "c"])
                .map(|(time, text)| LyricLine {
                    time: Some(time),
                    text: text.into(),
                    description: String::new(),
                })
                .collect(),
            plain: String::new(),
            provider: LyricsProvider::LrcLib,
            translations: Vec::new(),
        };
        let mut state = LyricsState::new(LyricsProvider::LrcLib);
        state.lyrics = LoadState::Ready(Arc::new(lyrics));
        state.mode = LyricsViewMode::Synced;
        p.pane_mut(pane).lyrics = Some(state);

        let _ = p.update(Message::LyricsLineClicked(pane, 20.0));

        assert!((p.playback_progress() - 0.2).abs() < 0.001);
        let state = p.pane(pane).lyrics.as_ref().unwrap();
        assert_eq!(state.scrolled_to, Some(2));
    }

    #[test]
    fn right_click_anchor_subtracts_list_scroll() {
        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.bounds.tracks.insert(
            pane,
            ListGeometry {
                translation_y: 200.0,
                ..ListGeometry::default()
            },
        );
        let anchored = p.window_point(pane, Point::new(300.0, 500.0));
        assert_eq!((anchored.x, anchored.y), (300.0, 300.0));

        let unmeasured = p.window_point(QUEUE_PANE_ID, Point::new(10.0, 20.0));
        assert_eq!((unmeasured.x, unmeasured.y), (10.0, 20.0));
    }

    /// An artist page scrolls as a whole, and its popular-tracks list scrolls
    /// inside that page: the row's point arrives shifted by both offsets.
    #[test]
    fn a_popular_list_artist_section_subtracts_the_page_scroll() {
        use crate::data::library::LibraryKind;

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.reset_test_pane(vec![crate::app::ViewData::default()]);
        p.bounds.cards.insert(
            pane,
            ListGeometry {
                translation_y: 480.0,
                ..ListGeometry::default()
            },
        );

        // Any other view's track list is its own page: the card host offset
        // belongs to no enclosing scrollable there.
        let anchored = p.window_point(pane, Point::new(300.0, 900.0));
        assert_eq!((anchored.x, anchored.y), (300.0, 900.0));

        p.view_data_in_mut(pane).kind = ViewKind::from(&LibraryItem {
            kind: LibraryKind::Artist,
            id: "ar1".into(),
            title: "Artist".into(),
            thumbnail: String::new(),
            provider: ProviderId::YouTube,
            url: String::new(),
        });
        // The popular list has its own scroll offset on top of the page's.
        p.bounds.tracks.insert(
            pane,
            ListGeometry {
                translation_y: 96.0,
                ..ListGeometry::default()
            },
        );
        let anchored = p.window_point(pane, Point::new(300.0, 900.0));
        assert_eq!((anchored.x, anchored.y), (300.0, 324.0));
    }

    /// A card's own view, as the three card hosts build it.
    fn album_view() -> crate::app::view_data::CardMenuTarget {
        let item = LibraryItem {
            kind: crate::data::library::LibraryKind::Album,
            id: "a1".into(),
            title: "Album".into(),
            thumbnail: String::new(),
            provider: ProviderId::YouTube,
            url: "https://music.youtube.com/browse/MPREb_a1".into(),
        };
        crate::app::view_data::CardMenuTarget::new(Card::new(item))
    }

    #[test]
    fn a_card_right_click_opens_a_menu_that_reads_off_the_target() {
        use crate::app::{interaction::CardAction, update::operation::ScrollTarget};

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        let _ = p.update(Message::CardRightClicked {
            host: ScrollTarget::Cards(pane),
            pane,
            target: album_view(),
            rail: None,
            point: Point::new(10.0, 20.0),
        });

        let Some(Dialog::CardMenu(menu)) = &p.dialog else {
            panic!("a card right-click should open the card menu");
        };
        assert_eq!(menu.pane, pane);
        assert_eq!(
            menu.actions(),
            vec![
                CardAction::Open,
                CardAction::OpenInBrowser,
                CardAction::SaveAsPlaylist,
                CardAction::ToggleLibrary,
            ]
        );
        assert!(!menu.saved(&p.library));

        // The library entry comes off the same view the card click opens.
        let _ = p.update(Message::CardMenuToggleLibrary);
        assert!(p.dialog.is_none());
        assert!(p.library.contains(
            crate::data::library::LibraryKind::Album,
            ProviderId::YouTube,
            "a1",
        ));
    }

    #[test]
    fn a_reported_scroll_never_invents_track_list_geometry() {
        use crate::app::update::operation::ScrollTarget;

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        let _ = p.update(Message::Scrolled(
            ScrollTarget::Tracks(pane),
            iced::Vector::new(0.0, 90.0),
        ));
        // Track lists are virtualized off captured bounds, so an offset that
        // arrives before the capture pass must be dropped, not stored against
        // empty bounds (which would look like "fits on screen").
        assert!(p.bounds.tracks.is_empty());
        assert!(p.bounds.queue.is_none());
        assert!(p.bounds.library.is_none());

        // A card host only ever carries an offset, so it can record one.
        let _ = p.update(Message::Scrolled(
            ScrollTarget::Cards(pane),
            iced::Vector::new(0.0, 90.0),
        ));
        assert!((p.bounds.scroll_offset(ScrollTarget::Cards(pane)) - 90.0).abs() < f32::EPSILON);
    }

    #[test]
    fn card_right_click_undoes_the_host_scroll_on_both_axes() {
        use crate::app::update::operation::ScrollTarget;

        let mut p = MusicPlayer::new_with(config::Config::default());
        let pane = p.session.focused;
        p.bounds.cards.insert(
            pane,
            ListGeometry {
                translation_y: 120.0,
                ..ListGeometry::default()
            },
        );

        // A card in a horizontally scrolled artist-page shelf: both the
        // shelf's x offset and the page's y offset come off.
        p.bounds
            .card_rows
            .insert((pane, RailKey::Artist(ArtistSectionKind::Albums)), 210.0);
        let anchored = p.card_window_point(
            ScrollTarget::Cards(pane),
            Some(RailKey::Artist(ArtistSectionKind::Albums)),
            Point::new(300.0, 500.0),
        );
        assert_eq!((anchored.x, anchored.y), (90.0, 380.0));

        // The same host without a shelf only shifts y.
        let vertical =
            p.card_window_point(ScrollTarget::Cards(pane), None, Point::new(300.0, 500.0));
        assert_eq!((vertical.x, vertical.y), (300.0, 380.0));

        // A sidebar row reads the library list's offset, and a shelf with no
        // captured offset yet (a section still loading) leaves x alone.
        p.bounds.library = Some(ListGeometry {
            translation_y: 40.0,
            ..ListGeometry::default()
        });
        let sidebar = p.card_window_point(
            ScrollTarget::Library,
            Some(RailKey::Artist(ArtistSectionKind::Related)),
            Point::new(30.0, 300.0),
        );
        assert_eq!((sidebar.x, sidebar.y), (30.0, 260.0));
    }
}
