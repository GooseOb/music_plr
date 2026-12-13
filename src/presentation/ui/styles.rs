use iced::{
    border,
    widget::{button, container, svg, text},
    Color,
};

use crate::presentation::theme::{self, blend_colors, AppTheme, Palette};

/// Button style skeleton: `bg`/`text_color` receive the palette and whether
/// the button is hovered or pressed; `None` bg means transparent.
pub fn button_style<B, T>(
    bg: B,
    text_color: T,
    radius: f32,
) -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static
where
    B: Fn(&Palette, bool) -> Option<Color> + 'static,
    T: Fn(&Palette, bool) -> Color + 'static,
{
    move |theme, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: bg(&theme.palette, hot).map(Into::into),
            text_color: text_color(&theme.palette, hot),
            border: border::rounded(radius),
            ..Default::default()
        }
    }
}

pub fn bg_secondary() -> impl Fn(&AppTheme) -> container::Style + 'static {
    |theme| container::Style {
        background: Some(theme.palette.bg_secondary.into()),
        ..Default::default()
    }
}

pub fn bg_tertiary() -> impl Fn(&AppTheme) -> container::Style + 'static {
    |theme| container::Style {
        background: Some(theme.palette.bg_tertiary.into()),
        ..Default::default()
    }
}

pub fn bg_overlay() -> impl Fn(&AppTheme) -> container::Style + 'static {
    |theme| container::Style {
        background: Some(theme.palette.overlay.into()),
        ..Default::default()
    }
}

pub fn bg_rounded(bg: fn(&Palette) -> Color) -> impl Fn(&AppTheme) -> container::Style + 'static {
    move |theme| container::Style {
        background: Some(bg(&theme.palette).into()),
        border: border::rounded(theme::RADIUS_MD),
        ..Default::default()
    }
}

pub fn bg_popup() -> impl Fn(&AppTheme) -> container::Style + 'static {
    bg_rounded(|p| p.bg_secondary)
}

pub fn bg_search_hist() -> impl Fn(&AppTheme) -> container::Style + 'static {
    bg_rounded(|p| p.bg_tertiary)
}

pub fn bg_toast(is_error: bool) -> impl Fn(&AppTheme) -> container::Style + 'static {
    move |theme| {
        let border_color = if is_error {
            theme.palette.danger
        } else {
            theme.palette.fg_accent
        };
        container::Style {
            background: Some(theme.palette.bg_secondary.into()),
            border: border::Border {
                color: border_color,
                width: 2.0,
                radius: border::Radius::from(theme::RADIUS_MD),
            },
            ..Default::default()
        }
    }
}

pub fn fg_secondary() -> impl Fn(&AppTheme) -> text::Style + 'static {
    |theme| text::Style {
        color: theme.palette.fg_secondary.into(),
    }
}

pub fn fg_accent() -> impl Fn(&AppTheme) -> text::Style + 'static {
    |theme| text::Style {
        color: theme.palette.fg_accent.into(),
    }
}

pub fn fg_danger() -> impl Fn(&AppTheme) -> text::Style + 'static {
    |theme| text::Style {
        color: theme.palette.danger.into(),
    }
}

pub fn fg_tab(active: bool) -> impl Fn(&AppTheme) -> text::Style + 'static {
    move |theme| text::Style {
        color: if active {
            theme.palette.fg
        } else {
            theme.palette.fg_secondary
        }
        .into(),
    }
}

pub fn icon_style(
    color: fn(&Palette) -> Color,
) -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    move |theme, _| svg::Style {
        color: Some(color(&theme.palette)),
    }
}

pub fn icon_style_fg() -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    icon_style(|p| p.fg)
}

pub fn icon_style_fg_muted() -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    icon_style(|p| p.fg_muted)
}

pub fn icon_style_fg_secondary() -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    icon_style(|p| p.fg_secondary)
}

pub fn icon_style_accent_dimmed() -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    |theme, _| svg::Style {
        color: Some(blend_colors(
            theme.palette.fg_accent,
            theme.palette.bg_secondary,
            0.8,
        )),
    }
}

pub fn icon_style_accent() -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    icon_style(|p| p.fg_accent)
}

pub fn icon_style_primary() -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    icon_style(|p| p.fg_on_accent)
}

