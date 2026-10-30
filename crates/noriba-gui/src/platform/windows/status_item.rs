//! #144: the tray status item (notification area icon) and its popup on Windows (spec §5.1).
//! This file starts with the `Window` contract and the test-window recorder; the notify icon
//! of real windows (`Shell_NotifyIconW`, applied by `flush` outside the App borrow) follows.
//! The popup window of real windows lives in `status_popup.rs`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError, TryLockError};

use noriba_gallery::widgets::status_popup::POPUP_WIDTH_DIP;
use noriba_render::{Canvas, RecordingCanvas};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{
    NIF_GUID, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NIN_SELECT, NINF_KEY, NOTIFY_ICON_MESSAGE, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HICON, RegisterWindowMessageW, WM_CONTEXTMENU, WM_LBUTTONUP, WM_RBUTTONUP,
};
use windows::core::{GUID, w};

use super::Window;
use super::timer::WM_NORIBA_TRAY;
use super::{status_icon, status_popup};
use crate::status_item::{StatusItemInput, StatusItemView, TrayState};

/// The height cap of a test window's popup (the stand-in for 70% of the work area).
const TEST_POPUP_MAX_HEIGHT: f32 = 600.0;

/// What a `Window::create_test*` window records instead of a tray icon and a popup window.
mod recorder {
    use super::*;

    #[derive(Default)]
    pub(super) struct Slot {
        pub(super) view: Option<StatusItemView>,
        pub(super) pushes: usize,
        /// The content height of the open popup; `None` while closed.
        pub(super) popup_height: Option<f32>,
    }

    static SLOTS: Mutex<Option<HashMap<isize, Slot>>> = Mutex::new(None);

    pub(in crate::platform::windows) fn register(hwnd: HWND) {
        SLOTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(hwnd.0 as isize, Slot::default());
    }

    pub(super) fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Slot) -> R) -> Option<R> {
        let mut guard = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_mut()?.get_mut(&(hwnd.0 as isize)).map(f)
    }
}

pub(super) use recorder::register as register_test_window;

impl Window {
    /// Show `view` in the notification area; `None` removes the icon. The shell call is deferred
    /// off the App borrow.
    pub fn set_status_item(&self, view: Option<StatusItemView>) {
        let want = view.as_ref().map(|v| (v.state, v.tooltip.clone()));
        let recorded = recorder::with(self.hwnd(), move |s| {
            s.view = view;
            s.pushes += 1;
        });
        if recorded.is_none() {
            PENDING.with(|p| *p.borrow_mut() = Some((self.hwnd().0 as isize, want)));
        }
    }

    /// Push `view` again even when it did not change: the light / dark mode changed (#158). On
    /// Windows the icon itself is recomposed by `recolor`, which `wnd_proc` calls directly.
    pub fn refresh_status_item(&self, view: StatusItemView) {
        self.set_status_item(Some(view));
    }

    /// Open the popup, or resize it when open, for content `content_height_dip` tall; the height
    /// is capped by the work area.
    pub fn show_status_popup(&self, content_height_dip: f32) {
        let recorded = recorder::with(self.hwnd(), |s| s.popup_height = Some(content_height_dip));
        if recorded.is_none() {
            status_popup::request(self.hwnd(), Some(content_height_dip));
        }
    }

    pub fn hide_status_popup(&self) {
        if recorder::with(self.hwnd(), |s| s.popup_height = None).is_none() {
            status_popup::request(self.hwnd(), None);
        }
    }

    /// Draw one frame of the open popup: `f` gets its canvas and size in DIPs. `false` when
    /// there is no popup surface.
    pub fn draw_status_popup(&self, f: impl FnOnce(&mut dyn Canvas, (f32, f32))) -> bool {
        // A real popup window (on a test window only from `test_create_status_popup_hidden`).
        if status_popup::is_live(self.hwnd()) {
            return status_popup::draw(self.hwnd(), f);
        }
        // Read the height first: `f` must not run under the recorder lock.
        let Some(Some(height)) = recorder::with(self.hwnd(), |s| s.popup_height) else {
            return false;
        };
        let mut canvas = RecordingCanvas::new(1.0);
        f(
            &mut canvas,
            (POPUP_WIDTH_DIP, height.min(TEST_POPUP_MAX_HEIGHT)),
        );
        true
    }

    /// Test-only: the view last pushed to a test window.
    #[doc(hidden)]
    pub fn test_status_item(&self) -> Option<StatusItemView> {
        recorder::with(self.hwnd(), |s| s.view.clone()).flatten()
    }

