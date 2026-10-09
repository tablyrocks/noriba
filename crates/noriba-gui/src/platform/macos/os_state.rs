//! Every live OS read the macOS translation layer makes, in one place
//! (v0.4.18 spec §3.2 C3). Each read consults a thread-local override
//! first; a test sets them (`set_overrides_for_test`), the product never
//! does, so without an override every function is exactly the AppKit /
//! IOKit call it replaced. Thread-local: AppKit reads happen on the main
//! thread, and libtest worker threads never see each other's overrides.

use std::cell::RefCell;

use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSWindow, NSWindowOcclusionState};

use crate::state::window_state::PowerSource;

/// Values a test forces; `None` = read the OS.
#[derive(Debug, Clone, Copy, Default)]
pub struct Overrides {
    pub pressed_mouse_buttons: Option<usize>,
    pub modifier_flags: Option<NSEventModifierFlags>,
    pub double_click_interval: Option<f64>,
    pub occlusion_visible: Option<bool>,
    pub key_window: Option<bool>,
    /// v0.4.20: whether a window has a sheet attached.
    pub attached_sheet: Option<bool>,
    pub miniaturized: Option<bool>,
    pub power_source: Option<PowerSource>,
    pub low_power_mode: Option<bool>,
}

thread_local! {
    static OVERRIDES: RefCell<Option<Overrides>> = const { RefCell::new(None) };
}

fn get() -> Overrides {
    OVERRIDES.with(|o| o.borrow().unwrap_or_default())
}

#[doc(hidden)]
pub fn set_overrides_for_test(o: Overrides) {
    OVERRIDES.with(|cell| *cell.borrow_mut() = Some(o));
}

#[doc(hidden)]
pub fn update_overrides_for_test(f: impl FnOnce(&mut Overrides)) {
    OVERRIDES.with(|cell| {
        let mut o = cell.borrow().unwrap_or_default();
        f(&mut o);
        *cell.borrow_mut() = Some(o);
    });
}

#[doc(hidden)]
pub fn clear_overrides_for_test() {
    OVERRIDES.with(|cell| *cell.borrow_mut() = None);
}

#[doc(hidden)]
pub fn overrides_active() -> bool {
    OVERRIDES.with(|cell| cell.borrow().is_some())
}

pub fn pressed_mouse_buttons() -> usize {
    get()
        .pressed_mouse_buttons
        .unwrap_or_else(NSEvent::pressedMouseButtons)
}

pub fn modifier_flags() -> NSEventModifierFlags {
    get()
        .modifier_flags
        .unwrap_or_else(NSEvent::modifierFlags_class)
}

pub fn double_click_interval() -> f64 {
    get()
        .double_click_interval
        .unwrap_or_else(NSEvent::doubleClickInterval)
}

pub fn occlusion_visible(window: &NSWindow) -> bool {
    get().occlusion_visible.unwrap_or_else(|| {
        window
            .occlusionState()
            .contains(NSWindowOcclusionState::Visible)
    })
}

pub fn is_key_window(window: &NSWindow) -> bool {
    get().key_window.unwrap_or_else(|| window.isKeyWindow())
}

/// Whether `window` has a sheet attached (`attachedSheet` non-nil).
pub fn has_attached_sheet(window: &NSWindow) -> bool {
    get()
        .attached_sheet
        .unwrap_or_else(|| window.attachedSheet().is_some())
}

pub fn is_miniaturized(window: &NSWindow) -> bool {
    get()
        .miniaturized
        .unwrap_or_else(|| window.isMiniaturized())
}

pub fn power_source() -> PowerSource {
    get()
        .power_source
        .unwrap_or_else(super::power::query_power_source)
}

pub fn low_power_mode() -> bool {
    get()
        .low_power_mode
        .unwrap_or_else(super::power::query_low_power_mode)
}

/// v0.5.2: the main bundle's identifier; `None` outside a `.app` (`cargo
/// run`, test binaries, the `macos_events` harness), where
/// `UNUserNotificationCenter` must never be touched (spike M6). The one
/// read here with no override: every test process is unbundled, so the
/// real read already answers `None` there.
pub fn bundle_identifier() -> Option<String> {
    objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|s| s.to_string())
}
