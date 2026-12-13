//! Registry of values the palette can change after an `=` prefix.
use std::borrow::Cow;

use crate::{
    application::{language::Language, settings::ThemeKind},
    domain::catalog::ProviderId,
    infrastructure::{lyrics::LyricsProvider, providers, support::deps::COOKIE_BROWSERS},
    presentation::{
        features::settings::SettingsChange,
        i18n::{language_label, Strings},
        model::{Message, MusicPlayer},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAccent {
    OnLabel,
    OffLabel,
    OnDetail,
    OffDetail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetFieldKind {
    Options,
    Numeric,
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetFieldId {
    Volume,
    SeekTo,
    Theme,
    Language,
    DefaultProvider,
    DefaultLyricsProvider,
    VolumeNormalization,
    DownloadDir,
    CacheMaxSize,
    MaxHistoryVisible,
    MaxHistoryStored,
    MaxRecentlyPlayed,
    CookieBrowser,
    TranslationBaseUrl,
    TranslationApiKey,
    TranslationModel,
    CheckUpdatesOnStartup,
    CheckDepUpdatesOnStartup,
    ProviderEnabled,
    LyricsProviderEnabled,
}

#[derive(Debug, Clone)]
pub struct SetOption {
    pub label: Cow<'static, str>,
    pub value: String,
    pub detail: Option<Cow<'static, str>>,
    pub accent: Option<RowAccent>,
}

impl SetOption {
    fn new(label: impl Into<Cow<'static, str>>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            detail: None,
            accent: None,
        }
    }

    fn label_state(mut self, on: bool) -> Self {
        self.accent = Some(if on {
            RowAccent::OnLabel
        } else {
            RowAccent::OffLabel
        });
        self
    }

    fn state(mut self, on: bool, strings: &Strings) -> Self {
        self.detail = Some(Cow::Borrowed(if on {
            strings.pal_set_on
        } else {
            strings.pal_set_off
        }));
        self.accent = Some(if on {
            RowAccent::OnDetail
        } else {
            RowAccent::OffDetail
        });
        self
    }
}

type CurrentFn = fn(&MusicPlayer) -> Option<Cow<'static, str>>;
type StateFn = fn(&MusicPlayer) -> bool;
type OptionsFn = fn(&MusicPlayer) -> Vec<SetOption>;

#[derive(Debug, Clone, Copy)]
pub struct Bound {
    pub min: f64,
    pub max: Option<f64>,
}

impl Bound {
    pub const fn at_least(min: f64) -> Self {
        Self { min, max: None }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SetField {
    pub id: SetFieldId,
    pub token: &'static str,
    pub label: fn(&Strings) -> &'static str,
    pub keywords: &'static str,
    pub current: Option<CurrentFn>,
    pub state: Option<StateFn>,
    pub options: Option<OptionsFn>,
    pub bounds: Option<Bound>,
    pub kind: SetFieldKind,
}

impl SetField {
    pub const fn new(
        id: SetFieldId,
        token: &'static str,
        label: fn(&Strings) -> &'static str,
        keywords: &'static str,
    ) -> Self {
        Self {
            id,
            token,
            label,
            keywords,
            current: None,
            state: None,
            options: None,
            bounds: None,
            kind: SetFieldKind::Free,
        }
    }

    pub const fn current(mut self, current: CurrentFn) -> Self {
        self.current = Some(current);
        self
    }

    pub const fn bool_current(mut self, current: (CurrentFn, StateFn)) -> Self {
        self.current = Some(current.0);
        self.state = Some(current.1);
        self
    }

    pub const fn options(mut self, options: OptionsFn) -> Self {
        self.options = Some(options);
        self.kind = SetFieldKind::Options;
        self
    }

    pub const fn bounds(mut self, bounds: Bound) -> Self {
        self.bounds = Some(bounds);
        self.kind = SetFieldKind::Numeric;
        self
    }
}

fn on_off(strings: &Strings) -> Vec<SetOption> {
    [(true, strings.pal_set_on), (false, strings.pal_set_off)]
        .into_iter()
        .map(|(on, label)| {
            SetOption::new(Cow::Borrowed(label), if on { "on" } else { "off" }).label_state(on)
        })
        .collect()
}

macro_rules! bool_current {
    ($field:ident) => {
        (
            |player: &MusicPlayer| {
                Some(Cow::Borrowed(if player.config.$field {
                    player.strings.pal_set_on
                } else {
                    player.strings.pal_set_off
                }))
            },
            |player: &MusicPlayer| player.config.$field,
        )
    };
}

fn uint_message(value: &str, bounds: Bound, make: fn(String) -> SettingsChange) -> Option<Message> {
    value.parse::<u64>().ok().map(|v| {
        let v = clamp_to_bounds(v as f64, bounds) as u64;
        Message::SettingsChanged(make(v.to_string()))
    })
}

fn bool_message(value: &str, make: fn(bool) -> SettingsChange) -> Option<Message> {
    parse_bool(value).map(|v| Message::SettingsChanged(make(v)))
}

fn text_message(value: &str, make: fn(String) -> SettingsChange) -> Option<Message> {
    (!value.is_empty()).then(|| Message::SettingsChanged(make(value.to_string())))
}

fn lyrics_provider(value: &str) -> Option<LyricsProvider> {
    LyricsProvider::all()
        .iter()
        .find(|provider| provider.name().eq_ignore_ascii_case(value))
        .copied()
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Some(true),
        "off" | "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn parse_time(value: &str) -> Option<f32> {
    let parts: Vec<_> = value.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut secs = 0.0;
    for part in parts {
        let n: f32 = part.parse().ok()?;
        if n < 0.0 || (part.len() > 1 && part.starts_with('0') && n >= 60.0) {
            return None;
        }
        secs = secs * 60.0 + n;
    }
    (secs.is_finite() && secs >= 0.0).then_some(secs)
}

pub const SET_FIELDS: &[SetField] = &[
    SetField::new(
        SetFieldId::Volume,
        "volume",
        |s| s.palette_set_volume,
        "volume sound level percent",
    )
    .current(|p| {
        Some(Cow::Owned(format!(
            "{}%",
            (p.session.volume * 100.0).round() as u32
        )))
    })
    .bounds(Bound {
        min: 0.0,
        max: Some(100.0),
    }),
    SetField::new(
        SetFieldId::SeekTo,
        "seek",
        |s| s.palette_set_seek,
        "seek jump position time seconds",
    ),
    SetField::new(
        SetFieldId::Theme,
        "theme",
        |s| s.theme_lbl,
        "theme appearance dark light colors",
    )
    .options(|p| {
        ThemeKind::ALL
            .iter()
            .map(|&kind| SetOption::new(Cow::Borrowed(p.strings.theme_label(kind)), kind.token()))
            .collect()
    }),
    SetField::new(
        SetFieldId::Language,
        "language",
        |s| s.language_lbl,
        "language locale translation ui",
    )
    .options(|_| {
        Language::ALL
            .iter()
            .enumerate()
            .map(|(index, &language)| {
                SetOption::new(Cow::Borrowed(language_label(language)), index.to_string())
            })
            .collect()
    }),
    SetField::new(
        SetFieldId::DefaultProvider,
        "default-provider",
        |s| s.default_provider_lbl,
        "default provider streaming source",
    )
    .options(|p| {
        providers::defaultable()
            .into_iter()
            .map(|provider| SetOption::new(p.strings.provider(provider), provider.slug()))
            .collect()
    }),
    SetField::new(
        SetFieldId::DefaultLyricsProvider,
        "default-lyrics-provider",
        |s| s.default_lyrics_provider_lbl,
        "default lyrics provider source",
    )
    .options(|p| {
        p.config
            .enabled_lyrics_providers()
            .into_iter()
            .map(|provider| {
                SetOption::new(
                    Cow::Borrowed(provider.name()),
                    provider.name().to_lowercase(),
                )
            })
            .collect()
    }),
    SetField::new(
        SetFieldId::VolumeNormalization,
        "volume-normalization",
        |s| s.normalize_volume_lbl,
        "volume normalization normalize loudness",
    )
    .bool_current(bool_current!(volume_normalization))
    .options(|p| on_off(p.strings)),
    SetField::new(
        SetFieldId::DownloadDir,
        "download-dir",
        |s| s.download_dir_lbl,
        "download directory folder path",
    )
    .current(|p| Some(Cow::Owned(p.config.download_dir.clone()))),
    SetField::new(
        SetFieldId::CacheMaxSize,
        "cache-size",
        |s| s.cache_size_lbl,
        "cache size limit megabytes storage",
    )
    .current(|p| Some(Cow::Owned(p.config.cache_max_size_mb.to_string())))
    .bounds(Bound::at_least(1.0)),
    SetField::new(
        SetFieldId::MaxHistoryVisible,
        "history-rows",
        |s| s.hist_rows_lbl,
        "search history visible rows",
    )
    .current(|p| Some(Cow::Owned(p.config.max_search_history_visible.to_string())))
    .bounds(Bound::at_least(1.0)),
    SetField::new(
        SetFieldId::MaxHistoryStored,
        "history-entries",
        |s| s.hist_entries_lbl,
        "search history stored entries",
    )
    .current(|p| Some(Cow::Owned(p.config.max_search_history_stored.to_string())))
    .bounds(Bound::at_least(1.0)),
    SetField::new(
        SetFieldId::MaxRecentlyPlayed,
        "recent-kept",
        |s| s.recent_kept_lbl,
        "recently played kept count history",
    )
    .current(|p| Some(Cow::Owned(p.config.max_recently_played.to_string())))
    .bounds(Bound::at_least(1.0)),
    SetField::new(
        SetFieldId::CookieBrowser,
        "cookie-browser",
        |s| s.cookie_browser_lbl,
        "cookies browser age restricted",
    )
    .current(|p| {
        Some(
            p.config
                .cookie_browser
                .clone()
                .map_or_else(|| Cow::Borrowed(p.strings.cookies_off), Cow::Owned),
        )
    })
    .options(|p| {
        std::iter::once(SetOption::new(Cow::Borrowed(p.strings.cookies_off), "off"))
            .chain(
                COOKIE_BROWSERS
                    .iter()
                    .map(|&browser| SetOption::new(Cow::Borrowed(browser), browser.to_lowercase())),
            )
            .collect()
    }),
    SetField::new(
        SetFieldId::TranslationBaseUrl,
        "translation-url",
        |s| s.translation_base_url_lbl,
        "translation server url openai",
    )
    .current(|p| Some(Cow::Owned(p.config.translation_base_url.clone()))),
    SetField::new(
        SetFieldId::TranslationApiKey,
        "translation-key",
        |s| s.translation_api_key_lbl,
        "translation api key secret",
    ),
    SetField::new(
        SetFieldId::TranslationModel,
        "translation-model",
        |s| s.translation_model_lbl,
        "translation model ai",
    )
    .current(|p| Some(Cow::Owned(p.config.translation_model.clone())))
    .options(|p| match &p.translation_models {
        Some(crate::infrastructure::support::load_state::LoadState::Ready(models)) => models
            .iter()
            .map(|model| SetOption::new(Cow::Owned(model.clone()), model.clone()))
            .collect(),
        _ => Vec::new(),
    }),
    SetField::new(
        SetFieldId::CheckUpdatesOnStartup,
        "check-updates",
        |s| s.check_updates_on_startup_lbl,
        "check app updates startup automatic",
    )
    .bool_current(bool_current!(check_updates_on_startup))
    .options(|p| on_off(p.strings)),
    SetField::new(
        SetFieldId::CheckDepUpdatesOnStartup,
        "check-dependency-updates",
        |s| s.check_dep_updates_on_startup_lbl,
        "check dependency yt-dlp updates startup",
    )
    .bool_current(bool_current!(check_dep_updates_on_startup))
    .options(|p| on_off(p.strings)),
    SetField::new(
        SetFieldId::ProviderEnabled,
        "providers",
        |s| s.palette_set_provider,
        "enable disable providers on off",
    )
    .options(|p| {
        ProviderId::builtin_all()
            .iter()
            .copied()
            .chain(crate::infrastructure::data::custom_providers::all_provider_ids())
            .map(|provider| {
                SetOption::new(p.strings.provider(provider), provider.slug())
                    .state(providers::enabled(provider), p.strings)
            })
            .collect()
    }),
    SetField::new(
        SetFieldId::LyricsProviderEnabled,
        "lyrics-providers",
        |s| s.palette_set_lyrics_provider,
        "enable disable lyrics providers on off",
    )
    .options(|p| {
        LyricsProvider::all()
            .iter()
            .map(|&provider| {
                SetOption::new(
                    Cow::Borrowed(provider.name()),
                    provider.name().to_lowercase(),
                )
                .state(p.config.lyrics_provider_enabled(provider), p.strings)
            })
            .collect()
    }),
];

pub fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

pub fn clamp_to_bounds(value: f64, bounds: Bound) -> f64 {
    value.clamp(bounds.min, bounds.max.unwrap_or(f64::INFINITY))
}

impl SetFieldId {
    pub fn bounds(self) -> Option<Bound> {
        self.field().bounds
    }

    pub fn id(self) -> &'static str {
        self.field().token
    }

    pub fn kind(self) -> SetFieldKind {
        self.field().kind
    }

    pub fn accent(self, player: &MusicPlayer) -> Option<RowAccent> {
        self.field().state.map(|state| {
            if state(player) {
                RowAccent::OnDetail
            } else {
                RowAccent::OffDetail
            }
        })
    }

    pub fn parse(text: &str) -> Option<Self> {
        let needle = text.trim().trim_start_matches('=').trim().to_lowercase();
        SET_FIELDS
            .iter()
            .find(|field| field.token == needle)
            .map(|field| field.id)
    }

    /// Whether `text` is still a partial field name rather than a committed
    /// value (`volume norm` names a field, `volume 50` does not).
    pub fn is_partial(text: &str) -> bool {
        let needle = text.to_lowercase().replace(' ', "-");
        SET_FIELDS
            .iter()
            .any(|field| field.token.starts_with(&needle))
    }

    pub fn field(self) -> &'static SetField {
        SET_FIELDS
            .iter()
            .find(|field| field.id == self)
            .expect("every id is in the registry")
    }

    pub fn options(self, player: &MusicPlayer) -> Vec<SetOption> {
        self.field().options.map(|f| f(player)).unwrap_or_default()
    }

    pub fn message(self, value: &str, player: &MusicPlayer) -> Option<Message> {
        let value = value.trim();
        match self {
            Self::Volume => value.parse::<f32>().ok().map(|v| {
                Message::SetVolume(
                    (clamp_to_bounds(f64::from(v), self.bounds().expect("volume bounds")) as f32)
                        / 100.0,
                )
            }),
            Self::SeekTo => {
                let secs = parse_time(value)?;
                (player.duration > 0.0 && player.duration.is_finite())
                    .then(|| Message::Seek((secs / player.duration).clamp(0.0, 1.0)))
            }
            _ => self.settings_message(value, player),
        }
    }

    fn settings_message(self, value: &str, player: &MusicPlayer) -> Option<Message> {
        match self {
            Self::Theme => ThemeKind::parse(&value.to_lowercase())
                .map(|kind| Message::SettingsChanged(SettingsChange::Theme(kind))),
            Self::Language => {
                let index: usize = value.parse().ok()?;
                Language::ALL
                    .get(index)
                    .map(|&language| Message::SettingsChanged(SettingsChange::Language(language)))
            }
            Self::DefaultProvider
            | Self::DefaultLyricsProvider
            | Self::ProviderEnabled
            | Self::LyricsProviderEnabled => self.provider_message(value, player),
            Self::VolumeNormalization => bool_message(value, SettingsChange::VolumeNormalization),
            Self::DownloadDir => text_message(value, SettingsChange::DownloadDir),
            Self::CacheMaxSize => uint_message(value, self.bounds()?, SettingsChange::CacheMaxSize),
            Self::MaxHistoryVisible => {
                uint_message(value, self.bounds()?, SettingsChange::MaxHistoryVisible)
            }
            Self::MaxHistoryStored => {
                uint_message(value, self.bounds()?, SettingsChange::MaxHistoryStored)
            }
            Self::MaxRecentlyPlayed => {
                uint_message(value, self.bounds()?, SettingsChange::MaxRecentlyPlayed)
            }
            Self::CookieBrowser => {
                if value.eq_ignore_ascii_case("off") {
                    return Some(Message::SettingsChanged(SettingsChange::CookieBrowser(
                        None,
                    )));
                }
                COOKIE_BROWSERS
                    .iter()
                    .find(|browser| browser.eq_ignore_ascii_case(value))
                    .map(|&browser| {
                        Message::SettingsChanged(SettingsChange::CookieBrowser(Some(
                            browser.to_string(),
                        )))
                    })
            }
            Self::TranslationBaseUrl => text_message(value, SettingsChange::TranslationBaseUrl),
            Self::TranslationApiKey => Some(Message::SettingsChanged(
                SettingsChange::TranslationApiKey(value.to_string()),
            )),
            Self::TranslationModel => text_message(value, SettingsChange::TranslationModel),
            Self::CheckUpdatesOnStartup => {
                bool_message(value, SettingsChange::CheckUpdatesOnStartup)
            }
            Self::CheckDepUpdatesOnStartup => {
                bool_message(value, SettingsChange::CheckDepUpdatesOnStartup)
            }
            Self::Volume | Self::SeekTo => None,
        }
    }

    fn provider_message(self, value: &str, player: &MusicPlayer) -> Option<Message> {
        match self {
            Self::DefaultProvider => ProviderId::from_slug(value)
                .filter(|provider| {
                    let caps = providers::capabilities(*provider);
                    caps.stream && caps.download
                })
                .map(|provider| {
                    Message::SettingsChanged(SettingsChange::DefaultProvider(provider))
                }),
            Self::DefaultLyricsProvider => lyrics_provider(value).map(|provider| {
                Message::SettingsChanged(SettingsChange::DefaultLyricsProvider(provider))
            }),
            Self::ProviderEnabled => ProviderId::from_slug(value).map(|provider| {
                Message::SettingsChanged(SettingsChange::ProviderEnabled(
                    provider,
                    !providers::enabled(provider),
                ))
            }),
            Self::LyricsProviderEnabled => lyrics_provider(value)
                .or_else(|| {
                    value
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| LyricsProvider::all().get(i).copied())
                })
                .map(|provider| {
                    Message::SettingsChanged(SettingsChange::LyricsProviderEnabled(
                        provider,
                        !player.config.lyrics_provider_enabled(provider),
                    ))
                }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        application::language::Language, infrastructure::data::config,
        presentation::i18n::StringsFor,
    };

    #[test]
    fn every_field_has_a_label_in_every_language() {
        for language in Language::ALL {
            let strings = language.strings();
            for field in SET_FIELDS {
                assert!(
                    !(field.label)(strings).is_empty(),
                    "{:?} {language:?}",
                    field.id
                );
                assert!(!field.keywords.is_empty(), "{:?}", field.id);
            }
        }
    }

    #[test]
    fn ids_parse_from_their_canonical_token() {
        for field in SET_FIELDS {
            assert_eq!(SetFieldId::parse(field.id.id()), Some(field.id));
            assert_eq!(
                SetFieldId::parse(&format!("= {}", field.id.id())),
                Some(field.id)
            );
        }
    }

    #[test]
    fn values_parse_into_messages() {
        let mut player = MusicPlayer::new_with(config::Config::default());
        player.duration = 100.0;
        let cases = [
            (SetFieldId::Volume, "50"),
            (SetFieldId::SeekTo, "1:30"),
            (SetFieldId::Theme, "light"),
            (SetFieldId::Language, "1"),
            (SetFieldId::DefaultProvider, "youtube"),
            (SetFieldId::DefaultLyricsProvider, "lrclib"),
            (SetFieldId::VolumeNormalization, "on"),
            (SetFieldId::DownloadDir, "/tmp/music"),
            (SetFieldId::CacheMaxSize, "500"),
            (SetFieldId::MaxHistoryVisible, "10"),
            (SetFieldId::MaxHistoryStored, "50"),
            (SetFieldId::MaxRecentlyPlayed, "20"),
            (SetFieldId::CookieBrowser, "off"),
            (SetFieldId::TranslationBaseUrl, "http://localhost:1234/v1"),
            (SetFieldId::TranslationApiKey, ""),
            (SetFieldId::TranslationModel, "model"),
            (SetFieldId::CheckUpdatesOnStartup, "off"),
            (SetFieldId::CheckDepUpdatesOnStartup, "on"),
            (SetFieldId::ProviderEnabled, "youtube"),
            (SetFieldId::LyricsProviderEnabled, "lrclib"),
        ];
        for (id, value) in cases {
            assert!(id.message(value, &player).is_some(), "{id:?} <- {value}");
        }
        assert!(SetFieldId::Volume.message("101", &player).is_some());
        assert!(
            (clamp_to_bounds(101.0, SetFieldId::Volume.bounds().unwrap()) - 100.0).abs() < 0.001
        );
        assert!((clamp_to_bounds(-5.0, SetFieldId::Volume.bounds().unwrap()) - 0.0).abs() < 0.001);
        assert!(SetFieldId::SeekTo.message("bad", &player).is_none());
        assert!(SetFieldId::Theme.message("purple", &player).is_none());
    }

    #[test]
    fn provider_toggle_lists_disabled_providers_with_their_state() {
        let player = MusicPlayer::new_with(config::Config::default());
        crate::infrastructure::providers::set_disabled_providers(vec![ProviderId::YouTube]);
        let options = SetFieldId::ProviderEnabled.options(&player);
        let youtube = options
            .iter()
            .find(|option| option.value == "youtube")
            .expect("a switched-off provider is still listed");
        assert_eq!(youtube.detail.as_deref(), Some(player.strings.pal_set_off));
        let soundcloud = options
            .iter()
            .find(|option| option.value == "soundcloud")
            .expect("an enabled provider is listed");
        assert_eq!(
            soundcloud.detail.as_deref(),
            Some(player.strings.pal_set_on)
        );
        crate::infrastructure::providers::set_disabled_providers(Vec::new());
    }

    #[test]
    fn theme_options_are_localized_but_values_stay_stable() {
        for language in Language::ALL {
            let config = config::Config {
                language,
                ..config::Config::default()
            };
            let player = MusicPlayer::new_with(config);
            let options = SetFieldId::Theme.options(&player);
            let labels: Vec<_> = options.iter().map(|option| option.label.as_ref()).collect();
            assert_eq!(
                labels,
                vec![
                    language.strings().theme_dark,
                    language.strings().theme_light
                ],
                "{language:?}"
            );
            let values: Vec<_> = options.iter().map(|option| option.value.as_str()).collect();
            assert_eq!(values, vec!["dark", "light"], "{language:?}");
        }
    }

    #[test]
    fn provider_options_use_localized_names() {
        let player = MusicPlayer::new_with(config::Config::default());
        let options = SetFieldId::ProviderEnabled.options(&player);
        let youtube = options
            .iter()
            .find(|option| option.value == "youtube")
            .expect("YouTube is listed");
        assert_eq!(youtube.label, player.strings.provider(ProviderId::YouTube));
    }

    #[test]
    fn time_values_accept_seconds_and_colon_forms() {
        assert_eq!(parse_time("90"), Some(90.0));
        assert_eq!(parse_time("1:30"), Some(90.0));
        assert_eq!(parse_time("1:02:03"), Some(3723.0));
        assert_eq!(parse_time("noon"), None);
    }
}
