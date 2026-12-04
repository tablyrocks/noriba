//! #332: the pure side of `MacKeychainStore` (spec §5.4), compiled on every OS
//! so its tests run everywhere. No keychain call lives here, and no value is
//! ever formatted.

use std::collections::HashMap;

use uuid::Uuid;

use super::StoreError;

/// errSecItemNotFound: the keychain item does not exist (an empty table).
pub const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;
/// errSecUserCanceled: the user answered the keychain dialog with Deny.
pub const ERR_SEC_USER_CANCELED: i32 = -128;

/// macOS OSStatus -> StoreError (spec §5.4): -128 errSecUserCanceled is
/// `Denied`, anything else is `Os(status)`.
pub fn status_to_error(status: i32) -> StoreError {
    if status == ERR_SEC_USER_CANCELED {
        StoreError::Denied
    } else {
        StoreError::Os(status)
    }
}

/// The single-item rule as pure state (spec §5.4): the table last read, or
/// `None` when the last read failed or never ran. A write is only computed
/// from a known table, so an unread table is never overwritten.
#[derive(Default)]
pub struct MacTableState {
    table: Option<HashMap<Uuid, String>>,
}

impl MacTableState {
    /// After a successful read (or -25300 = an empty table).
    pub fn loaded(&mut self, t: HashMap<Uuid, String>) {
        self.table = Some(t);
    }

    /// After a failed read: the next write must read again first.
    pub fn forget(&mut self) {
        self.table = None;
    }

    pub fn is_known(&self) -> bool {
        self.table.is_some()
    }

    /// A copy with `id` set; `None` when the table is not known.
    pub fn with_set(&self, id: Uuid, passcode: &str) -> Option<HashMap<Uuid, String>> {
        let mut t = self.table.clone()?;
        t.insert(id, passcode.to_string());
        Some(t)
    }

    /// A copy without `id`; `None` when the table is not known.
    pub fn with_removed(&self, id: Uuid) -> Option<HashMap<Uuid, String>> {
        let mut t = self.table.clone()?;
        t.remove(&id);
        Some(t)
    }

    /// A copy holding only the ids in `keep`; `None` when the table is not known.
    pub fn with_retained(&self, keep: &[Uuid]) -> Option<HashMap<Uuid, String>> {
        let mut t = self.table.clone()?;
        t.retain(|id, _| keep.contains(id));
        Some(t)
    }

    /// The known table restricted to `ids` (empty when the table is unknown).
    pub fn filtered(&self, ids: &[Uuid]) -> HashMap<Uuid, String> {
        match &self.table {
            Some(t) => ids
                .iter()
                .filter_map(|id| t.get(id).map(|v| (*id, v.clone())))
                .collect(),
            None => HashMap::new(),
        }
    }

    /// Whether `new` equals the known table (a write would change nothing).
    pub fn same_as(&self, new: &HashMap<Uuid, String>) -> bool {
        self.table.as_ref() == Some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn known(entries: &[(u128, &str)]) -> MacTableState {
        let mut s = MacTableState::default();
        s.loaded(
            entries
                .iter()
                .map(|(n, p)| (id(*n), p.to_string()))
                .collect(),
        );
        s
    }

    #[test]
    fn status_minus_128_is_denied() {
        assert_eq!(status_to_error(-128), StoreError::Denied);
    }

    #[test]
    fn status_other_is_os() {
        assert_eq!(status_to_error(-25293), StoreError::Os(-25293));
        assert_eq!(status_to_error(-34018), StoreError::Os(-34018));
    }

    #[test]
    fn unknown_table_refuses_writes() {
        let s = MacTableState::default();
        assert!(!s.is_known());
        assert!(s.with_set(id(1), "a").is_none());
        assert!(s.with_removed(id(1)).is_none());
        assert!(s.with_retained(&[id(1)]).is_none());
    }

    #[test]
    fn after_forget_writes_are_refused_again() {
        let mut s = known(&[(1, "a")]);
        assert!(s.with_set(id(2), "b").is_some());
        s.forget();
        assert!(!s.is_known());
        assert!(s.with_set(id(2), "b").is_none());
        assert!(s.with_removed(id(1)).is_none());
        assert!(s.with_retained(&[]).is_none());
    }

    #[test]
    fn with_set_adds_and_replaces() {
        let s = known(&[(1, "a")]);
        let added = s.with_set(id(2), "b").unwrap();
        assert_eq!(added.len(), 2);
        assert_eq!(added[&id(1)], "a");
        assert_eq!(added[&id(2)], "b");
        let replaced = s.with_set(id(1), "z").unwrap();
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[&id(1)], "z");
    }

    #[test]
    fn with_removed_drops_only_that_id() {
        let s = known(&[(1, "a"), (2, "b")]);
        let t = s.with_removed(id(1)).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[&id(2)], "b");
        // A missing id changes nothing.
        assert!(s.same_as(&s.with_removed(id(9)).unwrap()));
    }

    #[test]
    fn with_retained_keeps_only_keep() {
        let s = known(&[(1, "a"), (2, "b"), (3, "c")]);
        let t = s.with_retained(&[id(1), id(3), id(9)]).unwrap();
        assert_eq!(t.len(), 2);
        assert!(t.contains_key(&id(1)) && t.contains_key(&id(3)));
    }

    #[test]
    fn filtered_returns_requested_ids_only() {
        let s = known(&[(1, "a"), (2, "b")]);
        let t = s.filtered(&[id(2), id(9)]);
        assert_eq!(t.len(), 1);
        assert_eq!(t[&id(2)], "b");
        assert!(MacTableState::default().filtered(&[id(1)]).is_empty());
    }
}
