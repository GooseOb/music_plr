use iced::{
    alignment,
    widget::{checkbox, scrollable, text, text_input, Container, Space},
    Element, Length,
};

use super::{
    primary_selection::selectable_input,
    shared_components::{
        dep_status_text, scope_tab_row, section_label, text_button, text_input_row,
    },
    Message, MusicPlayer,
};
use crate::{
    app::{
        custom_provider::{ConnectionTest, CustomProviderField, CustomProviderForm},
        dependency_dialog::{dep_desc, DepOpState, DepStatus},
        ui::{
            shared_components::secure_text_input_row,
            styles::{fg_accent, fg_secondary},
        },
        update::SettingsChange,
        ViewData,
    },
    data::custom_providers::{CustomProviderConnection, CustomProviderKind},
    deps::DepKind,
    i18n::{Direction, Language, Strings},
    load_state::LoadState,
    providers::{ProviderCaps, ProviderId},
    theme::{self, AppTheme},
};

/// A labelled row of chips: the shared shape of every settings picker.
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

fn default_provider_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.default_provider_lbl,
        ProviderId::defaultable().iter().map(|&provider| {
            (
                player.strings.provider(provider),
                player.config.default_provider == provider,
                Message::SettingsChanged(SettingsChange::DefaultProvider(provider)),
            )
        }),
    )
}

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
    provider: crate::lyrics::LyricsProvider,
) -> Element<'_, Message, AppTheme> {
    checkbox(player.config.lyrics_provider_enabled(provider))
        .label(provider.name())
        .on_toggle(move |enabled| {
            Message::SettingsChanged(SettingsChange::LyricsProviderEnabled(provider, enabled))
        })
        .spacing(theme::SPACING_MD)
        .into()
}

fn lyrics_section(
    player: &MusicPlayer,
) -> impl IntoIterator<Item = Element<'_, Message, AppTheme>> {
    let dir = player.strings.direction;
    let toggles = dir
        .column(
            crate::lyrics::LyricsProvider::all()
                .iter()
                .copied()
                .map(|provider| lyrics_provider_checkbox(player, provider)),
        )
        .spacing(theme::SPACING_SM);
    [default_lyrics_provider_picker(player), toggles.into()]
}

fn cookie_browser_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let current = player.config.cookie_browser.as_deref();
    let items = std::iter::once((
        player.strings.cookies_off,
        current.is_none(),
        Message::SettingsChanged(SettingsChange::CookieBrowser(None)),
    ))
    .chain(crate::deps::COOKIE_BROWSERS.iter().map(|&browser| {
        (
            browser,
            current == Some(browser),
            Message::SettingsChanged(SettingsChange::CookieBrowser(Some(browser.to_string()))),
        )
    }));
    picker(
        player.strings.direction,
        player.strings.cookie_browser_lbl,
        items,
    )
}

fn translation_section(
    player: &MusicPlayer,
) -> impl IntoIterator<Item = Element<'_, Message, AppTheme>> {
    let cfg = &player.config;
    let base_url = text_input_row(
        player.strings.direction,
        player.strings.translation_base_url_lbl,
        &cfg.translation_base_url,
        crate::translate::DEFAULT_BASE_URL,
        |s| Message::SettingsChanged(SettingsChange::TranslationBaseUrl(s)),
    );
    let api_key = secure_text_input_row(
        player.strings.direction,
        player.strings.translation_api_key_lbl,
        &cfg.translation_api_key,
        "",
        |s| Message::SettingsChanged(SettingsChange::TranslationApiKey(s)),
    );
    let model = text_input_row(
        player.strings.direction,
        player.strings.translation_model_lbl,
        &cfg.translation_model,
        crate::translate::DEFAULT_MODEL,
        |s| Message::SettingsChanged(SettingsChange::TranslationModel(s)),
    );
    let loading = player
        .translation_models
        .as_ref()
        .is_some_and(LoadState::is_loading);
    let refresh = text_button(player.strings.translation_refresh_models)
        .on_press_maybe((!loading).then_some(Message::RequestTranslationModels))
        .into();
    let models_panel = match &player.translation_models {
        Some(LoadState::Ready(models)) if !models.is_empty() => {
            let filter = selectable_input(
                &player.translation_models_filter,
                text_input(
                    player.strings.find_in_list,
                    &player.translation_models_filter,
                )
                .align_x(player.strings.direction.align())
                .on_input(Message::TranslationModelsFilterChanged)
                .padding(theme::SPACING_SM),
            );
            let needle = crate::util::FuzzyQuery::new(&player.translation_models_filter);
            let mut visible = models.iter().filter(|name| needle.matches(name)).peekable();
            let list = if visible.peek().is_none() {
                text(player.strings.no_results_found)
                    .style(fg_secondary())
                    .into()
            } else {
                scope_tab_row(
                    player.strings.direction,
                    visible.map(|name| {
                        (
                            name.clone(),
                            *name == cfg.translation_model,
                            Message::SettingsChanged(SettingsChange::TranslationModel(
                                name.clone(),
                            )),
                        )
                    }),
                )
            };
            Some([filter, list])
        }
        _ => None,
    };
    let status = match &player.translation_models {
        None => None,
        Some(LoadState::Loading) => Some(text(player.strings.loading).style(fg_secondary()).into()),
        Some(LoadState::Failed(e)) => Some(
            text((player.strings.translation_models_failed)(e))
                .style(fg_secondary())
                .into(),
        ),
        Some(LoadState::Ready(models)) => models.is_empty().then(|| {
            text(player.strings.translation_no_models)
                .style(fg_secondary())
                .into()
        }),
    };
    [base_url, api_key, model, refresh]
        .into_iter()
        .chain(status)
        .chain(models_panel.into_iter().flatten())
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

