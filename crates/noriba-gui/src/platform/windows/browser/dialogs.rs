//! `ScriptDialogOpening` (spec §4 [dialogs]): the page's alert / confirm /
//! prompt / beforeunload is held with a deferral until the App answers
//! (`AnswerDialog`). A deferral still held when its view closes is completed
//! with the automatic answer first (`complete_all`), so no page script is left
//! blocked.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{HSTRING, PWSTR};

use super::{Ctx, key};
use crate::browser::dialog::auto_answer;
use crate::browser::event::{BrowserEvent, DialogAnswer, DialogKind};
use crate::state::ids::TerminalId;

struct Pending {
    tid: TerminalId,
    kind: DialogKind,
    args: ICoreWebView2ScriptDialogOpeningEventArgs,
    deferral: ICoreWebView2Deferral,
}

thread_local! {
    static PENDING: RefCell<HashMap<(isize, u64), Pending>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// What an answer does to the dialog: whether it is accepted, and the text
/// a prompt returns.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Decision {
    pub accept: bool,
    pub text: Option<String>,
}

/// `Ok`, `Text` and `Leave` accept; `Cancel` and `Stay` leave the dialog
/// unaccepted (a confirm returns false, a prompt null, a beforeunload stays).
pub(super) fn decide(answer: &DialogAnswer) -> Decision {
    match answer {
        DialogAnswer::Ok | DialogAnswer::Leave => Decision {
            accept: true,
            text: None,
        },
        DialogAnswer::Text(t) => Decision {
            accept: true,
            text: Some(t.clone()),
        },
        DialogAnswer::Cancel | DialogAnswer::Stay => Decision {
            accept: false,
            text: None,
        },
    }
}

fn kind_of(k: COREWEBVIEW2_SCRIPT_DIALOG_KIND) -> Option<DialogKind> {
    if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT {
        Some(DialogKind::Alert)
    } else if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM {
        Some(DialogKind::Confirm)
    } else if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT {
        Some(DialogKind::Prompt)
    } else if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD {
        Some(DialogKind::BeforeUnload)
    } else {
        None
    }
}

/// Apply `answer` to the dialog's args (before `Complete()`).
pub(super) fn apply_answer(
    args: &ICoreWebView2ScriptDialogOpeningEventArgs,
    answer: &DialogAnswer,
) -> windows::core::Result<()> {
    let d = decide(answer);
    if let Some(text) = &d.text {
        unsafe { args.SetResultText(&HSTRING::from(text.as_str()))? };
    }
    if d.accept {
        unsafe { args.Accept()? };
    }
    Ok(())
}

/// Take the dialog's deferral and report it to the App. An error before the
/// dialog is held leaves it unaccepted (cancelled): nothing is reported.
pub(super) fn on_dialog(
    c: &Ctx,
    args: &ICoreWebView2ScriptDialogOpeningEventArgs,
) -> Option<BrowserEvent> {
    if c.is_parked() {
        // A parked page gets the automatic answer at once: nothing is held
        // or shown.
        let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
        if unsafe { args.Kind(&mut kind) }.is_ok()
            && let Some(kind) = kind_of(kind)
            && let Err(e) = apply_answer(args, &auto_answer(kind))
        {
            tracing::debug!(error = %e, "browser: answering a parked script dialog failed");
        }
        return None;
    }
    let read = || -> windows::core::Result<(DialogKind, String, String, String)> {
        let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
        let (mut uri, mut msg, mut def) = (PWSTR::null(), PWSTR::null(), PWSTR::null());
        unsafe {
            args.Kind(&mut kind)?;
            args.Uri(&mut uri)?;
            args.Message(&mut msg)?;
            args.DefaultText(&mut def)?;
        }
        let (uri, msg, def) = (
            webview2_com::take_pwstr(uri),
            webview2_com::take_pwstr(msg),
            webview2_com::take_pwstr(def),
        );
        let kind = kind_of(kind).ok_or_else(windows::core::Error::empty)?;
        Ok((kind, uri, msg, def))
    };
    let (kind, uri, message, default_text) = match read() {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "browser: unreadable script dialog, cancelling it");
            return None;
        }
    };
    let deferral = match unsafe { args.GetDeferral() } {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(error = %e, "browser: no deferral for a script dialog, cancelling it");
            return None;
        }
    };
    let request = NEXT.with(|n| n.replace(n.get() + 1));
    PENDING.with(|p| {
        p.borrow_mut().insert(
            (c.raw, request),
            Pending {
                tid: c.tid,
                kind,
                args: args.clone(),
                deferral,
            },
        )
    });
    let domain = noriba_viewer::web::WebUrl::parse_reporting(&uri)
        .map(|u| u.host().to_owned())
        .unwrap_or_default();
    Some(BrowserEvent::Dialog {
        request,
        kind,
        domain,
        message,
        default_text,
    })
}