    /// Test-only: how many times `set_status_item` was called on a test window.
    #[doc(hidden)]
    pub fn test_status_item_pushes(&self) -> usize {
        recorder::with(self.hwnd(), |s| s.pushes).unwrap_or(0)
    }

    /// Test-only: whether a test window's popup is open.
    #[doc(hidden)]
    pub fn test_status_popup_open(&self) -> bool {
        recorder::with(self.hwnd(), |s| s.popup_height.is_some()).unwrap_or(false)
    }
}

/// The fixed high half of every noriba tray GUID; the low half is the instance key.
const TRAY_GUID_NAMESPACE: u64 = 0x6e6f_7269_6261_4a51;
/// The `uID` of the icon (its identity when it was added without a GUID).
const TRAY_UID: u32 = 1;

/// The `guidItem` of the icon of the noriba at the exe path of `instance_key` (16 hex digits,
/// `instance_key_for_exe`): stable across launches of one path, so Windows keeps its pin (D18).
pub fn tray_guid(instance_key: &str) -> GUID {
    let low = u64::from_str_radix(instance_key, 16)
        .unwrap_or_else(|_| crate::platform::single_instance::fnv1a_64(instance_key.as_bytes()));
    GUID::from_u128((u128::from(TRAY_GUID_NAMESPACE) << 64) | u128::from(low))
}

/// The GUID of this process's exe path.
fn this_tray_guid() -> GUID {
    static GUID_OF_EXE: OnceLock<GUID> = OnceLock::new();
    *GUID_OF_EXE.get_or_init(|| {
        let key = std::env::current_exe()
            .map(|exe| crate::platform::instance_key_for_exe(&exe))
            .unwrap_or_else(|_| "unknown".to_string());
        tray_guid(&key)
    })
}

/// The registered `"TaskbarCreated"` message (Explorer restarted: add the icon again).
pub(super) fn taskbar_created_message() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

/// The App input of a `WM_NORIBA_TRAY` callback (the event is `LOWORD(lParam)`). Under
/// `NOTIFYICON_VERSION_4` a click, a keyboard selection or the context-menu key toggles the
/// popup; the mouse messages sent before them are ignored, so one click toggles once. When
/// `NIM_SETVERSION` failed (`legacy`) the shell sends only the old-style mouse messages, and a
/// left or right button release toggles it.
pub(super) fn input_for_callback(lparam: LPARAM, legacy: bool) -> Option<StatusItemInput> {
    let event = (lparam.0 & 0xFFFF) as u32;
    let toggles = if legacy {
        event == WM_LBUTTONUP || event == WM_RBUTTONUP
    } else {
        event == NIN_SELECT || event == NIN_SELECT | NINF_KEY || event == WM_CONTEXTMENU
    };
    toggles.then_some(StatusItemInput::IconClicked)
}

/// `wnd_proc`'s `WM_NORIBA_TRAY`: the App input of the callback, except the icon click that
/// follows the popup closing on its deactivation (that click meant "close").
pub(super) fn tray_input(lparam: LPARAM) -> Option<StatusItemInput> {
    input_for_callback(lparam, LEGACY_CALLBACKS.get())
        .filter(|&i| !status_popup::is_dismiss_echo(i))
}

/// The screen rect of the icon this process shows, to place the popup by.
pub(super) fn icon_rect() -> Option<RECT> {
    let record = (*TRAY.lock().unwrap_or_else(PoisonError::into_inner))?;
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: HWND(record.hwnd as _),
        uID: record.uid,
        guidItem: record.guid.unwrap_or_default(),
    };
    // SAFETY: `id` is a fully initialised `NOTIFYICONIDENTIFIER` with `cbSize` set.
    unsafe { Shell_NotifyIconGetRect(&id) }.ok()
}

/// How an added icon is identified; every later call uses the same form.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TrayRecord {
    hwnd: isize,
    uid: u32,
    /// `None` when the icon was added without `NIF_GUID` (another process held the GUID).
    guid: Option<GUID>,
}

/// The added icon, process-global so the panic hook can remove it.
static TRAY: Mutex<Option<TrayRecord>> = Mutex::new(None);

fn set_tray_record(record: Option<TrayRecord>) {
    *TRAY.lock().unwrap_or_else(PoisonError::into_inner) = record;
}

/// Every `Shell_NotifyIconW` call this process made (test windows must never make one).
static SHELL_CALLS: AtomicUsize = AtomicUsize::new(0);

/// Test-only: how many `Shell_NotifyIconW` calls this process made.
#[doc(hidden)]
pub fn test_status_item_shell_calls() -> usize {
    SHELL_CALLS.load(Ordering::Relaxed)
}