fn updates_section(
    player: &MusicPlayer,
) -> impl IntoIterator<Item = Element<'_, Message, AppTheme>> {
    let tr = &player.strings;
    let check_on_startup = checkbox(player.config.check_updates_on_startup)
        .label(tr.check_updates_on_startup_lbl)
        .on_toggle(|b| Message::SettingsChanged(SettingsChange::CheckUpdatesOnStartup(b)))
        .spacing(theme::SPACING_MD)
        .into();
    let status: Element<'_, Message, AppTheme> = match &player.update_status {
        crate::app::update::UpdateStatus::Unchecked => Space::new().into(),
        crate::app::update::UpdateStatus::Checking => {
            text(tr.checking_for_updates).style(fg_secondary()).into()
        }
        crate::app::update::UpdateStatus::UpToDate => text(tr.up_to_date).style(fg_accent()).into(),
        crate::app::update::UpdateStatus::Available { version, .. } => tr
            .direction
            .column([
                text((tr.update_available)(version))
                    .style(fg_accent())
                    .into(),
                text_button(tr.update_now)
                    .on_press(Message::UpdateApp)
                    .into(),
            ])
            .spacing(theme::SPACING_SM)
            .into(),
        crate::app::update::UpdateStatus::Updating { progress } => {
            let (downloaded, total) = *progress;
            let pct = if total > 0 {
                (downloaded * 100).checked_div(total).unwrap_or(0).min(100)
            } else {
                0
            };
            tr.direction
                .column([
                    text(tr.updating).into(),
                    text((tr.percent)(pct)).style(fg_secondary()).into(),
                ])
                .spacing(theme::SPACING_SM)
                .into()
        }
        crate::app::update::UpdateStatus::UpdateApplied { version } => {
            text((tr.update_applied)(version)).style(fg_accent()).into()
        }
        crate::app::update::UpdateStatus::Error(e) => {
            text((tr.update_failed)(e)).style(fg_secondary()).into()
        }
        crate::app::update::UpdateStatus::PackageManaged => {
            text(tr.package_managed).style(fg_secondary()).into()
        }
    };

    [
        text_button(tr.check_for_updates)
            .on_press(Message::CheckForUpdates)
            .into(),
        check_on_startup,
        text((tr.current_version)(crate::app::update::APP_VERSION))
            .style(fg_secondary())
            .into(),
        status,
    ]
}

fn language_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.language_lbl,
        Language::ALL.iter().map(|&language| {
            (
                language.label(),
                player.config.language == language,
                Message::SettingsChanged(SettingsChange::Language(language)),
            )
        }),
    )
}

fn theme_picker(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.theme_lbl,
        theme::ThemeKind::ALL.iter().map(|&kind| {
            (
                player.strings.theme_label(kind),
                player.config.theme_kind == kind,
                Message::SettingsChanged(SettingsChange::Theme(kind)),
            )
        }),
    )
}

/// One provider's on/off switch. Switched-off providers are hidden from every
/// picker (search bar, default provider, context menus, artist headers,
/// server-playlist groups); their existing tracks keep playing. `labelled`
/// draws the provider's name next to the box, which the custom-provider rows
/// skip because their own row already shows it.
fn provider_checkbox(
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
fn capability_summary(player: &MusicPlayer, caps: ProviderCaps) -> Element<'_, Message, AppTheme> {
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
        .style(fg_secondary())
        .into()
}

/// The built-in providers' checkboxes plus the custom-provider list.
fn providers_section(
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
                        capability_summary(player, provider.capabilities()),
                    ])
                    .spacing(theme::SPACING_2XS)
                    .into()
                }),
        )
        .spacing(theme::SPACING_MD);

    [
        default_provider_picker(player),
        builtin.into(),
        text(tr.sec_providers).style(fg_secondary()).into(),
        custom_providers_section(player),
    ]
}

