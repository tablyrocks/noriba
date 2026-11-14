//! Host-mutating input queued while the host is borrowed (borrow rule 2),
//! the translated `keyDown:` and the `NSTextInputClient` snapshot.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;

use objc2_app_kit::NSEventModifierFlags;

use crate::app::MenuCommand;
use crate::composition::MarkedDecoration;
use crate::platform::macos::input::{
    MOD_ALT, MOD_CTRL, ctrl_control_char, meta_exempt_key, ns_modifiers_to_mods, single_scalar,
    translate_key_down,
};
use crate::state::window_state::PowerSource;
use crate::window::MouseButton;

/// A translated `keyDown:` (spec §4.2 step 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyDownInput {
    /// `None` when no VK is derivable; only the control character (if
    /// any) can then apply.
    pub vk: Option<u32>,
    pub mods: u32,
    /// The control character to send if the router leaves a `Ctrl+<char>`
    /// unconsumed (`ctrl_control_char`).
    pub ctrl_char: Option<char>,
    /// Raw `NSEvent.modifierFlags` bits, for `option_meta_applies`.
    pub modifier_flags: usize,
    /// `charactersIgnoringModifiers` as one scalar: what a Meta key sends
    /// after `ESC` (spec §1-4).
    pub base_char: Option<char>,
    /// `meta_exempt_key`: this key's Option combination is never Meta.
    pub meta_exempt: bool,
}

/// `keyDown:` steps 1 + 3 input, or `None` when the key goes straight to
/// `interpretKeyEvents:` (spec §4.2): no VK is derivable and neither
/// Control nor Option is down. With Control down the key is always routed
/// — the control character does not depend on a VK (US `Ctrl+Shift+-`
/// reads "_" and has none, yet must send `0x1F`), and a `Ctrl+<key>` with
/// neither is swallowed by `MacHost::key_down`. With Option down it is
/// routed so `MacHost::key_down` can apply Option as Meta (mac.4 §1-4).
pub fn key_down_input(
    key_code: u16,
    chars_ignoring_modifiers: Option<&str>,
    flags: NSEventModifierFlags,
) -> Option<KeyDownInput> {
    let mods = ns_modifiers_to_mods(flags);
    let vk = translate_key_down(key_code, chars_ignoring_modifiers, flags).map(|(vk, _)| vk);
    if vk.is_none() && mods & (MOD_CTRL | MOD_ALT) == 0 {
        return None;
    }
    Some(KeyDownInput {
        vk,
        mods,
        ctrl_char: ctrl_control_char(chars_ignoring_modifiers, mods),
        modifier_flags: flags.0,
        base_char: single_scalar(chars_ignoring_modifiers),
        meta_exempt: meta_exempt_key(key_code),
    })
}

/// What the `NSTextInputClient` queries answer from without borrowing the
/// host (borrow rule 4). Refreshed after every host-borrowing call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImeSnapshot {
    /// `App::ime_marked_utf16_len`: `Some` while the IME has marked text.
    pub marked_len_utf16: Option<usize>,
    /// `App::ime_caret_rect_px`: candidate-window anchor, physical px from
    /// the view's top-left.
    pub caret_rect_px: (i32, i32, i32, i32),
}