pub fn icon_style_playbar_button(
    active: bool,
) -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    move |theme, _| svg::Style {
        color: Some(if active {
            theme.palette.fg_on_accent
        } else {
            theme.palette.fg_secondary
        }),
    }
}

pub fn icon_style_tab(active: bool) -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    move |theme, _| svg::Style {
        color: Some(if active {
            theme.palette.fg_accent
        } else {
            theme.palette.fg_muted
        }),
    }
}

pub fn icon_color(color: Color) -> impl Fn(&AppTheme, svg::Status) -> svg::Style + 'static {
    move |_, _| svg::Style { color: Some(color) }
}

pub fn button_style_primary() -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        |p, hot| Some(if hot { p.accent_hover } else { p.accent }),
        |p, _| p.fg_on_accent,
        theme::RADIUS_SM,
    )
}

pub fn button_style_playbar(
    enabled: bool,
) -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        move |p, hot| {
            Some(if hot {
                if enabled {
                    p.accent_hover
                } else {
                    p.button_hover
                }
            } else if enabled {
                p.accent
            } else {
                p.button
            })
        },
        move |p, _| if enabled { p.fg_on_accent } else { p.fg },
        theme::RADIUS_SM,
    )
}

pub fn button_style_danger() -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        |p, hot| Some(if hot { p.danger_hover } else { p.danger }),
        |p, _| p.fg_on_danger,
        theme::RADIUS_SM,
    )
}

pub fn button_style_nav(
    enabled: bool,
) -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        move |p, hot| {
            Some(if enabled {
                if hot {
                    p.button_hover
                } else {
                    p.button
                }
            } else {
                p.bg
            })
        },
        move |p, _| if enabled { p.fg } else { p.fg_muted },
        theme::RADIUS_SM,
    )
}

pub fn button_style_list_item(
    active: bool,
) -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        move |p, hot| {
            Some(if hot {
                p.bg_hover
            } else if active {
                p.bg_current
            } else {
                p.bg_secondary
            })
        },
        move |p, _| if active { p.fg } else { p.fg_secondary },
        theme::RADIUS_SM,
    )
}

pub fn button_style_scope(
    selected: bool,
) -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    move |theme, status| {
        let p = &theme.palette;
        button::Style {
            background: match status {
                button::Status::Disabled => None,
                button::Status::Pressed | button::Status::Hovered => {
                    Some(if selected { p.accent_hover } else { p.bg_hover }.into())
                }
                button::Status::Active => {
                    Some(if selected { p.accent } else { p.bg_tertiary }.into())
                }
            },
            text_color: if matches!(status, button::Status::Disabled) {
                p.fg_muted
            } else if selected {
                p.fg_on_accent
            } else {
                p.fg_secondary
            },
            border: border::rounded(theme::RADIUS_SM),
            ..Default::default()
        }
    }
}

pub fn context_menu_item_style(active: bool) -> impl Fn(&AppTheme) -> container::Style + 'static {
    move |theme| container::Style {
        background: if active {
            Some(theme.palette.bg_hover.into())
        } else {
            None
        },
        border: border::rounded(theme::RADIUS_SM),
        ..Default::default()
    }
}

pub fn button_style_panel_item(
    active: bool,
) -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        move |p, hot| {
            if hot {
                Some(if active { p.bg_current } else { p.bg_hover })
            } else if active {
                Some(p.bg_current.scale_alpha(0.7))
            } else {
                None
            }
        },
        move |p, _| if active { p.fg } else { p.fg_secondary },
        theme::RADIUS_MD,
    )
}

pub fn button_style_hist() -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        |p, hot| hot.then(|| p.fg.scale_alpha(0.15)),
        |p, hot| if hot { p.fg } else { p.fg_secondary },
        theme::RADIUS_SM,
    )
}

pub fn button_style_album() -> impl Fn(&AppTheme, button::Status) -> button::Style + 'static {
    button_style(
        |_, _| None,
        |p, hot| if hot { p.fg } else { p.fg_secondary },
        0.0,
    )
}

pub fn scroll_padding() -> iced::Padding {
    iced::Padding {
        top: 0.0,
        bottom: 0.0,
        left: 0.0,
        right: theme::SPACING_MD,
    }
}
