//! `WebResourceRequested` (spec §5.1 / §7.2): shell files answered at once,
//! document images read on a worker thread (a UNC image must not stall the
//! UI) and answered through a deferral on the UI thread. Anything else is
//! a 404.
//!
//! Nothing here reads the host through `with_host`: a request can arrive
//! while the host is taken out (a COM call made from `with_host` pumps
//! messages), and it would then get no response at all. The environment
//! is captured by the event handler's closure (released with the handler)
//! and the document folder lives in its own per-window table, which
//! `declare` keeps current.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, PWSTR};

use crate::viewer::resource::{PageResource, Served, classify, serve_shell};

struct Pending {
    hwnd: isize,
    env: ICoreWebView2Environment,
    args: ICoreWebView2WebResourceRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

thread_local! {
    static PENDING: RefCell<HashMap<u64, Pending>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    /// The declared document's folder per window (images are served from
    /// under it only).
    static DOC_DIRS: RefCell<HashMap<isize, PathBuf>> = RefCell::new(HashMap::new());
}

/// The document folder of `hwnd`'s current declaration (`None`: no viewer).
pub(super) fn set_doc_dir(hwnd: HWND, dir: Option<PathBuf>) {
    let k = hwnd.0 as isize;
    DOC_DIRS.with(|m| match dir {
        Some(d) => {
            m.borrow_mut().insert(k, d);
        }
        None => {
            m.borrow_mut().remove(&k);
        }
    });
}

/// Forget every window's document folder (`shutdown_all`).
pub(super) fn clear_doc_dirs() {
    DOC_DIRS.with(|m| m.borrow_mut().clear());
}

pub(super) fn on_request(
    hwnd: HWND,
    env: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
) {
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
        PageResource::Shell(path) => respond(env, args, serve_shell(&path, origin).ok_or(404)),
        PageResource::DocAsset(rel) => {
            let dir = DOC_DIRS.with(|m| m.borrow().get(&(hwnd.0 as isize)).cloned());
            let Some(dir) = dir else {
                return respond(env, args, Err(404));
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
                        env: env.clone(),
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
        PageResource::Unknown => respond(env, args, Err(404)),
    }
}

/// A worker thread's read finished: answer the deferred request.
pub(super) fn complete(id: u64, result: Result<Served, u16>) {
    let Some(p) = PENDING.with(|m| m.borrow_mut().remove(&id)) else {
        return;
    };
    respond(&p.env, &p.args, result);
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

fn respond(
    env: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    r: Result<Served, u16>,
) {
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
