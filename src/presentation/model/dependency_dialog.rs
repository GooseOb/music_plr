//! State for the startup "missing dependencies" dialog.
//!
//! `MusicPlayer` opens this dialog when [`crate::infrastructure::support::deps::detect_missing`] reports
//! something absent. The user checks which auto-installable deps to fetch
//! (default: all) and either installs them or discards.

use std::collections::{HashMap, HashSet};

use crate::{infrastructure::support::deps::DepKind, presentation::i18n::Strings};

/// Per-dependency state shared by the startup dialog and the Settings view so
/// progress and results survive navigation.
#[derive(Debug, Default)]
pub struct DepOpState {
    /// Live operation, or how the last one ended.
    pub status: DepStatus,
    /// Version the app would run for this dependency (the resolved binary's
    /// release tag or `--version`), refreshed by the background probe and
    /// after install/delete.
    pub version: Option<String>,
    /// Whether the app manages its own copy, cached so rendering a row never
    /// touches the filesystem.
    pub managed: bool,
    /// Newer upstream tag when the managed copy is out of date.
    pub update_available: Option<String>,
}

impl DepOpState {
    /// State for `kind` as detected at startup: the cheap local checks only.
    /// The resolved version arrives from the background probe, which keeps
    /// `yt-dlp --version` off the startup path.
    pub fn detected(kind: DepKind) -> Self {
        Self {
            managed: crate::infrastructure::support::deps::installed_via_app(kind),
            ..Self::default()
        }
    }

    /// Refresh the captured install state after an install or delete.
    pub fn refresh(&mut self, kind: DepKind) {
        self.version = crate::infrastructure::support::deps::installed_version(kind);
        self.managed = crate::infrastructure::support::deps::installed_via_app(kind);
    }

    /// Record download progress only while an install is running, so a late
    /// progress event can't move the bar of a finished install.
    pub fn set_progress(&mut self, downloaded: u64, total: u64) {
        if let DepStatus::Installing {
            downloaded: current,
            total: size,
        } = &mut self.status
        {
            *current = downloaded;
            *size = total;
        }
    }
}

/// Stand-in for a dependency with no entry in `MusicPlayer.dep_ops`; the map
/// is pre-populated for every kind, so this only guards a future gap.
pub static IDLE: std::sync::LazyLock<DepOpState> = std::sync::LazyLock::new(DepOpState::default);

/// Mutually exclusive phases of a dependency operation: the state can't claim
/// to be installing and deleting at once, or carry a stale result into the
/// next run.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum DepStatus {
    #[default]
    Idle,
    Installing {
        downloaded: u64,
        total: u64,
    },
    Installed,
    InstallFailed(String),
    Deleting,
    DeleteFailed(String),
}

impl DepStatus {
    pub fn installing() -> Self {
        Self::Installing {
            downloaded: 0,
            total: 0,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Installing { .. } | Self::Deleting)
    }
}

#[derive(Debug, Default, Clone)]
pub struct DependencyDialog {
    pub missing: Vec<DepKind>,
    /// Dependencies available on the system but not managed by the app, shown in
    /// a separate "found on system" section; the user may opt to install a managed
    /// copy, unchecked by default.
    pub found: Vec<DepKind>,
    /// Auto-installable missing deps the user has checked (all checked by
    /// default); the install action fetches exactly these.
    pub selected: HashSet<DepKind>,
}

impl DependencyDialog {
    pub fn new(missing: Vec<DepKind>, found: Vec<DepKind>) -> Self {
        // Default-select every auto-installable missing dep. Found-on-system
        // deps start unchecked: the user must explicitly opt to install a
        // managed copy.
        let selected = missing
            .iter()
            .copied()
            .filter(|d| d.auto_installable())
            .collect();
        Self {
            missing,
            found,
            selected,
        }
    }

    /// Auto-installable deps the user selected that haven't been attempted
    /// yet, read from the shared `ops` map (the single source of truth for
    /// per-dependency install state).
    pub fn pending(&self, ops: &HashMap<DepKind, DepOpState>) -> Vec<DepKind> {
        self.selected
            .iter()
            .copied()
            .filter(|d| ops.get(d).is_none_or(|o| o.status == DepStatus::Idle))
            .collect()
    }

    /// Whether every selected dep has finished (success or failure), so the
    /// install button can disable and the dialog can show completion.
    pub fn all_resolved(&self, ops: &HashMap<DepKind, DepOpState>) -> bool {
        self.selected.iter().all(|d| {
            ops.get(d).is_some_and(|o| {
                matches!(o.status, DepStatus::Installed | DepStatus::InstallFailed(_))
            })
        })
    }
}

/// Description line for a dependency kind, shown in both the startup dialog and
/// the Settings Dependencies section. Single source for the `DepKind` → text
/// mapping so the two views can't drift apart.
pub fn dep_desc(tr: &Strings, kind: DepKind) -> &'static str {
    match kind {
        DepKind::YtDlp => tr.deps_yt_dlp_desc,
    }
}
