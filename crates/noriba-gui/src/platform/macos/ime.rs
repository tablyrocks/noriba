//! Pure helpers for the `NSTextInputClient` adapter (v0.5.0-mac.3).
//!
//! Contract (spec §4.3, mac.0 spike-05):
//! - `TerminalView` (`event_loop.rs`) implements the 11 protocol methods.
//!   It keeps NO marked text of its own: IMM32 (message-based) and
//!   NSTextInputClient (callback-based) both feed the ONE OS-neutral
//!   composition model in `App` (`begin_composition` /
//!   `on_widget_ime_composition` / `on_widget_ime_result` /
//!   `on_widget_ime_end`), which routes to the terminal or a modal
//!   `TextField` by `focused_widget`.
//! - Mutating callbacks go through `PendingInput`; the query callbacks
//!   (`hasMarkedText` / `markedRange` / `selectedRange` /
//!   `firstRectForCharacterRange:`) never borrow the host and answer from
//!   the view's `Cell<ImeSnapshot>` (spec §2.5 rule 4).
//! - Protocol methods may be plain safe `fn` even where objc2 declares
//!   them `unsafe fn` (dispatch is by selector).

use objc2::runtime::AnyObject;
use objc2_foundation::{NSAttributedString, NSString};

/// Plain text of the `string` argument `NSTextInputClient` methods receive
/// (an `NSString` or an `NSAttributedString`). Anything else yields an
/// empty string with a warning instead of panicking inside an AppKit
/// callback.
pub(crate) fn ns_object_to_string(string: &AnyObject) -> String {
    if let Some(attributed) = string.downcast_ref::<NSAttributedString>() {
        return attributed.string().to_string();
    }
    if let Some(plain) = string.downcast_ref::<NSString>() {
        return plain.to_string();
    }
    tracing::warn!(
        "NSTextInputClient string argument was neither NSString nor NSAttributedString (class: {:?})",
        string.class().name()
    );
    String::new()
}

/// `setMarkedText:selectedRange:` → the IMM32-shaped `(attrs, cursor)` pair
/// `App::on_widget_ime_composition` takes, all in UTF-16 units.
///
/// The selected range is the clause being converted (`ATTR_TARGET_CONVERTED`
/// = 1), everything else is plain input (`ATTR_INPUT` = 0), and the caret
/// sits at the end of the selection — while typing AppKit passes
/// `{len, 0}`, i.e. the caret at the end. `NSNotFound` / out-of-range
/// values clamp to the string.
pub(crate) fn marked_attrs_and_cursor(
    utf16_len: usize,
    selected_location: usize,
    selected_length: usize,
) -> (Vec<u8>, usize) {
    let start = selected_location.min(utf16_len);
    let end = start.saturating_add(selected_length).min(utf16_len);
    let attrs = (0..utf16_len)
        .map(|i| u8::from((start..end).contains(&i)))
        .collect();
    (attrs, end)
}
