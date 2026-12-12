//! #332: `PasscodeStore` on the Windows Credential Manager.
//!
//! One generic credential per project, named `noriba/passcode/<uuid>`. The
//! target name carries the project id only (never the project name), the
//! `UserName` and `Comment` fields stay null, and the credential persists for
//! this machine only (`CRED_PERSIST_LOCAL_MACHINE`, never enterprise roaming).
//!
//! Hermetic tests must never construct or use `WindowsCredentialStore`; the
//! tests below cover the pure name and size helpers only.

use std::collections::HashMap;

use ::windows::Win32::Foundation::ERROR_NOT_FOUND;
use ::windows::Win32::Security::Credentials::{
    CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
    CredDeleteW, CredFree, CredReadW, CredWriteW,
};
use ::windows::core::{HRESULT, PCWSTR, PWSTR};
use uuid::Uuid;

use super::{PasscodeStore, StoreError};

/// Prefix of every credential target name this store writes.
const TARGET_PREFIX: &str = "noriba/passcode/";
/// The prefix under a dev profile (`noriba_config::paths::dev_profile`), so a development build never reads or
/// overwrites an installed noriba's passcodes.
const DEV_TARGET_PREFIX: &str = "noriba-dev/passcode/";

/// Windows Credential Manager: one generic credential per project (spec §5.1).
#[derive(Debug, Default)]
pub struct WindowsCredentialStore;

/// The credential target name for a project id.
pub(crate) fn target_name(id: Uuid) -> String {
    target_name_in(id, noriba_config::paths::dev_profile().is_some())
}

/// `target_name` with the dev profile given.
fn target_name_in(id: Uuid, dev: bool) -> String {
    let prefix = if dev {
        DEV_TARGET_PREFIX
    } else {
        TARGET_PREFIX
    };
    format!("{prefix}{}", id.hyphenated())
}

/// A passcode must fit one credential blob.
fn check_blob_size(len: usize) -> Result<(), StoreError> {
    if len > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(StoreError::Os(-1));
    }
    Ok(())
}

/// NUL-terminated UTF-16 copy of a target name.
fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

fn os_error(e: &::windows::core::Error) -> StoreError {
    StoreError::Os(e.code().0)
}

fn is_not_found(e: &::windows::core::Error) -> bool {
    e.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0)
}

impl PasscodeStore for WindowsCredentialStore {
    fn load(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, StoreError> {
        let mut found = HashMap::new();
        for &id in ids {
            let target = wide(&target_name(id));
            let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `target` is a NUL-terminated UTF-16 buffer that outlives
            // the call; `cred` is a valid out-pointer the API fills on success.
            let read =
                unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut cred) };
            match read {
                Ok(()) => {
                    // SAFETY: on success `cred` points to a CREDENTIALW the API
                    // allocated; its blob is `CredentialBlobSize` readable bytes
                    // (or null with size 0). The bytes are copied out before the
                    // buffer is freed with `CredFree` exactly once, on every path.
                    let text = unsafe {
                        let c = &*cred;
                        let bytes = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                            &[][..]
                        } else {
                            std::slice::from_raw_parts(
                                c.CredentialBlob,
                                c.CredentialBlobSize as usize,
                            )
                        };
                        let text = std::str::from_utf8(bytes).map(str::to_owned);
                        CredFree(cred as *const _);
                        text
                    };
                    match text {
                        Ok(s) => {
                            found.insert(id, s);
                        }
                        Err(_) => return Err(StoreError::Os(-1)),
                    }
                }
                Err(e) if is_not_found(&e) => {}
                Err(e) => return Err(os_error(&e)),
            }
        }
        Ok(found)
    }

    fn set(&mut self, id: Uuid, passcode: &str) -> Result<(), StoreError> {
        let blob = passcode.as_bytes();
        check_blob_size(blob.len())?;
        let mut target = wide(&target_name(id));
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: `cred` points to live buffers (`target`, `blob`) for the whole
        // call; CredWriteW only reads them and copies the data into the store.
        // UserName and Comment stay null.
        unsafe { CredWriteW(&cred, 0) }.map_err(|e| os_error(&e))
    }

    fn remove(&mut self, id: Uuid) -> Result<(), StoreError> {
        let target = wide(&target_name(id));
        // SAFETY: `target` is a NUL-terminated UTF-16 buffer that outlives the call.
        match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            Err(e) => Err(os_error(&e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0b9d3c52-6a4e-4f1b-9a7d-2c1e8f5a4b36";

    #[test]
    fn target_name_is_prefix_plus_lowercase_uuid() {
        let id = Uuid::parse_str(&ID.to_uppercase()).unwrap();
        assert_eq!(target_name(id), format!("noriba/passcode/{ID}"));
    }

    #[test]
    fn a_dev_profile_names_its_credentials_apart() {
        let id = Uuid::parse_str(ID).unwrap();
        assert_eq!(target_name_in(id, false), format!("noriba/passcode/{ID}"));
        assert_eq!(
            target_name_in(id, true),
            format!("noriba-dev/passcode/{ID}")
        );
    }

    #[test]
    fn oversized_passcode_is_refused_before_the_api() {
        assert_eq!(check_blob_size(2560), Ok(()));
        assert_eq!(check_blob_size(2561), Err(StoreError::Os(-1)));
    }
}
