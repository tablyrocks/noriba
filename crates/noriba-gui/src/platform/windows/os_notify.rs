//! v0.5.2: OS notifications on Windows (spec §4). This file starts with
//! the test-window recorder and the `Window` entry points; the WinRT
//! toast host is added below it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, IInspectable, Interface, Ref};

use super::Window;
use crate::os_notify::{NotifyKey, OsNotifyAvailability, OsNotifyCommand, UnavailableReason};
use crate::platform::ToastIdentity;

/// Commands and availability of `Window::create_test*` windows.
mod recorder {
    use super::*;

    pub(super) struct Slot {
        pub(super) commands: Vec<OsNotifyCommand>,
        pub(super) availability: OsNotifyAvailability,
    }

    static SLOTS: Mutex<Option<HashMap<isize, Slot>>> = Mutex::new(None);

    pub(in crate::platform::windows) fn register(hwnd: HWND) {
        SLOTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(
                hwnd.0 as isize,
                Slot {
                    commands: Vec::new(),
                    availability: OsNotifyAvailability::Available,
                },
            );
    }

    pub(super) fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Slot) -> R) -> Option<R> {
        let mut guard = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_mut()?.get_mut(&(hwnd.0 as isize)).map(f)
    }
}

pub(super) use recorder::register as register_test_window;

impl Window {
    /// What OS notifications can do now (spec §2.1).
    pub fn os_notify_availability(&self) -> OsNotifyAvailability {
        if let Some(a) = recorder::with(self.hwnd(), |s| s.availability) {
            return a;
        }
        READER.with(|r| r.set(self.hwnd().0 as isize));
        host_availability()
    }

    /// The only way App shows / removes OS notifications (spec §2).
    pub fn apply_os_notifications(&self, cmds: Vec<OsNotifyCommand>) {
        let recorded = recorder::with(self.hwnd(), |s| s.commands.extend(cmds.iter().cloned()));
        if recorded.is_none() {
            enqueue(self.hwnd(), cmds);
        }
    }

    /// Restore and bring noriba forward (or its open native modal).
    pub fn bring_to_front(&self) {
        if recorder::with(self.hwnd(), |_| ()).is_some() {
            // Test windows only record the request (synchronously).
            super::single_instance::bring_to_front(self.hwnd());
            return;
        }
        // App calls this while `&mut App` is borrowed inside the handler, and
        // ShowWindow / SetForegroundWindow send WM_SIZE / WM_ACTIVATE to our
        // own wnd_proc (a nested handler call). Post the single-instance
        // activation message instead; its wnd_proc arm brings the window
        // forward outside the borrow.
        unsafe {
            if let Err(e) = PostMessageW(
                Some(self.hwnd()),
                super::single_instance::activate_message(),
                WPARAM(0),
                LPARAM(0),
            ) {
                tracing::debug!(error = %e, "Failed to post the activation request");
            }
        }
    }

    #[doc(hidden)]
    pub fn test_os_notify_commands(&self) -> Vec<OsNotifyCommand> {
        recorder::with(self.hwnd(), |s| std::mem::take(&mut s.commands)).unwrap_or_default()
    }

    #[doc(hidden)]
    pub fn test_set_os_notify_availability(&self, a: OsNotifyAvailability) {
        recorder::with(self.hwnd(), |s| s.availability = a);
    }

    #[doc(hidden)]
    pub fn test_bring_to_front_requests(&self) -> u32 {
        self.test_activation_requests()
    }
}

const ICON_PNG: &[u8] = include_bytes!("../../../assets/noriba-256.png");
/// How often `Setting()` is re-read (the user may turn noriba off in
/// Windows Settings while it runs).
const SETTING_TTL: Duration = Duration::from_secs(2);