fn notify(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
    SHELL_CALLS.fetch_add(1, Ordering::Relaxed);
    // SAFETY: `data` is a fully initialised `NOTIFYICONDATAW` with `cbSize` set.
    unsafe { Shell_NotifyIconW(message, data) }.as_bool()
}

/// The identity part of the icon's `NOTIFYICONDATAW`.
fn data_of(record: &TrayRecord) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: HWND(record.hwnd as _),
        uID: record.uid,
        ..Default::default()
    };
    if let Some(guid) = record.guid {
        data.uFlags |= NIF_GUID;
        data.guidItem = guid;
    }
    data
}

fn set_icon_and_tip(data: &mut NOTIFYICONDATAW, icon: Option<HICON>, tooltip: &str) {
    if let Some(icon) = icon {
        data.uFlags |= NIF_ICON;
        data.hIcon = icon;
    }
    data.uFlags |= NIF_TIP | NIF_SHOWTIP;
    let max = data.szTip.len() - 1;
    for (dst, src) in data.szTip.iter_mut().zip(tooltip.encode_utf16().take(max)) {
        *dst = src;
    }
}

/// What the real window wants shown: `(hwnd, Some((state, tooltip)))`, or `None` to remove.
type Want = (isize, Option<(TrayState, String)>);

/// The icon this thread shows (the main window's).
#[derive(Default)]
struct Host {
    want: Option<Want>,
    record: Option<TrayRecord>,
    shown: Option<(TrayState, String)>,
    icon: Option<HICON>,
    /// `NIM_ADD` failed with and without the GUID; tried again only after `TaskbarCreated`.
    gave_up: bool,
}

thread_local! {
    /// The latest view a real window asked for inside a handler; applied by `flush`.
    static PENDING: RefCell<Option<Want>> = const { RefCell::new(None) };
    /// Explorer restarted (`TaskbarCreated`): the icon must be added again.
    static RECREATE: Cell<bool> = const { Cell::new(false) };
    /// The taskbar's light / dark mode changed: the icon must be redrawn (#158).
    static RECOLOR: Cell<bool> = const { Cell::new(false) };
    /// How many times `recolor` was asked for on this thread (test seam).
    static RECOLOR_REQUESTS: Cell<usize> = const { Cell::new(0) };
    static HOST: RefCell<Host> = RefCell::new(Host::default());
    /// `flush` is running (a shell call may let a nested `flush` run, which then returns).
    static FLUSHING: Cell<bool> = const { Cell::new(false) };
    /// `NIM_SETVERSION` failed: callbacks arrive in the old style (`input_for_callback`).
    static LEGACY_CALLBACKS: Cell<bool> = const { Cell::new(false) };
}

/// `wnd_proc` got `TaskbarCreated`: add the icon again, now unless a handler is running.
pub(super) fn recreate() {
    RECREATE.set(true);
    if super::wnd_proc::dispatch_depth() == 0 {
        flush();
    }
}

/// `wnd_proc` got `WM_SETTINGCHANGE` "ImmersiveColorSet": redraw the icon in the taskbar's new
/// colours, now unless a handler is running (#158). Not routed through App, so a suspended
/// handler cannot drop it; `flush` re-applies the last wanted view.
pub(super) fn recolor() {
    RECOLOR.set(true);
    RECOLOR_REQUESTS.set(RECOLOR_REQUESTS.get() + 1);
    if super::wnd_proc::dispatch_depth() == 0 {
        flush();
    }
}

/// Test-only: how many icon recolours this thread asked for.
#[doc(hidden)]
pub fn test_status_item_recolor_requests() -> usize {
    RECOLOR_REQUESTS.get()
}

/// Apply what the real window asked for. Called by `wnd_proc` after the outermost handler call
/// returns, so no `&mut App` is alive while the shell is called.
pub(super) fn flush() {
    if FLUSHING.replace(true) {
        return;
    }
    loop {
        let pending = PENDING.with(|p| p.borrow_mut().take());
        let re_add = RECREATE.replace(false);
        let recolor = RECOLOR.replace(false);
        if pending.is_none() && !re_add && !recolor {
            break;
        }
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            if let Some(want) = pending {
                host.want = Some(want);
            }
            if re_add {
                host.gave_up = false;
            }
            apply(&mut host, re_add, recolor);
        });
    }
    FLUSHING.set(false);
    status_popup::flush();
}

