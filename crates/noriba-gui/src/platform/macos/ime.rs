//! `NSTextInputClient` adapter (v0.5.0-mac.4).
//!
//! Contract (mac.0 spike-05): implement the 11 protocol methods; keep
//! marked text in `RefCell`/`Cell` ivars. Protocol methods may be plain
//! safe `fn` even where objc2 declares them `unsafe fn` (dispatch is by
//! selector). IMM32 (message-based) and NSTextInputClient (callback-based)
//! must both feed ONE OS-neutral composition-state model through their own
//! platform adapters. Caret rect comes from real CTLine typographic bounds.

/// Register the view's `NSTextInputClient` conformance.
pub fn install_text_input_client() {
    todo!("v0.5.0-mac.4: NSTextInputClient (11 methods)")
}
