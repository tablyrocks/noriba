//! v0.5.10 (spec §3 B): preview card grids are drawn through the Direct2D
//! layer store; a card whose size changed is redrawn at once, even while
//! its throttled refresh would otherwise show the kept image.
#![cfg(target_os = "windows")]

use std::time::Instant;

use noriba_gui::app::App;

/// Two sessions: the first seeded is the inactive one shown as a card.
fn app_with_a_card() -> (App, noriba_gui::state::ids::TerminalId) {
    let mut app = App::new_test_app().expect("test app");
    let card = app.test_seed_fake_session_with_pending_bytes(b"card\r\n");
    app.test_seed_fake_session_with_pending_bytes(b"main\r\n");
    app.test_pump_all_sessions();
    (app, card)
}

#[test]
fn an_unchanged_card_is_baked_once() {
    let (mut app, card) = app_with_a_card();
    let now = Instant::now();
    app.test_render_offscreen(1280, 800, 1.0, now, None)
        .expect("first render");
    assert!(app.test_preview_layer_request(card).is_some());
    let baked = app.test_layer_bake_count();
    assert!(baked >= 1, "the card grid was not drawn into a layer");
    app.test_render_offscreen(1280, 800, 1.0, now, None)
        .expect("second render");
    assert_eq!(app.test_layer_bake_count(), baked);
}

#[test]
fn a_resized_card_refreshes_immediately() {
    let (mut app, card) = app_with_a_card();
    let now = Instant::now();
    app.test_render_offscreen(1280, 800, 1.0, now, None)
        .expect("first render");
    let first = app.test_preview_layer_request(card).expect("card planned");
    let baked = app.test_layer_bake_count();
    // A wider window resizes the sessions (a new version) and the card;
    // at the same instant the throttle holds the refresh back ...
    app.test_render_offscreen(1600, 800, 1.0, now, None)
        .expect("resized render");
    let req = app.test_preview_layer_request(card).expect("card planned");
    assert_ne!(req.version, first.version, "the sessions were not resized");
    assert!(req.allow_stale, "the plan should be throttled here");
    // ... but the new card size is redrawn in this very frame.
    assert!(
        app.test_layer_bake_count() > baked,
        "the resized card was not redrawn"
    );
}
