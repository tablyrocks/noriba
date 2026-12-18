//! The COM toast activator of a packaged noriba (#399, spec §5.5).
//!
//! Windows delivers a click on a packaged app's toast (banner or Notification
//! Center) to the class the manifest names in `ToastNotificationActivation`,
//! not to the `Activated` event of the toast object (which only works for the
//! process that showed it). The class is a local server of `noriba.exe`:
//! this process registers its class factory at boot and Windows calls
//! `Activate` on a COM RPC thread, with foreground rights for the running
//! process. An unpackaged noriba registers nothing and keeps `Activated`.

use std::ffi::c_void;
use std::sync::Once;

use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoInitializeEx, CoRegisterClassObject,
    IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, INotificationActivationCallback_Impl,
    NOTIFICATION_USER_INPUT_DATA,
};
use windows::core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, Result, implement};

use crate::os_notify::{MAX_CLICK_IDENTIFIER_BYTES, decode_click_identifier};

/// `platform::identity::TOAST_ACTIVATOR_CLSID` (the manifest's CLSID) as a GUID.
const CLSID_TOAST_ACTIVATOR: GUID = GUID::from_u128(0x5BE4FBAB_4319_4E28_81E6_EE20C3FA2429);

/// Read the NUL-terminated UTF-16 string at `p`, looking at no more than
/// `MAX_CLICK_IDENTIFIER_BYTES + 1` units: a longer (or unterminated) string
/// is `None`. The caller is any process of the user, so nothing past the bound
/// is touched.
///
/// # Safety
/// `p` is null or points at memory readable up to the first NUL, or for
/// `MAX_CLICK_IDENTIFIER_BYTES + 1` units, whichever comes first.
unsafe fn read_bounded_utf16(p: *const u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut units = Vec::with_capacity(MAX_CLICK_IDENTIFIER_BYTES);
    for i in 0..=MAX_CLICK_IDENTIFIER_BYTES {
        // SAFETY: by the contract above; the loop stops at the first NUL.
        let u = unsafe { p.add(i).read() };
        if u == 0 {
            return String::from_utf16(&units).ok();
        }
        units.push(u);
    }
    None
}

/// What Windows calls for a click: the identifier is validated (bounded,
/// canonical `NotifyKey`) and queued like an in-process `Activated` click.
/// Runs on a COM thread: it never touches `App`.
#[implement(INotificationActivationCallback)]
struct Activator {
    /// The window to wake; `None` finds this process's main window at click
    /// time (a click before the window exists is dropped: a cold start has no
    /// terminal to focus and the normal launch brings the window forward).
    target: Option<isize>,
}

impl INotificationActivationCallback_Impl for Activator_Impl {
    fn Activate(
        &self,
        _appusermodelid: &PCWSTR,
        invokedargs: &PCWSTR,
        _data: *const NOTIFICATION_USER_INPUT_DATA,
        _count: u32,
    ) -> Result<()> {
        // SAFETY: COM marshals `invokedArgs` as an `[in, string]` LPCWSTR: null or
        // NUL-terminated, which is the contract of `read_bounded_utf16`.
        let id = unsafe { read_bounded_utf16(invokedargs.0) }
            .and_then(|s| decode_click_identifier(s.as_bytes()));
        let Some(id) = id else {
            tracing::debug!("Ignored a toast activation with an invalid argument");
            return Ok(());
        };
        let target = self.target.or_else(|| {
            super::single_instance::find_instance_window(std::process::id()).map(|h| h.0 as isize)
        });
        match target {
            Some(raw) => super::os_notify::post_click(raw, id),
            None => tracing::debug!("Ignored a toast activation: no main window yet"),
        }
        Ok(())
    }
}

