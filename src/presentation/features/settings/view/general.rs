use iced::Element;

use super::picker;
use crate::{
    application::language::Language,
    presentation::{
        features::settings::SettingsChange,
        i18n::language_label,
        model::{Message, MusicPlayer},
        theme::AppTheme,
    },
};

pub(super) fn cookie_browser_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let current = player.config.cookie_browser.as_deref();
    let items = std::iter::once((
        player.strings.cookies_off,
        current.is_none(),
        Message::SettingsChanged(SettingsChange::CookieBrowser(None)),
    ))
    .chain(
        crate::infrastructure::support::deps::COOKIE_BROWSERS
            .iter()
            .map(|&browser| {
                (
                    browser,
                    current == Some(browser),
                    Message::SettingsChanged(SettingsChange::CookieBrowser(Some(
                        browser.to_string(),
                    ))),
                )
            }),
    );
    picker(
        player.strings.direction,
        player.strings.cookie_browser_lbl,
        items,
    )
}

pub(super) fn language_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.language_lbl,
        Language::ALL.iter().map(|&language| {
            (
                language_label(language),
                player.config.language == language,
                Message::SettingsChanged(SettingsChange::Language(language)),
            )
        }),
    )
}

pub(super) fn theme_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.theme_lbl,
        crate::application::settings::ThemeKind::ALL
            .iter()
            .map(|&kind| {
                (
                    player.strings.theme_label(kind),
                    player.config.theme_kind == kind,
                    Message::SettingsChanged(SettingsChange::Theme(kind)),
                )
            }),
    )
}
