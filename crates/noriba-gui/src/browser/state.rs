//! Per-terminal browser state (spec §5.2). Held in `AppState`, never in
//! `TerminalSpec`. The URL is never logged; only `WebUrl::redacted()` is.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use noriba_config::workspace::PersistedBrowser;
use noriba_viewer::web::{MAX_URL_CHARS, WebUrl, clean_title};

use super::dialog::DialogLimiter;
use super::event::{BlockedKind, BrowserEvent};
use crate::state::ids::TerminalId;
use crate::viewer::crash::crash_gives_up;

/// How long a notice stays in the header.
pub const NOTICE_SECS: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Https,
    Http,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeAction {
    ShowInFolder(PathBuf),
    Reload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserNotice {
    pub text: String,
    pub action: Option<NoticeAction>,
    pub expires_at: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BrowserState {
    pub url: WebUrl,
    pub title: String,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
    pub security: Security,
    pub notice: Option<BrowserNotice>,
    pub generation: u64,
    pub document_seq: u64,
    /// Gave up after a repeated crash: the body shows "Page crashed" + Reload.
    pub crashed: bool,
    pub reloaded_after_crash_at: Option<Instant>,
    pub dialogs: DialogLimiter,
}

#[derive(Debug, Default)]
pub struct BrowserHub {
    states: HashMap<TerminalId, BrowserState>,
    next_generation: u64,
    pub platform_error: Option<String>,
    /// The browser page holds keyboard focus.
    pub focused: bool,
}

impl BrowserHub {
    pub fn get(&self, tid: TerminalId) -> Option<&BrowserState> {
        self.states.get(&tid)
    }

    pub fn get_mut(&mut self, tid: TerminalId) -> Option<&mut BrowserState> {
        self.states.get_mut(&tid)
    }

    /// Opens (or replaces) the page of `tid`; returns its new generation.
    pub fn open(&mut self, tid: TerminalId, url: WebUrl) -> u64 {
        self.next_generation += 1;
        let generation = self.next_generation;
        let security = match url.scheme() {
            noriba_viewer::web::Scheme::Https => Security::Https,
            noriba_viewer::web::Scheme::Http => Security::Http,
        };
        self.states.insert(
            tid,
            BrowserState {
                url,
                title: String::new(),
                can_go_back: false,
                can_go_forward: false,
                loading: true,
                security,
                notice: None,
                generation,
                document_seq: 0,
                crashed: false,
                reloaded_after_crash_at: None,
                dialogs: DialogLimiter::default(),
            },
        );
        generation
    }

    /// `true` when there was a page to close.
    pub fn close(&mut self, tid: TerminalId) -> bool {
        self.states.remove(&tid).is_some()
    }

    pub fn forget(&mut self, tid: TerminalId) {
        self.states.remove(&tid);
    }

    /// Applies an event from the web view of generation `generation`.
    /// `false`: it came from a page that is gone or replaced (dropped).
    /// `Created` / `Unavailable` / `Focus` are for the App to handle; the
    /// hub only says they are current.
    pub fn apply(
        &mut self,
        tid: TerminalId,
        generation: u64,
        ev: &BrowserEvent,
        now: Instant,
    ) -> bool {
        let Some(s) = self.states.get_mut(&tid) else {
            return false;
        };
        if generation != s.generation {
            return false;
        }
        let notice = match ev {
            BrowserEvent::NavigationStarting => {
                s.document_seq += 1;
                None
            }
            BrowserEvent::Navigated {
                url,
                can_go_back,
                can_go_forward,
                security,
            } => {
                s.document_seq += 1;
                // `about:blank` and the like keep the last real URL.
                // The page is somewhere the header cannot name, so it must
                // not keep the last page's lock either (spec §8.4).
                s.security = match WebUrl::parse(url) {
                    Ok(parsed) => {
                        s.url = parsed;
                        *security
                    }
                    Err(_) => Security::Other,
                };
                s.can_go_back = *can_go_back;
                s.can_go_forward = *can_go_forward;
                None
            }
            BrowserEvent::TitleChanged(t) => {
                s.title = clean_title(t);
                None
            }
            BrowserEvent::LoadingChanged(l) => {
                s.loading = *l;
                None
            }
            BrowserEvent::Blocked { what } => Some((blocked_text(*what).to_owned(), None)),
            BrowserEvent::DownloadSaved { file_name, path } => Some((
                format!("Saved {}", clean_title(file_name)),
                Some(NoticeAction::ShowInFolder(path.clone())),
            )),
            BrowserEvent::Crashed => {
                if crash_gives_up(s.reloaded_after_crash_at, now) {
                    s.crashed = true;
                } else {
                    s.reloaded_after_crash_at = Some(now);
                }
                None
            }
            BrowserEvent::Created
            | BrowserEvent::Unavailable(_)
            | BrowserEvent::DownloadConfirm { .. }
            | BrowserEvent::Dialog { .. }
            | BrowserEvent::BrowserProcessExited
            | BrowserEvent::Focus(_) => None,
        };
        if let Some((text, action)) = notice {
            s.notice = Some(new_notice(text, action, now));
        }
        true
    }

    pub fn push_notice(
        &mut self,
        tid: TerminalId,
        text: String,
        action: Option<NoticeAction>,
        now: Instant,
    ) {
        if let Some(s) = self.states.get_mut(&tid) {
            s.notice = Some(new_notice(text, action, now));
        }
    }

    /// What may be written to workspace.toml: origin and path only.
    pub fn persisted(&self, tid: TerminalId) -> Option<PersistedBrowser> {
        self.states.get(&tid).map(|s| {
            let full = s.url.persisted();
            // Longer than the restore cap would be dropped on the next start:
            // keep the origin so the page still comes back.
            let url = if full.chars().count() > MAX_URL_CHARS {
                s.url.origin()
            } else {
                full
            };
            PersistedBrowser { url }
        })
    }

    /// Restores a saved page. A stored URL that no longer parses (a
    /// hand-edited `javascript:`, one over the length cap) is refused so the
    /// terminal itself still restores normally.
    pub fn restore(&mut self, tid: TerminalId, p: &PersistedBrowser) -> bool {
        match WebUrl::parse(&p.url) {
            Ok(url) => {
                self.open(tid, url);
                true
            }
            Err(e) => {
                tracing::warn!(error = ?e, "dropping a stored browser URL that no longer parses");
                false
            }
        }
    }

    pub fn terminals(&self) -> impl Iterator<Item = TerminalId> + '_ {
        self.states.keys().copied()
    }
}

fn new_notice(text: String, action: Option<NoticeAction>, now: Instant) -> BrowserNotice {
    BrowserNotice {
        text,
        action,
        expires_at: now + Duration::from_secs(NOTICE_SECS),
    }
}

fn blocked_text(what: BlockedKind) -> &'static str {
    match what {
        BlockedKind::ExternalApp => "Blocked a request to open another app",
        BlockedKind::Scheme => "Blocked a link that is not a web page",
        BlockedKind::Permission => "Blocked a permission request",
        BlockedKind::Certificate => "Blocked: the site's certificate is not valid",
        BlockedKind::Download => "Blocked a download",
    }
}
