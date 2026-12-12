//! #332: `PasscodeStore` on one macOS keychain item.
//!
//! Every passcode lives in a single generic-password item
//! (service `noriba`, account `project-passcodes`) holding the JSON table of
//! `table`, so one keychain dialog covers all projects. The legacy file
//! keychain is used on purpose: `kSecUseDataProtectionKeychain` needs
//! entitlements noriba does not have (spike M5: -34018).
//!
//! The single-item rule (spec §5.4): a write is computed only from a table
//! that was read successfully, so a failed or denied read never leads to an
//! overwrite. `MacTableState` holds that rule as pure state.
//!
//! Tests must never construct or use `MacKeychainStore`; the pure helpers are
//! covered in `mac_table_state` and `table`. Nothing here logs or formats a
//! passcode or the table.

use std::collections::HashMap;
use std::ptr::{self, NonNull};

use objc2_core_foundation::{CFData, CFDictionary, CFRetained, CFString, CFType, kCFBooleanTrue};
use objc2_security::{
    SecItemAdd, SecItemCopyMatching, SecItemDelete, SecItemUpdate, kSecAttrAccount, kSecAttrLabel,
    kSecAttrService, kSecClass, kSecClassGenericPassword, kSecMatchLimit, kSecMatchLimitOne,
    kSecReturnData, kSecValueData,
};
use uuid::Uuid;

use super::mac_table_state::{ERR_SEC_ITEM_NOT_FOUND, MacTableState, status_to_error};
use super::table::{decode_table, encode_table};
use super::{PasscodeStore, StoreError};

const SERVICE: &str = "noriba";
/// The service under a dev profile (`noriba_config::paths::dev_profile`): the keychain item holds every passcode, so
/// a development build that wrote the installed noriba's item would replace that noriba's whole table.
const DEV_SERVICE: &str = "noriba-dev";
const ACCOUNT: &str = "project-passcodes";
const LABEL: &str = "noriba project passcodes";

/// The keychain service of the item, apart under a dev profile.
fn service_in(dev: bool) -> &'static str {
    if dev { DEV_SERVICE } else { SERVICE }
}

/// The macOS keychain: one generic-password item holding every passcode.
#[derive(Default)]
pub struct MacKeychainStore {
    state: MacTableState,
}

impl std::fmt::Debug for MacKeychainStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No values: neither the table nor a passcode is ever printed.
        f.debug_struct("MacKeychainStore").finish_non_exhaustive()
    }
}

