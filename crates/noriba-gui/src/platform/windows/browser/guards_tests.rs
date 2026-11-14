//! The refusing handlers of `guards.rs`, `downloads.rs` and `dialogs.rs`, run
//! over fake args objects (no WebView2): each must refuse / cancel / answer
//! exactly as it should and name the right notice.

use std::cell::{Cell, RefCell};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{BOOL, PCWSTR, PWSTR, implement};

use super::dialogs::apply_answer;
use super::downloads::on_save_as;
use super::guards::{on_basic_auth, on_client_certificate, on_permission, on_screen_capture};
use crate::browser::event::{BlockedKind, BrowserEvent, DialogAnswer};

fn nope<T>() -> windows::core::Result<T> {
    Err(windows::core::Error::from(windows::core::HRESULT(
        0x8000_4001_u32 as i32,
    )))
}

fn blocked(what: BlockedKind) -> BrowserEvent {
    BrowserEvent::Blocked { what }
}

#[implement(ICoreWebView2PermissionRequestedEventArgs)]
struct FakePermission {
    state: Cell<i32>,
}

impl ICoreWebView2PermissionRequestedEventArgs_Impl for FakePermission_Impl {
    fn Uri(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PermissionKind(&self, _: *mut COREWEBVIEW2_PERMISSION_KIND) -> windows::core::Result<()> {
        Ok(())
    }
    fn IsUserInitiated(&self, _: *mut BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn State(&self, s: *mut COREWEBVIEW2_PERMISSION_STATE) -> windows::core::Result<()> {
        unsafe { *s = COREWEBVIEW2_PERMISSION_STATE(self.state.get()) };
        Ok(())
    }
    fn SetState(&self, s: COREWEBVIEW2_PERMISSION_STATE) -> windows::core::Result<()> {
        self.state.set(s.0);
        Ok(())
    }
    fn GetDeferral(&self) -> windows::core::Result<ICoreWebView2Deferral> {
        nope()
    }
}

#[test]
fn every_permission_is_denied_and_reported() {
    let args: ICoreWebView2PermissionRequestedEventArgs = FakePermission {
        state: Cell::new(COREWEBVIEW2_PERMISSION_STATE_DEFAULT.0),
    }
    .into();
    assert_eq!(on_permission(&args), blocked(BlockedKind::Permission));
    let mut s = COREWEBVIEW2_PERMISSION_STATE::default();
    unsafe { args.State(&mut s).unwrap() };
    assert_eq!(s, COREWEBVIEW2_PERMISSION_STATE_DENY);
}

#[implement(ICoreWebView2ScreenCaptureStartingEventArgs)]
struct FakeCapture {
    cancel: Cell<bool>,
    handled: Cell<bool>,
}

impl ICoreWebView2ScreenCaptureStartingEventArgs_Impl for FakeCapture_Impl {
    fn Cancel(&self, v: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *v = self.cancel.get().into() };
        Ok(())
    }
    fn SetCancel(&self, v: BOOL) -> windows::core::Result<()> {
        self.cancel.set(v.as_bool());
        Ok(())
    }
    fn Handled(&self, v: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *v = self.handled.get().into() };
        Ok(())
    }
    fn SetHandled(&self, v: BOOL) -> windows::core::Result<()> {
        self.handled.set(v.as_bool());
        Ok(())
    }
    fn OriginalSourceFrameInfo(&self) -> windows::core::Result<ICoreWebView2FrameInfo> {
        nope()
    }
    fn GetDeferral(&self) -> windows::core::Result<ICoreWebView2Deferral> {
        nope()
    }
}

#[test]
fn screen_capture_is_cancelled_and_handled() {
    let args: ICoreWebView2ScreenCaptureStartingEventArgs = FakeCapture {
        cancel: Cell::new(false),
        handled: Cell::new(false),
    }
    .into();
    assert_eq!(on_screen_capture(&args), blocked(BlockedKind::Permission));
    let (mut c, mut h) = (BOOL::default(), BOOL::default());
    unsafe {
        args.Cancel(&mut c).unwrap();
        args.Handled(&mut h).unwrap();
    }
    assert!(c.as_bool(), "screen capture was not cancelled");
    assert!(h.as_bool(), "the capture picker was not suppressed");
}