/// A host-mutating event, applied with the host borrowed (borrow rule 2).
#[derive(Debug, Clone, PartialEq)]
pub enum PendingInput {
    /// The view's frame changed; the new physical size is read from
    /// `Window::client_size` when applied, so a stale queued resize never
    /// applies an outdated size.
    Resize,
    /// The backing scale factor changed to the carried value (D15).
    BackingChanged(f64),
    /// `windowDidBecomeKey:` (`true`) / `windowDidResignKey:` (D10).
    Focus(bool),
    /// `windowDidMiniaturize:` (`true`) / `windowDidDeminiaturize:`.
    Minimized(bool),
    /// `windowDidChangeOcclusionState:` — `true` when the window is not
    /// visible at all (v0.5.0-mac.5b spec 3-5).
    Occluded(bool),
    /// The IOKit power-source notification fired; carries the re-probed
    /// `power::query_power_source()` (v0.5.0-mac.5a spec §2-1).
    PowerSource(PowerSource),
    /// `NSProcessInfoPowerStateDidChangeNotification`; carries the
    /// re-probed `power::query_low_power_mode()` (spec §2-2).
    LowPowerMode(bool),
    /// `windowShouldClose:` — the ✕ button.
    CloseRequest,
    /// `windowDidMove:` / `windowDidResize:` / full-screen exit:
    /// re-snapshot the `[window]` geometry (spec §3-2).
    GeometryChanged,
    /// `windowDidChangeScreen:` — the window now sits mostly on another
    /// screen: re-snapshot the `[window]` geometry in that screen's
    /// coordinates (v0.5.0-mac.5a spec §2-5). A scale change is delivered
    /// separately as `BackingChanged`.
    ScreenChanged,
    /// `applicationDidChangeScreenParameters:` — a display was attached /
    /// detached or its resolution / arrangement changed. The view has
    /// already rescued an unreachable window (outside the host borrow);
    /// this re-snapshots the geometry, since the primary screen's height
    /// feeds the `[window]` y flip even when the window did not move.
    ScreenParametersChanged,
    /// The sheet host attached / ended sheets or fell back to inline
    /// (v0.4.20): `App::on_modal_surfaces_changed`.
    ModalSurfacesChanged,
    AnimTick,
    BlinkTick,
    /// `mouseDown:` / `rightMouseDown:` (v0.4.15: left and right; middle
    /// stays unwired, Windows parity). Coordinates are physical px,
    /// top-left origin.
    MouseDown {
        button: MouseButton,
        x: i32,
        y: i32,
        mods: u32,
    },
    /// `mouseMoved:` / `mouseDragged:`; `buttons` is the `MB_*` mask.
    MouseMove {
        x: i32,
        y: i32,
        buttons: u32,
        mods: u32,
    },
    /// `mouseUp:` / `rightMouseUp:`.
    MouseUp {
        button: MouseButton,
        x: i32,
        y: i32,
    },
    /// `mouseExited:` — clears the hover widget.
    MouseLeave,
    /// `scrollWheel:` in AppKit units; converted to `WHEEL_DELTA` units
    /// when applied, against the `App`'s current cell height.
    Wheel {
        delta_y: f64,
        precise: bool,
        x: i32,
        y: i32,
        mods: u32,
    },
    /// A `keyDown:` that arrived while the host was busy (or before boot).
    /// It is routed when drained, but without the `interpretKeyEvents:`
    /// fallback: that must run inside `keyDown:` itself.
    Key(KeyDownInput),
    /// A key release as a Win32 VK (`flagsChanged:` → `VK_CONTROL` / the
    /// Command sentinel `VK_LWIN`).
    KeyUp(u32),
    /// #3: Control or Command was pressed or released (`flagsChanged:`),
    /// with the new `MOD_*` bits, so a link hover follows the modifier.
    ModifiersChanged(u32),
    /// `setMarkedText:selectedRange:replacementRange:`; `selected` is the
    /// selected range's `(location, length)` in UTF-16 units.
    ImeSetMarked {
        text: String,
        selected: (usize, usize),
    },
    /// `setMarkedText:` with an `NSAttributedString`: `decoration` is what
    /// its `NSMarkedClauseSegment` / `NSUnderlineStyle` runs say (v0.5.0-mac.4
    /// F2). A plain `NSString` still arrives as `ImeSetMarked`.
    ImeSetMarkedDecorated {
        text: String,
        selected: (usize, usize),
        decoration: MarkedDecoration,
    },
    /// `insertText:replacementRange:`.
    ImeInsert(String),
    /// `unmarkText`.
    ImeUnmark,
    /// A main-menu click (`menu::MenuTarget`, spec §2-2).
    Menu(MenuCommand),
    /// v0.5.0 plan 3: the viewer WKWebView was created
    /// (`App::on_viewer_webview_created`).
    ViewerCreated,
    /// The viewer WKWebView could not be created; the text is shown in the
    /// viewer body (`App::set_viewer_platform_error`).
    ViewerUnavailable(String),
    /// A message the viewer page posted (`webkit.messageHandlers.noriba`,
    /// the JSON text `viewer.js` sends), for `App::on_viewer_message`.
    ViewerMessage(String),
    /// The viewer page gained (`true`) or lost real focus
    /// (`NoribaPageView`'s `becomeFirstResponder` / `resignFirstResponder`),
    /// for `App::on_viewer_platform_focus`.
    ViewerFocus(bool),
    /// `performDragOperation:` — Finder dropped `paths` at `(x, y)`
    /// (physical px, top-left origin). Applied through
    /// `App::on_drop_files`, which re-runs the drop gate.
    DropFiles {
        paths: Vec<PathBuf>,
        x: i32,
        y: i32,
    },
    /// v0.5.2: an OS notification of this instance was clicked.
    OsNotificationClicked(crate::state::ids::TerminalId),
    /// v0.5.2: the notification authorization changed; repaint.
    OsNotifyStatusChanged,
    /// #144: the menu bar item was clicked or the popup panel got input
    /// (`App::on_status_item_input`).
    StatusItem(crate::status_item::StatusItemInput),
    /// OS light / dark appearance changed (Issue #50).
    OsAppearanceChanged,
    /// #169: an event of `tid`'s browser page (`platform/macos/browser`),
    /// for `App::on_browser_event`. Never logged: it carries URLs and titles.
    Browser {
        tid: crate::state::ids::TerminalId,
        generation: u64,
        event: crate::browser::event::BrowserEvent,
    },
}

/// Apply queued items one at a time. `acquire` borrows the host (or
/// returns `None` while it is busy, leaving the queue intact for the
/// outer frame); the queue itself is borrowed only for each `pop_front`,
/// so `apply` may push new items, which this same call then drains.
pub(crate) fn drain_pending<T, G>(
    queue: &RefCell<VecDeque<T>>,
    mut acquire: impl FnMut() -> Option<G>,
    mut apply: impl FnMut(&mut G, T),
) {
    loop {
        let Some(mut guard) = acquire() else {
            return;
        };
        let Some(item) = queue.borrow_mut().pop_front() else {
            return;
        };
        apply(&mut guard, item);
    }
}
