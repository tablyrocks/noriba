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
//! chords arrive first through the window's content view, the
//! [`ContainerView`] (v0.5.0), whose `performKeyEquivalent:` asks the
//! router once before any subview and hands anything it does not consume
//! to AppKit (subviews, then menus); `TerminalView`'s own
//! `performKeyEquivalent:` never asks. A Command chord that still reaches
//! `keyDown:` is dropped (spec §1-3). A modal sheet's `ModalView`
//! (v0.4.20) hands its keys, key equivalents, IME callbacks and mouse
//! events to the main view's same path; only its own `interpretKeyEvents:`
//! runs on it, and the container skips the router while a sheet is
//! attached.
//!
//! Rendering has a single entry point, [`TerminalView::render_now`], driven
//! by the coalesced [`RedrawScheduler`] (D11); `drawRect:` is only a
//! fallback, since a layer-hosting view never gets it from
//! `setNeedsDisplay`.
//!
//! Layout (v0.5.0-mac.5a Task 0, behaviour-neutral split): `pending`
//! (queued input + `keyDown:` translation), `input_host` (`InputHost`
//! services), `host` (`MacHost`), `view` (`TerminalView`), `container_view`
//! (`ContainerView`, v0.5.0), `app_delegate`
//! (termination), `run` (`run_app`). Public paths are re-exported here.
//!
//! [`KeyRouted`]: crate::app::KeyRouted
//! [`RedrawScheduler`]: super::redraw::RedrawScheduler

mod app_delegate;
mod boot;
mod container_view;
mod host;
mod input_host;
mod modal_view;
pub mod offscreen_window;
mod pending;
mod run;
mod view;
mod view_callbacks;

pub(crate) use app_delegate::bring_app_forward_for;
pub use boot::AppBoot;
pub use container_view::{ContainerView, ContainerViewIvars};
pub use host::MacHost;
pub use input_host::MacInputHost;
pub use modal_view::{ModalView, ModalViewIvars};
pub use offscreen_window::OffscreenWindow;
pub(crate) use pending::drain_pending;
pub use pending::{ImeSnapshot, KeyDownInput, PendingInput, key_down_input};
pub use run::{
    MainWindow, SEH_TEST_WARNING, ShowMode, WindowClass, WindowOpts, build_main_window, run_app,
    warn_unsupported_flags,
};
pub use view::{BootArgs, TerminalView, TerminalViewIvars};
