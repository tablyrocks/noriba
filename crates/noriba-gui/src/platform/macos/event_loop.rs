//! NSApplication / NSWindow / `TerminalView` event loop hosting the shared
//! multi-terminal `App` (v0.5.0-mac.3, spec §2.5 / §4.5 / §4.6 / §4.7).
//!
//! Implementation contract (mac.0 spikes 01/02):
//! - Use `NSView` + `CAMetalLayer`, not `MTKView`.
//! - Call `setLayer:` BEFORE `setWantsLayer:YES` (layer-hosting view);
//!   overriding `+layerClass` does not work in objc2 0.6.4 (fix f5a11d2).
//! - `define_class!` ivars live in a separate struct (`#[ivars = X]`),
//!   accessed via `self.ivars()`.
//!
//! Host borrow discipline (spec §2.5):
//! 1. `TerminalViewIvars::host` is borrowed for exactly one `App` /
//!    `InputRouter` call and released before any AppKit call that can
//!    re-enter the view.
//! 2. Every host-mutating event goes through [`PendingInput`]: it is
//!    queued, then drained while the host is free. An event that arrives
//!    while the host is borrowed (AppKit re-entrancy) stays queued and is
//!    drained by the outer frame once it releases — it is never dropped.
//! 3. `App`-side effects on AppKit (`Window::invalidate` / `post_quit`)
//!    are asynchronous, so they never re-enter the view mid-borrow. The
//!    exception is `Window::cancel_ime_composition` (`discardMarkedText`),
//!    whose re-entrant `NSTextInputClient` callbacks queue per rule 2.
//! 4. The `NSTextInputClient` queries (`hasMarkedText` / `markedRange` /
//!    `selectedRange` / `firstRectForCharacterRange:`) must answer
//!    synchronously and never borrow the host: they read the
//!    [`ImeSnapshot`] cell, refreshed after every host-borrowing call.
//!
//! Keyboard (spec §4.2): `keyDown:` routes `(VK, MOD_*)` through
//! `InputRouter::route_key` with a direct borrow (it needs the
//! [`KeyRouted`] answer), and only a key the router did not consume
//! reaches `-interpretKeyEvents:` — with no borrow held, since AppKit
//! re-enters `insertText:` / `setMarkedText:` from inside it. Command
//! chords arrive first through `performKeyEquivalent:`, which asks the
//! router and hands anything it does not consume to AppKit (menus); a
//! Command chord that still reaches `keyDown:` is dropped (spec §1-3).
//!
//! Rendering has a single entry point, [`TerminalView::render_now`], driven
//! by the coalesced [`RedrawScheduler`] (D11); `drawRect:` is only a
//! fallback, since a layer-hosting view never gets it from
//! `setNeedsDisplay`.

use std::cell::{Cell, RefCell, RefMut};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSApplicationTerminateReply, NSAutoresizingMaskOptions, NSBackingStoreType, NSCursor,
    NSDragOperation, NSDraggingDestination, NSDraggingInfo, NSEvent, NSEventModifierFlags,
    NSEventType, NSMarkedClauseSegmentAttributeName, NSTextInputClient, NSTrackingArea,
    NSTrackingAreaOptions, NSUnderlineStyleAttributeName, NSView, NSWindow,
    NSWindowCollectionBehavior, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound,
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSUInteger,
    ns_string,
};
use objc2_quartz_core::CAMetalLayer;

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_config::workspace::WorkspaceState;
use noriba_render::RenderBackend;
use noriba_render::metal::MetalBackend;

use crate::app::{App, CursorShape, InputHost, InputRouter, KeyRouted, MenuCommand, Persistence};
use crate::cli::Cli;
use crate::composition::{MarkedDecoration, marked_decoration};
use crate::crash::PreviousCrash;
use crate::shortcut::ShortcutScheme;
use crate::state::shell_choice::ShellChoice;
use crate::widget_id::WidgetId;

use super::dnd::{
    drag_operation, dragging_point_px, file_paths_from_pasteboard, register_drag_types,
};
use super::geometry::{
    backing_scale_factor, launch_restore_plan, ns_rect, physical_size, view_point_to_px,
};
use super::ime::{marked_attrs_and_cursor, marked_segments, ns_object_to_string};
use super::input::{
    MOD_ALT, MOD_CMD, MOD_CTRL, MouseButton, ctrl_control_char, meta_exempt_key,
    ns_modifiers_to_mods, option_meta_applies, pressed_buttons_to_mask, single_scalar,
    translate_key_down, wheel_delta_to_raw,
};
use super::redraw::RedrawScheduler;
use super::timer::{arm_sync_watchdog, cancel_sync_watchdog, start_tick_threads};
use super::window::{
    QUIT_CONFIRMED, TerminateReply, Window, close_request_brings_app_forward, terminate_reply,
};

/// Initial content size (DIP) of the main window.
const INITIAL_CONTENT_SIZE: (f64, f64) = (1024.0, 640.0);

/// Double-click drift tolerance in DIP. AppKit exposes no system metric
/// for it; 4 DIP matches the Windows default (`SM_CXDOUBLECLK` = 4 px at
/// 96 DPI).
const DOUBLE_CLICK_SLOP_DIP: f64 = 4.0;

/// Fallback when `NSEvent.doubleClickInterval` reports a non-positive or
/// non-finite value (Windows' default `GetDoubleClickTime`).
const FALLBACK_DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);

