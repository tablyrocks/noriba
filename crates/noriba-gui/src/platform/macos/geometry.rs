//! Window geometry and Retina scale.
//!
//! Contract (mac.0 spike-02): pass the backing scale explicitly to the
//! renderer (`begin_frame(scale)`), and hook BOTH `setFrameSize:` and
//! `viewDidChangeBackingProperties` so moving between 1x / 2x displays
//! re-derives drawable size.

use objc2::MainThreadOnly;
use objc2_app_kit::{NSScreen, NSView};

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