fn custom_providers_section(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
    let tr = &player.strings;
    let dir = tr.direction;
    let children = player
        .custom_providers
        .providers
        .is_empty()
        .then(|| text(tr.custom_provider_none).style(fg_secondary()).into())
        .into_iter()
        .chain(player.custom_providers.providers.iter().map(|provider| {
            let info = dir
                .column([
                    text(&provider.name).style(fg_accent()).into(),
                    text(format!(
                        "{} · {}",
                        provider.kind().label(),
                        provider.location()
                    ))
                    .style(fg_secondary())
                    .into(),
                ])
                .spacing(theme::SPACING_2XS)
                .width(Length::Fill);
            let actions = dir
                .row(
                    [
                        text_button(tr.ctx_edit)
                            .on_press(Message::CustomProviderEdit(provider.id))
                            .into(),
                        text_button(tr.delete)
                            .on_press(Message::CustomProviderDelete(provider.id))
                            .into(),
                    ]
                    .into_iter(),
                )
                .spacing(theme::SPACING_XS);
            dir.row(
                [
                    provider_checkbox(
                        player,
                        ProviderId::Custom(provider.kind(), provider.id),
                        false,
                    ),
                    info.into(),
                    actions.into(),
                ]
                .into_iter(),
            )
            .spacing(theme::SPACING_MD)
            .align_y(alignment::Vertical::Center)
            .into()
        }))
        .chain([player.custom_provider_form.as_ref().map_or_else(
            || {
                text_button(tr.custom_provider_add)
                    .on_press(Message::CustomProviderAdd)
                    .into()
            },
            |form| custom_provider_form(player, form),
        )]);

    dir.column(children).spacing(theme::SPACING_MD).into()
}

fn custom_provider_form<'a>(
    player: &'a MusicPlayer,
    form: &'a CustomProviderForm,
) -> Element<'a, Message, AppTheme> {
    let tr = &player.strings;
    let dir = tr.direction;
    let title = if form.id.is_some() {
        tr.ctx_edit
    } else {
        tr.custom_provider_add
    };

    let testing = matches!(form.test, ConnectionTest::Testing);
    let actions = dir
        .row(
            [
                text_button(tr.custom_provider_test)
                    .on_press_maybe((!testing).then_some(Message::CustomProviderTest))
                    .into(),
                text_button(tr.save)
                    .on_press(Message::CustomProviderSave)
                    .into(),
                text_button(tr.cancel)
                    .on_press(Message::CustomProviderCancel)
                    .into(),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_XS);

    let status = match &form.test {
        ConnectionTest::Idle => None,
        ConnectionTest::Testing => Some(
            text(tr.custom_provider_testing)
                .style(fg_secondary())
                .into(),
        ),
        ConnectionTest::Ok(detail) => Some(
            text((tr.custom_provider_test_ok)(detail))
                .style(fg_accent())
                .into(),
        ),
        ConnectionTest::Failed(error) => Some(
            text((tr.custom_provider_test_failed)(error))
                .style(fg_secondary())
                .into(),
        ),
    };

    let children = [text(title)
        .size(theme::TEXT_SIZE_LG)
        .style(fg_accent())
        .into()]
    .into_iter()
    .chain(custom_provider_fields(player, form))
    .chain([actions.into()])
    .chain(status);

    dir.column(children).spacing(theme::SPACING_SM).into()
}

fn custom_provider_kind_picker<'a>(
    player: &'a MusicPlayer,
    form: &'a CustomProviderForm,
) -> Element<'a, Message, AppTheme> {
    picker(
        player.strings.direction,
        player.strings.custom_provider_type_lbl,
        CustomProviderKind::ALL.iter().map(|&kind| {
            (
                kind.label(),
                form.draft.kind() == kind,
                Message::CustomProviderKindChanged(kind),
            )
        }),
    )
}

