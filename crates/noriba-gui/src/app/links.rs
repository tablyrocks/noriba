//! Issue #3: what a click on a path / URL in the terminal does. The path is
//! resolved from strings on the UI thread; every file-system look happens on a
//! one-shot probe thread whose result `sync_link_probes` applies in Phase A.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use noriba_terminal::{LinkHit, LinkTarget};
use noriba_viewer::link::{
    ExternalKind, LinkAction, Probed, RefuseReason, classify, probe, resolve_link_path,
};
use noriba_viewer::location::Location;
use noriba_viewer::resolve::document_kind;

use super::App;
use crate::browser::link_route::LinkOrigin;
use crate::state::ids::TerminalId;
use crate::state::modal::{Modal, ModalAnimation, ModalForm};
use crate::state::shell_choice::ShellChoice;

/// A click waiting for its probe.
pub(super) struct LinkProbeJob {
    tid: TerminalId,
    line: Option<u32>,
    /// The resolved (not yet canonical) path, for de-duplicating clicks.
    path: PathBuf,
    rx: Receiver<Probed>,
}

/// Most click probes in flight; a click beyond it does nothing.
const MAX_LINK_JOBS: usize = 8;

/// The WSL distribution of each WSL terminal (`note_wsl_distro`).
pub(super) type WslDistros = HashMap<TerminalId, String>;

impl App {
    /// A click without Shift on `target` (the call the unit tests keep).
    #[cfg(test)]
    pub(in crate::app) fn activate_link(&mut self, tid: TerminalId, target: LinkTarget) {
        self.activate_link_hit(
            tid,
            LinkHit {
                target,
                spans: Vec::new(),
                shown: None,
            },
            false,
        );
    }

    /// A click on `hit`. A URL that passes `validate_link_url` goes through
    /// `route_web_link` (its visible text is the OSC 8 text, when there is
    /// one); a path is resolved and probed off the UI thread, and
    /// `sync_link_probes` acts on the result. A second click on a path whose
    /// probe is still running adds nothing.
    pub(in crate::app) fn activate_link_hit(&mut self, tid: TerminalId, hit: LinkHit, shift: bool) {
        let LinkHit { target, shown, .. } = hit;
        match target {
            LinkTarget::Url(url) => {
                let Some(url) = crate::viewer::url::validate_link_web(&url) else {
                    return;
                };
                let origin = match shown {
                    Some(shown) => LinkOrigin::Osc8 { shown },
                    None => LinkOrigin::TerminalText,
                };
                self.route_web_link(tid, url, origin, shift);
            }
            LinkTarget::Path { text, line } => {
                let Some(path) = self.resolve_link_target_path(tid, &text) else {
                    return;
                };
                self.queue_link_probe(tid, path, line);
            }
        }
    }

    /// Queue a click probe for the absolute `path`; nothing is queued when the
    /// same probe is already running for `tid` or `MAX_LINK_JOBS` are in flight.
    pub(in crate::app) fn queue_link_probe(
        &mut self,
        tid: TerminalId,
        path: PathBuf,
        line: Option<u32>,
    ) {
        let pending = self
            .link_probes
            .iter()
            .any(|j| j.tid == tid && j.path == path);
        if pending || self.link_probes.len() >= MAX_LINK_JOBS {
            return;
        }
        let rx = self.spawn_link_probe(path.clone());
        self.link_probes.push(LinkProbeJob {
            tid,
            line,
            path,
            rx,
        });
    }

    /// `text` (a path as written in terminal `tid`) as an absolute path: from
    /// the session's OSC 7 cwd (else the saved cwd) and, for WSL, its noted
    /// distribution. A leading `~` expands to the app's cached home (never
    /// for WSL). `None` when it cannot be resolved.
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
        // Issue #107: `~` expands to the host home; a WSL session's home is
        // its Linux home, which noriba does not know, so `~` there resolves
        // to nothing rather than to the host home.
        let home = if is_wsl {
            None
        } else {
            self.home_dir.as_deref().and_then(|p| p.to_str())
        };
        resolve_link_path(text, cwd.as_deref(), home, distro, is_wsl)
    }

    /// Probe `path` on its own thread; the `WakeFn` is posted once the result
    /// is in the channel so an idle app still paints the outcome.
    pub(in crate::app) fn spawn_link_probe(&self, path: PathBuf) -> Receiver<Probed> {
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
                Ok(found) => self.finish_link_job(job.tid, job.line, &found),
                Err(TryRecvError::Empty) => self.link_probes.push(job),
                Err(TryRecvError::Disconnected) => {}
            }
        }
    }

    /// Act on a probe result. Everything (classification, the confirmation,
    /// the viewer and the opener) uses the canonical path the probe returned,
    /// never the link that was clicked.
    fn finish_link_job(&mut self, tid: TerminalId, line: Option<u32>, found: &Probed) {
        if self.state.find_terminal(tid).is_none() {
            return;
        }
        match classify(&found.path, &found.probe, line) {
            LinkAction::Viewer { path, line } => match line {
                // A PDF has pages, not lines: open it without a jump.
                Some(n) if document_kind(&path).has_lines() => {
                    let _ = self.open_at(tid, path, Location::Lines { first: n, last: n });
                }
                _ => self.open_viewer(tid, path),
            },
            LinkAction::Confirm { kind, target } => self.push_open_external(kind, target),
            LinkAction::Refuse { reason, shown } => {
                let text = match reason {
                    RefuseReason::NotFound => format!("File not found: {shown}"),
                    RefuseReason::Unsupported => {
                        format!("This file type is not opened: {shown}")
                    }
                };
                // The notice is runtime-only (never saved): a repaint is all it needs.
                self.state.push_notice(text);
                self.invalidate();
            }
        }
    }

    /// Ask before opening `target`, unless the very same confirmation is
    /// already the top modal (a double click opens it once).
    pub(in crate::app) fn push_open_external(&mut self, kind: ExternalKind, target: String) {
        // A confirmation already dismissed and still fading does not count (#105).
        let same = self.modal_stack().last().is_some_and(|m| {
            matches!(&m.form, ModalForm::OpenExternal { kind: k, target: t } if *k == kind && *t == target)
                && !matches!(m.animation, ModalAnimation::Closing { .. })
        });
        if !same {
            self.push_modal(Modal::open_external(kind, target));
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
