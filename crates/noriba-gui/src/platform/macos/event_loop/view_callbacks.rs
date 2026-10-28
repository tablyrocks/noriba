//! `TerminalView` callback bodies kept outside `view.rs` so that file stays
//! under the 1,000-line budget (v0.5.0-mac.5a spec §0): following
//! screen-configuration changes (spec §2-5), the v0.4.18 C6 test
//! recording hooks, and the v0.4.20 modal-sheet entry points (incl. the
//! main window's key-resign decision). The
//! `define_class!` selectors stay in `view.rs` and delegate here.

use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSView, NSWindowStyleMask};
use objc2_foundation::NSArray;

use crate::app::KeyRouted;
use crate::cocoa_geometry::rescue_frame;
use crate::platform::macos::geometry::{
    backing_scale_changed, backing_scale_factor, cocoa_frame, ns_rect, visible_screen_frames,
};
use crate::platform::macos::modal::{KeyNotice, focus_report};
use crate::platform::macos::os_state;
use crate::platform::macos::redraw::RedrawScheduler;
use crate::platform::macos::window::Window;

use super::{MacHost, PendingInput, TerminalView, key_down_input};

/// v0.4.18 C6: copies of what the view dispatched / routed, kept only
/// while a test records. Thread-local because the view is main-thread only.
#[derive(Default)]
struct DispatchLog {
    inputs: Vec<PendingInput>,
    routed: Vec<KeyRouted>,
}

thread_local! {
    static DISPATCH_LOG: std::cell::RefCell<Option<DispatchLog>> =
        const { std::cell::RefCell::new(None) };
}

/// Called first thing in `TerminalView::dispatch`; a no-op unless a test
/// records.
pub(super) fn log_dispatch(input: &PendingInput) {
    DISPATCH_LOG.with(|l| {
        if let Some(log) = l.borrow_mut().as_mut() {
            log.inputs.push(input.clone());
        }
    });
}

/// Called with the final `KeyRouted` of `keyDown:` / `performKeyEquivalent:`
/// routing; a no-op unless a test records.
pub(super) fn log_routed(routed: KeyRouted) {
    DISPATCH_LOG.with(|l| {
        if let Some(log) = l.borrow_mut().as_mut() {
            log.routed.push(routed);
        }
    });
}

impl TerminalView {
    /// Test-only: start (`true`, with an empty log) or stop recording.
    #[doc(hidden)]
    pub fn record_dispatch_for_test(&self, on: bool) {
        DISPATCH_LOG.with(|l| *l.borrow_mut() = on.then(DispatchLog::default));
    }

    /// Test-only: the inputs dispatched since the last take.
    #[doc(hidden)]
    pub fn test_take_dispatched(&self) -> Vec<PendingInput> {
        DISPATCH_LOG.with(|l| {
            l.borrow_mut()
                .as_mut()
                .map(|log| std::mem::take(&mut log.inputs))
                .unwrap_or_default()
        })
    }

    /// Test-only: the key routing answers since the last take.
    #[doc(hidden)]
    pub fn test_take_key_routed(&self) -> Vec<KeyRouted> {
        DISPATCH_LOG.with(|l| {
            l.borrow_mut()
                .as_mut()
                .map(|log| std::mem::take(&mut log.routed))
                .unwrap_or_default()
        })
    }

    /// Test-only: run `f` with the host borrowed (released before
    /// returning). `None` while the host is busy or not booted.
    #[doc(hidden)]
    pub fn test_with_host<R>(&self, f: impl FnOnce(&mut MacHost) -> R) -> Option<R> {
        let mut guard = self.ivars().host.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    }

    /// Test-only: take the host out of the view, so a test can drop `App`
    /// while the window is alive. `None` while busy or not booted.
    #[doc(hidden)]
    pub fn test_take_host(&self) -> Option<MacHost> {
        self.ivars().host.try_borrow_mut().ok()?.take()
    }

