//! Background install and version-probe plumbing for runtime dependencies.
pub(crate) mod view;

use iced::Task;

use crate::{
    infrastructure::support::deps::DepKind,
    presentation::model::{
        dependency_dialog::DepStatus,
        dialog::Dialog,
        message::{BackendResult, Message},
        MusicPlayer,
    },
};

impl MusicPlayer {
    /// Spawn a background install thread that reports download progress and the
    /// final result back to the main thread through `tx` (as [`BackendResult`]).
    /// Single helper for both the startup dialog and the Settings view so the
    /// install/report plumbing lives in one place.
    fn spawn_dep_install(tx: tokio::sync::mpsc::UnboundedSender<BackendResult>, kind: DepKind) {
        std::thread::spawn(move || {
            let tx_progress = tx.clone();
            let result =
                crate::infrastructure::support::deps::install(kind, move |downloaded, total| {
                    let _ = tx_progress
                        .send(BackendResult::DependencyProgress(kind, downloaded, total));
                });
            let _ = tx.send(BackendResult::DependencyInstalled(
                kind,
                result.map_err(|e| e.to_string()),
            ));
        });
    }

    /// Spawn a background install thread for each selected, not-yet-attempted
    /// dependency. Results arrive via [`BackendResult::DependencyInstalled`],
    /// bridged to the UI as they land and applied in [`Self::process_result`].
    pub(crate) fn handle_install_dependencies(&mut self) -> Task<Message> {
        let Some(Dialog::Dependencies(dialog)) = &self.dialog else {
            return Task::none();
        };
        let pending = dialog.pending(&self.dep_ops);
        let tx = self.result_tx.clone();
        for kind in pending {
            self.dep_ops.entry(kind).or_default().status = DepStatus::installing();
            Self::spawn_dep_install(tx.clone(), kind);
        }
        Task::none()
    }

    /// Install a single dependency from the Settings view into the app cache.
    /// Progress/result land in [`BackendResult::DependencyInstalled`] and update
    /// [`MusicPlayer::dep_ops`].
    pub(crate) fn handle_dep_settings_install(&mut self, kind: DepKind) {
        if !kind.auto_installable() {
            return;
        }
        let op = self.dep_ops.entry(kind).or_default();
        if op.status.is_busy() {
            return;
        }
        op.status = DepStatus::installing();
        Self::spawn_dep_install(self.result_tx.clone(), kind);
    }

    /// Remove the app-managed copy of a dependency from the Settings view.
    /// Result lands in [`BackendResult::DependencyDeleted`] and updates
    /// [`MusicPlayer::dep_ops`].
    pub(crate) fn handle_dep_settings_delete(&mut self, kind: DepKind) {
        if !crate::infrastructure::support::deps::installed_via_app(kind) {
            return;
        }
        let op = self.dep_ops.entry(kind).or_default();
        if op.status.is_busy() {
            return;
        }
        op.status = DepStatus::Deleting;
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let result = crate::infrastructure::support::deps::uninstall(kind);
            let _ = tx.send(BackendResult::DependencyDeleted(
                kind,
                result.map_err(|e| e.to_string()),
            ));
        });
    }

    /// Update the app-managed dependency to the tag found by the release
    /// check. Progress and the result reuse the install plumbing, so the
    /// Settings row and startup dialog share one status.
    pub(crate) fn handle_dep_settings_update(&mut self, kind: DepKind) {
        let Some(tag) = self
            .dep_ops
            .get(&kind)
            .and_then(|op| op.update_available.clone())
        else {
            return;
        };
        let op = self.dep_ops.entry(kind).or_default();
        if op.status.is_busy() {
            return;
        }
        op.status = DepStatus::installing();
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let tx_progress = tx.clone();
            let result = crate::infrastructure::support::deps::install_version(
                kind,
                &tag,
                move |downloaded, total| {
                    let _ = tx_progress
                        .send(BackendResult::DependencyProgress(kind, downloaded, total));
                },
            );
            let _ = tx.send(BackendResult::DependencyInstalled(
                kind,
                result.map_err(|e| e.to_string()),
            ));
        });
    }

    /// Probe every dependency off the main thread: resolve the versions the
    /// app would run and, when `remote`, look for a newer managed release.
    /// Versions are local and always probed; only the network half is gated by
    /// the setting. Runs at startup and from the Settings "check" button.
    pub fn start_dep_probe(&mut self, remote: bool) {
        if remote && self.dep_probe_in_flight {
            return;
        }
        if remote {
            self.dep_probe_in_flight = true;
        }
        let tx = self.result_tx.clone();
        std::thread::spawn(move || {
            let results = crate::infrastructure::support::deps::probe(remote);
            let _ = tx.send(BackendResult::DependencyProbed { remote, results });
        });
    }
}
