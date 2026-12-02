//! #160: the residual "exit N in Ns" header label goes away 3 s after the
//! command finished by time alone, so a `StatusLabel` deadline asks for the
//! frame that drops it, in an unfocused window with no output too.

use std::time::{Duration, Instant};

use crate::app::App;
use crate::app::DeadlineKind;
use crate::state::session_status::SessionStatus;
use crate::widget_tree::WidgetNode;

/// The label is hidden once more than this has passed since the finish
/// (`RESIDUAL_FADE_AFTER` of `state::session_status`).
const FADE_AFTER: Duration = Duration::from_secs(3);

fn header_text(app: &App) -> Option<String> {
    app.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
        WidgetNode::MainTerminalContainer { status_label, .. } => {
            status_label.as_ref().map(|l| l.text())
        }
        _ => None,
    })
}

fn label_deadline(app: &App) -> Option<Instant> {
    app.frame_deadlines.deadline_of(DeadlineKind::StatusLabel)
}

/// An app whose active terminal finished a command `ago` before now.
fn finished_app(ago: Duration) -> (App, Instant) {
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    let finished_at = Instant::now() - ago;
    app.sessions
        .get_mut(&tid)
        .expect("the seeded session")
        .set_status(SessionStatus::Finished {
            exit_code: Some(0),
            duration: Duration::from_secs(21),
            command: None,
            finished_at,
        });
    (app, finished_at)
}

#[test]
fn the_exit_label_fades_at_its_deadline_in_an_unfocused_window_with_no_output() {
    let (mut app, finished_at) = finished_app(Duration::from_millis(1_000));
    app.set_window_focus(false);
    app.render().unwrap();
    assert_eq!(header_text(&app).as_deref(), Some("exit 0 in 21s"));
    let at = label_deadline(&app).expect("the exit label arms the frame that drops it");
    let fade = finished_at + FADE_AFTER;
    assert!(at > fade, "never while the label is still shown");
    assert!(
        at <= fade + Duration::from_millis(500),
        "soon after the 3 s: {:?}",
        at.duration_since(fade)
    );
    // The deadline wakes the window: once it is due a frame is drawn.
    while Instant::now() < at {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.frame_deadlines.due(Instant::now()));
    app.render().unwrap();
    assert_eq!(header_text(&app), None, "the exit label is gone");
    assert_eq!(label_deadline(&app), None, "nothing more to wait for");
}

#[test]
fn a_faded_exit_label_arms_no_deadline() {
    let (mut app, _) = finished_app(Duration::from_secs(10));
    app.set_window_focus(false);
    app.render().unwrap();
    assert_eq!(header_text(&app), None);
    assert_eq!(label_deadline(&app), None);
}
