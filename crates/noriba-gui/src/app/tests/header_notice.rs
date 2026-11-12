//! #213: a link-refusal notice is shown as a temporary, error-toned header
//! label that expires by itself (a `StatusLabel` deadline asks for the frame).

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{StatusLabel, StatusTone};

use crate::app::App;
use crate::app::DeadlineKind;
use crate::widget_tree::WidgetNode;

fn header_label(app: &App) -> Option<StatusLabel> {
    app.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
        WidgetNode::MainTerminalContainer { status_label, .. } => status_label.clone(),
        _ => None,
    })
}

#[test]
fn test_header_notice_shows_in_failed_tone_and_arms_its_expiry() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_fake_session();
    app.state_mut()
        .push_notice("File not found: C:/nope/a.md".into());
    app.render().unwrap();

    let label = header_label(&app).expect("the notice is the header label");
    assert_eq!(
        label,
        StatusLabel::plain("File not found: C:/nope/a.md", StatusTone::Failed)
    );
    assert!(app.state().toasts.is_empty(), "no toast card");

    let expires = app.state().active_notice.as_ref().unwrap().expires_at;
    let at = app
        .frame_deadlines
        .deadline_of(DeadlineKind::StatusLabel)
        .expect("the expiry arms a frame");
    assert!(at >= expires, "never before the notice expires");
    assert!(at <= expires + Duration::from_millis(500));
}

#[test]
fn test_header_notice_expires() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_fake_session();
    app.state_mut().push_notice("gone soon".into());
    // Pretend the notice is already past its time.
    app.state_mut().active_notice.as_mut().unwrap().expires_at =
        Instant::now() - Duration::from_millis(1);
    app.render().unwrap();
    assert!(
        app.last_tree
            .as_ref()
            .is_some_and(|t| t.nodes.iter().any(|n| matches!(
                n,
                WidgetNode::MainTerminalContainer {
                    active_terminal: Some(_),
                    ..
                }
            ))),
        "the active terminal's container is in the tree"
    );
    assert_ne!(
        header_label(&app),
        Some(StatusLabel::plain("gone soon", StatusTone::Failed))
    );
}
