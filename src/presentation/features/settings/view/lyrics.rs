use iced::{widget::checkbox, Element};

use super::picker;
use crate::presentation::{
    features::settings::SettingsChange,
    model::{Message, MusicPlayer},
    theme,
    theme::AppTheme,
};

fn default_lyrics_provider_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.default_lyrics_provider_lbl,
        player
            .config
            .enabled_lyrics_providers()
            .into_iter()
            .map(|provider| {
                (
                    provider.name(),
                    player.config.default_lyrics_provider == provider,
                    Message::SettingsChanged(SettingsChange::DefaultLyricsProvider(provider)),
                )
            }),
    )
}

fn lyrics_provider_checkbox(
    player: &MusicPlayer,
    provider: crate::infrastructure::lyrics::LyricsProvider,
) -> Element<'_, Message, AppTheme> {
    checkbox(player.config.lyrics_provider_enabled(provider))
        .label(provider.name())
        .on_toggle(move |enabled| {
            Message::SettingsChanged(SettingsChange::LyricsProviderEnabled(provider, enabled))
        })
        .spacing(theme::SPACING_MD)
        .into()
}

pub(super) fn lyrics_section(
    player: &MusicPlayer,
) -> impl IntoIterator<Item = Element<'_, Message, AppTheme>> {
    let dir = player.strings.direction;
    let toggles = dir
        .column(
            crate::infrastructure::lyrics::LyricsProvider::all()
                .iter()
                .copied()
                .map(|provider| lyrics_provider_checkbox(player, provider)),
        )
        .spacing(theme::SPACING_SM);
    [default_lyrics_provider_picker(player), toggles.into()]
}
