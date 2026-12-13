use iced::{
    widget::{checkbox, text},
    Element,
};

use super::{custom_providers::custom_providers_section, picker};
use crate::{
    domain::catalog::{ProviderCaps, ProviderId},
    infrastructure::providers,
    presentation::{
        features::settings::SettingsChange,
        model::{Message, MusicPlayer},
        theme,
        theme::AppTheme,
    },
};

fn default_provider_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.default_provider_lbl,
        providers::defaultable().iter().map(|&provider| {
            (
                player.strings.provider(provider),
                player.config.default_provider == provider,
                Message::SettingsChanged(SettingsChange::DefaultProvider(provider)),
            )
        }),
    )
}

/// One provider's on/off switch. Switched-off providers are hidden from every
/// picker (search bar, default provider, context menus, artist headers,
/// server-playlist groups); their existing tracks keep playing. `labelled`
/// draws the provider's name next to the box, which the custom-provider rows
/// skip because their own row already shows it.
pub(super) fn provider_checkbox(
    player: &MusicPlayer,
    provider: ProviderId,
    labelled: bool,
) -> Element<'_, Message, AppTheme> {
    let toggle = checkbox(!player.config.disabled_providers.contains(&provider))
        .on_toggle(move |enabled| {
            Message::SettingsChanged(SettingsChange::ProviderEnabled(provider, enabled))
        })
        .spacing(theme::SPACING_MD);
    if labelled {
        toggle.label(player.strings.provider(provider)).into()
    } else {
        toggle.into()
    }
}

/// One compact line listing what a provider offers, in a fixed order.
/// Capabilities the provider (or the missing tooling) can't serve are left
/// out, so the line reflects what the app can actually do with it.
pub(super) fn capability_summary(
    player: &MusicPlayer,
    caps: ProviderCaps,
) -> Element<'_, Message, AppTheme> {
    let tr = player.strings;
    let labels: Vec<&'static str> = [
        (caps.search, tr.search),
        (caps.stream, tr.cap_stream),
        (caps.download, tr.downloads),
        (caps.radio, tr.cap_radio),
        (caps.home, tr.home),
        (caps.artist_header, tr.artists),
        (caps.server_playlists, tr.cap_server_playlists),
    ]
    .into_iter()
    .filter_map(|(available, label)| available.then_some(label))
    .collect();
    text(format!("{}: {}", tr.capabilities_lbl, labels.join(" · ")))
        .size(theme::TEXT_SIZE_XS)
        .style(crate::presentation::ui::styles::fg_secondary())
        .into()
}

/// The built-in providers' checkboxes plus the custom-provider list.
pub(super) fn providers_section(
    player: &MusicPlayer,
) -> impl IntoIterator<Item = Element<'_, Message, AppTheme>> {
    let tr = &player.strings;
    let dir = tr.direction;
    let builtin = dir
        .column(
            ProviderId::builtin_all()
                .iter()
                .copied()
                .filter(|provider| *provider != ProviderId::Local)
                .map(|provider| {
                    dir.column([
                        provider_checkbox(player, provider, true),
                        capability_summary(player, providers::capabilities(provider)),
                    ])
                    .spacing(theme::SPACING_2XS)
                    .into()
                }),
        )
        .spacing(theme::SPACING_MD);

    [
        default_provider_picker(player),
        builtin.into(),
        text(tr.sec_providers)
            .style(crate::presentation::ui::styles::fg_secondary())
            .into(),
        custom_providers_section(player),
    ]
}
