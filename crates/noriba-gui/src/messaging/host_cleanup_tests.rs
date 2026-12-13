use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use super::*;

#[test]
fn the_work_runs_on_another_thread_and_the_wait_sees_it_end() {
    let t = Arc::new(Tracker::new());
    let (tx, rx) = mpsc::channel();
    assert!(t.spawn(
        (),
        move |()| tx.send(thread::current().id()).unwrap(),
        |()| {}
    ));
    assert_ne!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        thread::current().id()
    );
    assert!(t.wait(Duration::from_secs(2)));
    assert_eq!(t.running(), 0);
}

#[test]
fn the_exit_wait_is_bounded_while_a_cleanup_is_still_running() {
    let t = Arc::new(Tracker::new());
    let (release, hold) = mpsc::channel::<()>();
    t.spawn(
        (),
        move |()| {
            let _ = hold.recv_timeout(Duration::from_secs(5));
        },
        |()| {},
    );
    let started = Instant::now();
    assert!(
        !t.wait(Duration::from_millis(150)),
        "still running: not idle"
    );
    let took = started.elapsed();
    assert!(
        took >= Duration::from_millis(100),
        "waited the bound: {took:?}"
    );
    assert!(
        took < Duration::from_secs(1),
        "never past the bound: {took:?}"
    );
    assert_eq!(t.running(), 1);
    drop(release);
    assert!(t.wait(Duration::from_secs(2)), "ends once the work does");
}

#[test]
fn a_panicking_cleanup_still_counts_as_ended() {
    let t = Arc::new(Tracker::new());
    t.spawn(
        (),
        |()| panic!("cleanup panics (expected by the test)"),
        |()| {},
    );
    assert!(t.wait(Duration::from_secs(2)));
}

#[test]
fn a_failed_spawn_hands_the_work_back_to_detach_without_waiting() {
    let t = Arc::new(Tracker::new());
    set_cleanup_seams(CleanupSeams {
        fail_spawn: true,
        ..CleanupSeams::default()
    });
    let mut detached = None;
    let started = Instant::now();
    let spawned = t.spawn(7u32, |_| panic!("must not run"), |w| detached = Some(w));
    set_cleanup_seams(CleanupSeams::default());
    assert!(!spawned);
    assert_eq!(detached, Some(7), "the work survives the failed spawn");
    assert!(started.elapsed() < Duration::from_millis(100));
    assert_eq!(t.running(), 0, "a detached cleanup is not counted");
}
