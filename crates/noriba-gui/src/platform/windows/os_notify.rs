//! v0.5.2: OS notifications on Windows (spec §4). This file starts with
//! the test-window recorder and the `Window` entry points; the WinRT
//! toast host is added below it.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::HWND;

use super::Window;
use crate::os_notify::{OsNotifyAvailability, OsNotifyCommand};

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
        host_availability()
    }

    /// The only way App shows / removes OS notifications (spec §2).
    pub fn apply_os_notifications(&self, cmds: Vec<OsNotifyCommand>) {
        let recorded = recorder::with(self.hwnd(), |s| s.commands.extend(cmds.iter().cloned()));
        if recorded.is_none() {
            host_apply(self.hwnd(), cmds);
        }
    }

    /// Restore and bring noriba forward (or its open native modal).
    pub fn bring_to_front(&self) {
        super::single_instance::bring_to_front(self.hwnd());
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

/// Real windows before Task 6: nothing is shown.
fn host_availability() -> OsNotifyAvailability {
    OsNotifyAvailability::Unavailable(crate::os_notify::UnavailableReason::RegistrationFailed)
}

fn host_apply(_hwnd: HWND, _cmds: Vec<OsNotifyCommand>) {}