/// A dictionary of `(key, value)` CF pairs, as `SecItem*` takes.
fn dict(pairs: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFType, CFType>> {
    let keys: Vec<&CFType> = pairs.iter().map(|(k, _)| k.as_ref()).collect();
    let values: Vec<&CFType> = pairs.iter().map(|(_, v)| *v).collect();
    CFDictionary::from_slices(&keys, &values)
}

/// `{class: generic password, service: SERVICE, account: ACCOUNT}` plus `extra`.
fn query(extra: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFType, CFType>> {
    let service = CFString::from_str(service_in(noriba_config::paths::dev_profile().is_some()));
    let account = CFString::from_str(ACCOUNT);
    // SAFETY: the Security constants are immutable statics initialised by the
    // framework before any Rust code runs.
    let (class_key, class_val, service_key, account_key) = unsafe {
        (
            kSecClass,
            kSecClassGenericPassword,
            kSecAttrService,
            kSecAttrAccount,
        )
    };
    let mut pairs: Vec<(&CFString, &CFType)> = vec![
        (class_key, class_val.as_ref()),
        (service_key, service.as_ref()),
        (account_key, account.as_ref()),
    ];
    pairs.extend_from_slice(extra);
    dict(&pairs)
}

impl MacKeychainStore {
    /// Read the item and remember the table; any failure makes the state
    /// unknown so no write can follow it (spec §5.4).
    fn read_table(&mut self) -> Result<(), StoreError> {
        // SAFETY: immutable framework statics.
        let (return_data, limit_key, limit_one) =
            unsafe { (kSecReturnData, kSecMatchLimit, kSecMatchLimitOne) };
        // SAFETY: an immutable CoreFoundation static, set before any Rust code runs.
        let Some(yes) = (unsafe { kCFBooleanTrue }).map(AsRef::<CFType>::as_ref) else {
            // Never a panic here: it would end the store worker. No read
            // happened, so the table stays unknown.
            self.state.forget();
            return Err(StoreError::Os(-1));
        };
        let q = query(&[(return_data, yes), (limit_key, limit_one.as_ref())]);
        let mut result: *const CFType = ptr::null();
        // SAFETY: `q` is a valid query dictionary and `result` a valid out
        // pointer for the call.
        let status = unsafe { SecItemCopyMatching(q.as_opaque(), &mut result) };
        match status {
            0 => {
                let Some(raw) = NonNull::new(result.cast_mut()) else {
                    self.state.forget();
                    return Err(StoreError::UnknownFormat);
                };
                // SAFETY: the call returns a +1 retained CFType, released
                // exactly once when `item` drops.
                let item: CFRetained<CFType> = unsafe { CFRetained::from_raw(raw) };
                // With kSecReturnData this is a CFData; anything else is not a
                // table we can read, never assumed to be one.
                let Ok(data) = item.downcast::<CFData>() else {
                    self.state.forget();
                    return Err(StoreError::UnknownFormat);
                };
                match decode_table(&data.to_vec()) {
                    Ok(t) => {
                        self.state.loaded(t);
                        Ok(())
                    }
                    Err(e) => {
                        self.state.forget();
                        Err(e)
                    }
                }
            }
            ERR_SEC_ITEM_NOT_FOUND => {
                self.state.loaded(HashMap::new());
                Ok(())
            }
            other => {
                self.state.forget();
                Err(status_to_error(other))
            }
        }
    }

    /// Write `new` as the whole table (delete when empty) and, on success,
    /// make it the known table. On failure the state is left as it was.
    fn write_table(&mut self, new: HashMap<Uuid, String>) -> Result<(), StoreError> {
        if self.state.same_as(&new) {
            return Ok(());
        }
        let base = query(&[]);
        if new.is_empty() {
            // SAFETY: `base` is a valid query dictionary.
            let status = unsafe { SecItemDelete(base.as_opaque()) };
            if status != 0 && status != ERR_SEC_ITEM_NOT_FOUND {
                return Err(status_to_error(status));
            }
        } else {
            let data = CFData::from_bytes(&encode_table(&new));
            // SAFETY: immutable framework statics.
            let (value_key, label_key) = unsafe { (kSecValueData, kSecAttrLabel) };
            let update = dict(&[(value_key, data.as_ref())]);
            // SAFETY: both dictionaries are valid for the call.
            let mut status = unsafe { SecItemUpdate(base.as_opaque(), update.as_opaque()) };
            if status == ERR_SEC_ITEM_NOT_FOUND {
                let label = CFString::from_str(LABEL);
                let add = query(&[(label_key, label.as_ref()), (value_key, data.as_ref())]);
                // SAFETY: `add` is a valid attribute dictionary; the result
                // out pointer is not requested (null).
                status = unsafe { SecItemAdd(add.as_opaque(), ptr::null_mut()) };
            }
            if status != 0 {
                return Err(status_to_error(status));
            }
        }
        self.state.loaded(new);
        Ok(())
    }

    /// Read first when the table is unknown, so a write never overwrites an
    /// unread table.
    fn ensure_known(&mut self) -> Result<(), StoreError> {
        if self.state.is_known() {
            Ok(())
        } else {
            self.read_table()
        }
    }
}

impl PasscodeStore for MacKeychainStore {
    fn load(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, StoreError> {
        // Always re-read, so a later dialog answer counts.
        self.read_table()?;
        Ok(self.state.filtered(ids))
    }

    fn set(&mut self, id: Uuid, passcode: &str) -> Result<(), StoreError> {
        self.ensure_known()?;
        match self.state.with_set(id, passcode) {
            Some(new) => self.write_table(new),
            None => Err(StoreError::UnknownFormat),
        }
    }

    fn remove(&mut self, id: Uuid) -> Result<(), StoreError> {
        self.ensure_known()?;
        match self.state.with_removed(id) {
            Some(new) => self.write_table(new),
            None => Err(StoreError::UnknownFormat),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dev_profile_names_its_keychain_item_apart() {
        assert_eq!(service_in(false), "noriba");
        assert_eq!(service_in(true), "noriba-dev");
    }
}
