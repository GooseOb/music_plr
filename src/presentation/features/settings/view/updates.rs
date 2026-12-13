use iced::{
    widget::{checkbox, text, Space},
    Element,
};

use crate::{
    infrastructure::support::deps::DepKind,
    presentation::{
        features::{settings::SettingsChange, updates::UpdateStatus},
        i18n::Strings,
        model::{
            dependency_dialog::{dep_desc, DepOpState, DepStatus},
            Message, MusicPlayer,
        },
        theme,
        theme::AppTheme,
        ui::{
            styles::{fg_accent, fg_secondary},
            widgets::{dep_status_text, text_button},
        },
    },
};

pub(super) fn updates_section(
    player: &MusicPlayer,
) -> impl IntoIterator<Item = Element<'_, Message, AppTheme>> {
    let tr = &player.strings;
    let check_on_startup = checkbox(player.config.check_updates_on_startup)
        .label(tr.check_updates_on_startup_lbl)
        .on_toggle(|b| Message::SettingsChanged(SettingsChange::CheckUpdatesOnStartup(b)))
        .spacing(theme::SPACING_MD)
        .into();
    let status: Element<'_, Message, AppTheme> = match &player.update_status {
        UpdateStatus::Unchecked => Space::new().into(),
        UpdateStatus::Checking => text(tr.checking_for_updates).style(fg_secondary()).into(),
        UpdateStatus::UpToDate => text(tr.up_to_date).style(fg_accent()).into(),
        UpdateStatus::Available { version, .. } => tr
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
        UpdateStatus::Updating { progress } => {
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
        UpdateStatus::UpdateApplied { version } => {
            text((tr.update_applied)(version)).style(fg_accent()).into()
        }
        UpdateStatus::Error(e) => text((tr.update_failed)(e)).style(fg_secondary()).into(),
        UpdateStatus::PackageManaged => text(tr.package_managed).style(fg_secondary()).into(),
    };

    [
        text_button(tr.check_for_updates)
            .on_press(Message::CheckForUpdates)
            .into(),
        check_on_startup,
        text((tr.current_version)(
            crate::presentation::features::updates::APP_VERSION,
        ))
        .style(fg_secondary())
        .into(),
        status,
    ]
}

/// A row in the Settings Dependencies section: name, description, version,
/// live status, and Update/Install/Delete buttons. Even deps already present on
/// the system can be (re)installed as a managed copy, with a "Found on system"
/// note.
pub(super) fn dep_settings_row(
    player: &MusicPlayer,
    kind: DepKind,
) -> Element<'_, Message, AppTheme> {
    let tr = player.strings;
    let op = player
        .dep_ops
        .get(&kind)
        .unwrap_or(&crate::presentation::model::dependency_dialog::IDLE);
    let available = crate::infrastructure::support::deps::is_available(kind);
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
