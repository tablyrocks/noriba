//! Pointer input for the visually hosted WebView2 (spec §5.1): the window
//! keeps the mouse, the router decides what is over the page, and this
//! module turns it into `SendMouseInput`.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};

use super::ViewerEvent;
use crate::platform::windows::webview_common::input::{
    Accelerator, KeyFromPage, accelerator_decision, send_mouse,
};
use crate::viewer::mouse::{ViewerMouse, ViewerMouseKind};

/// Send `ev` to the page at `origin` (the page's client-pixel top-left).
/// A move also asks Windows for a `WM_MOUSELEAVE`, so the page learns when
/// the pointer leaves the window straight from its body.
pub(super) fn send(
    hwnd: HWND,
    composition: &ICoreWebView2CompositionController,
    origin: (i32, i32),
    ev: &ViewerMouse,
) {
    if let Err(e) = send_mouse(composition, ev, origin) {
        tracing::debug!(error = %e, "viewer: SendMouseInput failed");
    }
    if ev.kind == ViewerMouseKind::Move {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut tme);
        }
    }
}

/// The viewer's own event for a key the page reported.
fn viewer_event(key: KeyFromPage) -> ViewerEvent {
    match key {
        KeyFromPage::KeyDown { vk, mods, sys } => ViewerEvent::KeyDown { vk, mods, sys },
        KeyFromPage::KeyUp { vk } => ViewerEvent::KeyUp { vk },
    }
}

/// `AcceleratorKeyPressed` (spec §4.4). Decided synchronously, since
/// WebView2 reads `Handled` when this returns: noriba's chords are taken
/// from the page and queued for the router; modifier releases are passed on
/// (a project cycle commits on the Ctrl release) without taking them from
/// the page.
pub(super) fn on_accelerator(
    hwnd: HWND,
    args: &ICoreWebView2AcceleratorKeyPressedEventArgs,
) -> windows::core::Result<()> {
    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
    let mut vk = 0u32;
    unsafe {
        args.KeyEventKind(&mut kind)?;
        args.VirtualKey(&mut vk)?;
    }
    let scheme = crate::shortcut::ShortcutScheme::current();
    match accelerator_decision(kind, vk, crate::window::modifiers(), scheme) {
        Accelerator::Take(key) => {
            unsafe { args.SetHandled(true)? };
            super::send_event(hwnd, viewer_event(key));
        }
        Accelerator::Tell(key) => super::send_event(hwnd, viewer_event(key)),
        Accelerator::Leave => {}
    }
    Ok(())
}
