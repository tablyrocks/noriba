//! v0.5.2: OS notifications on macOS (spec §5). Task 8 fills this in.

use super::window::Window;
use crate::os_notify::{OsNotifyAvailability, OsNotifyCommand, UnavailableReason};

pub(crate) fn availability(_window: &Window) -> OsNotifyAvailability {
    OsNotifyAvailability::Unavailable(UnavailableReason::NotBundled)
}

pub(crate) fn queue(_window: &Window, _cmds: Vec<OsNotifyCommand>) {}