fn custom_provider_fields<'a>(
    player: &'a MusicPlayer,
    form: &'a CustomProviderForm,
) -> Vec<Element<'a, Message, AppTheme>> {
    let tr = &player.strings;
    let dir = tr.direction;
    let name = text_input_row(
        dir,
        tr.custom_provider_name_lbl,
        &form.draft.name,
        "",
        |value| Message::CustomProviderField(CustomProviderField::Name, value),
    );
    let kind = custom_provider_kind_picker(player, form);
    let capabilities = capability_summary(player, form.draft.kind().capabilities());
    match &form.draft.connection {
        CustomProviderConnection::S3(s3) => vec![
            name,
            kind,
            capabilities,
            text_input_row(
                dir,
                tr.custom_provider_bucket_lbl,
                &s3.bucket,
                "my-music",
                |value| Message::CustomProviderField(CustomProviderField::Bucket, value),
            ),
            text_input_row(
                dir,
                tr.custom_provider_region_lbl,
                &s3.region,
                "us-east-1",
                |value| Message::CustomProviderField(CustomProviderField::Region, value),
            ),
            text_input_row(
                dir,
                tr.custom_provider_endpoint_lbl,
                &s3.endpoint,
                "https://s3.us-east-1.amazonaws.com",
                |value| Message::CustomProviderField(CustomProviderField::Endpoint, value),
            ),
            text_input_row(
                dir,
                tr.custom_provider_access_key_lbl,
                &s3.access_key,
                "",
                |value| Message::CustomProviderField(CustomProviderField::AccessKey, value),
            ),
            secure_text_input_row(
                dir,
                tr.custom_provider_secret_key_lbl,
                &s3.secret_key,
                "",
                |value| Message::CustomProviderField(CustomProviderField::SecretKey, value),
            ),
            checkbox(s3.path_style)
                .label(tr.custom_provider_path_style_lbl)
                .on_toggle(Message::CustomProviderPathStyle)
                .spacing(theme::SPACING_MD)
                .into(),
            checkbox(s3.public_bucket)
                .label(tr.custom_provider_public_lbl)
                .on_toggle(Message::CustomProviderPublicBucket)
                .spacing(theme::SPACING_MD)
                .into(),
        ],
        CustomProviderConnection::Subsonic(http) | CustomProviderConnection::Jellyfin(http) => {
            vec![
                name,
                kind,
                capabilities,
                text_input_row(
                    dir,
                    tr.custom_provider_url_lbl,
                    &http.server_url,
                    "https://music.example.com",
                    |value| Message::CustomProviderField(CustomProviderField::ServerUrl, value),
                ),
                text_input_row(
                    dir,
                    tr.custom_provider_username_lbl,
                    &http.username,
                    "",
                    |value| Message::CustomProviderField(CustomProviderField::Username, value),
                ),
                secure_text_input_row(
                    dir,
                    tr.custom_provider_password_lbl,
                    &http.password,
                    "",
                    |value| Message::CustomProviderField(CustomProviderField::Password, value),
                ),
            ]
        }
    }
}

#[allow(clippy::too_many_lines)]
pub(super) fn view_settings(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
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

/// A row in the Settings Dependencies section: name, description, version,
/// live status, and Update/Install/Delete buttons. Even deps already present on
/// the system can be (re)installed as a managed copy, with a "Found on system"
/// note.
fn dep_settings_row(player: &MusicPlayer, kind: DepKind) -> Element<'_, Message, AppTheme> {
    let tr = player.strings;
    let op = player
        .dep_ops
        .get(&kind)
        .unwrap_or(&crate::app::dependency_dialog::IDLE);
    let available = crate::deps::is_available(kind);
    let update = op.update_available.as_deref();
    let idle = !op.status.is_busy();

    let status = dep_settings_status(op, tr, available, update);

    let update_button = update.map(|_| {
        text_button(tr.deps_update).on_press_maybe(idle.then_some(Message::DepSettingsUpdate(kind)))
    });
    let manage = kind.auto_installable().then_some(if op.managed {
        text_button(tr.deps_delete).on_press_maybe(idle.then_some(Message::DepSettingsDelete(kind)))
    } else {
        text_button(tr.deps_install)
            .on_press_maybe(idle.then_some(Message::DepSettingsInstall(kind)))
    });

    let buttons = (update.is_some() || manage.is_some()).then(|| {
        tr.direction
            .row(update_button.into_iter().chain(manage).map(Into::into))
            .spacing(theme::SPACING_SM)
            .into()
    });

    tr.direction
        .column(
            [
                text(kind.name()).style(fg_accent()).into(),
                text(dep_desc(tr, kind)).style(fg_secondary()).into(),
            ]
            .into_iter()
            .chain(op.version.as_deref().map(|version| {
                text((tr.deps_version)(version))
                    .style(fg_secondary())
                    .into()
            }))
            .chain(buttons)
            .chain([status]),
        )
        .spacing(theme::SPACING_XS)
        .into()
}

/// Status line for a dependency row: the live operation first (a successful
/// install falls through to the base state), then a discovered update, then the
/// persistent install state.
fn dep_settings_status(
    op: &DepOpState,
    tr: &Strings,
    available: bool,
    update: Option<&str>,
) -> Element<'static, Message, AppTheme> {
    let live = match &op.status {
        DepStatus::Idle | DepStatus::Installed => None,
        status => dep_status_text(status, tr),
    };
    if let Some(element) = live {
        return element;
    }
    if let Some(tag) = update {
        text((tr.deps_update_available)(tag))
            .style(fg_accent())
            .into()
    } else if op.managed {
        text(tr.deps_managed_by_app).style(fg_accent()).into()
    } else if available {
        text(tr.deps_found_on_system).style(fg_accent()).into()
    } else {
        text(tr.deps_not_installed).style(fg_secondary()).into()
    }
}
