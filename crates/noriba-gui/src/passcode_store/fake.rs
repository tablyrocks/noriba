//! #332: an in-memory `PasscodeStore` for tests (never a real credential store).
//!
//! Not behind `#[cfg(test)]`: `App::new_test_app` uses it too.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use super::{PasscodeStore, StoreError};

/// One call the store handled, in order. Only writes that went through are
/// recorded (a failed `set` / `remove` / `retain` leaves no entry); a
/// single-item reload before a write is recorded as `Load(0)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeCall {
    /// A `load`, with the number of ids requested.
    Load(usize),
    /// A `set` that stored this id.
    Set(Uuid),
    /// A `remove` of this id.
    Remove(Uuid),
    /// A `retain`, with the size of `keep`.
    Retain(usize),
}

#[derive(Default)]
struct FakeInner {
    entries: HashMap<Uuid, String>,
    calls: Vec<FakeCall>,
    load_failures: VecDeque<StoreError>,
    write_failure: Option<StoreError>,
    single_item: bool,
    /// Single-item mode only: the last `load` succeeded.
    known: bool,
}

/// A cloneable handle over shared state, so a test keeps a view of the store
/// it handed to a worker.
#[derive(Clone, Default)]
pub struct FakeStore {
    inner: Arc<Mutex<FakeInner>>,
}

impl FakeStore {
    /// An empty store in the default (per-entry) mode.
    pub fn new() -> Self {
        Self::default()
    }

    /// Model the macOS single item (spec §5.4): `set` / `remove` / `retain`
    /// re-run `load` first when the last `load` failed (or none ran yet), and
    /// fail without writing if that reload fails.
    pub fn single_item(self) -> Self {
        self.lock().single_item = true;
        self
    }

    /// Seed one entry without recording a call.
    pub fn with_entry(self, id: Uuid, passcode: &str) -> Self {
        self.lock().entries.insert(id, passcode.to_string());
        self
    }

    /// Queue a failure for a coming `load` (several can be queued).
    pub fn fail_next_load(&self, e: StoreError) {
        self.lock().load_failures.push_back(e);
    }

    /// Fail the next `set` / `remove` / `retain` once.
    pub fn fail_next_write(&self, e: StoreError) {
        self.lock().write_failure = Some(e);
    }

    /// A copy of every entry currently held.
    pub fn entries(&self) -> HashMap<Uuid, String> {
        self.lock().entries.clone()
    }

    /// The calls handled so far; see `FakeCall` for what is recorded.
    pub fn calls(&self) -> Vec<FakeCall> {
        self.lock().calls.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FakeInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Run before a write: single-item mode reloads an unknown table.
    fn prepare_write(&mut self) -> Result<(), StoreError> {
        let needs_reload = {
            let g = self.lock();
            g.single_item && !g.known
        };
        if needs_reload {
            self.load(&[])?;
        }
        if let Some(e) = self.lock().write_failure.take() {
            return Err(e);
        }
        Ok(())
    }
}

impl PasscodeStore for FakeStore {
    fn load(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, StoreError> {
        let mut g = self.lock();
        g.calls.push(FakeCall::Load(ids.len()));
        if let Some(e) = g.load_failures.pop_front() {
            g.known = false;
            return Err(e);
        }
        g.known = true;
        Ok(g.entries
            .iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(id, v)| (*id, v.clone()))
            .collect())
    }

    fn set(&mut self, id: Uuid, passcode: &str) -> Result<(), StoreError> {
        self.prepare_write()?;
        let mut g = self.lock();
        g.calls.push(FakeCall::Set(id));
        g.entries.insert(id, passcode.to_string());
        Ok(())
    }

    fn remove(&mut self, id: Uuid) -> Result<(), StoreError> {
        self.prepare_write()?;
        let mut g = self.lock();
        g.calls.push(FakeCall::Remove(id));
        g.entries.remove(&id);
        Ok(())
    }

    fn retain(&mut self, keep: &[Uuid]) -> Result<(), StoreError> {
        self.prepare_write()?;
        let mut g = self.lock();
        g.calls.push(FakeCall::Retain(keep.len()));
        g.entries.retain(|id, _| keep.contains(id));
        Ok(())
    }
}

impl std::fmt::Debug for FakeStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FakeStore {{ entries: {} }}", self.lock().entries.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn fake_set_then_load() {
        let mut s = FakeStore::new();
        s.set(id(1), "pw").unwrap();
        let got = s.load(&[id(1)]).unwrap();
        assert_eq!(got.get(&id(1)).map(String::as_str), Some("pw"));
    }

    #[test]
    fn load_returns_only_requested_ids() {
        let mut s = FakeStore::new()
            .with_entry(id(1), "a")
            .with_entry(id(2), "b");
        let got = s.load(&[id(2), id(3)]).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[&id(2)], "b");
    }

    #[test]
    fn fake_remove_missing_is_ok() {
        let mut s = FakeStore::new();
        assert_eq!(s.remove(id(9)), Ok(()));
    }

    #[test]
    fn retain_drops_unknown_ids() {
        let mut s = FakeStore::new()
            .with_entry(id(1), "a")
            .with_entry(id(2), "b");
        s.retain(&[id(1)]).unwrap();
        let e = s.entries();
        assert_eq!(e.len(), 1);
        assert!(e.contains_key(&id(1)));
    }

    #[test]
    fn failed_write_changes_nothing() {
        let mut s = FakeStore::new().with_entry(id(1), "a");
        s.fail_next_write(StoreError::Os(5));
        assert_eq!(s.set(id(2), "b"), Err(StoreError::Os(5)));
        let after_failure = s.entries();
        assert_eq!(after_failure.len(), 1);
        assert_eq!(after_failure[&id(1)], "a");
        assert_eq!(s.calls(), vec![], "a failed write is not recorded");
        assert_eq!(s.remove(id(1)), Ok(()), "the failure is returned once");
        assert!(s.entries().is_empty());

        let mut s2 = FakeStore::new().with_entry(id(1), "a");
        s2.fail_next_write(StoreError::Os(6));
        assert_eq!(s2.retain(&[]), Err(StoreError::Os(6)));
        assert_eq!(s2.entries().len(), 1);
    }

    #[test]
    fn single_item_mode_reloads_before_writing_after_a_failed_load() {
        let mut s = FakeStore::new().single_item();
        s.fail_next_load(StoreError::Denied);
        assert_eq!(s.load(&[id(1)]), Err(StoreError::Denied));
        assert_eq!(s.set(id(1), "pw"), Ok(()));
        assert_eq!(
            s.calls(),
            vec![FakeCall::Load(1), FakeCall::Load(0), FakeCall::Set(id(1))]
        );
    }

    #[test]
    fn single_item_mode_does_not_write_when_the_reload_fails() {
        let mut s = FakeStore::new().single_item().with_entry(id(1), "a");
        s.fail_next_load(StoreError::Denied);
        s.fail_next_load(StoreError::Denied);
        assert_eq!(s.load(&[id(1)]), Err(StoreError::Denied));
        assert_eq!(s.set(id(2), "b"), Err(StoreError::Denied));
        let e = s.entries();
        assert_eq!(e.len(), 1);
        assert_eq!(e[&id(1)], "a");
    }

    #[test]
    fn debug_never_prints_passcodes() {
        let s = FakeStore::new().with_entry(id(1), "hunter2");
        let text = format!("{s:?}");
        assert!(!text.contains("hunter2"));
        assert_eq!(text, "FakeStore { entries: 1 }");
    }
}