struct Host {
    group: String,
    /// The AUMID toasts are posted under (`ToastIdentity::aumid`).
    aumid: String,
    registered: bool,
    setting: Option<(Instant, bool)>,
    toasts: HashMap<NotifyKey, ToastNotification>,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

/// Notification identifiers from `Activated` (WinRT worker threads), drained on the UI
/// thread by `WM_NORIBA_OS_NOTIFY`.
static CLICKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Serializes the lib tests that read or write `CLICKED` (the process-wide
/// queue): each holds it for its whole body.
#[cfg(test)]
pub(crate) static CLICKED_TEST_LOCK: Mutex<()> = Mutex::new(());

pub fn group_for(instance_key: &str) -> String {
    format!("noriba-{instance_key}")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn toast_xml(title: &str, body: &str, launch: &str) -> String {
    format!(
        "<toast launch=\"{}\" activationType=\"foreground\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape(launch),
        escape(title),
        escape(body)
    )
}

fn set_reg(aumid: &str, value: &str, data: &str) -> windows::core::Result<()> {
    let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{aumid}"));
    let wide: Vec<u16> = data.encode_utf16().chain(Some(0)).collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            &HSTRING::from(value),
            REG_SZ.0,
            Some(wide.as_ptr().cast()),
            (wide.len() * 2) as u32,
        )
    }
    .ok()
}

/// The icon stays in the platform folder even under a dev profile: the AUMID it is registered for is the one every
/// noriba of this user shares, and an installed noriba registers the same bytes at the same path.
fn write_icon() -> std::io::Result<std::path::PathBuf> {
    let dir = dirs::data_local_dir()
        .ok_or_else(|| std::io::Error::other("no local data dir"))?
        .join("noriba");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("notification-icon.png");
    if std::fs::read(&path).ok().as_deref() != Some(ICON_PNG) {
        std::fs::write(&path, ICON_PNG)?;
    }
    Ok(path)
}

/// Whether toasts can be posted under `identity`. A packaged identity needs
/// no registration (the package declares it); an unpackaged one is
/// registered in HKCU by `register` on every boot.
fn registration(identity: &ToastIdentity, register: impl FnOnce() -> bool) -> bool {
    !identity.register_in_hkcu || register()
}

/// Boot (after the single-instance check, before App): register the AUMID
/// every time (an unregistered AUMID drops toasts silently; spike §3) and
/// clear this instance's leftovers from a crash. A packaged noriba skips the
/// registration: its package already declares the AUMID (#399).
pub fn init(instance_key: &str, identity: &ToastIdentity) {
    let registered = registration(identity, || match write_icon() {
        Ok(icon) => set_reg(&identity.aumid, "DisplayName", "noriba")
            .and_then(|()| set_reg(&identity.aumid, "IconUri", &icon.to_string_lossy()))
            .map_err(|e| tracing::warn!(?e, "failed to register the notification AUMID"))
            .is_ok(),
        Err(e) => {
            tracing::warn!(?e, "failed to write the notification icon");
            false
        }
    });
    let group = group_for(instance_key);
    remove_group(&group, &identity.aumid);
    let mut host = Host {
        group,
        aumid: identity.aumid.clone(),
        registered,
        setting: None,
        toasts: HashMap::new(),
    };
    // No App exists yet, so reading `Setting()` here cannot re-enter it.
    refresh_availability(&mut host);
    put_host(host);
}

/// After the event loop: remove what this instance still shows (spec D7).
/// Commands still queued are dropped: removing the whole group below
/// supersedes every Remove, and a late Post must not outlive the instance.
pub fn shutdown() {
    QUEUE.with(|q| q.borrow_mut().clear());
    if let Some(host) = take_host() {
        remove_group(&host.group, &host.aumid);
    }
}

fn remove_group(group: &str, aumid: &str) {
    let r = ToastNotificationManager::History()
        .and_then(|h| h.RemoveGroupWithId(&HSTRING::from(group), &HSTRING::from(aumid)));
    if let Err(e) = r {
        tracing::debug!(?e, "RemoveGroup failed");
    }
}

/// The host is taken out of the thread_local around any WinRT call (they
/// can re-enter the message loop), like the viewer host.
fn take_host() -> Option<Host> {
    HOST.with(|h| h.borrow_mut().take())
}

fn put_host(host: Host) {
    HOST.with(|h| *h.borrow_mut() = Some(host));
}

thread_local! {
    /// Commands App produced inside a handler; WinRT can pump messages and
    /// re-enter App, so they are only applied by `flush` (outside any
    /// `&mut App`).
    static QUEUE: RefCell<Vec<(isize, OsNotifyCommand)>> = const { RefCell::new(Vec::new()) };
    /// What App sees as availability; refreshed by `init` / `flush` only.
    static AVAILABILITY: Cell<OsNotifyAvailability> = const {
        Cell::new(OsNotifyAvailability::Unavailable(UnavailableReason::RegistrationFailed))
    };
    /// The real window that last read the availability; woken by `flush`
    /// when it changes, so an open Terminal Settings hint follows.
    static READER: Cell<isize> = const { Cell::new(0) };
}

/// Queue commands of a real window (never calls WinRT).
fn enqueue(hwnd: HWND, cmds: Vec<OsNotifyCommand>) {
    QUEUE.with(|q| {
        q.borrow_mut()
            .extend(cmds.into_iter().map(|c| (hwnd.0 as isize, c)));
    });
}

/// Drain the queue into `apply` until it stays empty (`apply` may let a
/// nested handler queue more).
fn drain_queue(mut apply: impl FnMut(Vec<(isize, OsNotifyCommand)>)) {
    loop {
        let batch = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if batch.is_empty() {
            return;
        }
        apply(batch);
    }
}

fn host_availability() -> OsNotifyAvailability {
    AVAILABILITY.with(Cell::get)
}

/// Re-read availability (the `Setting()` read is TTL-limited) into the cache.
fn refresh_availability(host: &mut Host) {
    let result = if !host.registered {
        OsNotifyAvailability::Unavailable(UnavailableReason::RegistrationFailed)
    } else {
        let enabled = match host.setting {
            Some((at, enabled)) if at.elapsed() < SETTING_TTL => enabled,
            _ => {
                let enabled = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
                    host.aumid.as_str(),
                ))
                .and_then(|n| n.Setting())
                .map(|s| s == NotificationSetting::Enabled)
                .unwrap_or(true);
                host.setting = Some((Instant::now(), enabled));
                enabled
            }
        };
        if enabled {
            OsNotifyAvailability::Available
        } else {
            OsNotifyAvailability::Unavailable(UnavailableReason::DeniedBySystem)
        }
    };
    AVAILABILITY.with(|a| a.set(result));
}

