//! #169: the answers of the browser's modals (spec §4 [dialogs], §5.8): a
//! page's alert / confirm / prompt / beforeunload, the download confirmation,
//! the link confirmation and "Clear browser data?". The forms themselves are
//! `state/modal/browser.rs`.
//!
//! A dialog or download nobody can see is answered for the user at once with
//! the answer that changes nothing; a dialog that is shown is always answered
//! before its page's view goes away (`release_browser`).

use std::time::Instant;

use noriba_viewer::web::WebUrl;

use super::super::App;
use crate::browser::dialog::{DialogDisposition, auto_answer, dialog_shown};
use crate::browser::event::{BrowserCommand, DialogAnswer, DialogKind};
use crate::browser::pane::PaneFront;
use crate::state::ids::TerminalId;
use crate::state::modal::{Modal, ModalAnimation, ModalForm, SAVE_GUARD};

/// What the user's "no" (Esc, Cancel, the scrim) answers: the dialog is
/// declined, which for `beforeunload` is "stay".
fn declined_answer(kind: DialogKind) -> DialogAnswer {
    match kind {
        DialogKind::BeforeUnload => DialogAnswer::Stay,
        other => auto_answer(other),
    }
}

/// What the user's "yes" answers.
fn accepted_answer(kind: DialogKind, input: &str) -> DialogAnswer {
    match kind {
        DialogKind::Alert | DialogKind::Confirm => DialogAnswer::Ok,
        DialogKind::Prompt => DialogAnswer::Text(input.to_owned()),
        DialogKind::BeforeUnload => DialogAnswer::Leave,
    }
}

/// The terminal a browser modal belongs to.
fn modal_tid(form: &ModalForm) -> Option<TerminalId> {
    match form {
        ModalForm::BrowserDialog { tid, .. }
        | ModalForm::BrowserDownload { tid, .. }
        | ModalForm::OpenInBrowser { tid, .. } => Some(*tid),
        _ => None,
    }
}

impl App {
    /// Whether the user could see a dialog of `tid`'s page right now.
    fn browser_visible_to_user(&self, tid: TerminalId) -> bool {
        dialog_shown(
            self.state.active_terminal == Some(tid),
            self.state.effective_front(tid) == Some(PaneFront::Web),
            // Only a minimized window hides a dialog: one merely covered by
            // another app is still the user's to answer.
            self.state.window_state.minimized,
        )
    }

