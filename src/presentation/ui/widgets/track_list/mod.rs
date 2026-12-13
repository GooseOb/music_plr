mod row;

use iced::{
    widget::{scrollable, Column, Space},
    Element, Length,
};
pub(crate) use row::{track_row_layout, view_track_row};

use self::row::view_track_row_inner;
use super::feedback::empty_state;
use crate::{
    domain::library::Track,
    presentation::{
        model::{
            interaction::TrackPos,
            pane::{is_main_pane, PaneId},
            Message, MusicPlayer, ViewData,
        },
        theme,
        theme::AppTheme,
        ui::{
            ids::track_list_id,
            scroll::{scrolled, ScrollTarget},
        },
    },
};

pub(crate) fn view_track_list<'a>(
    tracks: &'a [Track],
    player: &'a MusicPlayer,
    pane: PaneId,
    index_offset: usize,
) -> Element<'a, Message, AppTheme> {
    if tracks.is_empty() {
        return empty_state(player.strings.no_tracks_found);
    }

    let view_data = is_main_pane(pane).then(|| player.view_data_in(pane));
    let show_album = view_data.is_some_and(ViewData::show_album);
    let show_plays = view_data.is_some_and(ViewData::show_plays);

    virtual_scrollable(tracks.len(), pane, player, |i| {
        view_track_row_inner(
            &tracks[i],
            TrackPos::new(i + index_offset, pane),
            player,
            show_album,
            show_plays,
        )
    })
}

pub(crate) fn virtual_scrollable<'a, F>(
    count: usize,
    pane: PaneId,
    player: &'a MusicPlayer,
    render_row: F,
) -> Element<'a, Message, AppTheme>
where
    F: Fn(usize) -> Element<'a, Message, AppTheme>,
{
    let row_h = theme::ROW_HEIGHT;
    let overscan = 6usize;
    let geo = player.bounds.list_geo(pane);
    // A list's first frame has no capture yet.
    let viewport_height = geo.map_or(player.window_size.height, |g| g.bounds.height);
    let translation_y = geo.map_or(0.0, |g| g.translation_y);
    let (first, end) = visible_range(count, row_h, translation_y, viewport_height, overscan);

    let children = (first > 0)
        .then(|| row_spacer(first as f32 * row_h))
        .into_iter()
        .chain((first..end).map(render_row))
        .chain((end < count).then(|| row_spacer((count - end) as f32 * row_h)));

    let id = track_list_id(pane);
    scrollable(Column::with_children(children))
        .id(id)
        .height(Length::Fill)
        .on_scroll(move |vp| scrolled(ScrollTarget::Tracks(pane), vp.absolute_offset()))
        .into()
}

/// Half-open range of rows a virtualized list draws for a viewport. The
/// scrollable clamps its own offset to the content's height, so a capture taken
/// before the list shrank can point past the last row; clamp it here too, or
/// the window would start after the content.
fn visible_range(
    count: usize,
    row_h: f32,
    translation_y: f32,
    viewport_height: f32,
    overscan: usize,
) -> (usize, usize) {
    let translation_y = translation_y.min((count as f32 * row_h - viewport_height).max(0.0));
    let first = ((((translation_y / row_h) - overscan as f32).max(0.0)) as usize).min(count);
    let visible = ((viewport_height / row_h).ceil() as usize) + overscan * 2;
    (first, (first + visible).min(count))
}

pub(crate) fn row_spacer<'a>(height: f32) -> Element<'a, Message, AppTheme> {
    Space::new().height(height).into()
}

#[cfg(test)]
mod tests {
    use super::visible_range;

    const ROW: f32 = 48.0;

    #[test]
    fn an_uncaptured_list_renders_only_a_screenful() {
        let (first, end) = visible_range(10_000, ROW, 0.0, 768.0, 6);
        assert_eq!(first, 0);
        assert_eq!(end, (768.0f32 / ROW).ceil() as usize + 12);
        assert!(end < 10_000);
    }

    #[test]
    fn a_captured_window_follows_the_scroll_offset() {
        let (first, end) = visible_range(1_000, ROW, 100.0 * ROW, 480.0, 2);
        assert_eq!(first, 98);
        assert_eq!(end, 98 + 10 + 4);
    }

    #[test]
    fn a_short_list_renders_entirely() {
        assert_eq!(visible_range(5, ROW, 0.0, 480.0, 6), (0, 5));
    }

    #[test]
    fn a_stale_offset_clamps_to_the_last_screen() {
        let (first, end) = visible_range(100, ROW, f32::MAX, 480.0, 2);
        assert_eq!(first, 88);
        assert_eq!(end, 100);
    }
}
