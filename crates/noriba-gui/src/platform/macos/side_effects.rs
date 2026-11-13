//! OS side effects of the macOS `Window` / `AppDelegate` that a test must
//! observe instead of performing (v0.4.18 spec §3.2 C4): the alert sound,
//! the Dock bounce, Finder, bringing noriba forward, `terminate:` and the
//! general pasteboard. While a test has record mode on (thread-local, the
//! product never turns it on) `note` logs the effect and the caller skips
//! the OS call; the clipboard switches to process memory.

use std::cell::RefCell;
use std::path::PathBuf;

use objc2_app_kit::NSRequestUserAttentionType;

#[derive(Debug, Clone, PartialEq)]
pub enum SideEffect {
    Beep,
    RequestAttention(NSRequestUserAttentionType),
    OpenFolder(PathBuf),
    /// `Window::open_path`: a file or folder opened with its default app.
    OpenPath(PathBuf),
    /// `Window::show_in_folder`: a file selected in a Finder window (the
    /// file itself is never opened).
    RevealPath(PathBuf),
    /// `Window::open_url`: an `http(s)` link from the viewer page.
    OpenUrl(String),
    /// `bring_app_forward`: unhide + activate + (deminiaturize) + order front.
    BringForward {
        deminiaturize: bool,
    },
    Terminate,
    /// `Window::set_dark_chrome`: the main window's `NSAppearance`.
    Appearance {
        dark: bool,
    },
    /// A modal sheet was attached (`beginSheet:`), logged for ordering
    /// only: the attach itself always happens.
    SheetAttached {
        id: u64,
    },
}

#[derive(Default)]
struct Recorder {
    effects: Vec<SideEffect>,
    clipboard: Option<String>,
}

thread_local! {
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

#[doc(hidden)]
pub fn record_for_test(on: bool) {
    RECORDER.with(|r| *r.borrow_mut() = on.then(Recorder::default));
}

#[doc(hidden)]
pub fn recording() -> bool {
    RECORDER.with(|r| r.borrow().is_some())
}

#[doc(hidden)]
pub fn take_for_test() -> Vec<SideEffect> {
    RECORDER.with(|r| {
        r.borrow_mut()
            .as_mut()
            .map(|rec| std::mem::take(&mut rec.effects))
            .unwrap_or_default()
    })
}

/// Log `effect` when recording; `true` = recorded, the caller must not act.
pub(crate) fn note(effect: SideEffect) -> bool {
    RECORDER.with(|r| match r.borrow_mut().as_mut() {
        Some(rec) => {
            rec.effects.push(effect);
            true
        }
        None => false,
    })
}

pub(crate) fn memory_clipboard_write(text: &str) {
    RECORDER.with(|r| {
        if let Some(rec) = r.borrow_mut().as_mut() {
            rec.clipboard = Some(text.to_owned());
        }
    });
}

pub(crate) fn memory_clipboard_read() -> Option<String> {
    RECORDER.with(|r| r.borrow().as_ref().and_then(|rec| rec.clipboard.clone()))
}
