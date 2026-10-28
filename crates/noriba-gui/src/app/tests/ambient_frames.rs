//! #148: frames whose only cause is background output are deferred to the
//! ambient tick; this file holds the window-side cause bookkeeping tests.

use crate::app::App;
use crate::platform::FrameCause;

#[test]
fn test_window_records_wake_and_explicit() {
    let app = App::new_test_app().unwrap();
    let window = app.window();
    // Drop anything the construction itself asked for.
    let _ = window.take_frame_cause();

    window.test_note_wake();
    assert_eq!(
        window.take_frame_cause(),
        FrameCause {
            wake: true,
            explicit: false
        }
    );
    assert_eq!(window.take_frame_cause(), FrameCause::default());

    window.invalidate();
    assert_eq!(
        window.take_frame_cause(),
        FrameCause {
            wake: false,
            explicit: true
        }
    );
}