    /// Test-only: `dispatch` (queue + drain) from outside the module.
    #[doc(hidden)]
    pub fn test_dispatch(&self, input: PendingInput) {
        self.dispatch(input);
    }

    /// Test-only: detach the redraw scheduler's render callback (harness
    /// teardown); already queued redraw blocks become no-ops.
    #[doc(hidden)]
    pub fn test_clear_render_callback(&self) {
        self.redraw_scheduler().clear_render_callback(self.mtm());
    }
}

impl TerminalView {
    /// `windowDidChangeOcclusionState:` (v0.5.0-mac.5b spec 3-5): queue
    /// whether the window is fully hidden. No host borrow is held across
    /// the AppKit getter.
    pub(super) fn occlusion_changed(&self) {
        let Some(window) = self.window() else {
            return;
        };
        let visible = crate::platform::macos::os_state::occlusion_visible(&window);
        self.dispatch(PendingInput::Occluded(!visible));
    }

    /// `windowDidChangeScreen:` (v0.5.0-mac.5a spec §2-5): re-snapshot the
    /// geometry on the new screen and, as a safety net for a missed
    /// `viewDidChangeBackingProperties`, re-apply the backing scale if the
    /// layer still carries the previous screen's. No host borrow is held
    /// across the AppKit getters or the layer call.
    pub(super) fn window_changed_screen(&self) {
        let scale = backing_scale_factor(self);
        let layer = self.metal_layer();
        let rescaled = backing_scale_changed(layer.contentsScale(), scale);
        if rescaled {
            layer.setContentsScale(scale);
            self.dispatch(PendingInput::BackingChanged(scale));
        }
        self.dispatch(PendingInput::ScreenChanged);
        if rescaled {
            self.render_now();
        }
    }

    /// `applicationDidChangeScreenParameters:` (spec §2-5), forwarded by
    /// `AppDelegate`: rescue the window if no screen can show it any more,
    /// then queue the geometry re-snapshot.
    pub(super) fn screen_parameters_changed(&self) {
        self.rescue_unreachable_window();
        self.dispatch(PendingInput::ScreenParametersChanged);
    }

    /// Move the window onto the primary screen when `rescue_frame` says it
    /// is unreachable. Runs with no host borrow: `setFrame:display:`
    /// re-enters `setFrameSize:` / `windowDidMove:`, which queue their
    /// `PendingInput`s normally. Native full screen is left to AppKit.
    fn rescue_unreachable_window(&self) {
        let Some(window) = self.window() else {
            return;
        };
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        let current = cocoa_frame(window.frame());
        let screens = visible_screen_frames(self.mtm());
        if let Some(target) = rescue_frame(current, &screens) {
            tracing::info!(
                ?current,
                ?target,
                "window is no longer reachable on any screen; moving it to the primary screen"
            );
            window.setFrame_display(ns_rect(target), true);
        }
    }
}

/// v0.4.20 modal sheets: the main view's entry points for `ModalView` and
/// the sheet host (`platform/macos/modal.rs`).
impl TerminalView {
    /// Render the modal sheet at stack `index` (v0.4.20 spec §5.2): one
    /// `App` call under the host borrow, then the same aftercare as any
    /// host call (queued inputs, `ImeSnapshot`: the sheet's layout moves
    /// the text field caret). A busy host retries on `redraw`.
    pub(crate) fn render_modal_now(&self, index: usize, redraw: &RedrawScheduler) {
        match self.ivars().host.try_borrow_mut() {
            Ok(mut guard) => {
                if let Some(host) = guard.as_mut() {
                    host.app.render_modal_surface(index);
                }
            }
            Err(_) => {
                redraw.request();
                return;
            }
        }
        self.drain_pending_inputs();
    }