/// Win32 `VK_CONTROL`: reported on a Control release (Windows parity; the
/// Mac scheme commits a project cycle on Command release instead).
const VK_CONTROL: u32 = 0x11;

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
    /// `windowShouldClose:` — the ✕ button.
    CloseRequest,
    /// `windowDidMove:` / `windowDidResize:` / full-screen exit:
    /// re-snapshot the `[window]` geometry (spec §3-2).
    GeometryChanged,
    AnimTick,
    BlinkTick,
    /// `mouseDown:` (left button only; right / middle stay unwired,
    /// Windows parity). Coordinates are physical px, top-left origin.
    MouseDown {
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
    /// `mouseUp:` (left button).
    MouseUp {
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
    /// `performDragOperation:` — Finder dropped `paths` at `(x, y)`
    /// (physical px, top-left origin). Applied through
    /// `App::on_drop_files`, which re-runs the drop gate.
    DropFiles {
        paths: Vec<PathBuf>,
        x: i32,
        y: i32,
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

/// AppKit implementation of the OS services `InputRouter` needs.
pub struct MacInputHost {
    redraw: RedrawScheduler,
    /// Current backing scale factor, for the DIP → physical slop.
    scale: f64,
}

impl MacInputHost {
    pub fn new(redraw: RedrawScheduler, scale: f64) -> Self {
        Self { redraw, scale }
    }
}

impl InputHost for MacInputHost {
    fn set_cursor(&mut self, shape: CursorShape) {
        let cursor = match shape {
            CursorShape::Arrow => NSCursor::arrowCursor(),
            // The replacement (`columnResizeCursorInDirections:`) is
            // macOS 15+ only; this one works on every supported release.
            #[allow(deprecated)]
            CursorShape::ResizeLeftRight => NSCursor::resizeLeftRightCursor(),
        };
        cursor.set();
    }

    fn double_click_interval(&self) -> Duration {
        let secs = NSEvent::doubleClickInterval();
        if secs.is_finite() && secs > 0.0 {
            Duration::from_secs_f64(secs)
        } else {
            FALLBACK_DOUBLE_CLICK_INTERVAL
        }
    }

    fn double_click_slop(&self) -> (i32, i32) {
        let px = ((DOUBLE_CLICK_SLOP_DIP * self.scale).round() as i32).max(1);
        (px, px)
    }

    fn live_modifiers(&self) -> u32 {
        ns_modifiers_to_mods(NSEvent::modifierFlags_class())
    }

    fn arm_sync_watchdog(&mut self) {
        arm_sync_watchdog(&self.redraw);
    }

    fn cancel_sync_watchdog(&mut self) {
        cancel_sync_watchdog();
    }
}

/// The shared `App` plus the router and platform services that drive it —
/// the macOS counterpart of the Windows bin's `Runner`.
pub struct MacHost {
    pub app: App,
    pub router: InputRouter,
    pub host: MacInputHost,
    /// Sub-unit remainder of precise scroll deltas (`wheel_delta_to_raw`).
    pub(crate) wheel_carry: f64,
}

impl MacHost {
    pub fn new(app: App, host: MacInputHost) -> Self {
        Self {
            app,
            router: InputRouter::new(),
            host,
            wheel_carry: 0.0,
        }
    }

    /// Render one frame; a `SyncPending` skip arms the sync watchdog.
    pub fn render(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }

    /// Apply one event. Resize / backing changes do not request a redraw:
    /// their callers render synchronously right after (live resize must
    /// not lag a main-queue turn), and a re-entrant caller whose render
    /// finds the host busy requests one itself.
    pub fn apply(&mut self, input: PendingInput) {
        match input {
            PendingInput::Resize => self.resize_to_view(),
            PendingInput::BackingChanged(scale) => {
                self.host.scale = scale;
                self.app.rescale(scale as f32);
                self.resize_to_view();
            }
            PendingInput::Focus(focused) => self.app.set_window_focus(focused),
            PendingInput::Minimized(minimized) => self.app.set_window_minimized(minimized),
            PendingInput::CloseRequest => {
                self.app.on_close_request();
                self.app.window().invalidate();
            }
            PendingInput::GeometryChanged => self.app.mark_settings_dirty(),
            PendingInput::AnimTick => self.router.on_anim_tick(&mut self.app),
            PendingInput::BlinkTick => self.router.on_blink_tick(&mut self.app),
            PendingInput::MouseDown { x, y, mods } => self.router.on_mouse_down(
                &mut self.app,
                &mut self.host,
                MouseButton::Left,
                x,
                y,
                mods,
            ),
            PendingInput::MouseMove {
                x,
                y,
                buttons,
                mods,
            } => self
                .router
                .on_mouse_move(&mut self.app, &mut self.host, x, y, buttons, mods),
            PendingInput::MouseUp { x, y } => {
                self.router
                    .on_mouse_up(&mut self.app, &mut self.host, MouseButton::Left, x, y)
            }
            PendingInput::MouseLeave => self.router.on_mouse_leave(&mut self.app),
            PendingInput::Wheel {
                delta_y,
                precise,
                x,
                y,
                mods,
            } => {
                let raw = wheel_delta_to_raw(
                    delta_y,
                    precise,
                    self.app.cell_size_dip().1,
                    self.app.scroll_lines(),
                    &mut self.wheel_carry,
                );
                if raw != 0 {
                    self.router.on_wheel(&mut self.app, raw, x, y, mods);
                }
            }
            PendingInput::Key(input) => {
                let _ = self.key_down(input);
            }
            PendingInput::KeyUp(vk) => self.router.on_key_up(&mut self.app, vk),
            PendingInput::ImeSetMarked { text, selected } => self.set_marked_text(text, selected),
            PendingInput::ImeSetMarkedDecorated {
                text,
                selected,
                decoration,
            } => self.set_marked_text_decorated(text, selected, decoration),
            PendingInput::ImeInsert(text) => self.insert_text(text),
            PendingInput::ImeUnmark => self.commit_marked_text(),
            PendingInput::Menu(cmd) => self.app.dispatch_menu(cmd),
            PendingInput::DropFiles { paths, x, y } => self.app.on_drop_files(paths, x, y),
        }
    }

    /// Route one keydown (spec §4.2 step 3, mac.4 §1-3 / §1-4).
    ///
    /// - Command chords (from `performKeyEquivalent:`) are the router's
    ///   alone: no control-character or swallow fallback, so an unbound
    ///   ⌃⌘F / ⌘H / ⌘Q stays `NotConsumed` and reaches AppKit.
    /// - Option+←/→ (without Control) are word motion, whatever the
    ///   Option-as-Meta setting.
    /// - Any other Option key is Meta only when `option_meta_applies`
    ///   and no modal is open; otherwise its `MOD_ALT` is stripped so the key behaves exactly as
    ///   in mac.3 (AppKit composes the character).
    /// - A `Ctrl+<char>` the router leaves unconsumed (modal `Ignore`
    ///   included) becomes its control character through `on_scalar`
    ///   (ESC-prefixed through `on_meta_scalar` under Meta), standing in
    ///   for the WM_CHAR Windows would deliver; an unconsumed Meta key
    ///   sends `ESC` + its unmodified character; any other unconsumed
    ///   Control / Meta key is swallowed, as Windows produces no WM_CHAR
    ///   for it (AppKit would insert the bare "1" / "-"). `NotConsumed`
    ///   tells `keyDown:` to fall through to `interpretKeyEvents:`.
    ///
    /// The Meta decision lives here rather than in the router because it
    /// is modifier translation, not shortcut logic (Q10): which physical
    /// Option key is down is only visible in the device-dependent
    /// `NX_DEVICE{L,R}ALTKEYMASK` bits of this platform's event, and the
    /// outcome is just whether `MOD_ALT` reaches the router. The `ESC`
    /// prefix itself is still produced by the router's shared encoder.
    pub fn key_down(&mut self, input: KeyDownInput) -> KeyRouted {
        const VK_LEFT: u32 = 0x25;
        const VK_RIGHT: u32 = 0x27;
        if input.mods & MOD_CMD != 0 {
            return self.route_translated_key(input);
        }
        let mut mods = input.mods;
        if mods & MOD_ALT != 0 {
            if mods & MOD_CTRL == 0
                && let Some(vk @ (VK_LEFT | VK_RIGHT)) = input.vk
            {
                return self
                    .router
                    .route_word_motion(&mut self.app, &mut self.host, vk, mods);
            }
            // A modal's text field takes composed characters (e.g. the
            // Option+E dead key) from `interpretKeyEvents:`, so Option is
            // never Meta while a modal is open.
            let meta = !input.meta_exempt
                && self.app.modal_stack().is_empty()
                && option_meta_applies(input.modifier_flags, self.app.option_as_meta());
            if !meta {
                mods &= !MOD_ALT;
            }
        }
        let meta = mods & MOD_ALT != 0;
        let routed = self.route_translated_key(KeyDownInput { mods, ..input });
        if routed == KeyRouted::Consumed {
            return routed;
        }
        let fallback = input
            .ctrl_char
            .or(if meta { input.base_char } else { None });
        if let Some(ch) = fallback {
            if meta {
                self.router.on_meta_scalar(&mut self.app, ch);
            } else {
                self.router.on_scalar(&mut self.app, ch);
            }
            return KeyRouted::Consumed;
        }
        if mods & MOD_CTRL != 0 || meta {
            return KeyRouted::Consumed;
        }
        KeyRouted::NotConsumed
    }

    /// `InputRouter::route_key` for a translated key, with no fallback;
    /// `NotConsumed` when no VK is derivable.
    fn route_translated_key(&mut self, input: KeyDownInput) -> KeyRouted {
        match input.vk {
            Some(vk) => self
                .router
                .route_key(&mut self.app, &mut self.host, vk, input.mods, false),
            None => KeyRouted::NotConsumed,
        }
    }

    /// What the `NSTextInputClient` queries should answer right now.
    pub fn ime_snapshot(&self) -> ImeSnapshot {
        ImeSnapshot {
            marked_len_utf16: self.app.ime_marked_utf16_len(),
            caret_rect_px: self.app.ime_caret_rect_px(),
        }
    }

    /// `setMarkedText:` with a plain string: `set_marked_text_decorated`
    /// with no decoration (no thick runs, no clause table), so the target
    /// comes from `selectedRange` alone.
    fn set_marked_text(&mut self, text: String, selected: (usize, usize)) {
        self.set_marked_text_decorated(text, selected, MarkedDecoration::default());
    }

    /// `set_marked_text` with the attributed-string decoration: thick
    /// runs override the `selectedRange` target estimate and the clause
    /// table feeds the clause gaps (spec §5-3). The caret always comes
    /// from `selectedRange`. The first update calls `begin_composition`;
    /// an empty string is AppKit's "remove the marked text" and ends the
    /// composition.
    fn set_marked_text_decorated(
        &mut self,
        text: String,
        (location, length): (usize, usize),
        decoration: MarkedDecoration,
    ) {
        if text.is_empty() {
            self.cancel_marked_text();
            return;
        }
        if self.app.ime_marked_utf16_len().is_none() {
            self.app.begin_composition();
        }
        let (estimated, cursor) =
            marked_attrs_and_cursor(text.encode_utf16().count(), location, length);
        let attrs = decoration.attrs.unwrap_or(estimated);
        self.app
            .on_widget_ime_composition_with_clauses(text, attrs, decoration.clauses, cursor);
        self.app.window().invalidate();
    }

    /// `insertText:` → a commit while composing, otherwise typed text
    /// scalar by scalar (the Windows `WM_CHAR` path, spec §4.3).
    fn insert_text(&mut self, text: String) {
        if self.app.ime_marked_utf16_len().is_some() {
            self.app.on_widget_ime_result(text);
            self.app.window().invalidate();
            return;
        }
        for ch in text.chars() {
            self.router.on_scalar(&mut self.app, ch);
        }
    }

    /// An emptied preedit (`setMarkedText:""`) → `on_widget_ime_end`
    /// (a cancel). Skipped when nothing is composing: in a modal whose
    /// focus is not a `TextField`, `on_widget_ime_end` calls
    /// `discardMarkedText`, which may re-enter `unmarkText` /
    /// `setMarkedText:` — without this check they would chase each other
    /// through the pending queue forever.
    fn cancel_marked_text(&mut self) {
        if self.app.ime_marked_utf16_len().is_none() && self.app.composition().is_none() {
            return;
        }
        self.app.on_widget_ime_end();
        self.app.window().invalidate();
    }

    /// `unmarkText` → commit the current preedit via
    /// `on_widget_ime_result` (Apple: "accept the marked text as if it had
    /// been inserted normally"), e.g. on an input-source switch that never
    /// sends `insertText:`. A no-op when nothing is composing, which also
    /// breaks the `discardMarkedText` re-entry loop: the only commit arm
    /// that calls `discardMarkedText` (a modal focused off its
    /// `TextField`) never has a preedit to commit, since
    /// `begin_composition` refuses to start one under a modal.
    fn commit_marked_text(&mut self) {
        let Some(text) = self.marked_text() else {
            return;
        };
        self.app.on_widget_ime_result(text);
        self.app.window().invalidate();
    }

    /// The preedit of whichever widget the IME is composing into
    /// (mirrors `App::ime_marked_utf16_len`'s routing).
    fn marked_text(&self) -> Option<String> {
        if self.app.focused_widget() == WidgetId::ModalTextField {
            let tf = self.app.modal_stack().last()?.text_field()?;
            return tf.ime.as_ref().map(|ime| ime.text.clone());
        }
        self.app.composition().map(|c| c.text.clone())
    }

    fn resize_to_view(&mut self) {
        let (w, h) = self.app.window().client_size();
        self.app.resize(w, h);
    }
}

/// Everything `main_macos` hands to [`run_app`] (spec §4.7): the loaded
/// config plus `app::boot`'s startup plan (v0.5.0-mac.4 D2).
pub struct BootArgs {
    pub config: Config,
    pub workspace: Option<WorkspaceState>,
    pub cli_shell: Option<ShellChoice>,
    pub settings: SettingsState,
    pub cli: Cli,
    pub previous_crashes: Vec<PreviousCrash>,
    pub persistence: Persistence,
}

/// Instance variables for `TerminalView`.
pub struct TerminalViewIvars {
    /// `None` until [`TerminalView::boot`] has built the `App`.
    pub(crate) host: RefCell<Option<MacHost>>,
    pub(crate) pending: RefCell<VecDeque<PendingInput>>,
    /// Strong owner of the view's redraw scheduler. Lives on the main
    /// thread with the view; other threads only get its requester.
    redraw: RedrawScheduler,
    /// The hover tracking area installed by `install_tracking_area`.
    tracking_area: RefCell<Option<Retained<NSTrackingArea>>>,
    /// Answers for the `NSTextInputClient` queries (borrow rule 4).
    ime: Cell<ImeSnapshot>,
    /// Whether Control was down at the last `flagsChanged:`, to detect
    /// its release.
    ctrl_down: Cell<bool>,
    /// A clone of the `Window` handed to `App` (set by `boot`), so the
    /// window-delegate callbacks can feed its geometry tracker without
    /// borrowing the host.
    services: RefCell<Option<Window>>,
    /// Whether Command was down at the last `flagsChanged:`, to detect its
    /// release (commits a Cmd+↑/↓ project cycle, spec §1-2).
    cmd_down: Cell<bool>,
}

define_class!(
    // SAFETY:
    // - NSView has no subclassing requirements beyond what's overridden here.
    // - `TerminalView` does not implement `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TerminalViewIvars]
    pub struct TerminalView;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for TerminalView {}

    impl TerminalView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            // AppKit call first, with no host borrow held (borrow rule 1).
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self.as_super()));
            }
            let (x, y) = self.event_px(event);
            let mods = ns_modifiers_to_mods(event.modifierFlags());
            self.dispatch(PendingInput::MouseDown { x, y, mods });
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.dispatch_mouse_move(event);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.dispatch_mouse_move(event);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let (x, y) = self.event_px(event);
            self.dispatch(PendingInput::MouseUp { x, y });
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.dispatch(PendingInput::MouseLeave);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let (x, y) = self.event_px(event);
            let precise = event.hasPreciseScrollingDeltas();
            let delta_y = if precise {
                event.scrollingDeltaY()
            } else {
                event.deltaY()
            };
            let mods = ns_modifiers_to_mods(event.modifierFlags());
            self.dispatch(PendingInput::Wheel {
                delta_y,
                precise,
                x,
                y,
                mods,
            });
        }

        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            self.install_tracking_area();
            // SAFETY: Forwarding to the NSView hook.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.render_now();
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, new_size: NSSize) {
            // SAFETY: Forwarding to NSView's designated method to preserve AppKit layout.
            let _: () = unsafe { msg_send![super(self), setFrameSize: new_size] };
            self.dispatch(PendingInput::Resize);
            self.render_now();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Forwarding to the NSView hook.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            let scale = backing_scale_factor(self);
            self.metal_layer().setContentsScale(scale);
            self.dispatch(PendingInput::BackingChanged(scale));
            self.render_now();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let flags = event.modifierFlags();
            // Step 0: a Command chord only gets here when neither the router
            // (`performKeyEquivalent:`) nor a menu item took it; it never
            // reaches the PTY or `interpretKeyEvents:` (spec §1-3).
            if flags.contains(NSEventModifierFlags::Command) {
                return;
            }
            // Step 2: while the IME has marked text every key is its.
            if self.ivars().ime.get().marked_len_utf16.is_none() {
                let chars = event.charactersIgnoringModifiers().map(|s| s.to_string());
                // Steps 1 + 3.
                if let Some(input) = key_down_input(event.keyCode(), chars.as_deref(), flags)
                    && self.route_key_down(input) == KeyRouted::Consumed
                {
                    return;
                }
            }
            // Step 4, with no borrow held: AppKit re-enters `insertText:` /
            // `setMarkedText:` / `doCommandBySelector:` from in here
            // (mac.0 spike-05: without this forward no NSTextInputClient
            // callback fires).
            self.interpretKeyEvents(&NSArray::from_slice(&[event]));
        }

        /// Command chords, before the menu bar sees them (spec §1-3, Q10
        /// option 1: the router is the only decision point). Consumed →
        /// `YES`, so a menu item with the same key equivalent does not fire;
        /// otherwise `super` (the view hierarchy, then AppKit tries the main
        /// menu: ⌘H / ⌘M / ⌘Q …).
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let flags = event.modifierFlags();
            // No early `return`: `define_class!` converts only the tail
            // expression to the selector's `Bool`.
            let consumed = event.r#type() == NSEventType::KeyDown
                && flags.contains(NSEventModifierFlags::Command)
                && {
                    let chars = event.charactersIgnoringModifiers().map(|s| s.to_string());
                    key_down_input(event.keyCode(), chars.as_deref(), flags)
                        .is_some_and(|input| self.route_key_equivalent(input) == KeyRouted::Consumed)
                };
            if consumed {
                true
            } else {
                // SAFETY: forwarding to NSView's performKeyEquivalent: keeps
                // AppKit's key-equivalent search (subviews, then the menu bar).
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            let flags = event.modifierFlags();
            let ctrl = flags.contains(NSEventModifierFlags::Control);
            if self.ivars().ctrl_down.replace(ctrl) && !ctrl {
                // Kept for parity with Windows' WM_KEYUP(VK_CONTROL); the Mac
                // scheme does not commit on it.
                self.dispatch(PendingInput::KeyUp(VK_CONTROL));
            }
            let cmd = flags.contains(NSEventModifierFlags::Command);
            if self.ivars().cmd_down.replace(cmd) && !cmd {
                // Releasing Command commits a Cmd+↑/↓ project cycle.
                self.dispatch(PendingInput::KeyUp(ShortcutScheme::Mac.primary_release_vk()));
            }
            // SAFETY: Forwarding to NSResponder's flagsChanged: keeps the
            // event on the responder chain.
            let _: () = unsafe { msg_send![super(self), flagsChanged: event] };
        }
    }

    // SAFETY: every method below matches the NSTextInputClient selector's
    // signature. The mutating callbacks only queue `PendingInput`s; the
    // queries read `ImeSnapshot` and never borrow the host (spec §2.5
    // rules 2 and 4). Pointer arguments (`actualRange`) are never written.
    unsafe impl NSTextInputClient for TerminalView {
        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.ivars().ime.get().marked_len_utf16.is_some()
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            match self.ivars().ime.get().marked_len_utf16 {
                Some(len) => NSRange::new(0, len),
                None => NSRange::new(NSNotFound as NSUInteger, 0),
            }
        }

        /// The terminal exposes no document selection to the IME (the
        /// value mac.2 validated on real hardware; winit does the same).
        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            NSRange::new(NSNotFound as NSUInteger, 0)
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(
            &self,
            string: &AnyObject,
            selected_range: NSRange,
            _replacement_range: NSRange,
        ) {
            let text = ns_object_to_string(string);
            let selected = (selected_range.location, selected_range.length);
            // Attributes are read here, inside the callback, because the
            // AppKit object does not outlive it; no host borrow is held.
            let decoration = string
                .downcast_ref::<NSAttributedString>()
                .map(|attributed| {
                    marked_decoration(text.encode_utf16().count(), &marked_segments(attributed))
                });
            match decoration {
                Some(decoration) => self.dispatch(PendingInput::ImeSetMarkedDecorated {
                    text,
                    selected,
                    decoration,
                }),
                None => self.dispatch(PendingInput::ImeSetMarked { text, selected }),
            }
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.dispatch(PendingInput::ImeUnmark);
        }

        /// Ask the input method for clause segments and underline styles
        /// (spec §5-3); without these AppKit may send a plain string.
        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            // SAFETY: AppKit's exported attribute-name statics, valid for
            // the life of the process.
            let keys = unsafe { [NSMarkedClauseSegmentAttributeName, NSUnderlineStyleAttributeName] };
            NSArray::from_slice(&keys)
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring_for_proposed_range(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> Option<Retained<NSAttributedString>> {
            None
        }

        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, _replacement_range: NSRange) {
            self.dispatch(PendingInput::ImeInsert(ns_object_to_string(string)));
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> NSUInteger {
            // Per Apple's `NSTextInputClient` contract, a client that
            // cannot determine a character index returns `NSNotFound`,
            // not 0 (which would claim the first character).
            NSNotFound as NSUInteger
        }

        /// The candidate-window anchor: `ImeSnapshot::caret_rect_px`
        /// (physical px, top-left origin) → view DIP → window → screen.
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> NSRect {
            let (x, y, w, h) = self.ivars().ime.get().caret_rect_px;
            let scale = backing_scale_factor(self);
            let view_rect = NSRect::new(
                NSPoint::new(f64::from(x) / scale, f64::from(y) / scale),
                NSSize::new(f64::from(w) / scale, f64::from(h) / scale),
            );
            let window_rect = self.convertRect_toView(view_rect, None);
            match self.window() {
                Some(window) => window.convertRectToScreen(window_rect),
                None => window_rect,
            }
        }

        /// Intentional no-op: special keys were already routed by
        /// `keyDown:`, and an unhandled selector must not `NSBeep`.
        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _command: Sel) {}
    }

    // SAFETY: every method below matches the NSWindowDelegate selector's
    // signature; the window holds its delegate weakly and the view outlives
    // it as the window's content view.
    unsafe impl NSWindowDelegate for TerminalView {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> bool {
            // The ExitApp confirmation (or `Window::post_quit` when no
            // terminal is live) decides; AppKit must never close the
            // window itself (spec §4.6).
            self.dispatch(PendingInput::CloseRequest);
            false
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Focus(true));
        }

        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Focus(false));
        }

        #[unsafe(method(windowDidMiniaturize:))]
        fn window_did_miniaturize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Minimized(true));
        }

        #[unsafe(method(windowDidDeminiaturize:))]
        fn window_did_deminiaturize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::Minimized(false));
        }

        #[unsafe(method(windowDidMove:))]
        fn window_did_move(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::GeometryChanged);
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            self.dispatch(PendingInput::GeometryChanged);
        }

        #[unsafe(method(windowShouldZoom:toFrame:))]
        fn window_should_zoom(&self, _window: &NSWindow, _new_frame: NSRect) -> bool {
            // Title-bar double-click, Window ▸ Zoom and the launch-time
            // `zoom:` all pass through here before the frame changes.
            if let Some(services) = self.window_services() {
                services.note_will_zoom();
            }
            true
        }

        #[unsafe(method(windowWillEnterFullScreen:))]
        fn window_will_enter_full_screen(&self, _notification: &NSNotification) {
            if let Some(services) = self.window_services() {
                services.note_will_enter_full_screen();
            }
        }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn window_did_exit_full_screen(&self, _notification: &NSNotification) {
            if let Some(services) = self.window_services() {
                services.note_did_exit_full_screen();
            }
            self.dispatch(PendingInput::GeometryChanged);
        }

        #[unsafe(method(windowDidFailToEnterFullScreen:))]
        fn window_did_fail_to_enter_full_screen(&self, _window: &NSWindow) {
            if let Some(services) = self.window_services() {
                services.note_did_exit_full_screen();
            }
        }
    }

    // SAFETY: every method below matches the NSDraggingDestination
    // selector's signature. The two feedback queries borrow the host
    // immutably for one side-effect-free `App` call and release it before
    // returning (spec §2.5 rule 1); the drop itself is queued as a
    // `PendingInput` (rule 2) after the pasteboard read, which runs with no
    // borrow held.
    unsafe impl NSDraggingDestination for TerminalView {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.drag_operation_for(sender)
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.drag_operation_for(sender)
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            // No early `return`: `define_class!` maps the `bool` result to
            // `objc2::runtime::Bool` only for the body's tail expression.
            let (x, y) = dragging_point_px(self, sender);
            let paths = if self.drop_accepts(x, y) == Some(false) {
                Vec::new()
            } else {
                file_paths_from_pasteboard(&sender.draggingPasteboard())
            };
            let accepted = !paths.is_empty();
            if accepted {
                self.dispatch(PendingInput::DropFiles { paths, x, y });
            }
            accepted
        }
    }
);