/// Apply queued commands and refresh availability. Called by `wnd_proc`
/// after the outermost handler call returns, so no `&mut App` is alive.
/// The host is taken out around the WinRT calls; a nested call (the UI
/// thread pumps messages inside them) finds it absent and returns, and the
/// outer drain loop picks up what the nested handler queued.
pub(super) fn flush() {
    let Some(mut host) = take_host() else { return };
    let before = host_availability();
    refresh_availability(&mut host);
    if host_availability() != before {
        wake_reader();
    }
    drain_queue(|batch| {
        for (raw, cmd) in batch {
            apply_one(&mut host, HWND(raw as _), cmd);
        }
    });
    put_host(host);
}

/// Post a frame to the window App reads availability through (nothing
/// else repaints when only the availability changed).
fn wake_reader() {
    let raw = READER.with(Cell::get);
    if raw == 0 {
        return;
    }
    unsafe {
        if let Err(e) = PostMessageW(
            Some(HWND(raw as _)),
            super::WM_NORIBA_WAKE,
            WPARAM(0),
            LPARAM(0),
        ) {
            tracing::debug!(error = %e, "Failed to post the availability wake");
        }
    }
}

fn apply_one(host: &mut Host, hwnd: HWND, cmd: OsNotifyCommand) {
    let r = match cmd {
        OsNotifyCommand::Post {
            key, title, body, ..
        } => show(host, hwnd, key, &title, &body),
        OsNotifyCommand::Remove { tid } => {
            host.toasts.remove(&NotifyKey::Terminal(tid));
            ToastNotificationManager::History().and_then(|hist| {
                hist.RemoveGroupedTagWithId(
                    &HSTRING::from(NotifyKey::Terminal(tid).identifier()),
                    &HSTRING::from(host.group.as_str()),
                    &HSTRING::from(host.aumid.as_str()),
                )
            })
        }
        OsNotifyCommand::RemoveAll => {
            host.toasts.clear();
            remove_group(&host.group, &host.aumid);
            Ok(())
        }
    };
    if let Err(e) = r {
        tracing::warn!(?e, "OS notification command failed");
    }
}

fn show(
    host: &mut Host,
    hwnd: HWND,
    key: NotifyKey,
    title: &str,
    body: &str,
) -> windows::core::Result<()> {
    let id = key.identifier();
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(toast_xml(title, body, &id)))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(id.as_str()))?;
    toast.SetGroup(&HSTRING::from(host.group.as_str()))?;
    let raw = hwnd.0 as isize;
    toast.Activated(&TypedEventHandler::new(
        move |_: Ref<ToastNotification>, args: Ref<IInspectable>| {
            // WinRT worker thread: never touch App; queue and post.
            if let Ok(arg) = args
                .ok()
                .and_then(|a| a.cast::<ToastActivatedEventArgs>())
                .and_then(|a| a.Arguments())
            {
                post_click(raw, arg.to_string());
            }
            Ok(())
        },
    ))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(host.aumid.as_str()))?
        .Show(&toast)?;
    host.toasts.insert(key, toast);
    Ok(())
}