fn finish(p: Pending, answer: &DialogAnswer) {
    if let Err(e) = apply_answer(&p.args, answer) {
        tracing::debug!(error = %e, "browser: answering a script dialog failed");
    }
    if let Err(e) = unsafe { p.deferral.Complete() } {
        tracing::debug!(error = %e, "browser: completing a script dialog failed");
    }
}

/// `AnswerDialog`: answer and complete the held dialog (`false`: none).
pub(super) fn answer(
    hwnd: windows::Win32::Foundation::HWND,
    request: u64,
    a: &DialogAnswer,
) -> bool {
    let p = PENDING.with(|m| m.borrow_mut().remove(&(key(hwnd), request)));
    match p {
        Some(p) => {
            finish(p, a);
            true
        }
        None => false,
    }
}

/// Complete every dialog held for `tid` with its automatic answer.
pub(super) fn complete_all(hwnd: windows::Win32::Foundation::HWND, tid: TerminalId) {
    let mine: Vec<Pending> = PENDING.with(|m| {
        let mut m = m.borrow_mut();
        let keys: Vec<_> = m
            .iter()
            .filter(|((h, _), p)| *h == key(hwnd) && p.tid == tid)
            .map(|(k, _)| *k)
            .collect();
        keys.into_iter().filter_map(|k| m.remove(&k)).collect()
    });
    for p in mine {
        let a = auto_answer(p.kind);
        finish(p, &a);
    }
}

/// The requests held for this window (tests).
pub(super) fn pending_requests(hwnd: windows::Win32::Foundation::HWND) -> Vec<u64> {
    PENDING.with(|m| {
        let mut v: Vec<u64> = m
            .borrow()
            .keys()
            .filter(|(h, _)| *h == key(hwnd))
            .map(|(_, r)| *r)
            .collect();
        v.sort_unstable();
        v
    })
}

impl super::view::BrowserView {
    pub(super) fn register_dialogs(&mut self, c: &Ctx) -> Result<(), String> {
        let cc = c.clone();
        let wv = self.webview.clone();
        let mut tok = 0i64;
        unsafe {
            wv.add_ScriptDialogOpening(
                &webview2_com::ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args
                        && let Some(ev) = on_dialog(&cc, &args)
                    {
                        cc.send(ev);
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(|e| format!("ScriptDialogOpening: {e}"))?;
        }
        let t = tok;
        self.guard_removers.push(Box::new(move || {
            drop(unsafe { wv.remove_ScriptDialogOpening(t) })
        }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_accept_or_leave_the_dialog_unaccepted() {
        assert!(decide(&DialogAnswer::Ok).accept);
        assert!(decide(&DialogAnswer::Leave).accept);
        assert!(!decide(&DialogAnswer::Cancel).accept);
        assert!(!decide(&DialogAnswer::Stay).accept);
        let t = decide(&DialogAnswer::Text("x".into()));
        assert_eq!((t.accept, t.text.as_deref()), (true, Some("x")));
        assert_eq!(decide(&DialogAnswer::Ok).text, None);
    }
}
