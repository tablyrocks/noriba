//! v0.5.10: a preview card's held-back refresh asks for a `PreviewRefresh`
//! frame only on a backend that shows kept layer images (Direct2D); Metal
//! draws every card fresh, so a frame of its own would be wasted.

use std::time::{Duration, Instant};

use noriba_render::RenderBackend;

use crate::app::App;

#[test]
fn a_held_back_card_refresh_is_scheduled_only_when_the_backend_caches_layers() {
    let mut app = App::new_test_app().unwrap();
    let (tid, fake) = app.test_seed_fake_session();
    // #139: a carousel needs two rows.
    app.test_seed_fake_session_inactive();
    app.render().unwrap();
    let tree = app.last_tree.take().expect("a presented tree");
    // Start from a clean throttle so the timing below is exact.
    app.bump_render_epoch();
    let t0 = Instant::now();
    assert_eq!(
        app.plan_preview_cards(&tree, t0),
        None,
        "first plan refreshes"
    );
    assert!(
        app.test_preview_layer_request(tid).is_some(),
        "the card is planned"
    );
    fake.lock().unwrap().push_incoming(b"output");
    app.sessions.get_mut(&tid).unwrap().pump();
    let due = app.plan_preview_cards(&tree, t0 + Duration::from_millis(10));
    let caches = app.backend.caches_layers();
    #[cfg(target_os = "windows")]
    assert!(caches, "Direct2D keeps layer images");
    #[cfg(target_os = "macos")]
    assert!(!caches, "Metal draws every layer fresh");
    assert_eq!(due.is_some(), caches, "due = {due:?}");
}
