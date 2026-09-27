//! Window geometry and Retina scale.
//!
//! Contract (mac.0 spike-02): pass the backing scale explicitly to the
//! renderer (`begin_frame(scale)`), and hook BOTH `setFrameSize:` and
//! `viewDidChangeBackingProperties` so moving between 1x / 2x displays
//! re-derives drawable size.

use objc2_app_kit::NSView;

/// Current backing scale factor of `view`'s window (1.0, 2.0, 3.0).
pub fn backing_scale_factor(_view: &NSView) -> f64 {
    todo!("v0.5.0-mac.3: NSWindow.backingScaleFactor")
}

pub fn dip_to_px(dip: f32, dpi_scale: f32) -> i32 {
    (dip * dpi_scale).round() as i32
}
