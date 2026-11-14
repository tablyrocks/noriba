//! Permission, screen capture, client certificate and basic authentication
//! (spec §4 [permissions, certificates, authentication]): every request is
//! refused, never asked. Screen capture and client certificates are cancelled
//! and handled (two guards). A permission is denied and a basic-auth request
//! cancelled with one call each: if that single call fails (only on a dead
//! object) the default prompt could still appear; nothing more is done.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::Interface;

use super::Ctx;
use crate::browser::event::{BlockedKind, BrowserEvent};

/// `PermissionRequested`: any kind is denied. `SetState(DENY)` alone is
/// enough (measured: notifications, geolocation and camera are all refused
/// without a prompt); `SetHandled` only stops a frame-level request from being
/// raised again at the WebView level, so it is not used.
pub(super) fn on_permission(args: &ICoreWebView2PermissionRequestedEventArgs) -> BrowserEvent {
    if let Err(e) = unsafe { args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY) } {
        tracing::warn!(error = %e, "browser: denying a permission failed");
    }
    BrowserEvent::Blocked {
        what: BlockedKind::Permission,
    }
}

/// `ScreenCaptureStarting`: cancelled, handled (no picker).
pub(super) fn on_screen_capture(
    args: &ICoreWebView2ScreenCaptureStartingEventArgs,
) -> BrowserEvent {
    if let Err(e) = unsafe { args.SetCancel(true) } {
        tracing::warn!(error = %e, "browser: cancelling screen capture failed");
    }
    if let Err(e) = unsafe { args.SetHandled(true) } {
        tracing::warn!(error = %e, "browser: SetHandled failed on screen capture");
    }
    BrowserEvent::Blocked {
        what: BlockedKind::Permission,
    }
}

/// `ClientCertificateRequested`: cancelled, handled (no picker).
pub(super) fn on_client_certificate(args: &ICoreWebView2ClientCertificateRequestedEventArgs) {
    if let Err(e) = unsafe { args.SetCancel(true) } {
        tracing::warn!(error = %e, "browser: cancelling a client certificate request failed");
    }
    if let Err(e) = unsafe { args.SetHandled(true) } {
        tracing::warn!(error = %e, "browser: SetHandled failed on a client certificate request");
    }
}

/// `BasicAuthenticationRequested`: cancelled (no credential prompt).
pub(super) fn on_basic_auth(args: &ICoreWebView2BasicAuthenticationRequestedEventArgs) {
    if let Err(e) = unsafe { args.SetCancel(true) } {
        tracing::warn!(error = %e, "browser: cancelling a credential request failed");
    }
}

impl super::view::BrowserView {
    pub(super) fn register_guards(&mut self, c: &Ctx) -> Result<(), String> {
        register_guard_handlers(&self.webview, c, &mut self.guard_removers)
    }
}

/// The permission, screen-capture, certificate, auth and context-menu guards
/// of one WebView, with their removers appended to `removers`. Shared by a
/// page's view and the never-shown throwaway controller (whose `Ctx` is
/// deny-only, so these only refuse and say nothing).
pub(super) fn register_guard_handlers(
    webview: &ICoreWebView2,
    c: &Ctx,
    removers: &mut Vec<Box<dyn FnOnce()>>,
) -> Result<(), String> {
    {
        fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
            move |err| format!("{what}: {err}")
        }
        let wv = webview.clone();
        let mut tok = 0i64;
        unsafe {
            let cc = c.clone();
            wv.add_PermissionRequested(
                &webview2_com::PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        cc.send(on_permission(&args));
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("PermissionRequested"))?;
            let (w, t) = (wv.clone(), tok);
            removers.push(Box::new(move || drop(w.remove_PermissionRequested(t))));

            let cc = c.clone();
            let wv27: ICoreWebView2_27 = wv.cast().map_err(e("WebView2_27"))?;
            wv27.add_ScreenCaptureStarting(
                &webview2_com::ScreenCaptureStartingEventHandler::create(Box::new(
                    move |_, args| {
                        if let Some(args) = args {
                            cc.send(on_screen_capture(&args));
                        }
                        Ok(())
                    },
                )),
                &mut tok,
            )
            .map_err(e("ScreenCaptureStarting"))?;
            let t = tok;
            removers.push(Box::new(move || drop(wv27.remove_ScreenCaptureStarting(t))));

            let wv5: ICoreWebView2_5 = wv.cast().map_err(e("WebView2_5"))?;
            wv5.add_ClientCertificateRequested(
                &webview2_com::ClientCertificateRequestedEventHandler::create(Box::new(
                    move |_, args| {
                        if let Some(args) = args {
                            on_client_certificate(&args);
                        }
                        Ok(())
                    },
                )),
                &mut tok,
            )
            .map_err(e("ClientCertificateRequested"))?;
            let t = tok;
            removers.push(Box::new(move || {
                drop(wv5.remove_ClientCertificateRequested(t))
            }));

            let wv10: ICoreWebView2_10 = wv.cast().map_err(e("WebView2_10"))?;
            wv10.add_BasicAuthenticationRequested(
                &webview2_com::BasicAuthenticationRequestedEventHandler::create(Box::new(
                    move |_, args| {
                        if let Some(args) = args {
                            on_basic_auth(&args);
                        }
                        Ok(())
                    },
                )),
                &mut tok,
            )
            .map_err(e("BasicAuthenticationRequested"))?;
            let t = tok;
            removers.push(Box::new(move || {
                drop(wv10.remove_BasicAuthenticationRequested(t))
            }));

            let wv11: ICoreWebView2_11 = wv.cast().map_err(e("WebView2_11"))?;
            wv11.add_ContextMenuRequested(
                &webview2_com::ContextMenuRequestedEventHandler::create(Box::new(
                    move |_, args| {
                        if let Some(args) = args {
                            super::context_menu::on_context_menu(&args);
                        }
                        Ok(())
                    },
                )),
                &mut tok,
            )
            .map_err(e("ContextMenuRequested"))?;
            let t = tok;
            removers.push(Box::new(move || drop(wv11.remove_ContextMenuRequested(t))));
        }
        Ok(())
    }
}
