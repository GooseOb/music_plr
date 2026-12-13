use iced::{
    alignment,
    widget::{checkbox, text},
    Element, Length,
};

use super::{
    picker,
    providers::{capability_summary, provider_checkbox},
};
use crate::{
    domain::catalog::ProviderId,
    infrastructure::data::custom_providers::{CustomProviderConnection, CustomProviderKind},
    presentation::{
        model::{
            custom_provider::{ConnectionTest, CustomProviderField, CustomProviderForm},
            Message, MusicPlayer,
        },
        theme,
        theme::AppTheme,
        ui::{
            styles::{fg_accent, fg_secondary},
            widgets::{secure_text_input_row, text_button, text_input_row},
        },
    },
};

pub(super) fn custom_providers_section(player: &MusicPlayer) -> Element<'_, Message, AppTheme> {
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
