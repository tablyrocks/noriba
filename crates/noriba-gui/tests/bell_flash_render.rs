#![cfg(target_os = "windows")]

use noriba_gui::app::{App, BellFlashAnim};
use std::time::{Duration, Instant};

#[test]
fn bell_flash_anim_alpha_math() {
    let now = Instant::now();
    let anim = BellFlashAnim {
        start_time: now,
        duration_ms: 120,
    };

    // At elapsed = 0ms, alpha is 0.25
    let alpha_0 = anim.alpha_at(now);
    assert_eq!(alpha_0, Some(0.25));

    // At elapsed = 60ms, alpha is 0.125
    let alpha_60 = anim.alpha_at(now + Duration::from_millis(60));
    assert_eq!(alpha_60, Some(0.125));

    // At elapsed >= 120ms, animation is completed (returns None)
    let alpha_120 = anim.alpha_at(now + Duration::from_millis(120));
    assert_eq!(alpha_120, None);

    let alpha_150 = anim.alpha_at(now + Duration::from_millis(150));
    assert_eq!(alpha_150, None);
}

#[test]
fn bell_flash_render_lifecycle_clears_expired_flash() {
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");

    // Active flash animation: kept during render
    app.bell_flash = Some(BellFlashAnim {
        start_time: Instant::now(),
        duration_ms: 120,
    });
    app.render().expect("render should succeed");
    assert!(app.bell_flash.is_some());

    // Expired flash animation: cleared to None during render
    app.bell_flash = Some(BellFlashAnim {
        start_time: Instant::now() - Duration::from_millis(150),
        duration_ms: 120,
    });
    app.render().expect("render should succeed");
    assert!(app.bell_flash.is_none());
}