impl TerminalView {
    /// Creates a `TerminalView` hosted by a `CAMetalLayer`. The `App` is
    /// built later by [`TerminalView::boot`], once the view is in its
    /// window (so the real backing scale factor is known).
    fn new(mtm: MainThreadMarker, frame: NSRect, redraw: RedrawScheduler) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TerminalViewIvars {
            host: RefCell::new(None),
            pending: RefCell::new(VecDeque::new()),
            redraw,
            tracking_area: RefCell::new(None),
            ime: Cell::new(ImeSnapshot::default()),
            ctrl_down: Cell::new(false),
            services: RefCell::new(None),
            cmd_down: Cell::new(false),
        });
        // SAFETY: `initWithFrame:` is NSView's designated initializer; `this`
        // is freshly allocated and `frame` is a valid, finite NSRect.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };

        // Pre-create the CAMetalLayer and install it via `-setLayer:` before
        // `-setWantsLayer:YES` per spike-02 f5a11d2 contract:
        // Apple's documented pattern is that when a layer is already attached,
        // `-setWantsLayer:YES` uses it as-is instead of asking `-makeBackingLayer`
        // (which consults `+layerClass`) to create a default one.
        let metal_layer = CAMetalLayer::new();
        this.setLayer(Some(&metal_layer));
        this.setWantsLayer(true);

        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        // Hover must work before AppKit's first `updateTrackingAreas`.
        this.install_tracking_area();
        // Finder file drops (spec §4-1). No host exists yet; nothing borrowed.
        register_drag_types(&this);
        this
    }

    /// Replace this view's hover tracking area (spec §4.1). With
    /// `InVisibleRect` AppKit keeps the rect in sync itself, so the rect
    /// passed here is ignored.
    fn install_tracking_area(&self) {
        // Each `borrow_mut()` below is short-lived and dropped before the
        // AppKit call that follows it — holding the `RefCell` borrow across
        // `removeTrackingArea:` / `addTrackingArea:` would violate the "never
        // hold a borrow across an AppKit call" rule (spec §2.5) since those
        // calls can re-enter this view (e.g. via a delegate callback).
        let old = self.ivars().tracking_area.borrow_mut().take();
        if let Some(old) = old {
            self.removeTrackingArea(&old);
        }
        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the owner is this view, which implements the
        // `mouseMoved:` / `mouseExited:` messages the options request;
        // the tracking area does not retain its owner, and the view
        // removes the area before replacing it. No user info is passed.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
        *self.ivars().tracking_area.borrow_mut() = Some(area);
    }

    /// The event's location in this view as physical px, top-left origin
    /// (the view is flipped, so no Y flip; spec §4.1).
    fn event_px(&self, event: &NSEvent) -> (i32, i32) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        view_point_to_px(p.x, p.y, backing_scale_factor(self))
    }

    fn dispatch_mouse_move(&self, event: &NSEvent) {
        let (x, y) = self.event_px(event);
        let buttons = pressed_buttons_to_mask(NSEvent::pressedMouseButtons());
        let mods = ns_modifiers_to_mods(event.modifierFlags());
        self.dispatch(PendingInput::MouseMove {
            x,
            y,
            buttons,
            mods,
        });
    }

    /// The `Window` services clone; the `RefCell` borrow ends before the
    /// caller makes any AppKit call.
    fn window_services(&self) -> Option<Window> {
        self.ivars().services.borrow().clone()
    }

    /// Downcasts `self.layer()` back to `CAMetalLayer`.
    fn metal_layer(&self) -> Retained<CAMetalLayer> {
        self.layer()
            .expect("setLayer(Some(&metal_layer)) must run before metal_layer() is called")
            .downcast::<CAMetalLayer>()
            .expect("TerminalView's installed layer must remain a CAMetalLayer")
    }

    /// Build the Metal backend, `Window` and `App`, install the host, then
    /// wire the render callback and tick timers (spec §4.7). Call after
    /// the view is its window's content view.
    fn boot(&self, mtm: MainThreadMarker, args: BootArgs) -> anyhow::Result<()> {
        let scale = backing_scale_factor(self);
        let layer = self.metal_layer();
        layer.setContentsScale(scale);
        let size = self.bounds().size;
        let (w_px, h_px) = physical_size(size.width, size.height, scale);

        let mut backend = MetalBackend::new(layer)
            .map_err(|e| anyhow::anyhow!("failed to create MetalBackend: {e:?}"))?;
        backend
            .resize(w_px, h_px)
            .map_err(|e| anyhow::anyhow!("failed to size MetalBackend: {e:?}"))?;

        let redraw = self.ivars().redraw.clone();
        let window = Window::new(mtm, self, redraw.clone());
        *self.ivars().services.borrow_mut() = Some(window.clone());
        let wake = window.make_wake_fn();
        let app = App::new_macos(
            backend,
            window,
            wake,
            &args.config,
            scale as f32,
            args.workspace,
            args.cli_shell,
            args.settings,
            args.cli,
            args.previous_crashes,
            args.persistence,
        )?;

        *self.ivars().host.borrow_mut() = Some(MacHost::new(app, MacInputHost::new(redraw, scale)));
        self.install_callbacks(mtm);
        // Apply anything AppKit delivered while the host did not exist yet
        // (the `setContentView:` resize, early focus).
        self.drain_pending_inputs();
        Ok(())
    }

    /// Point the redraw scheduler and the tick threads at this view. The
    /// closures hold a weak reference so the view's own scheduler does not
    /// keep it alive.
    fn install_callbacks(&self, mtm: MainThreadMarker) {
        let view = Weak::new(self);
        self.ivars().redraw.set_render_callback(
            mtm,
            Box::new(move || {
                if let Some(view) = view.load() {
                    view.render_now();
                }
            }),
        );
        let anim_view = Weak::new(self);
        let blink_view = Weak::new(self);
        start_tick_threads(
            mtm,
            Box::new(move || {
                if let Some(view) = anim_view.load() {
                    view.dispatch(PendingInput::AnimTick);
                }
            }),
            Box::new(move || {
                if let Some(view) = blink_view.load() {
                    view.dispatch(PendingInput::BlinkTick);
                }
            }),
        );
    }

    /// The single render entry (D11). If the host is already borrowed (a
    /// re-entrant `drawRect:` / `setFrameSize:`), the frame is retried on
    /// the next main-queue turn instead of being skipped for good.
    pub fn render_now(&self) {
        let ivars = self.ivars();
        match ivars.host.try_borrow_mut() {
            Ok(mut guard) => {
                if let Some(host) = guard.as_mut() {
                    host.render();
                }
            }
            Err(_) => {
                ivars.redraw.request();
                return;
            }
        }
        self.drain_pending_inputs();
    }

    /// Queue `input` and apply everything queued if the host is free.
    fn dispatch(&self, input: PendingInput) {
        self.ivars().pending.borrow_mut().push_back(input);
        self.drain_pending_inputs();
    }

    /// Queue a main-menu command (borrow rule 2); `menu::MenuTarget`'s
    /// `menuAction:` calls this.
    pub(crate) fn dispatch_menu_command(&self, cmd: MenuCommand) {
        self.dispatch(PendingInput::Menu(cmd));
    }

    /// `validateMenuItem:` answer, via a shared borrow. `false` before
    /// boot. If the host is busy (validation re-entered during an `App`
    /// call) answer `true`: `App::dispatch_menu` re-checks
    /// `menu_item_enabled` before acting, so a stale "enabled" can never
    /// run a disabled command.
    pub(crate) fn menu_item_enabled(&self, cmd: MenuCommand) -> bool {
        match self.ivars().host.try_borrow() {
            Ok(guard) => guard
                .as_ref()
                .is_some_and(|host| host.app.menu_item_enabled(cmd)),
            Err(_) => true,
        }
    }

    fn drain_pending_inputs(&self) {
        let ivars = self.ivars();
        drain_pending(
            &ivars.pending,
            || {
                let guard = ivars.host.try_borrow_mut().ok()?;
                RefMut::filter_map(guard, Option::as_mut).ok()
            },
            |host, input| host.apply(input),
        );
        self.refresh_ime_snapshot();
    }

    /// Route a keydown with a direct borrow, since `keyDown:` needs the
    /// `KeyRouted` answer. If the host is busy (or not booted yet) the key
    /// is queued and reported `Consumed`, so `interpretKeyEvents:` never
    /// runs for it: the queued key is still routed once `drain_pending`
    /// picks it up, but a plain letter typed at that moment would be lost,
    /// since only `interpretKeyEvents:` can turn it into an `insertText:`
    /// call. Practically unreachable: `keyDown:` only ever arrives from
    /// the top-level AppKit run loop, which never re-enters while `host`
    /// is borrowed for the duration of this call.
    fn route_key_down(&self, input: KeyDownInput) -> KeyRouted {
        let ivars = self.ivars();
        let routed = self.try_key_down(input).unwrap_or_else(|| {
            tracing::debug!(?input, "host busy on keyDown:; key queued");
            ivars
                .pending
                .borrow_mut()
                .push_back(PendingInput::Key(input));
            KeyRouted::Consumed
        });
        self.drain_pending_inputs();
        routed
    }

    /// Route a `performKeyEquivalent:` Command chord without queuing it.
    /// Unlike `route_key_down`, a busy (or not yet booted) host reports
    /// `NotConsumed`: queuing it would answer `YES` and keep ⌘H / ⌘M / ⌘Q
    /// from AppKit (spec §1-3). The cost is that a noriba ⌘ shortcut
    /// pressed at that moment is lost (`keyDown:` drops Command chords);
    /// as with `route_key_down`, the top-level run loop never delivers a
    /// key while the host is borrowed, so only a pre-boot key can hit it.
    fn route_key_equivalent(&self, input: KeyDownInput) -> KeyRouted {
        let routed = self.try_key_down(input);
        if routed.is_none() {
            tracing::debug!(?input, "host busy on performKeyEquivalent:; left to AppKit");
        }
        self.drain_pending_inputs();
        routed.unwrap_or(KeyRouted::NotConsumed)
    }

    /// `MacHost::key_down` with a direct borrow, released on return;
    /// `None` while the host is busy or not booted yet.
    fn try_key_down(&self, input: KeyDownInput) -> Option<KeyRouted> {
        let mut guard = self.ivars().host.try_borrow_mut().ok()?;
        guard.as_mut().map(|host| host.key_down(input))
    }

    /// Whether a modal is up, via a shared borrow released on return;
    /// `None` while the host is busy, `Some(false)` before boot.
    fn modal_open(&self) -> Option<bool> {
        let guard = self.ivars().host.try_borrow().ok()?;
        Some(
            guard
                .as_ref()
                .is_some_and(|host| !host.app.modal_stack().is_empty()),
        )
    }

    /// Re-read the `NSTextInputClient` answers from the `App` (borrow rule
    /// 4). Skipped while the host is borrowed; the outer frame refreshes
    /// once it releases.
    fn refresh_ime_snapshot(&self) {
        let ivars = self.ivars();
        if let Ok(guard) = ivars.host.try_borrow()
            && let Some(host) = guard.as_ref()
        {
            ivars.ime.set(host.ime_snapshot());
        }
    }

    /// The drop gate at `(x, y)` (physical px) for the drag callbacks that
    /// must answer synchronously. Borrows the host immutably for exactly one
    /// side-effect-free `App` call (borrow rule 1). `None` while the host is
    /// mutably borrowed (AppKit re-entrancy); `Some(false)` before boot.
    fn drop_accepts(&self, x: i32, y: i32) -> Option<bool> {
        let guard = self.ivars().host.try_borrow().ok()?;
        Some(
            guard
                .as_ref()
                .is_some_and(|host| host.app.drop_would_accept(x, y)),
        )
    }

    /// `draggingEntered:` / `draggingUpdated:` feedback: `Copy` over the
    /// main terminal body when a drop would be accepted, `None` (the
    /// forbidden cursor) elsewhere.
    fn drag_operation_for(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        let (x, y) = dragging_point_px(self, sender);
        drag_operation(self.drop_accepts(x, y))
    }
}

