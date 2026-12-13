use iced::{
    widget::{container, image, Column, Container, Row, Space},
    Element,
};

use crate::presentation::{
    icons, model::Message, theme::AppTheme, ui::styles::icon_style_fg_muted,
};

pub fn thumbnail(size: f32, thumb: Option<&std::path::PathBuf>) -> Element<'_, Message, AppTheme> {
    if let Some(path) = thumb.filter(|p| p.exists()) {
        image(image::Handle::from_path(path))
            .width(size)
            .height(size)
            .border_radius(size / 4.0)
            .content_fit(iced::ContentFit::Cover)
            .into()
    } else {
        icons::icon(icons::MUSIC_ICON, size)
            .style(icon_style_fg_muted())
            .into()
    }
}

/// The cover of a page assembled from its first four tracks' thumbnails: a
/// flush 2×2 board whose tiles round only their outward corner of the cover
/// (the widget primitives can't clip children into a rounded silhouette).
/// With no artwork at all it degrades to [`thumbnail`]'s own placeholder
/// glyph, so a freshly created playlist looks like every other page without
/// an image.
pub fn thumbnail_mosaic(
    size: f32,
    tiles: [Option<&std::path::PathBuf>; 4],
) -> Element<'_, Message, AppTheme> {
    if tiles.iter().all(|t| t.is_none_or(|p| !p.exists())) {
        return thumbnail(size, None);
    }
    let half = size / 2.0;
    let corner = half / 4.0;
    let tile = |thumb: Option<&std::path::PathBuf>,
                radius: iced::border::Radius|
     -> Element<'_, Message, AppTheme> {
        match thumb.filter(|p| p.exists()) {
            Some(path) => image(image::Handle::from_path(path))
                .width(half)
                .height(half)
                .border_radius(reflected(radius))
                .content_fit(iced::ContentFit::Cover)
                .into(),
            None => Container::new(Space::new())
                .width(half)
                .height(half)
                .style(move |theme: &AppTheme| container::Style {
                    background: Some(theme.palette.overlay.into()),
                    border: iced::border::rounded(radius),
                    ..Default::default()
                })
                .into(),
        }
    };
    Column::with_children([
        Row::with_children([
            tile(tiles[0], corner_radius(corner, 0.0, 0.0, 0.0)),
            tile(tiles[1], corner_radius(0.0, corner, 0.0, 0.0)),
        ])
        .into(),
        Row::with_children([
            tile(tiles[2], corner_radius(0.0, 0.0, corner, 0.0)),
            tile(tiles[3], corner_radius(0.0, 0.0, 0.0, corner)),
        ])
        .into(),
    ])
    .into()
}

pub fn corner_radius(
    top_left: f32,
    top_right: f32,
    bottom_left: f32,
    bottom_right: f32,
) -> iced::border::Radius {
    iced::border::Radius {
        top_left,
        top_right,
        bottom_left,
        bottom_right,
    }
}

/// The radius as `iced_wgpu`'s image shader applies it: point-reflected, so the
/// `top_left` field rounds the visual bottom-right and every other field its
/// opposite corner. Container quads round the named corners, so image tiles
/// pass their outward corner through here while board tiles don't.
fn reflected(radius: iced::border::Radius) -> iced::border::Radius {
    iced::border::Radius {
        top_left: radius.bottom_right,
        top_right: radius.bottom_left,
        bottom_right: radius.top_left,
        bottom_left: radius.top_right,
    }
}
