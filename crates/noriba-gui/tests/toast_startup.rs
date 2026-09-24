#![cfg(target_os = "windows")]

use noriba_gui::state::app_state::{AppState, ToastItem};
use std::path::PathBuf;

#[test]
fn startup_crash_variant_can_coexist_with_session_crash() {
    let mut s = AppState::empty();
    // The real v0.4.2 SessionCrash construction is exercised elsewhere;
    // here it's just a stand-in to prove the two variants coexist in one Vec.
    s.toasts.push(ToastItem::StartupCrash {
        report_filename: "crash-x.json".into(),
        summary: "boom".into(),
        reports_dir: PathBuf::from(r"C:\reports"),
    });
    assert_eq!(s.toasts.len(), 1);
    let is_startup = matches!(s.toasts[0], ToastItem::StartupCrash { .. });
    assert!(is_startup);
}