    /// A page's dialog arrived. Shown for the visible front page, unless the
    /// page was muted; otherwise answered at once.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn on_browser_dialog(
        &mut self,
        tid: TerminalId,
        generation: u64,
        request: u64,
        kind: DialogKind,
        domain: &str,
        message: &str,
        default_text: &str,
        now: Instant,
    ) {
        let auto = BrowserCommand::AnswerDialog {
            request,
            answer: auto_answer(kind),
        };
        if !self.browser_visible_to_user(tid) {
            self.window().browser_command(tid, auto);
            return;
        }
        let Some(s) = self.state.browser.get_mut(tid) else {
            return;
        };
        let document_seq = s.document_seq;
        match s.dialogs.on_dialog(now, document_seq) {
            DialogDisposition::AutoDismiss => self.window().browser_command(tid, auto),
            DialogDisposition::Show { offer_mute } => {
                self.push_modal(Modal::browser_dialog(
                    tid,
                    generation,
                    request,
                    kind,
                    domain,
                    message,
                    default_text,
                    offer_mute,
                ));
            }
        }
    }

    /// An executable download wants a decision: asked for the visible front
    /// page, discarded at once for any other.
    pub(super) fn on_browser_download_confirm(
        &mut self,
        tid: TerminalId,
        generation: u64,
        request: u64,
        file_name: &str,
    ) {
        // A document asks a few times at most; the rest are discarded.
        let allowed = self.state.browser.get_mut(tid).is_some_and(|s| {
            let seq = s.document_seq;
            s.downloads.allow(seq)
        });
        if allowed && self.browser_visible_to_user(tid) {
            self.push_modal(Modal::browser_download(tid, generation, request, file_name));
        } else {
            self.window().browser_command(
                tid,
                BrowserCommand::ResolveDownload {
                    request,
                    keep: false,
                },
            );
        }
    }

    /// The current page of `tid` is the one the modal asked about.
    fn modal_page_is_current(&self, tid: TerminalId, generation: u64) -> bool {
        self.state
            .browser
            .get(tid)
            .is_some_and(|s| s.generation == generation)
    }

    /// The top browser modal, unless it is already closing (a second click or
    /// key must not answer twice).
    fn open_top_modal_form(&self) -> Option<&ModalForm> {
        let m = self.state.modal_stack.last()?;
        (!matches!(m.animation, ModalAnimation::Closing { .. })).then_some(&m.form)
    }

    /// Esc, the secondary button or the scrim on a browser modal: the page
    /// gets the answer that declines (a download is discarded).
    pub(in crate::app) fn decline_top_browser_modal(&mut self) {
        let mut mute = false;
        let command = match self.open_top_modal_form() {
            Some(ModalForm::BrowserDialog {
                tid,
                generation,
                request,
                kind,
                stop_checked,
                ..
            }) if self.modal_page_is_current(*tid, *generation) => {
                mute = *stop_checked;
                Some((
                    *tid,
                    BrowserCommand::AnswerDialog {
                        request: *request,
                        answer: declined_answer(*kind),
                    },
                ))
            }
            Some(ModalForm::BrowserDownload {
                tid,
                generation,
                request,
                ..
            }) if self.modal_page_is_current(*tid, *generation) => Some((
                *tid,
                BrowserCommand::ResolveDownload {
                    request: *request,
                    keep: false,
                },
            )),
            _ => None,
        };
        if let Some((tid, cmd)) = command {
            self.window().browser_command(tid, cmd);
            if mute {
                self.mute_document(tid);
            }
        }
    }

    /// Every further dialog of `tid`'s current document is answered without
    /// asking, until the page navigates.
    fn mute_document(&mut self, tid: TerminalId) {
        if let Some(s) = self.state.browser.get_mut(tid) {
            let seq = s.document_seq;
            s.dialogs.mute(seq);
        }
    }

    /// The "Stop dialogs from this page" box: checked or unchecked. It only
    /// takes effect with the answer (OK / Cancel / Stay / Leave). `true` when
    /// the top modal had the box.
    pub(in crate::app) fn toggle_stop_checked(&mut self) -> bool {
        let Some(m) = self.state.modal_stack.last_mut() else {
            return false;
        };
        if matches!(m.animation, ModalAnimation::Closing { .. }) {
            return false;
        }
        let ModalForm::BrowserDialog {
            stop_checked,
            offer_mute: true,
            ..
        } = &mut m.form
        else {
            return false;
        };
        *stop_checked = !*stop_checked;
        self.invalidate();
        true
    }

    /// The window is back in front of the user (restored, uncovered or
    /// activated): every download confirmation waits again before Save works,
    /// so the click that brought the window back cannot land on it.
    pub(in crate::app) fn restart_download_guards(&mut self) {
        let now = Instant::now();
        for m in &mut self.state.modal_stack {
            if let ModalForm::BrowserDownload { opened_at, .. } = &mut m.form {
                *opened_at = now;
            }
        }
    }

    /// The action button (or Enter on it) of a browser modal. Returns
    /// whether the top modal was one.
    pub(in crate::app) fn confirm_top_browser_modal(&mut self) -> bool {
        self.confirm_top_browser_modal_at(Instant::now())
    }

    /// `confirm_top_browser_modal` at `now` (the test seam of the Save guard).
    pub(in crate::app) fn confirm_top_browser_modal_at(&mut self, now: Instant) -> bool {
        let Some(form) = self.open_top_modal_form() else {
            return false;
        };
        match form.clone_browser_form() {
            Some(BrowserModal::Dialog {
                tid,
                generation,
                request,
                kind,
                input,
                stop,
            }) => {
                if self.modal_page_is_current(tid, generation) {
                    self.window().browser_command(
                        tid,
                        BrowserCommand::AnswerDialog {
                            request,
                            answer: accepted_answer(kind, &input),
                        },
                    );
                    if stop {
                        self.mute_document(tid);
                    }
                }
                self.close_top_modal_confirm_with(|_app| {});
            }
            Some(BrowserModal::Download {
                tid,
                generation,
                request,
                opened_at,
            }) => {
                // A click aimed at the page must not save a file.
                if now.saturating_duration_since(opened_at) < SAVE_GUARD {
                    return true;
                }
                if self.modal_page_is_current(tid, generation) {
                    self.window().browser_command(
                        tid,
                        BrowserCommand::ResolveDownload {
                            request,
                            keep: true,
                        },
                    );
                }
                self.close_top_modal_confirm_with(|_app| {});
            }
            Some(BrowserModal::OpenInBrowser { tid, url }) => {
                self.close_top_modal_confirm_with(move |app| {
                    // Re-checked: the link was validated when it was routed,
                    // but a stale confirmation must never open anything else.
                    if let Ok(url) = WebUrl::parse(&url)
                        && app.state.find_terminal(tid).is_some()
                    {
                        app.open_url_in_browser(tid, url);
                    }
                });
            }
            Some(BrowserModal::ClearData) => {
                self.close_top_modal_confirm_with(|app| {
                    // Any terminal's command reaches the shared profile.
                    if let Some(tid) = app.state.active_terminal {
                        app.window().browser_command(tid, BrowserCommand::ClearData);
                    }
                });
            }
            None => return false,
        }
        true
    }

    /// `tid` is going away (or its page is replaced): every browser modal of
    /// it is dropped, a dialog first getting its harmless answer and a download
    /// being discarded, so no page waits on a modal nobody can answer.
    pub(in crate::app) fn drop_browser_modals(&mut self, tid: TerminalId) {
        let mut i = self.state.modal_stack.len();
        while i > 0 {
            i -= 1;
            let modal = &self.state.modal_stack[i];
            if modal_tid(&modal.form) != Some(tid) {
                continue;
            }
            let closing = matches!(modal.animation, ModalAnimation::Closing { .. });
            let command = match (&modal.form, closing) {
                (ModalForm::BrowserDialog { request, kind, .. }, false) => {
                    Some(BrowserCommand::AnswerDialog {
                        request: *request,
                        answer: auto_answer(*kind),
                    })
                }
                (ModalForm::BrowserDownload { request, .. }, false) => {
                    Some(BrowserCommand::ResolveDownload {
                        request: *request,
                        keep: false,
                    })
                }
                _ => None,
            };
            if let Some(cmd) = command {
                self.window().browser_command(tid, cmd);
            }
            if i + 1 == self.state.modal_stack.len() {
                let _ = self.pop_modal();
                let restored = self
                    .state
                    .focus_before_modal
                    .pop()
                    .unwrap_or(crate::widget_id::WidgetId::MainTerminal);
                self.set_focused_widget(restored);
            } else {
                self.state.modal_stack.remove(i);
                if i < self.state.focus_before_modal.len() {
                    self.state.focus_before_modal.remove(i);
                }
            }
        }
    }

    /// `tid`'s page is going away for good (the terminal closes): its modals
    /// are dropped with their answers, then the view is closed.
    pub(in crate::app) fn release_browser(&mut self, tid: TerminalId) {
        if self.state.browser.get(tid).is_none() {
            return;
        }
        self.drop_browser_modals(tid);
        self.window().browser_command(tid, BrowserCommand::Close);
    }
}

