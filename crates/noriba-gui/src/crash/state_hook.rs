//! Placeholder for Task 10 (`StateSnapshotSource` trait + registry). Always
//! returns `None` until Task 10 replaces this body.

pub(crate) fn try_snapshot(
    _cfg: &super::CrashConfig,
) -> Option<noriba_config::crash_report::StateSnapshot> {
    None
}
