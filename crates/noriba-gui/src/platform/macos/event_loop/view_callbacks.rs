//! `TerminalView` callback bodies kept outside `view.rs` so that file stays
//! under the 1,000-line budget (v0.5.0-mac.5a spec §0): following
//! screen-configuration changes (spec §2-5). The `define_class!` selectors
//! stay in `view.rs` and delegate here.

use objc2::MainThreadOnly;
use objc2_app_kit::NSWindowStyleMask;

use crate::cocoa_geometry::rescue_frame;
use crate::platform::macos::geometry::{
    backing_scale_changed, backing_scale_factor, cocoa_frame, ns_rect, visible_screen_frames,
};

use super::{PendingInput, TerminalView};

impl TerminalView {
    /// `windowDidChangeOcclusionState:` (v0.5.0-mac.5b spec 3-5): queue
    /// whether the window is fully hidden. No host borrow is held across
    /// the AppKit getter.
    pub(super) fn occlusion_changed(&self) {
        let Some(window) = self.window() else {
            return;
        };
        let visible = window
            .occlusionState()
            .contains(objc2_app_kit::NSWindowOcclusionState::Visible);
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
