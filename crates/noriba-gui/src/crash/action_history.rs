use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, atomic::AtomicBool};
use std::time::Instant;

use noriba_config::crash_report::{ActionEvent, ActionKind};

const ACTION_HISTORY_CAP: usize = 100;

pub struct ActionHistoryRing {
    inner: Mutex<VecDeque<ActionEvent>>,
    started_at: Instant,
    enabled: AtomicBool,
}

impl ActionHistoryRing {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(VecDeque::with_capacity(ACTION_HISTORY_CAP)),
            started_at: Instant::now(),
            enabled: AtomicBool::new(false),
        }
    }

    pub fn push(&self, kind: ActionKind) {
        // Fast path: if disabled, return early without locking
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }

        let timestamp_offset_ms = self.started_at.elapsed().as_millis() as u64;
        let event = ActionEvent {
            timestamp_offset_ms,
            kind,
        };

        let mut deque = self.inner.lock().unwrap();
        deque.push_back(event);

        // Enforce cap: pop oldest when full
        if deque.len() > ACTION_HISTORY_CAP {
            deque.pop_front();
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn drain_snapshot(&self) -> Vec<ActionEvent> {
        let deque = self.inner.lock().unwrap();
        deque.iter().cloned().collect()
    }
}

impl Default for ActionHistoryRing {
    fn default() -> Self {
        Self::new()
    }
}

unsafe impl Send for ActionHistoryRing {}
unsafe impl Sync for ActionHistoryRing {}
