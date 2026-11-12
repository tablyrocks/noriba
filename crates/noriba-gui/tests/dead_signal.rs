//! v0.5.0-mac.5a (spec §4): a signal death reaches `TerminalStatus::Dead`,
//! and the header's dead-status label names the signal.
//! OS-neutral: runs against the headless test `App` on both OSes.

use noriba_gui::app::App;
use noriba_gui::state::project::TerminalStatus;
use noriba_pty::ProcessExitStatus;

fn segv() -> Option<String> {
    Some("Segmentation fault: 11".to_string())
}

#[test]
fn signal_death_is_recorded_on_dead_status() {
    let mut app = App::new_test_app().expect("test app");
    let (tid, _fake) = app.test_seed_fake_session();

    app.simulate_session_exit_status(
        tid,
        ProcessExitStatus {
            code: Some(1),
            success: false,
            signal: segv(),
        },
    );

    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(1),
            signal: segv(),
        })
    );
}

#[test]
fn plain_abnormal_exit_keeps_signal_none() {
    let mut app = App::new_test_app().expect("test app");
    let (tid, _fake) = app.test_seed_fake_session();

    app.simulate_session_exit(tid, Some(137), false);

    assert_eq!(
        app.terminal_status(tid),
        Some(TerminalStatus::Dead {
            exit_code: Some(137),
            signal: None,
        })
    );
}

/// Built through the session-badge pass, exactly as `render` draws it.
#[test]
fn header_label_names_the_signal() {
    use noriba_gallery::widgets::{LabelPart, StatusDot, StatusTone};
    use noriba_gui::widget_tree::WidgetNode;

    let mut app = App::new_test_app().expect("test app");
    let (tid, _fake) = app.test_seed_fake_session();
    app.simulate_session_exit_status(
        tid,
        ProcessExitStatus {
            code: Some(1),
            success: false,
            signal: segv(),
        },
    );

    let tree = app.test_build_widget_tree();
    let label = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::MainTerminalContainer { status_label, .. } => status_label.clone(),
            _ => None,
        })
        .expect("dead status label");
    assert_eq!(label.parts[0], LabelPart::Dot(StatusDot::Error));
    assert_eq!(label.text(), "Terminated by signal: Segmentation fault: 11");
    assert_eq!(label.tone, StatusTone::Failed);
}
