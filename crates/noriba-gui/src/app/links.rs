//! Issue #3: what a click on a path / URL in the terminal does. The path is
//! resolved from strings on the UI thread; every file-system look happens on a
//! one-shot probe thread whose result `sync_link_probes` applies in Phase A.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use noriba_terminal::LinkTarget;
use noriba_viewer::link::{
    ExternalKind, LinkAction, Probe, RefuseReason, classify, probe, resolve_link_path,
};
use noriba_viewer::location::Location;
use noriba_viewer::resolve::{DocumentKind, document_kind};

use super::App;
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::state::shell_choice::ShellChoice;

/// A click waiting for its probe.
pub(super) struct LinkProbeJob {
    tid: TerminalId,
    line: Option<u32>,
    path: PathBuf,
    rx: Receiver<Probe>,
}

/// The WSL distribution of each WSL terminal (`note_wsl_distro`).
pub(super) type WslDistros = HashMap<TerminalId, String>;

impl App {
    /// A URL that passes `validate_web_url` asks first; a path is resolved and
    /// probed off the UI thread, and `sync_link_probes` acts on the result.
    pub(in crate::app) fn activate_link(&mut self, tid: TerminalId, target: LinkTarget) {
        match target {
            LinkTarget::Url(url) => {
                if let Some(url) = crate::viewer::url::validate_web_url(&url) {
                    self.push_modal(Modal::open_external(ExternalKind::Url, url));
                }
            }
            LinkTarget::Path { text, line } => {
                let Some(path) = self.resolve_link_target_path(tid, &text) else {
                    return;
                };
                let rx = self.spawn_link_probe(path.clone());
                self.link_probes.push(LinkProbeJob {
                    tid,
                    line,
                    path,
                    rx,
                });
            }
        }
    }

    /// `text` (a path as written in terminal `tid`) as an absolute path: from
    /// the session's OSC 7 cwd (else the saved cwd) and, for WSL, its noted
    /// distribution. `None` when it cannot be resolved.
    pub(in crate::app) fn resolve_link_target_path(
        &self,
        tid: TerminalId,
        text: &str,
    ) -> Option<PathBuf> {
        let spec = self.state.find_terminal(tid)?;
        let cwd = self
            .sessions
            .get(&tid)
            .and_then(|s| s.cwd().map(str::to_owned))
            .or_else(|| spec.cwd.as_ref().map(|p| p.to_string_lossy().into_owned()));
        let is_wsl = spec.shell.is_wsl();
        let distro = self.wsl_distros.get(&tid).map(String::as_str);
        resolve_link_path(text, cwd.as_deref(), distro, is_wsl)
    }

    /// Probe `path` on its own thread; the `WakeFn` is posted once the result
    /// is in the channel so an idle app still paints the outcome.
    pub(in crate::app) fn spawn_link_probe(&self, path: PathBuf) -> Receiver<Probe> {
        let wake = self
            .wake_fn
            .clone()
            .unwrap_or_else(|| self.window().make_wake_fn());
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new()
            .name("noriba-link-probe".into())
            .spawn(move || {
                let found = probe(&path, crate::platform::platform_is_package);
                let _ = tx.send(found);
                wake();
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "cannot start a link probe thread");
        }
        rx
    }

    /// Phase A: act on every finished click job. A result for a terminal that
    /// is gone is dropped; a job still running stays queued.
    pub(in crate::app) fn sync_link_probes(&mut self) {
        self.sync_link_hover();
        if self.link_probes.is_empty() {
            return;
        }
        let jobs = std::mem::take(&mut self.link_probes);
        for job in jobs {
            match job.rx.try_recv() {
                Ok(found) => self.finish_link_job(job.tid, job.line, &job.path, &found),
                Err(TryRecvError::Empty) => self.link_probes.push(job),
                Err(TryRecvError::Disconnected) => {}
            }
        }
    }

    fn finish_link_job(
        &mut self,
        tid: TerminalId,
        line: Option<u32>,
        path: &std::path::Path,
        found: &Probe,
    ) {
        if self.state.find_terminal(tid).is_none() {
            return;
        }
        match classify(path, found, line) {
            LinkAction::Viewer { path, line } => match line {
                // A PDF has pages, not lines: open it without a jump.
                Some(n) if document_kind(&path) != Some(DocumentKind::Pdf) => {
                    let _ = self.open_at(tid, path, Location::Lines { first: n, last: n });
                }
                _ => self.open_viewer(tid, path),
            },
            LinkAction::Confirm { kind, target } => {
                self.push_modal(Modal::open_external(kind, target));
            }
            LinkAction::Refuse { reason, shown } => {
                let text = match reason {
                    RefuseReason::NotFound => format!("File not found: {shown}"),
                    RefuseReason::Unsupported => {
                        format!("This file type is not opened: {shown}")
                    }
                };
                self.state.push_notice(text);
                self.mark_dirty();
                self.invalidate();
            }
        }
    }

    /// Remember the distribution a WSL terminal runs in (the named one, or the
    /// default one read from the OS); other shells record nothing.
    pub(in crate::app) fn note_wsl_distro(&mut self, tid: TerminalId, shell: &ShellChoice) {
        let distro = match shell {
            ShellChoice::Wsl {
                distribution: Some(d),
            } => Some(d.clone()),
            ShellChoice::Wsl { distribution: None } => self.window().wsl_default_distribution(),
            _ => None,
        };
        match distro {
            Some(d) => {
                self.wsl_distros.insert(tid, d);
            }
            None => {
                self.wsl_distros.remove(&tid);
            }
        }
    }

    /// Boot builds its sessions before the `App` exists: note them once it does.
    pub(in crate::app) fn note_boot_wsl_distros(&mut self) {
        let wsl: Vec<_> = self
            .state
            .projects
            .iter()
            .flat_map(|p| p.terminals.iter())
            .filter(|t| t.shell.is_wsl() && self.sessions.contains_key(&t.id))
            .map(|t| (t.id, t.shell.clone()))
            .collect();
        for (tid, shell) in wsl {
            self.note_wsl_distro(tid, &shell);
        }
    }

    /// Test-only: wait for every pending click job and hover probe, then
    /// apply the results.
    #[doc(hidden)]
    pub fn test_wait_link_probes(&mut self) {
        for _ in 0..1000 {
            self.sync_link_probes();
            if self.link_probes.is_empty() && !self.link_hover_probes_pending() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("a link probe never finished");
    }

    /// Test-only: the WSL distribution noted for `tid`.
    #[doc(hidden)]
    pub fn test_wsl_distro(&self, tid: TerminalId) -> Option<&str> {
        self.wsl_distros.get(&tid).map(String::as_str)
    }
}