fn apply(host: &mut Host, re_add: bool, recolor: bool) {
    let Some((hwnd, want)) = host.want.clone() else {
        return;
    };
    let Some((state, tooltip)) = want else {
        remove_icon(host);
        return;
    };
    if re_add {
        if let Some(record) = host.record {
            // Explorer may still list our icon (it also broadcasts `TaskbarCreated` on a DPI
            // change); removing our own entry first lets the add below succeed either way.
            notify(NIM_DELETE, &data_of(&record));
        }
        host.shown = None;
    }
    if host.gave_up || (!recolor && host.shown.as_ref() == Some(&(state, tooltip.clone()))) {
        return;
    }
    // A re-add redraws the icon too: the taskbar's DPI may have changed; a recolour does as
    // the taskbar's light / dark mode changed.
    let redraw =
        re_add || recolor || host.icon.is_none() || host.shown.as_ref().map(|s| s.0) != Some(state);
    let new_icon = if redraw {
        status_icon::tray_hicon(state)
    } else {
        None
    };
    let icon = new_icon.or(host.icon);
    let ok = match host.record {
        Some(record) if !re_add => modify(&record, icon, &tooltip),
        _ => {
            // The first add tries this exe's GUID; a re-add keeps the form the icon had.
            let guid = host.record.map_or(Some(this_tray_guid()), |r| r.guid);
            host.record = add(hwnd, guid, icon, &tooltip);
            set_tray_record(host.record);
            host.gave_up = host.record.is_none();
            host.record.is_some()
        }
    };
    if let Some(new_icon) = new_icon {
        // The shell keeps its own copy, so the previous icon can go.
        if let Some(old) = host.icon.replace(new_icon) {
            status_icon::destroy(old);
        }
    }
    host.shown = ok.then_some((state, tooltip));
}

/// One shell call of the add sequence.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AddStep {
    /// `NIM_ADD` (+ `NIM_SETVERSION` on success), with `NIF_GUID` when `Some`.
    Add(Option<GUID>),
    /// `NIM_DELETE` of a stale registration of the GUID.
    Delete(GUID),
}

/// The add sequence (pure): `run` performs a step and reports whether the shell accepted it.
/// With a GUID: add; on failure delete the stale GUID, add with it again, then once without
/// it. Returns the form the icon was added in (`Some(guid)`), or `None` when every add failed.
fn add_sequence(guid: Option<GUID>, mut run: impl FnMut(AddStep) -> bool) -> Option<Option<GUID>> {
    if run(AddStep::Add(guid)) {
        return Some(guid);
    }
    if let Some(g) = guid {
        // The GUID comes from the exe path and single-instance is per exe path, so its only
        // other holder is a ghost / dying instance of this exe: deleting it removes no live icon.
        run(AddStep::Delete(g));
        if run(AddStep::Add(guid)) {
            return Some(guid);
        }
        if run(AddStep::Add(None)) {
            return Some(None);
        }
    }
    None
}

/// Add the icon (see `add_sequence`); `None` when it could not be added at all.
fn add(hwnd: isize, guid: Option<GUID>, icon: Option<HICON>, tooltip: &str) -> Option<TrayRecord> {
    let record_of = |guid| TrayRecord {
        hwnd,
        uid: TRAY_UID,
        guid,
    };
    let added = add_sequence(guid, |step| match step {
        AddStep::Delete(g) => notify(NIM_DELETE, &data_of(&record_of(Some(g)))),
        AddStep::Add(guid) => {
            let record = record_of(guid);
            let mut data = data_of(&record);
            data.uFlags |= NIF_MESSAGE;
            data.uCallbackMessage = WM_NORIBA_TRAY;
            set_icon_and_tip(&mut data, icon, tooltip);
            if notify(NIM_ADD, &data) {
                let mut version = data_of(&record);
                version.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let legacy = !notify(NIM_SETVERSION, &version);
                if legacy {
                    tracing::warn!("tray: NIM_SETVERSION failed; using old-style callbacks");
                }
                LEGACY_CALLBACKS.set(legacy);
                return true;
            }
            // Always E_FAIL (spike), so it is only logged, never branched on.
            let error = windows::core::Error::from_thread();
            tracing::debug!(with_guid = guid.is_some(), %error, "tray: NIM_ADD failed");
            false
        }
    });
    if added.is_none() {
        tracing::warn!(
            "tray: the notification-area icon could not be added; continuing without it"
        );
    }
    added.map(record_of)
}

fn modify(record: &TrayRecord, icon: Option<HICON>, tooltip: &str) -> bool {
    let mut data = data_of(record);
    set_icon_and_tip(&mut data, icon, tooltip);
    let ok = notify(NIM_MODIFY, &data);
    if !ok {
        tracing::debug!("tray: NIM_MODIFY failed");
    }
    ok
}