/// Queue a click and wake the UI thread, from any thread: the one path both
/// the `Activated` handler and a click forwarded by a relaunched process take.
fn post_click(raw_hwnd: isize, id: String) {
    CLICKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(id);
    unsafe {
        let _ = PostMessageW(
            Some(HWND(raw_hwnd as _)),
            super::timer::WM_NORIBA_OS_NOTIFY,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

/// `WM_COPYDATA` in the main window's `wnd_proc`: a click forwarded by a
/// packaged noriba that Windows relaunched for a toast click. Anyone on the
/// desktop can send this, so only our own `dwData` and a bounded, valid
/// identifier count, and the only effect is that of a real click: it is
/// queued and posted, never run here (no `App` inside a handler).
///
/// # Safety
/// `lparam` is the `lparam` of a `WM_COPYDATA` message.
pub(super) unsafe fn accept_forwarded_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let cds = lparam.0 as *const COPYDATASTRUCT;
    if cds.is_null() {
        return false;
    }
    // SAFETY: for WM_COPYDATA the system passes a valid COPYDATASTRUCT.
    let cds = unsafe { &*cds };
    let len = cds.cbData as usize;
    if cds.dwData != super::single_instance::TOAST_CLICK_DATA
        || len > crate::os_notify::MAX_FORWARDED_CLICK_BYTES
        || cds.lpData.is_null()
    {
        return false;
    }
    // SAFETY: `lpData` points at `cbData` readable bytes for the message call,
    // and `len` is bounded above.
    let bytes = unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, len) };
    match crate::os_notify::decode_forwarded_click(bytes) {
        Some(id) => {
            post_click(hwnd.0 as isize, id);
            true
        }
        None => false,
    }
}