    /// #144: render the status popup panel (`platform/macos/status_popup.rs`): one `App` call
    /// under the host borrow, whether or not the main window is hidden. A busy host retries on
    /// `redraw`.
    pub(crate) fn render_status_popup_now(&self, redraw: &RedrawScheduler) {
        match self.ivars().host.try_borrow_mut() {
            Ok(mut guard) => {
                if let Some(host) = guard.as_mut() {
                    host.app.render_status_popup();
                }
            }
            Err(_) => {
                redraw.request();
                return;
            }
        }
        self.drain_pending_inputs();
    }

    /// `keyDown:` (spec §4.2 steps 0-4) for `client`, the view whose input
    /// context gets `interpretKeyEvents:`: this view, or a modal sheet's
    /// `ModalView` (v0.4.20 spec §4.1). The router decision always runs
    /// here, on the view that hosts `App`.
    pub(crate) fn key_down_for(&self, event: &NSEvent, client: &NSView) {
        let flags = event.modifierFlags();
        // Step 0: a Command chord only gets here when neither the router
        // (`performKeyEquivalent:`) nor a menu item took it; it never
        // reaches the PTY or `interpretKeyEvents:` (spec §1-3).
        if flags.contains(NSEventModifierFlags::Command) {
            return;
        }
        // Step 2: while the IME has marked text every key is its.
        if self.ime_snapshot().marked_len_utf16.is_none() {
            let chars = event.charactersIgnoringModifiers().map(|s| s.to_string());
            // Steps 1 + 3.
            if let Some(input) = key_down_input(event.keyCode(), chars.as_deref(), flags)
                && self.route_key_down(input) == KeyRouted::Consumed
            {
                return;
            }
        }
        // Step 4, with no borrow held: AppKit re-enters `insertText:` /
        // `setMarkedText:` / `doCommandBySelector:` from in here
        // (mac.0 spike-05: without this forward no NSTextInputClient
        // callback fires). The input context is the first responder's.
        client.interpretKeyEvents(&NSArray::from_slice(&[event]));
    }

    /// `windowDidBecomeKey:` / `windowDidResignKey:` of the main window:
    /// key moving to this window's own sheet (attached or declared) is not
    /// a focus loss (v0.4.20 spec §3.4).
    pub(super) fn handle_main_key_change(&self, notice: KeyNotice) {
        let sheet = notice == KeyNotice::MainResignedKey
            && (self
                .window()
                .is_some_and(|w| os_state::has_attached_sheet(&w))
                || self
                    .window_services()
                    .is_some_and(|w| w.modal_surface_is_native()));
        if let Some(focused) = focus_report(notice, sheet, false) {
            self.dispatch(PendingInput::Focus(focused));
        }
    }

    /// The `Window` services clone handed to `App` (`None` before boot).
    /// Public for the `test_synth` harness; `ModalView` reaches the sheet
    /// host through it.
    pub fn window_services_handle(&self) -> Option<Window> {
        self.window_services()
    }
}

/// v0.5.0 plan 3: the pointer over the viewer page.
impl TerminalView {
    /// `mouseMoved:`. Over the viewer page the WKWebView owns the pointer
    /// and its cursor (spec §5.2): the terminal side gets one `MouseLeave`
    /// when the pointer enters the page (clearing its hover), then nothing
    /// until it is back over the terminal. Drags are not affected: AppKit
    /// sends them to the view that took the press.
    pub(super) fn mouse_moved_or_leave_for_page(&self, event: &NSEvent) {
        // The page's frame is in the container's (flipped) points; the
        // container is the window's content view.
        let container = self.window().and_then(|w| w.contentView());
        let over = match (container, self.window_services()) {
            (Some(container), Some(services)) => {
                let p = container.convertPoint_fromView(event.locationInWindow(), None);
                // A toast drawn over the page is the terminal side's.
                services.viewer_body_contains((p.x, p.y))
                    && !services.overlay_hit_contains((p.x, p.y))
            }
            _ => false,
        };
        if over {
            if !self.ivars().over_page.replace(true) {
                self.dispatch(PendingInput::MouseLeave);
            }
            return;
        }
        self.ivars().over_page.set(false);
        self.dispatch_mouse_move(event);
    }
}