#[implement(ICoreWebView2ClientCertificateRequestedEventArgs)]
struct FakeClientCert {
    cancel: Cell<bool>,
    handled: Cell<bool>,
}

impl ICoreWebView2ClientCertificateRequestedEventArgs_Impl for FakeClientCert_Impl {
    fn Host(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn Port(&self, _: *mut i32) -> windows::core::Result<()> {
        Ok(())
    }
    fn IsProxy(&self, _: *mut BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn AllowedCertificateAuthorities(
        &self,
    ) -> windows::core::Result<ICoreWebView2StringCollection> {
        nope()
    }
    fn MutuallyTrustedCertificates(
        &self,
    ) -> windows::core::Result<ICoreWebView2ClientCertificateCollection> {
        nope()
    }
    fn SelectedCertificate(&self) -> windows::core::Result<ICoreWebView2ClientCertificate> {
        nope()
    }
    fn SetSelectedCertificate(
        &self,
        _: windows::core::Ref<ICoreWebView2ClientCertificate>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn Cancel(&self, v: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *v = self.cancel.get().into() };
        Ok(())
    }
    fn SetCancel(&self, v: BOOL) -> windows::core::Result<()> {
        self.cancel.set(v.as_bool());
        Ok(())
    }
    fn Handled(&self, v: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *v = self.handled.get().into() };
        Ok(())
    }
    fn SetHandled(&self, v: BOOL) -> windows::core::Result<()> {
        self.handled.set(v.as_bool());
        Ok(())
    }
    fn GetDeferral(&self) -> windows::core::Result<ICoreWebView2Deferral> {
        nope()
    }
}

#[test]
fn a_client_certificate_request_is_cancelled_and_handled() {
    let args: ICoreWebView2ClientCertificateRequestedEventArgs = FakeClientCert {
        cancel: Cell::new(false),
        handled: Cell::new(false),
    }
    .into();
    on_client_certificate(&args);
    let (mut c, mut h) = (BOOL::default(), BOOL::default());
    unsafe {
        args.Cancel(&mut c).unwrap();
        args.Handled(&mut h).unwrap();
    }
    assert!(c.as_bool(), "the certificate request was not cancelled");
    assert!(h.as_bool(), "the certificate picker was not suppressed");
}

#[implement(ICoreWebView2BasicAuthenticationRequestedEventArgs)]
struct FakeAuth {
    cancel: Cell<bool>,
}

impl ICoreWebView2BasicAuthenticationRequestedEventArgs_Impl for FakeAuth_Impl {
    fn Uri(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn Challenge(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn Response(&self) -> windows::core::Result<ICoreWebView2BasicAuthenticationResponse> {
        nope()
    }
    fn Cancel(&self, v: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *v = self.cancel.get().into() };
        Ok(())
    }
    fn SetCancel(&self, v: BOOL) -> windows::core::Result<()> {
        self.cancel.set(v.as_bool());
        Ok(())
    }
    fn GetDeferral(&self) -> windows::core::Result<ICoreWebView2Deferral> {
        nope()
    }
}

#[test]
fn a_basic_auth_request_is_cancelled() {
    let args: ICoreWebView2BasicAuthenticationRequestedEventArgs = FakeAuth {
        cancel: Cell::new(false),
    }
    .into();
    on_basic_auth(&args);
    let mut c = BOOL::default();
    unsafe { args.Cancel(&mut c).unwrap() };
    assert!(c.as_bool(), "the credential request was not cancelled");
}

#[implement(ICoreWebView2SaveAsUIShowingEventArgs)]
struct FakeSaveAs {
    cancel: Cell<bool>,
    suppress: Cell<bool>,
    /// `SetCancel` fails (the dialog must still be suppressed).
    cancel_fails: bool,
}

impl ICoreWebView2SaveAsUIShowingEventArgs_Impl for FakeSaveAs_Impl {
    fn ContentMimeType(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetCancel(&self, v: BOOL) -> windows::core::Result<()> {
        if self.cancel_fails {
            return nope();
        }
        self.cancel.set(v.as_bool());
        Ok(())
    }
    fn Cancel(&self, v: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *v = self.cancel.get().into() };
        Ok(())
    }
    fn SetSuppressDefaultDialog(&self, v: BOOL) -> windows::core::Result<()> {
        self.suppress.set(v.as_bool());
        Ok(())
    }
    fn SuppressDefaultDialog(&self, v: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *v = self.suppress.get().into() };
        Ok(())
    }
    fn GetDeferral(&self) -> windows::core::Result<ICoreWebView2Deferral> {
        nope()
    }
    fn SetSaveAsFilePath(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn SaveAsFilePath(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetAllowReplace(&self, _: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn AllowReplace(&self, _: *mut BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetKind(&self, _: COREWEBVIEW2_SAVE_AS_KIND) -> windows::core::Result<()> {
        Ok(())
    }
    fn Kind(&self, _: *mut COREWEBVIEW2_SAVE_AS_KIND) -> windows::core::Result<()> {
        Ok(())
    }
}

#[test]
fn save_as_is_cancelled_and_a_failed_cancel_still_hides_the_dialog() {
    let args: ICoreWebView2SaveAsUIShowingEventArgs = FakeSaveAs {
        cancel: Cell::new(false),
        suppress: Cell::new(false),
        cancel_fails: false,
    }
    .into();
    assert_eq!(on_save_as(&args), blocked(BlockedKind::Download));
    let mut c = BOOL::default();
    unsafe { args.Cancel(&mut c).unwrap() };
    assert!(c.as_bool(), "Save as was not cancelled");

    let args: ICoreWebView2SaveAsUIShowingEventArgs = FakeSaveAs {
        cancel: Cell::new(false),
        suppress: Cell::new(false),
        cancel_fails: true,
    }
    .into();
    assert_eq!(on_save_as(&args), blocked(BlockedKind::Download));
    let mut s = BOOL::default();
    unsafe { args.SuppressDefaultDialog(&mut s).unwrap() };
    assert!(s.as_bool(), "a failed cancel left the Save as dialog up");
}

#[implement(ICoreWebView2ScriptDialogOpeningEventArgs)]
struct FakeDialog {
    accepted: Cell<bool>,
    text: RefCell<Option<String>>,
}

impl ICoreWebView2ScriptDialogOpeningEventArgs_Impl for FakeDialog_Impl {
    fn Uri(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn Kind(&self, _: *mut COREWEBVIEW2_SCRIPT_DIALOG_KIND) -> windows::core::Result<()> {
        Ok(())
    }
    fn Message(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn Accept(&self) -> windows::core::Result<()> {
        self.accepted.set(true);
        Ok(())
    }
    fn DefaultText(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResultText(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetResultText(&self, t: &PCWSTR) -> windows::core::Result<()> {
        *self.text.borrow_mut() = Some(unsafe { t.to_string() }.unwrap());
        Ok(())
    }
    fn GetDeferral(&self) -> windows::core::Result<ICoreWebView2Deferral> {
        nope()
    }
}

#[test]
fn a_dialog_answer_accepts_with_its_text_or_leaves_the_dialog_unaccepted() {
    let run = |answer: DialogAnswer| {
        let fake = FakeDialog {
            accepted: Cell::new(false),
            text: RefCell::new(None),
        };
        let args: ICoreWebView2ScriptDialogOpeningEventArgs = fake.into();
        apply_answer(&args, &answer).unwrap();
        // Read back through the COM object's own state.
        let imp: &FakeDialog = unsafe { windows::core::AsImpl::as_impl(&args) };
        (imp.accepted.get(), imp.text.borrow().clone())
    };
    assert_eq!(run(DialogAnswer::Ok), (true, None));
    assert_eq!(run(DialogAnswer::Leave), (true, None));
    assert_eq!(
        run(DialogAnswer::Text("typed".into())),
        (true, Some("typed".into()))
    );
    assert_eq!(run(DialogAnswer::Cancel), (false, None));
    assert_eq!(run(DialogAnswer::Stay), (false, None));
}