/// Identifiers (`NotifyKey::identifier`) of clicked toasts since the last call.
pub(super) fn take_clicked() -> Vec<String> {
    std::mem::take(&mut *CLICKED.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Test seam: queue a click as the `Activated` handler would.
#[doc(hidden)]
pub fn test_push_os_notify_click(id: &str) {
    CLICKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(id.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_xml_escapes_markup() {
        let xml = toast_xml("a <b> & \"c\"", "it's <x>&y", "tid-1");
        assert!(
            xml.contains("<text>a &lt;b&gt; &amp; &quot;c&quot;</text>"),
            "{xml}"
        );
        assert!(
            xml.contains("<text>it&apos;s &lt;x&gt;&amp;y</text>"),
            "{xml}"
        );
        assert!(
            xml.starts_with("<toast launch=\"tid-1\" activationType=\"foreground\">"),
            "{xml}"
        );
        let doc = windows::Data::Xml::Dom::XmlDocument::new().unwrap();
        doc.LoadXml(&windows::core::HSTRING::from(xml))
            .expect("well-formed");
    }

    /// Regression: a real window's commands are queued, not applied (WinRT
    /// re-entered App from inside `ToastNotifier::Show`), until `drain_queue`.
    #[test]
    fn real_window_commands_are_queued_until_drained() {
        use crate::os_notify::OsNotifyCommand::RemoveAll;
        let hwnd = HWND(0x1234 as _);
        enqueue(hwnd, vec![RemoveAll, RemoveAll]);
        assert_eq!(QUEUE.with(|q| q.borrow().len()), 2, "nothing applied yet");

        let mut applied = Vec::new();
        drain_queue(|batch| {
            applied.extend(batch.iter().map(|(h, _)| *h));
            if applied.len() == 2 {
                // A nested handler queues more while applying.
                enqueue(hwnd, vec![RemoveAll]);
            }
        });
        assert_eq!(applied, vec![0x1234, 0x1234, 0x1234]);
        assert_eq!(QUEUE.with(|q| q.borrow().len()), 0);
    }

    /// #399: the production path of a click forwarded by a relaunched packaged
    /// noriba, called in-process with a `COPYDATASTRUCT` (no message is sent
    /// to any other process): only our own `dwData` and a bounded, valid
    /// identifier are queued.
    #[test]
    fn a_forwarded_click_is_queued_only_when_it_is_ours_bounded_and_valid() {
        let _clicked = CLICKED_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW};
        let w = crate::window::Window::create_test().unwrap();
        let accept = |data: usize, cb: u32, p: *mut std::ffi::c_void| unsafe {
            let cds = COPYDATASTRUCT {
                dwData: data,
                cbData: cb,
                lpData: p,
            };
            accept_forwarded_click(w.hwnd(), LPARAM(&cds as *const COPYDATASTRUCT as isize))
        };
        let ours = super::super::single_instance::TOAST_CLICK_DATA;
        let id = crate::state::ids::TerminalId::new().into_uuid().to_string();
        let bad = crate::state::ids::TerminalId::new().into_uuid().to_string();
        let long = [b'a'; crate::os_notify::MAX_FORWARDED_CLICK_BYTES + 1];

        assert!(!accept(ours + 1, bad.len() as u32, bad.as_ptr() as *mut _));
        assert!(!accept(ours, long.len() as u32, long.as_ptr() as *mut _));
        assert!(!accept(ours, id.len() as u32, std::ptr::null_mut()));
        assert!(!accept(ours, 7, b"garbage".as_ptr() as *mut _));
        assert!(!unsafe { accept_forwarded_click(w.hwnd(), LPARAM(0)) });
        assert!(accept(ours, id.len() as u32, id.as_ptr() as *mut _));

        let clicked = take_clicked();
        assert!(clicked.contains(&id), "{clicked:?}");
        assert!(!clicked.contains(&bad));
        assert!(clicked.iter().all(|c| c != "garbage"), "{clicked:?}");
        // Drain the wake the accepted click posted.
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, Some(w.hwnd()), 0, 0, PM_REMOVE) }.as_bool() {}
    }

    #[test]
    fn availability_is_cached_and_never_reads_winrt() {
        AVAILABILITY.with(|a| a.set(OsNotifyAvailability::Available));
        assert_eq!(host_availability(), OsNotifyAvailability::Available);
    }

    /// A change of availability alone wakes the reading window (an open
    /// Terminal Settings hint follows); an unchanged one posts nothing.
    #[test]
    fn flush_wakes_the_reader_only_when_availability_changes() {
        use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW};
        let w = crate::window::Window::create_test().unwrap();
        let wakes = || {
            let mut n = 0;
            let mut msg = MSG::default();
            while unsafe {
                PeekMessageW(
                    &mut msg,
                    Some(w.hwnd()),
                    super::super::WM_NORIBA_WAKE,
                    super::super::WM_NORIBA_WAKE,
                    PM_REMOVE,
                )
            }
            .as_bool()
            {
                n += 1;
            }
            n
        };
        READER.with(|r| r.set(w.hwnd().0 as isize));
        AVAILABILITY.with(|a| a.set(OsNotifyAvailability::Available));
        // Unregistered: `refresh_availability` never reaches WinRT.
        put_host(Host {
            group: group_for("test"),
            aumid: "rocks.tably.noriba".into(),
            registered: false,
            setting: None,
            toasts: HashMap::new(),
        });
        flush();
        assert_eq!(
            host_availability(),
            OsNotifyAvailability::Unavailable(UnavailableReason::RegistrationFailed)
        );
        assert_eq!(wakes(), 1, "a changed availability wakes the reader");
        flush();
        assert_eq!(wakes(), 0, "an unchanged availability posts nothing");
        let _ = take_host();
        READER.with(|r| r.set(0));
    }

    #[test]
    fn a_packaged_identity_is_registered_without_touching_hkcu() {
        let id = crate::platform::toast_identity(Some("TablyRocks.noriba_abc123"));
        let mut called = false;
        assert!(registration(&id, || {
            called = true;
            false
        }));
        assert!(!called, "a packaged noriba never writes the HKCU AUMID");
    }

    #[test]
    fn an_unpackaged_identity_is_registered_only_when_hkcu_succeeds() {
        let id = crate::platform::toast_identity(None);
        assert!(registration(&id, || true));
        assert!(!registration(&id, || false));
    }

    #[test]
    fn group_is_per_instance() {
        assert_eq!(group_for("0123456789abcdef"), "noriba-0123456789abcdef");
        assert_ne!(group_for("a"), group_for("b"));
    }

    #[test]
    fn test_windows_never_reach_the_host() {
        let w = crate::window::Window::create_test().unwrap();
        w.apply_os_notifications(vec![crate::os_notify::OsNotifyCommand::RemoveAll]);
        assert_eq!(
            w.test_os_notify_commands(),
            vec![crate::os_notify::OsNotifyCommand::RemoveAll]
        );
        assert!(
            HOST.with(|h| h.borrow().is_none()),
            "no host was created for a test window"
        );
    }
}
