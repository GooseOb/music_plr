//! The startup dialog for missing external dependencies.

use iced::{
    alignment,
    widget::{checkbox, scrollable, text, Column},
    Element,
};

use crate::{
    infrastructure::support::deps::DepKind,
    presentation::{
        model::{dependency_dialog::dep_desc, Message, MusicPlayer},
        theme,
        theme::AppTheme,
        ui::{
            overlay::view_dialog,
            styles::{button_style_primary, fg_accent, fg_secondary},
            widgets::{dep_status_text, dialog_button, dialog_button_row},
        },
    },
};

/// Startup dialog listing missing external dependencies. Each auto-installable
/// dep is a checkbox (default-checked); the user installs the checked ones or
/// discards.
pub(crate) fn view_dependency_dialog<'a>(
    player: &'a MusicPlayer,
    dialog: &'a crate::presentation::model::DependencyDialog,
) -> Element<'a, Message, AppTheme> {
    let tr = player.strings;

    let missing = !dialog.missing.is_empty();
    let found = !dialog.found.is_empty();
    let rows = missing
        .then(|| {
            [
                text(tr.deps_title).size(theme::TEXT_SIZE_LG).into(),
                text(tr.deps_intro).style(fg_secondary()).into(),
                scrollable(
                    Column::with_children(
                        dialog
                            .missing
                            .iter()
                            .map(|&kind| dep_checkbox_row(player, dialog, kind)),
                    )
                    .spacing(theme::SPACING_SM),
                )
                .into(),
            ]
        })
        .into_iter()
        .flatten()
        .chain(
            found
                .then(|| {
                    [
                        text(tr.deps_found_section_title)
                            .size(theme::TEXT_SIZE_LG)
                            .into(),
                        text(tr.deps_found_section_intro)
                            .style(fg_secondary())
                            .into(),
                        scrollable(
                            Column::with_children(
                                dialog
                                    .found
                                    .iter()
                                    .map(|&kind| dep_checkbox_row(player, dialog, kind)),
                            )
                            .spacing(theme::SPACING_SM),
                        )
                        .into(),
                    ]
                })
                .into_iter()
                .flatten(),
        );

    let pending = dialog.pending(&player.dep_ops);
    let installing_any = player.dep_ops.values().any(|o| o.status.is_busy());
    let install_btn = dialog_button(tr.deps_install_selected)
        .style(button_style_primary())
        .on_press_maybe(if pending.is_empty() && !installing_any {
            None
        } else {
            Some(Message::DepInstall)
        });
    let discard_btn = dialog_button(tr.deps_discard).on_press(Message::DepDismiss);

    let children = rows.chain([dialog_button_row(
        tr.direction,
        [discard_btn.into(), install_btn.into()].into_iter(),
    )
    .into()]);

    let content = tr
        .direction
        .column(children)
        .spacing(theme::SPACING_MD)
        .padding(theme::SPACING_MD)
        .width(theme::DIALOG_WIDTH_LG);

    view_dialog(content.into(), Message::DepDismiss)
}

/// A checkable dependency row with its name, description, and live status.
fn dep_checkbox_row<'a>(
    player: &'a MusicPlayer,
    dialog: &'a crate::presentation::model::DependencyDialog,
    kind: DepKind,
) -> Element<'a, Message, AppTheme> {
    let tr = &player.strings;
    let checked = dialog.selected.contains(&kind);
    let op = player.dep_ops.get(&kind);

    let header = tr
        .direction
        .row(
            [
                checkbox(checked)
                    .on_toggle(move |_| Message::DepToggle(kind))
                    .into(),
                text(kind.name()).style(fg_accent()).into(),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center);

    let version = op.and_then(|o| o.version.as_deref()).map(|version| {
        text((tr.deps_version)(version))
            .style(fg_secondary())
            .into()
    });

    let rows = [
        header.into(),
        text(dep_desc(tr, kind)).style(fg_secondary()).into(),
    ];
    let status: Option<Element<'a, Message, AppTheme>> =
        op.and_then(|o| dep_status_text(&o.status, tr));

    tr.direction
        .column(rows.into_iter().chain(version).chain(status))
        .spacing(theme::SPACING_XS)
        .into()
}
