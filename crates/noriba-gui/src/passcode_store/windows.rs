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
    CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW,
};
use ::windows::core::{HRESULT, PCWSTR, PWSTR, w};
use uuid::Uuid;

use super::{PasscodeStore, StoreError};

/// Prefix of every credential target name this store writes.
const TARGET_PREFIX: &str = "noriba/passcode/";

/// Windows Credential Manager: one generic credential per project (spec §5.1).
#[derive(Debug, Default)]
pub struct WindowsCredentialStore;

/// The credential target name for a project id.
pub(crate) fn target_name(id: Uuid) -> String {
    format!("{TARGET_PREFIX}{}", id.hyphenated())
}

/// The project id a target name was made from; `None` for any name this store
/// did not write (exact, case-sensitive prefix and a bare UUID after it).
pub(crate) fn id_from_target(name: &str) -> Option<Uuid> {
    let rest = name.strip_prefix(TARGET_PREFIX)?;
    // `Uuid::parse_str` also accepts braced / simple / urn forms; only the
    // hyphenated form is ours.
    if rest.len() != 36 {
        return None;
    }
    Uuid::parse_str(rest).ok()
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

    fn retain(&mut self, keep: &[Uuid]) -> Result<(), StoreError> {
        let mut count: u32 = 0;
        let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: the filter is a static NUL-terminated wide string; `count` and
        // `list` are valid out-pointers the API fills on success.
        match unsafe { CredEnumerateW(w!("noriba/passcode/*"), None, &mut count, &mut list) } {
            Ok(()) => {}
            Err(e) if is_not_found(&e) => return Ok(()),
            Err(e) => return Err(os_error(&e)),
        }
        let mut orphans = Vec::new();
        // SAFETY: on success `list` points to `count` valid CREDENTIALW pointers
        // owned by the API. Target names are copied into owned Strings, then the
        // whole list is freed with `CredFree` exactly once; nothing borrowed from
        // it is used afterwards.
        unsafe {
            for i in 0..count as usize {
                let c = &**list.add(i);
                if c.TargetName.is_null() {
                    continue;
                }
                let name = c.TargetName.to_string().unwrap_or_default();
                if let Some(id) = id_from_target(&name)
                    && !keep.contains(&id)
                {
                    orphans.push(id);
                }
            }
            CredFree(list as *const _);
        }
        for id in orphans {
            self.remove(id)?;
        }
        Ok(())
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
    fn id_from_target_round_trips_target_name() {
        let id = Uuid::parse_str(ID).unwrap();
        assert_eq!(id_from_target(&target_name(id)), Some(id));
    }

    #[test]
    fn id_from_target_rejects_foreign_names() {
        for name in [
            "noriba/passcode/x".to_string(),
            format!("other/{ID}"),
            format!("NORIBA/passcode/{ID}"),
            format!("noriba/passcode/{ID}/extra"),
            String::new(),
        ] {
            assert_eq!(id_from_target(&name), None, "{name}");
        }
    }

    #[test]
    fn oversized_passcode_is_refused_before_the_api() {
        assert_eq!(check_blob_size(2560), Ok(()));
        assert_eq!(check_blob_size(2561), Err(StoreError::Os(-1)));
    }
}
