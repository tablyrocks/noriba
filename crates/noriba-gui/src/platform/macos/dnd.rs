//! File drag-and-drop from Finder (v0.3.5 parity, v0.5.0-mac.4 spec §4-1).
//!
//! `TerminalView` (`event_loop/view.rs`) implements `NSDraggingDestination` and
//! calls the helpers below. Contract:
//! - The view registers for `NSPasteboardTypeFileURL` only, so AppKit only
//!   consults it for drags that carry file URLs.
//! - `draggingEntered:` / `draggingUpdated:` answer `Copy` where
//!   `App::drop_would_accept` accepts the point and `None` elsewhere (the
//!   forbidden cursor — macOS-only feedback, spec §4-1). They borrow the
//!   host immutably for that one side-effect-free call.
//! - `performDragOperation:` reads the file URLs with no host borrow held,
//!   converts the point exactly like the mouse adapter (`event_px`: view
//!   DIP × backing scale, flipped view, no Y flip), and queues
//!   `PendingInput::DropFiles`, which calls `App::on_drop_files` — from
//!   there on (gate / `send_as_paste` / bracketed paste / no Enter) the
//!   path is the same as Windows' `WM_DROPFILES`.

use std::path::PathBuf;

use objc2::ClassType;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSDragOperation, NSDraggingInfo, NSPasteboard, NSPasteboardTypeFileURL,
    NSPasteboardURLReadingFileURLsOnlyKey, NSView,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSURL};

use super::geometry::{backing_scale_factor, view_point_to_px};

/// Register `view` as a destination for file-URL drags.
pub fn register_drag_types(view: &NSView) {
    // SAFETY: `NSPasteboardTypeFileURL` is an immutable AppKit constant
    // that is initialised before any Rust code runs.
    let file_url = unsafe { NSPasteboardTypeFileURL };
    view.registerForDraggedTypes(&NSArray::from_slice(&[file_url]));
}

/// The drag feedback for a gate answer. `None` means the host was busy
/// (AppKit re-entrancy): answer `Copy`, since `App::on_drop_files` re-runs
/// the same gate when the queued drop is applied, whereas a pessimistic
/// answer would make AppKit cancel a drop that is actually valid.
pub fn drag_operation(accept: Option<bool>) -> NSDragOperation {
    match accept {
        Some(false) => NSDragOperation::None,
        Some(true) | None => NSDragOperation::Copy,
    }
}

/// The drag location in `view` as physical px, top-left origin — the same
/// conversion as `TerminalView::event_px` (the view is flipped, so no Y
/// flip; `draggingLocation` is in window base coordinates like
/// `NSEvent::locationInWindow`).
pub fn dragging_point_px(view: &NSView, sender: &ProtocolObject<dyn NSDraggingInfo>) -> (i32, i32) {
    let p = view.convertPoint_fromView(sender.draggingLocation(), None);
    view_point_to_px(p.x, p.y, backing_scale_factor(view))
}

/// A file URL's filesystem path. File reference URLs
/// (`file:///.file/id=…`) are resolved through `filePathURL` first; a
/// non-file URL yields `None`.
pub fn file_url_to_path(url: &NSURL) -> Option<PathBuf> {
    if !url.isFileURL() {
        return None;
    }
    url.filePathURL()?.to_file_path()
}

/// Every file URL on `pasteboard` as a path, in pasteboard order. Non-file
/// URLs are filtered out by `NSPasteboardURLReadingFileURLsOnlyKey`.
pub fn file_paths_from_pasteboard(pasteboard: &NSPasteboard) -> Vec<PathBuf> {
    let classes = NSArray::from_slice(&[NSURL::class()]);
    // SAFETY: an immutable AppKit constant, see `register_drag_types`.
    let file_urls_only = unsafe { NSPasteboardURLReadingFileURLsOnlyKey };
    let yes = NSNumber::new_bool(true);
    let yes: &AnyObject = &yes;
    let options = NSDictionary::from_slices(&[file_urls_only], &[yes]);
    // SAFETY: `classes` holds only `NSURL`, a class conforming to
    // `NSPasteboardReading`; `options` maps the documented
    // `NSPasteboardURLReadingFileURLsOnlyKey` to an `NSNumber` boolean, the
    // value type AppKit documents for it.
    let Some(objects) =
        (unsafe { pasteboard.readObjectsForClasses_options(&classes, Some(&options)) })
    else {
        return Vec::new();
    };
    objects
        .iter()
        .filter_map(|object| object.downcast_ref::<NSURL>().and_then(file_url_to_path))
        .collect()
}