/// Creates the activator for COM.
#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        if riid.is_null() || ppvobject.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked non-null; COM passes a writable out pointer.
        unsafe { *ppvobject = std::ptr::null_mut() };
        if punkouter.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let activator: INotificationActivationCallback = Activator { target: None }.into();
        // SAFETY: both pointers are non-null (checked above).
        unsafe { activator.query(riid, ppvobject).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// Register the activator class for the life of the process (packaged only;
/// the caller checks). A dedicated thread owns the multithreaded apartment
/// and parks forever, so calls arrive on COM's RPC threads and never inside
/// the UI thread's message loop. Failures are logged and noriba goes on: the
/// toast still shows, and a click then starts `noriba.exe -ToastActivated`,
/// which only brings the running instance forward.
pub(super) fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("noriba-toast-activator".into())
            .spawn(|| {
                // SAFETY: plain COM initialisation on a thread of our own.
                if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
                    tracing::warn!(error = %e, "CoInitializeEx failed; toast clicks are not delivered");
                    return;
                }
                let factory: IClassFactory = Factory.into();
                // SAFETY: the class id and factory outlive the call; the
                // registration lasts until the process ends.
                let registered = unsafe {
                    CoRegisterClassObject(
                        &CLSID_TOAST_ACTIVATOR,
                        &factory,
                        CLSCTX_LOCAL_SERVER,
                        REGCLS_MULTIPLEUSE,
                    )
                };
                if let Err(e) = registered {
                    tracing::warn!(error = %e, "CoRegisterClassObject failed; toast clicks are not delivered");
                    return;
                }
                loop {
                    std::thread::park();
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "could not start the toast activator thread");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ids::TerminalId;
    use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW};
    use windows::core::HSTRING;

    fn call(a: &INotificationActivationCallback, args: impl windows::core::Param<PCWSTR>) {
        // SAFETY: no user-input data is passed.
        unsafe { a.Activate(&HSTRING::from("aumid"), args, &[]) }.expect("always S_OK");
    }

    #[test]
    fn the_clsid_is_the_one_the_manifest_declares() {
        assert_eq!(
            format!("{CLSID_TOAST_ACTIVATOR:?}").to_uppercase(),
            crate::platform::identity::TOAST_ACTIVATOR_CLSID
        );
    }

    #[test]
    fn the_utf16_reader_is_bounded() {
        let ok: Vec<u16> = "abc\0".encode_utf16().collect();
        assert_eq!(
            unsafe { read_bounded_utf16(ok.as_ptr()) }.as_deref(),
            Some("abc")
        );
        assert_eq!(unsafe { read_bounded_utf16(std::ptr::null()) }, None);
        let max = "a".repeat(MAX_CLICK_IDENTIFIER_BYTES);
        let edge: Vec<u16> = max.encode_utf16().chain([0]).collect();
        assert_eq!(
            unsafe { read_bounded_utf16(edge.as_ptr()) }.as_deref(),
            Some(max.as_str())
        );
        // No NUL within the bound: refused without reading further.
        let long = [b'a' as u16; MAX_CLICK_IDENTIFIER_BYTES + 1];
        assert_eq!(unsafe { read_bounded_utf16(long.as_ptr()) }, None);
        let lone_surrogate = [0xD800u16, 0];
        assert_eq!(unsafe { read_bounded_utf16(lone_surrogate.as_ptr()) }, None);
    }

    /// The object Windows would call, made directly (no class registration,
    /// no other process): a valid identifier is queued like an `Activated`
    /// click; junk, an over-long string and null are not, and all return S_OK.
    #[test]
    fn a_click_is_queued_only_for_a_valid_identifier() {
        let _clicked = super::super::os_notify::CLICKED_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let w = crate::window::Window::create_test().unwrap();
        let a: INotificationActivationCallback = Activator {
            target: Some(w.hwnd().0 as isize),
        }
        .into();
        let id = TerminalId::new().into_uuid().to_string();
        let pm = format!("pm:{}", uuid::Uuid::new_v4());

        call(&a, &HSTRING::from("garbage"));
        call(&a, &HSTRING::from("a".repeat(200)));
        call(&a, &HSTRING::from(format!("{id} ")));
        call(&a, PCWSTR::null());
        assert!(super::super::os_notify::take_clicked().is_empty());

        call(&a, &HSTRING::from(id.as_str()));
        call(&a, &HSTRING::from(pm.as_str()));
        assert_eq!(super::super::os_notify::take_clicked(), vec![id, pm]);
        // Drain the wakes the accepted clicks posted.
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, Some(w.hwnd()), 0, 0, PM_REMOVE) }.as_bool() {}
    }

    /// The class factory, called in-process (no registration): it hands out the
    /// activator, refuses aggregation, and an activator with no target in a
    /// test process finds no main window and drops the click.
    #[test]
    fn the_factory_creates_the_activator_and_refuses_aggregation() {
        let _clicked = super::super::os_notify::CLICKED_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let f: IClassFactory = Factory.into();
        let a =
            unsafe { f.CreateInstance::<Option<&IUnknown>, INotificationActivationCallback>(None) }
                .expect("an activator");
        let id = TerminalId::new().into_uuid().to_string();
        call(&a, &HSTRING::from(id.as_str()));
        assert!(
            super::super::os_notify::take_clicked().is_empty(),
            "no main window in a test process: dropped"
        );

        let outer: IUnknown = Factory.into();
        let err = unsafe { f.CreateInstance::<_, INotificationActivationCallback>(&outer) }
            .expect_err("aggregation is refused");
        assert_eq!(err.code(), CLASS_E_NOAGGREGATION);
    }
}
