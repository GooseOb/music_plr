use iced::{
    widget::{text, text_input},
    Element,
};

use crate::{
    infrastructure::support::load_state::LoadState,
    presentation::{
        model::{Message, MusicPlayer},
        theme,
        theme::AppTheme,
        ui::{
            styles::fg_secondary,
            widgets::{
                scope_tab_row, secure_text_input_row, selectable_input, text_button, text_input_row,
            },
        },
    },
};

pub(super) fn translation_section(
    player: &MusicPlayer,
) -> impl IntoIterator<Item = Element<'_, Message, AppTheme>> {
    let cfg = &player.config;
    let base_url = text_input_row(
        player.strings.direction,
        player.strings.translation_base_url_lbl,
        &cfg.translation_base_url,
        crate::application::settings::DEFAULT_BASE_URL,
        |s| {
            Message::SettingsChanged(
                crate::presentation::features::settings::SettingsChange::TranslationBaseUrl(s),
            )
        },
    );
    let api_key = secure_text_input_row(
        player.strings.direction,
        player.strings.translation_api_key_lbl,
        &cfg.translation_api_key,
        "",
        |s| {
            Message::SettingsChanged(
                crate::presentation::features::settings::SettingsChange::TranslationApiKey(s),
            )
        },
    );
    let model = text_input_row(
        player.strings.direction,
        player.strings.translation_model_lbl,
        &cfg.translation_model,
        crate::application::settings::DEFAULT_MODEL,
        |s| {
            Message::SettingsChanged(
                crate::presentation::features::settings::SettingsChange::TranslationModel(s),
            )
        },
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
                            Message::SettingsChanged(crate::presentation::features::settings::SettingsChange::TranslationModel(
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