/// The parts of a browser modal an answer needs, copied out so no borrow of
/// the modal stack is held while the answer goes out.
enum BrowserModal {
    Dialog {
        tid: TerminalId,
        generation: u64,
        request: u64,
        kind: DialogKind,
        input: String,
        stop: bool,
    },
    Download {
        tid: TerminalId,
        generation: u64,
        request: u64,
        opened_at: Instant,
    },
    OpenInBrowser {
        tid: TerminalId,
        url: String,
    },
    ClearData,
}

impl ModalForm {
    fn clone_browser_form(&self) -> Option<BrowserModal> {
        Some(match self {
            ModalForm::BrowserDialog {
                tid,
                generation,
                request,
                kind,
                input,
                stop_checked,
                ..
            } => BrowserModal::Dialog {
                tid: *tid,
                generation: *generation,
                request: *request,
                kind: *kind,
                input: input.text.clone(),
                stop: *stop_checked,
            },
            ModalForm::BrowserDownload {
                tid,
                generation,
                request,
                opened_at,
                ..
            } => BrowserModal::Download {
                tid: *tid,
                generation: *generation,
                request: *request,
                opened_at: *opened_at,
            },
            ModalForm::OpenInBrowser { tid, url } => BrowserModal::OpenInBrowser {
                tid: *tid,
                url: url.clone(),
            },
            ModalForm::ClearBrowserData => BrowserModal::ClearData,
            _ => return None,
        })
    }
}
