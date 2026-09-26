//! NSApplication / NSWindow / NSView event loop (v0.5.0-mac.2).
//!
//! Implementation contract (mac.0 spikes 01/02):
//! - Use `NSView` + `CAMetalLayer`, not `MTKView`.
//! - Call `setLayer:` BEFORE `setWantsLayer:YES` (layer-hosting view);
//!   overriding `+layerClass` does not work in objc2 0.6.4 (fix f5a11d2).
//! - `define_class!` ivars live in a separate struct (`#[ivars = X]`),
//!   accessed via `self.ivars()`.
//! - Take `MainThreadMarker` once in `main`; the App owns the
//!   `Retained<NSWindow>` rather than a global `OnceCell`.

/// Run the AppKit event loop; returns the process exit code.
pub fn run_app() -> i32 {
    todo!("v0.5.0-mac.2: NSApplication + NSWindow + CAMetalLayer event loop")
}
