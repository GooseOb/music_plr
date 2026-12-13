use iced::{
    alignment,
    widget::{text, Column, Container, ProgressBar},
    Element, Length,
};

use super::spinner::spinner;
use crate::{
    domain::library::Track,
    infrastructure::support::load_state::LoadState,
    presentation::{
        i18n::Strings,
        model::{dependency_dialog::DepStatus, Message},
        theme,
        theme::AppTheme,
        ui::styles::{bg_secondary, fg_accent, fg_secondary},
    },
};

pub fn empty_state<'a>(msg: impl text::IntoFragment<'a>) -> Element<'a, Message, AppTheme> {
    Container::new(text(msg).style(fg_secondary()))
        .center(Length::Fill)
        .into()
}

pub fn loading_state<'a>(msg: impl text::IntoFragment<'a>) -> Element<'a, Message, AppTheme> {
    Container::new(
        Column::with_children([
            spinner(theme::SPINNER_SIZE),
            text::Text::new(msg).style(fg_secondary()).into(),
        ])
        .spacing(theme::SPACING_SM)
        .align_x(alignment::Horizontal::Center),
    )
    .center(Length::Fill)
    .into()
}

pub fn load_state_tracks<'a>(
    content: &'a LoadState<Vec<Track>>,
    tr: &Strings,
    loading_msg: &'a str,
) -> Result<&'a [Track], Element<'a, Message, AppTheme>> {
    match content {
        LoadState::Ready(tracks) => Ok(tracks),
        LoadState::Loading => Err(loading_state(loading_msg)),
        LoadState::Failed(e) => Err(empty_state((tr.couldnt_load)(e))),
    }
}

/// Download progress bar with a live percentage label, for dependency installs.
/// Shared by the startup dialog and the Settings Dependencies section so the
/// progress rendering can't drift between the two. Callers must ensure `total`
/// is non-zero (otherwise a plain "installing" label is more appropriate).
pub fn dep_progress_bar(
    downloaded: u64,
    total: u64,
    tr: &Strings,
) -> Element<'static, Message, AppTheme> {
    let pct = ((downloaded as f64 / total as f64) * 100.0) as u64;
    let bar = Container::new(ProgressBar::new(
        std::ops::RangeInclusive::new(0.0, total as f32),
        downloaded as f32,
    ))
    .height(8)
    .style(bg_secondary());
    Column::with_children([
        bar.into(),
        text((tr.percent)(pct))
            .size(theme::TEXT_SIZE_XS)
            .style(fg_secondary())
            .into(),
    ])
    .spacing(theme::SPACING_XS)
    .into()
}

/// Live status text for a dependency operation, shared by the startup dialog
/// and the Settings Dependencies section so the wording can't drift. Returns
/// `None` for `Idle`, letting the caller layer its own base-state text on top.
pub fn dep_status_text(
    status: &DepStatus,
    tr: &Strings,
) -> Option<Element<'static, Message, AppTheme>> {
    match status {
        DepStatus::Idle => None,
        DepStatus::Installing { downloaded, total } => Some(if *total > 0 {
            dep_progress_bar(*downloaded, *total, tr)
        } else {
            text(tr.deps_installing).style(fg_secondary()).into()
        }),
        DepStatus::Installed => Some(text(tr.deps_installed).style(fg_accent()).into()),
        DepStatus::InstallFailed(e) => Some(
            text((tr.deps_failed_detail)(e))
                .style(fg_secondary())
                .into(),
        ),
        DepStatus::Deleting => Some(text(tr.deps_deleting).style(fg_secondary()).into()),
        DepStatus::DeleteFailed(e) => Some(
            text((tr.deps_delete_failed_detail)(e))
                .style(fg_secondary())
                .into(),
        ),
    }
}
