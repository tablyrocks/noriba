//! Pure helpers for the `NSTextInputClient` adapter (v0.5.0-mac.3).
//!
//! Contract (spec §4.3, mac.0 spike-05):
//! - `TerminalView` (`event_loop/view.rs`) implements the 11 protocol methods.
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
use objc2_app_kit::{NSMarkedClauseSegmentAttributeName, NSUnderlineStyleAttributeName};
use objc2_foundation::{NSAttributedString, NSNumber, NSRange, NSString};

use crate::composition::MarkedSegment;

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

/// Walk an attributed preedit run by run (UTF-16 units) and report each
/// run's `NSMarkedClauseSegment` and `NSUnderlineStyle` values. A run
/// ends where either attribute's effective range ends. Values that are
/// not `NSNumber`s are treated as absent. Pure data out, so the
/// OS-neutral `composition::marked_decoration` does the mapping.
pub(crate) fn marked_segments(attributed: &NSAttributedString) -> Vec<MarkedSegment> {
    let len = attributed.length();
    let mut segments = Vec::new();
    let mut index = 0;
    while index < len {
        let mut clause_range = NSRange::new(index, len - index);
        let mut underline_range = NSRange::new(index, len - index);
        // SAFETY: both keys are AppKit's exported attribute-name statics;
        // `index < length`; the effective-range out-pointers point at live
        // locals.
        let (clause, underline) = unsafe {
            (
                attributed.attribute_atIndex_effectiveRange(
                    NSMarkedClauseSegmentAttributeName,
                    index,
                    &mut clause_range,
                ),
                attributed.attribute_atIndex_effectiveRange(
                    NSUnderlineStyleAttributeName,
                    index,
                    &mut underline_range,
                ),
            )
        };
        let end = clause_range.end().min(underline_range.end()).min(len);
        // Always make progress, whatever AppKit reports as the range.
        let end = if end <= index { index + 1 } else { end };
        segments.push(MarkedSegment {
            start: index,
            len: end - index,
            clause: clause.as_deref().and_then(number_value),
            underline: underline.as_deref().and_then(number_value).unwrap_or(0),
        });
        index = end;
    }
    segments
}

fn number_value(object: &AnyObject) -> Option<isize> {
    object
        .downcast_ref::<NSNumber>()
        .map(|number| number.integerValue())
}