/// Instance variables for `AppDelegate`.
#[derive(Default)]
struct AppDelegateIvars {
    /// The view whose `App` answers termination requests; set by
    /// `run_app` once the view exists. Weak: the window owns the view.
    view: RefCell<Option<Weak<TerminalView>>>,
}

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `AppDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AppDelegateIvars]
    struct AppDelegate;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: the methods below match the NSApplicationDelegate
    // selectors' signatures.
    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            // Quitting goes through `App::on_close_request` → ExitApp →
            // `Window::post_quit` only (D8, spec §4.6).
            false
        }

        /// Every AppKit termination request (⌘Q / Quit menu, Dock Quit,
        /// logout) lands here (spec §2-3). Only a quit `App` already
        /// confirmed via `post_quit` passes; anything else is cancelled
        /// and re-asked through `App::on_close_request` — the ✕ path —
        /// which shows ExitApp, quits at once with nothing live, or does
        /// nothing while a modal is open.
        #[unsafe(method(applicationShouldTerminate:))]
        fn application_should_terminate(
            &self,
            _sender: &NSApplication,
        ) -> NSApplicationTerminateReply {
            let view = self.ivars().view.borrow().as_ref().and_then(Weak::load);
            match (terminate_reply(QUIT_CONFIRMED.load(Ordering::SeqCst)), view) {
                (TerminateReply::CancelAndRequestClose, Some(view)) => {
                    schedule_close_request(&view);
                    NSApplicationTerminateReply::TerminateCancel
                }
                // Confirmed by `post_quit`, or no view left whose `App`
                // could ask the user: nothing left to protect.
                _ => NSApplicationTerminateReply::TerminateNow,
            }
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AppDelegateIvars::default());
        // SAFETY: The signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }

    /// Point termination requests at `view`'s `App`.
    fn attach_view(&self, view: &TerminalView) {
        *self.ivars().view.borrow_mut() = Some(Weak::new(view));
    }
}

/// Run the ✕ path (`PendingInput::CloseRequest` → `App::on_close_request`)
/// on a later main-queue turn, after `terminate:` has returned, rather
/// than inside AppKit's termination callback (spec §2-3). If a modal is
/// then up, noriba is brought forward so it can be answered.
fn schedule_close_request(view: &TerminalView) {
    let weak = MainThreadBound::new(Weak::new(view), view.mtm());
    DispatchQueue::main().exec_async(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::error!("close-request block ran off the main thread");
            return;
        };
        if let Some(view) = weak.get(mtm).load() {
            view.dispatch(PendingInput::CloseRequest);
            // The host borrow is released here: the AppKit calls below
            // re-enter through `windowDidDeminiaturize:` / `windowDidBecomeKey:`.
            if close_request_brings_app_forward(
                view.modal_open(),
                QUIT_CONFIRMED.load(Ordering::SeqCst),
            ) {
                bring_app_forward(mtm, &view);
            }
        }
    });
}

/// Unhide and activate noriba, deminiaturize its window if needed and
/// order it front (final review I1).
fn bring_app_forward(mtm: MainThreadMarker, view: &TerminalView) {
    let app = NSApplication::sharedApplication(mtm);
    app.unhide(None);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    if let Some(window) = view.window() {
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        window.makeKeyAndOrderFront(None);
    }
}

/// Build the window and the `App`, then run the AppKit event loop. Only
/// returns on a boot failure: quitting terminates the process from
/// `Window::post_quit`.
pub fn run_app(args: BootArgs) -> anyhow::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("run_app must run on the main thread"))?;
    let panic_test = args.cli.panic_test;
    if args.cli.seh_test {
        tracing::warn!("--seh-test is Windows-only; ignored on macOS");
    }

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    // Kept alive until the process exits: NSMenuItem holds its target
    // weakly (spec §2-1).
    let menu_target = super::menu::install_main_menu(mtm, &app);

    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    // v0.5.0-mac.4 D2 (spec §3-3): decide the launch frame from the saved
    // `[window]` before the NSWindow exists.
    let saved_geometry = args.settings.window.clone();
    let restore = launch_restore_plan(mtm, saved_geometry.as_ref());
    if saved_geometry.is_some() && restore.frame.is_none() {
        tracing::info!(
            "saved window geometry is off-screen or invalid; falling back to the centered default"
        );
    }

    let frame = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(INITIAL_CONTENT_SIZE.0, INITIAL_CONTENT_SIZE.1),
    );
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;

    // SAFETY: `initWithContentRect_styleMask_backing_defer` requires a freshly
    // allocated NSWindow and a valid style mask, both of which hold here.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: disable auto-release-on-close since window lifetime is managed
    // without an NSWindowController.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(ns_string!("noriba"));
    // Apply the saved frame before the content view is installed, so the
    // view — and the Metal backend `boot` sizes from its bounds — starts
    // at the restored size. The delegate is not set yet, so this fires no
    // geometry callback.
    if let Some(saved) = restore.frame {
        window.setFrame_display(ns_rect(saved), false);
    }
    // The View ▸ Enter Full Screen item and the green button enter native
    // full screen.
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);

    let view = TerminalView::new(mtm, frame, RedrawScheduler::new());
    menu_target.attach_view(&view);
    delegate.attach_view(&view);
    window.setContentView(Some(view.as_super()));
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    view.boot(mtm, args)?;

    window.makeFirstResponder(Some(view.as_super()));
    if restore.frame.is_none() {
        window.center();
    }
    window.makeKeyAndOrderFront(None);
    // Maximized is re-applied once the window is on screen, since `zoom:`
    // computes the standard frame for the screen the window is on;
    // `windowShouldZoom:toFrame:` records the restored frame as the
    // pre-zoom (normal) frame first.
    if restore.zoom && !window.isZoomed() {
        window.zoom(None);
    }
    // `boot` already snapshotted the `[window]` geometry at the initial
    // (0, 0) origin (first resize / first terminal); re-snapshot the final
    // on-screen frame, since `-center` is not documented to post
    // `windowDidMove:` (final review I2).
    view.dispatch(PendingInput::GeometryChanged);

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);

    view.render_now();

    // Fires after boot so the crash writer sees the real `App` state hook,
    // mirroring the Windows ordering (v0.4.8 final review, I1).
    if panic_test {
        panic!("Manual QA panic test triggered by --panic-test flag");
    }

    app.run();
    Ok(())
}