fn remove_icon(host: &mut Host) {
    if let Some(record) = host.record.take() {
        notify(NIM_DELETE, &data_of(&record));
        set_tray_record(None);
    }
    if let Some(icon) = host.icon.take() {
        status_icon::destroy(icon);
    }
    host.shown = None;
}

/// After the event loop: remove the icon this instance shows.
pub fn shutdown_status_item() {
    status_popup::shutdown();
    PENDING.with(|p| p.borrow_mut().take());
    RECREATE.set(false);
    HOST.with(|h| {
        let mut host = h.borrow_mut();
        remove_icon(&mut host);
        *host = Host::default();
    });
}

/// The panic hook: remove the icon (from any thread; the `HICON` dies with the process).
pub fn remove_status_item_for_crash() {
    let guard = match TRAY.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    if let Some(record) = *guard {
        notify(NIM_DELETE, &data_of(&record));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use windows::Win32::UI::WindowsAndMessaging::{
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
    };

    use super::*;
    use crate::platform::instance_key_for_exe;

    #[test]
    fn tray_guid_is_stable_per_instance_and_differs_across_paths() {
        let a = instance_key_for_exe(Path::new(r"C:\noriba-test-a\noriba.exe"));
        let b = instance_key_for_exe(Path::new(r"C:\noriba-test-b\noriba.exe"));
        assert_eq!(
            tray_guid(&a),
            tray_guid(&a),
            "the same path gets the same GUID"
        );
        assert_ne!(
            tray_guid(&a),
            tray_guid(&b),
            "another path gets another GUID"
        );
        // The high half is noriba's namespace, the low half the instance key.
        let (ga, gb) = (tray_guid(&a).to_u128(), tray_guid(&b).to_u128());
        assert_eq!(ga >> 64, gb >> 64);
        assert_eq!(ga as u64, u64::from_str_radix(&a, 16).unwrap());
    }

    /// Run `add_sequence` against scripted shell answers; returns the steps and the result.
    fn script(guid: Option<GUID>, answers: &[bool]) -> (Vec<AddStep>, Option<Option<GUID>>) {
        let mut steps = Vec::new();
        let mut answers = answers.iter().copied();
        let result = add_sequence(guid, |step| {
            steps.push(step);
            answers.next().expect("a scripted answer")
        });
        (steps, result)
    }

    #[test]
    fn callbacks_toggle_once_per_click_in_either_version() {
        let input = |event: u32, legacy| input_for_callback(LPARAM(event as isize), legacy);
        let clicked = Some(StatusItemInput::IconClicked);
        // Version 4: the shell sends the mouse messages and then NIN_SELECT / WM_CONTEXTMENU;
        // only the latter toggle, so one click toggles once.
        for event in [NIN_SELECT, NIN_SELECT | NINF_KEY, WM_CONTEXTMENU] {
            assert_eq!(input(event, false), clicked, "v4 event {event:#x}");
        }
        for event in [WM_LBUTTONUP, WM_RBUTTONUP, WM_LBUTTONDOWN, WM_MOUSEMOVE] {
            assert_eq!(input(event, false), None, "v4 event {event:#x}");
        }
        // NIM_SETVERSION failed: only the old-style button releases arrive.
        for event in [WM_LBUTTONUP, WM_RBUTTONUP] {
            assert_eq!(input(event, true), clicked, "legacy event {event:#x}");
        }
        for event in [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MOUSEMOVE, NIN_SELECT] {
            assert_eq!(input(event, true), None, "legacy event {event:#x}");
        }
    }

    #[test]
    fn add_sequence_clears_a_stale_guid_then_falls_back_without_it() {
        let g = tray_guid("0123456789abcdef");
        use AddStep::{Add, Delete};

        assert_eq!(
            script(Some(g), &[true]),
            (vec![Add(Some(g))], Some(Some(g)))
        );
        assert_eq!(
            script(Some(g), &[false, true, true]),
            (vec![Add(Some(g)), Delete(g), Add(Some(g))], Some(Some(g))),
            "a ghost holding the GUID is deleted and the pin kept"
        );
        assert_eq!(
            script(Some(g), &[false, false, false, true]),
            (
                vec![Add(Some(g)), Delete(g), Add(Some(g)), Add(None)],
                Some(None)
            ),
            "then once without the GUID"
        );
        assert_eq!(
            script(Some(g), &[false, false, false, false]),
            (vec![Add(Some(g)), Delete(g), Add(Some(g)), Add(None)], None),
            "then give up"
        );
        assert_eq!(
            script(None, &[false]),
            (vec![Add(None)], None),
            "a GUID-less icon is added once"
        );
    }
}
