//! #213: a link-refusal notice is shown as a temporary, error-toned header
//! label that expires by itself (a `StatusLabel` deadline asks for the frame).

use std::time::{Duration, Instant};

use noriba_gallery::widgets::StatusLabel;

use crate::app::App;
use crate::app::DeadlineKind;
use crate::widget_tree::WidgetNode;

fn header_label(app: &App) -> Option<StatusLabel> {
    app.last_tree.as_ref()?.nodes.iter().find_map(|n| match n {
        WidgetNode::MainTerminalContainer { status_label, .. } => status_label.clone(),
        _ => None,
    })
}

fn label_text(label: &StatusLabel) -> String {
    format!("{label:?}")
}

#[test]
fn test_header_notice_shows_in_failed_tone_and_arms_its_expiry() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_fake_session();
    app.state_mut()
        .push_notice("File not found: C:/nope/a.md".into());
    app.render().unwrap();

    let label = header_label(&app).expect("the notice is the header label");
    assert!(label_text(&label).contains("File not found: C:/nope/a.md"));
    assert!(label_text(&label).contains("Failed"));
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
    let shown = header_label(&app).map(|l| label_text(&l));
    assert!(!shown.unwrap_or_default().contains("gone soon"));
}
