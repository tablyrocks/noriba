//! `WebResourceRequested` (spec §5.1 / §7.2): shell files answered at once,
//! document images read on a worker thread (a UNC image must not stall the
//! UI) and answered through a deferral on the UI thread. Anything else is
//! a 404.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, PWSTR};

use crate::viewer::resource::{PageResource, Served, classify, serve_shell};

struct Pending {
    hwnd: isize,
    args: ICoreWebView2WebResourceRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

thread_local! {
    static PENDING: RefCell<HashMap<u64, Pending>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
}

pub(super) fn on_request(hwnd: HWND, args: &ICoreWebView2WebResourceRequestedEventArgs) {
    let uri = unsafe {
        let Ok(req) = args.Request() else { return };
        let mut p = PWSTR::null();
        if req.Uri(&mut p).is_err() {
            return;
        }
        webview2_com::take_pwstr(p)
    };
    let origin = noriba_viewer::shell::WINDOWS_ORIGIN;
    match classify(&uri, origin) {
        PageResource::Shell(path) => respond(hwnd, args, serve_shell(&path, origin).ok_or(404)),
        PageResource::DocAsset(rel) => {
            let dir = super::with_host(hwnd, |h| {
                h.declared.as_ref().and_then(|s| s.doc_dir.clone())
            })
            .flatten();
            let Some(dir) = dir else {
                return respond(hwnd, args, Err(404));
            };
            let Ok(deferral) = (unsafe { args.GetDeferral() }) else {
                return;
            };
            let id = NEXT_ID.with(|n| n.replace(n.get() + 1));
            let raw = hwnd.0 as isize;
            PENDING.with(|p| {
                p.borrow_mut().insert(
                    id,
                    Pending {
                        hwnd: raw,
                        args: args.clone(),
                        deferral,
                    },
                )
            });
            std::thread::spawn(move || {
                let result = crate::viewer::resource::load_doc_asset(&dir, &rel);
                super::queue_from_thread(raw, super::ThreadItem::AssetLoaded { id, result });
            });
        }
        PageResource::Unknown => respond(hwnd, args, Err(404)),
    }
}

/// A worker thread's read finished: answer the deferred request.
pub(super) fn complete(hwnd: HWND, id: u64, result: Result<Served, u16>) {
    let Some(p) = PENDING.with(|m| m.borrow_mut().remove(&id)) else {
        return;
    };
    respond(hwnd, &p.args, result);
    unsafe {
        let _ = p.deferral.Complete();
    }
}

/// Release this window's deferred requests (the WebView is closing).
pub(super) fn drop_pending(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    let mine: Vec<Pending> = PENDING.with(|m| {
        let mut m = m.borrow_mut();
        let ids: Vec<u64> = m
            .iter()
            .filter(|(_, p)| p.hwnd == raw)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter().filter_map(|id| m.remove(&id)).collect()
    });
    for p in mine {
        unsafe {
            let _ = p.deferral.Complete();
        }
    }
}

fn respond(hwnd: HWND, args: &ICoreWebView2WebResourceRequestedEventArgs, r: Result<Served, u16>) {
    let Some(env) = super::with_host(hwnd, |h| h.environment()).flatten() else {
        return;
    };
    let (status, reason, headers, bytes) = match r {
        Ok(s) => (200, "OK", format!("Content-Type: {}", s.mime), s.bytes),
        Err(code) => (
            i32::from(code),
            "Refused",
            "Content-Type: text/plain".to_string(),
            Vec::new(),
        ),
    };
    unsafe {
        let stream = SHCreateMemStream(Some(&bytes));
        match env.CreateWebResourceResponse(
            stream.as_ref(),
            status,
            &HSTRING::from(reason),
            &HSTRING::from(headers),
        ) {
            Ok(resp) => {
                let _ = args.SetResponse(&resp);
            }
            Err(e) => tracing::debug!(error = %e, "viewer: CreateWebResourceResponse failed"),
        }
    }
}
