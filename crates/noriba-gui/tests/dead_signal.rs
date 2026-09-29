//! v0.5.0-mac.5a (spec §4): a signal death reaches `TerminalStatus::Dead`,
//! the `SessionCrash` toast and the widget tree's `ToastData::Crash`.
//! OS-neutral: runs against the headless test `App` on both OSes.

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::ToastData;
use noriba_gui::app::App;
use noriba_gui::state::app_state::{AppState, ToastItem};
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::TerminalStatus;
use noriba_gui::widget_tree::{WidgetNode, build_widget_tree};
use noriba_pty::ProcessExitStatus;

fn segv() -> Option<String> {
    Some("Segmentation fault: 11".to_string())
}

#[test]
fn signal_death_is_recorded_on_dead_status_and_crash_toast() {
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
    assert_eq!(app.toasts().len(), 1);
    assert!(matches!(
        &app.toasts()[0],
        ToastItem::SessionCrash { terminal_id, exit_code: Some(1), signal, .. }
            if *terminal_id == tid && *signal == segv()
    ));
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
    assert!(matches!(
        &app.toasts()[0],
        ToastItem::SessionCrash {
            exit_code: Some(137),
            signal: None,
            ..
        }
    ));
}

#[test]
fn widget_tree_passes_the_signal_to_the_crash_toast_view() {
    let mut state = AppState::empty();
    let tid = TerminalId::new();
    state.toasts.push(ToastItem::SessionCrash {
        terminal_id: tid,
        terminal_name: "crashed".into(),
        exit_code: Some(1),
        signal: segv(),
    });

    let tree = build_widget_tree(&mut state, Rect::new(0.0, 0.0, 1280.0, 720.0), (8.0, 16.0));

    let toasts = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::ToastOverlay { toasts } => Some(toasts),
            _ => None,
        })
        .expect("toast overlay node");
    assert_eq!(
        toasts[0].data,
        ToastData::Crash {
            exit_code: Some(1),
            signal: segv(),
        }
    );
}
