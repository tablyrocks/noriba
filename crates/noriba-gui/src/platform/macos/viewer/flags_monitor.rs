//! While the page has focus, flagsChanged reaches only the WKWebView, so a
//! local monitor hands it to the terminal view (the Cmd release commits
//! the project cycle). Only then: the terminal's own `flagsChanged:` covers
//! the terminal-focused case, and calling both would release twice. Only
//! events for the main window count (a sheet's `ModalView` forwards its
//! own).

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask};

use crate::platform::macos::event_loop::{ContainerView, TerminalView};

/// The installed monitor; removed on drop (with the page).
pub(crate) struct FlagsMonitor(Retained<AnyObject>);

impl FlagsMonitor {
    /// Install the monitor; `None` when AppKit returns no monitor.
    pub(crate) fn install(terminal: &TerminalView, container: &ContainerView) -> Option<Self> {
        let t = Weak::new(terminal);
        let c = Weak::new(container);
        let block = RcBlock::new(move |ev: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit passes a live event for the block's duration.
            let e = unsafe { ev.as_ref() };
            if let (Some(t), Some(c)) = (t.load(), c.load()) {
                handle(e, &t, &c);
            }
            ev.as_ptr()
        });
        // SAFETY: main thread (the views are main-thread only); AppKit
        // retains the block until `removeMonitor:` (in `Drop`).
        let token = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::FlagsChanged, &block)
        };
        if token.is_none() {
            tracing::warn!("viewer: no flagsChanged monitor; a Cmd release in the page is lost");
        }
        token.map(Self)
    }
}

/// Hand `event` to the terminal when it is for the main window and the
/// page has focus there.
fn handle(event: &NSEvent, terminal: &TerminalView, container: &ContainerView) {
    let for_main = container
        .window()
        .is_some_and(|w| w.windowNumber() == event.windowNumber());
    if for_main && container.page_has_focus() {
        terminal.handle_flags_changed(event);
    }
}

impl Drop for FlagsMonitor {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the token `addLocalMonitor...` returned and
        // it is removed exactly once.
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}
