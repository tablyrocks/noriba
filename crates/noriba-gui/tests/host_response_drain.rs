//! D19 regression: `App::render`'s Phase A must write back every session's
//! queued host-response bytes (DSR/CPR replies, etc.), not just the active
//! terminal's, and it must do so before the minimized gate and the
//! `SyncPending` early return — otherwise a background zsh session (whose
//! PROMPT_SP emits `ESC[6n` on every prompt) stalls forever waiting for a
//! reply it will never receive while inactive, `SyncPending`, or minimized.
//! Runs on both Windows and macOS against a headless test `App` with
//! `FakePty`-backed sessions (no real shell spawns).

use noriba_gui::app::App;

const DSR_CPR: &[u8] = b"\x1b[6n";
const CPR_REPLY: &[u8] = b"\x1b[1;1R";

#[test]
fn inactive_session_receives_cpr_reply_during_normal_render() {
    let mut app = App::new_test_app().unwrap();
    // Active session — untouched by this test, just establishes that the
    // "active-only" write-back path used to gate on this one existing.
    let (_active_tid, _active_fake) = app.test_seed_fake_session();
    let (_tid, fake) = app.test_seed_fake_session_inactive();

    fake.lock().unwrap().push_incoming(DSR_CPR);
    let _ = app.render();

    assert_eq!(
        fake.lock().unwrap().outgoing(),
        CPR_REPLY,
        "inactive session's DSR must be answered during Phase A"
    );
}

#[test]
fn inactive_session_receives_cpr_reply_while_active_session_is_sync_pending() {
    let mut app = App::new_test_app().unwrap();
    // Active session enters synchronized-output mode (DEC 2026h), which
    // makes `render` return `Err(AppError::SyncPending)` before Phase B —
    // but Phase A (including the write-back) must already have run.
    let (_active_tid, active_fake) = app.test_seed_fake_session();
    active_fake.lock().unwrap().push_incoming(b"\x1b[?2026h");
    let (_tid, fake) = app.test_seed_fake_session_inactive();

    fake.lock().unwrap().push_incoming(DSR_CPR);
    let result = app.render();

    assert!(
        result.is_err(),
        "active session's synchronized-output mode should trip SyncPending"
    );
    assert_eq!(
        fake.lock().unwrap().outgoing(),
        CPR_REPLY,
        "inactive session's DSR must still be answered while the active session is SyncPending"
    );
}

#[test]
fn inactive_session_receives_cpr_reply_while_window_minimized() {
    let mut app = App::new_test_app().unwrap();
    let (_active_tid, _active_fake) = app.test_seed_fake_session();
    let (_tid, fake) = app.test_seed_fake_session_inactive();

    app.set_window_minimized(true);
    fake.lock().unwrap().push_incoming(DSR_CPR);
    let _ = app.render();

    assert_eq!(
        fake.lock().unwrap().outgoing(),
        CPR_REPLY,
        "inactive session's DSR must be answered even while the window is minimized"
    );
}

#[test]
fn active_session_receives_cpr_reply_while_minimized() {
    // Also a regression: Gate 1 (minimized bypass) currently returns
    // `Ok(())` BEFORE reaching the old active-only write-back block, so
    // even the active session's DSR went unanswered while minimized.
    let mut app = App::new_test_app().unwrap();
    let (_tid, fake) = app.test_seed_fake_session();

    app.set_window_minimized(true);
    fake.lock().unwrap().push_incoming(DSR_CPR);
    let _ = app.render();

    assert_eq!(
        fake.lock().unwrap().outgoing(),
        CPR_REPLY,
        "active session's DSR must still be answered while minimized"
    );
}
