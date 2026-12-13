mod custom_providers;
mod general;
mod lyrics;
mod providers;
mod translation;
mod updates;

use iced::{
    alignment,
    widget::{checkbox, scrollable, text, Container},
    Element, Length,
};

use self::{
    general::{cookie_browser_picker, language_picker, theme_picker},
    lyrics::lyrics_section,
    providers::providers_section,
    translation::translation_section,
    updates::{dep_settings_row, updates_section},
};
use crate::{
    infrastructure::support::deps::DepKind,
    presentation::{
        features::settings::SettingsChange,
        i18n::Direction,
        model::{Message, MusicPlayer, ViewData},
        theme,
        theme::AppTheme,
        ui::{
            styles::{fg_accent, fg_secondary},
            widgets::{scope_tab_row, section_label, text_button, text_input_row},
        },
    },
};

fn picker<'a, S>(
    dir: Direction,
    label: impl text::IntoFragment<'a>,
    items: impl DoubleEndedIterator<Item = (S, bool, Message)>,
) -> Element<'a, Message, AppTheme>
where
    S: text::IntoFragment<'static>,
{
    dir.column([text(label).into(), scope_tab_row(dir, items)])
        .spacing(theme::SPACING_SM)
        .into()
}

fn section<'a>(
    dir: Direction,
    label: &'a str,
    children: impl IntoIterator<Item = Element<'a, Message, AppTheme>>,
) -> Element<'a, Message, AppTheme> {
    dir.column([
        section_label(dir, label),
        dir.column(children).spacing(theme::SPACING_SM).into(),
    ])
    .spacing(theme::SPACING_MD)
    .into()
}

#[allow(clippy::too_many_lines)]
pub(crate) fn view_settings(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let cfg = &player.config;
    let tr = player.strings;
    let dir = tr.direction;

    let footer = Container::new(
        text(crate::APP_NAME)
            .size(theme::TEXT_SIZE_XL)
            .style(fg_accent()),
    )
    .width(Length::Fill)
    .align_x(alignment::Horizontal::Center);

    let normalize = checkbox(cfg.volume_normalization)
        .label(tr.normalize_volume_lbl)
        .on_toggle(|b| Message::SettingsChanged(SettingsChange::VolumeNormalization(b)))
        .spacing(theme::SPACING_MD)
        .into();

    let download_dir = text_input_row(
        tr.direction,
        tr.download_dir_lbl,
        &cfg.download_dir,
        "",
        |s| Message::SettingsChanged(SettingsChange::DownloadDir(s)),
    );

    let cache_size = {
        let row = text_input_row(
            tr.direction,
            tr.cache_size_lbl,
            &format!("{}", cfg.cache_max_size_mb),
            "1024",
            |s| Message::SettingsChanged(SettingsChange::CacheMaxSize(s)),
        );
        let used = text((tr.cache_used)(&crate::util::format_bytes(
            player.stream_cache.used_bytes(),
        )))
        .style(fg_secondary());
        dir.column([row, used.into()])
            .spacing(theme::SPACING_XS)
            .into()
    };

    let hist_visible = text_input_row(
        tr.direction,
        tr.hist_rows_lbl,
        &format!("{}", cfg.max_search_history_visible),
        "10",
        |s| Message::SettingsChanged(SettingsChange::MaxHistoryVisible(s)),
    );

    let hist_stored = text_input_row(
        tr.direction,
        tr.hist_entries_lbl,
        &format!("{}", cfg.max_search_history_stored),
        "100",
        |s| Message::SettingsChanged(SettingsChange::MaxHistoryStored(s)),
    );

    let recent = text_input_row(
        tr.direction,
        tr.recent_kept_lbl,
        &format!("{}", cfg.max_recently_played),
        "50",
        |s| Message::SettingsChanged(SettingsChange::MaxRecentlyPlayed(s)),
    );

    let stats_toggle = checkbox(cfg.collect_stats)
        .label(tr.stats_collect_lbl)
        .on_toggle(|b| Message::SettingsChanged(SettingsChange::CollectStats(b)))
        .spacing(theme::SPACING_MD)
        .into();

    let check_deps_on_startup = checkbox(player.config.check_dep_updates_on_startup)
        .label(tr.check_dep_updates_on_startup_lbl)
        .on_toggle(|b| Message::SettingsChanged(SettingsChange::CheckDepUpdatesOnStartup(b)))
        .spacing(theme::SPACING_MD)
        .into();

    let content = dir
        .column([
            footer.into(),
            section(
                tr.direction,
                tr.sec_playback,
                [normalize, cookie_browser_picker(player)],
            ),
            section(tr.direction, tr.providers, providers_section(player)),
            section(tr.direction, tr.sec_lyrics, lyrics_section(player)),
            section(tr.direction, tr.sec_updates, updates_section(player)),
            section(tr.direction, tr.sec_storage, [download_dir, cache_size]),
            section(
                tr.direction,
                tr.sec_history,
                [hist_visible, hist_stored, recent],
            ),
            section(
                tr.direction,
                tr.sec_translation,
                translation_section(player),
            ),
            section(tr.direction, tr.language_lbl, [language_picker(player)]),
            section(tr.direction, tr.sec_appearance, [theme_picker(player)]),
            section(
                tr.direction,
                tr.stats,
                [
                    stats_toggle,
                    text(tr.stats_collect_desc)
                        .size(theme::TEXT_SIZE_SM)
                        .style(fg_secondary())
                        .into(),
                    text_button(tr.stats_open)
                        .on_press(Message::NavigateTo(
                            player.session.focused,
                            ViewData::new_stats(),
                        ))
                        .into(),
                ],
            ),
            section(
                tr.direction,
                tr.sec_dependencies,
                std::iter::once(check_deps_on_startup).chain(
                    DepKind::all()
                        .iter()
                        .map(|&kind| dep_settings_row(player, kind)),
                ),
            ),
            text_button(tr.reset_defaults)
                .on_press(Message::SettingsResetDefaults)
                .into(),
        ])
        .spacing(theme::SPACING_XL);

    scrollable(Container::new(content).padding([theme::SPACING_MD, theme::SPACING_XL]))
        .id(iced::widget::Id::new("settings_scroll"))
        .into()
}
