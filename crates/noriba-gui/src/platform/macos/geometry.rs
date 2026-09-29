//! Window geometry and Retina scale.
//!
//! Contract (mac.0 spike-02): pass the backing scale explicitly to the
//! renderer (`begin_frame(scale)`), and hook BOTH `setFrameSize:` and
//! `viewDidChangeBackingProperties` so moving between 1x / 2x displays
//! re-derives drawable size.

use objc2::MainThreadOnly;
use objc2_app_kit::{NSScreen, NSView};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};

use noriba_config::settings::WindowGeometry;

use crate::cocoa_geometry::{CocoaFrame, RestorePlan, plan_window_restore};

/// Current backing scale factor of `view`'s window (1.0, 2.0, 3.0). A view
/// that is not in a window yet falls back to the main screen, then 1.0.
pub fn backing_scale_factor(view: &NSView) -> f64 {
    resolve_backing_scale(
        view.window().map(|w| w.backingScaleFactor()),
        NSScreen::mainScreen(view.mtm()).map(|s| s.backingScaleFactor()),
    )
}

/// Pick the first usable scale from the window, then the screen, else 1.0.
/// Zero / negative / non-finite values (a half-initialised window) are
/// treated as missing.
pub fn resolve_backing_scale(window: Option<f64>, screen: Option<f64>) -> f64 {
    window
        .filter(|s| is_usable_scale(*s))
        .or(screen.filter(|s| is_usable_scale(*s)))
        .unwrap_or(1.0)
}

fn is_usable_scale(scale: f64) -> bool {
    scale.is_finite() && scale > 0.0
}

/// Whether the scale the Metal layer was last given (`applied`, its
/// `contentsScale`) differs from the window's current backing scale — the
/// `windowDidChangeScreen:` safety net for a missed
/// `viewDidChangeBackingProperties` (v0.5.0-mac.5a spec §2-5). Scales are
/// small exact values (1.0 / 2.0 / 3.0), so an epsilon compare suffices.
pub fn backing_scale_changed(applied: f64, current: f64) -> bool {
    (applied - current).abs() > f64::EPSILON
}

/// A DIP size scaled to physical pixels, rounded, and clamped to at least
/// 1×1 (the same degenerate-but-safe floor as Windows' `client_size`).
pub fn physical_size(width_dip: f64, height_dip: f64, scale: f64) -> (u32, u32) {
    let px = |dip: f64| (dip * scale).round().max(1.0) as u32;
    (px(width_dip), px(height_dip))
}

pub fn dip_to_px(dip: f32, dpi_scale: f32) -> i32 {
    (dip * dpi_scale).round() as i32
}

/// A point in the view's own (flipped, top-left origin) DIP space →
/// physical px, the unit `InputRouter` takes. Floors to the pixel that
/// contains the point, like Win32 client coordinates; no Y flip, since
/// `TerminalView::isFlipped` is `YES` (spec §4.1).
pub fn view_point_to_px(x_dip: f64, y_dip: f64, scale: f64) -> (i32, i32) {
    (
        (x_dip * scale).floor() as i32,
        (y_dip * scale).floor() as i32,
    )
}

/// `NSRect` (Cocoa global screen space) → the pure [`CocoaFrame`].
pub fn cocoa_frame(rect: NSRect) -> CocoaFrame {
    CocoaFrame::new(
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    )
}

/// [`CocoaFrame`] → `NSRect`.
pub fn ns_rect(frame: CocoaFrame) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.x, frame.y),
        NSSize::new(frame.width, frame.height),
    )
}

/// Height of the primary screen — `NSScreen.screens[0]`, the one with the
/// menu bar whose bottom-left corner is the global origin (not
/// `mainScreen`, which follows the key window). `None` with no screens.
pub fn primary_screen_height(mtm: MainThreadMarker) -> Option<f64> {
    NSScreen::screens(mtm)
        .firstObject()
        .map(|screen| screen.frame().size.height)
}

/// Every screen's `visibleFrame` (menu bar and Dock excluded).
pub fn visible_screen_frames(mtm: MainThreadMarker) -> Vec<CocoaFrame> {
    NSScreen::screens(mtm)
        .to_vec()
        .iter()
        .map(|screen| cocoa_frame(screen.visibleFrame()))
        .collect()
}

/// The launch frame for the saved `[window]` against the screens
/// attached right now (spec §3-3).
pub fn launch_restore_plan(mtm: MainThreadMarker, saved: Option<&WindowGeometry>) -> RestorePlan {
    match primary_screen_height(mtm) {
        Some(primary_height) => {
            plan_window_restore(saved, primary_height, &visible_screen_frames(mtm))
        }
        None => RestorePlan::default(),
    }
}
