//! The controller stops when the `demo sdd` command that started it is gone (#370).

use super::*;

const GONE: &str = "the demo sdd command that started this run is gone";
const LINE: &str = "The demo sdd command that started this run has ended; closing.";

/// A demo run (no Enter is ever sent, so a wait for Enter fails the test by name).
fn run_demo_watched(world: World, events: Vec<InputEvent>, gone: Gone) -> Ran {
    let (tx, rx) = inbox_of(events);
    // The sender lives until the run is over: an empty inbox must be a timeout.
    let ran = run_watched(world, rx, false, |_| {}, None, gone);
    drop(tx);
    ran
}

fn assert_stopped(ran: &Ran, failed_step: &str) {
    assert!(ran.exited(1), "{}", ran.out);
    let result = ran.result();
    assert!(!result.ok);
    let last = result.steps.last().unwrap();
    assert_eq!(last.name, failed_step);
    assert!(!last.ok);
    assert_eq!(last.detail, GONE);
    // Every agent tab is closed; only the controller's own tab is left.
    assert_eq!(ran.open, vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
    assert!(ran.out.contains(LINE), "{}", ran.out);
    assert!(!ran.out.contains("Press Enter"), "{}", ran.out);
    assert_eq!(
        ran.file("controller.log").lines().last(),
        Some("finished: FAIL")
    );
}

#[test]
fn an_origin_that_goes_while_a_reply_is_awaited_fails_the_step_and_cleans_up() {
    for check in [true, false] {
        let (_tx, rx) = inbox_of(Vec::new());
        // Three pacing checks, then the first slices of the wait for the worker.
        let ran = run_watched(World::new(), rx, check, |_| {}, None, Gone::AfterCalls(5));
        assert_stopped(&ran, "worker-ready-1");
        assert!(!ran.calls_of("terminal close").is_empty());
    }
}

#[test]
fn an_origin_that_goes_while_waiting_for_a_terminal_to_leave_the_list_fails_the_step() {
    let mut world = World::new();
    world.ghost = Some(REV1);
    let events = good_replies().into_iter().take(2).collect();
    // Six pacing checks and one per queued reply, so the ninth call is the first poll.
    let ran = run_demo_watched(world, events, Gone::AfterCalls(8));
    assert_stopped(&ran, "close-reviewer-1");
}

#[test]
fn an_origin_that_goes_during_the_pacing_fails_the_next_step_without_the_pause() {
    for check in [true, false] {
        let (_tx, rx) = inbox_of(Vec::new());
        let ran = run_watched(World::new(), rx, check, |_| {}, None, Gone::AfterCalls(0));
        assert_stopped(&ran, "open-worker");
        assert!(!ran.sleeps.contains(&Duration::from_millis(1500)));
        assert!(ran.calls_of("terminal open").is_empty());
    }
}

#[test]
fn an_origin_that_goes_as_soon_as_the_result_is_written_still_waits_for_enter() {
    let (tx, rx) = inbox_of(good_replies());
    let entered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hook: Box<dyn FnOnce() + Send> = {
        let entered = entered.clone();
        Box::new(move || {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                entered.store(true, std::sync::atomic::Ordering::SeqCst);
                let _ = tx.send(InputEvent::Enter);
            });
        })
    };
    let ran = run_watched(
        World::new(),
        rx,
        false,
        |_| {},
        Some(hook),
        Gone::AfterResult,
    );
    assert!(ran.exited(0), "{}", ran.out);
    assert!(
        entered.load(std::sync::atomic::Ordering::SeqCst),
        "it did not wait for Enter"
    );
    assert!(ran.result().ok);
    assert!(!ran.out.contains(LINE), "{}", ran.out);
}

#[test]
fn an_origin_that_goes_before_a_send_fails_that_step_without_sending() {
    // The second pacing check (before send-task) already sees the loss.
    let ran = run_demo_watched(World::new(), Vec::new(), Gone::AfterCalls(1));
    assert_stopped(&ran, "send-task");
    assert!(ran.calls_of("msg send").is_empty(), "{:?}", ran.calls);
}

#[test]
fn a_loss_first_seen_on_the_last_steps_never_leaves_a_passing_result() {
    // Whatever step the loss is first seen at, result.json, the log line, the
    // summary and the exit code agree. Late losses leave every step ok, since
    // a close cannot fail: the result must still say ok false.
    let mut late = 0;
    for n in 0..40 {
        // A run that never sees the loss passes and waits for Enter: press it.
        let (tx, rx) = inbox_of(good_replies());
        let hook: Box<dyn FnOnce() + Send> = Box::new(move || {
            let _ = tx.send(InputEvent::Enter);
        });
        let ran = run_watched(
            World::new(),
            rx,
            false,
            |_| {},
            Some(hook),
            Gone::AfterCalls(n),
        );
        if !ran.out.contains(LINE) {
            continue;
        }
        let result = ran.result();
        assert!(!result.ok, "n = {n}: {}", ran.out);
        assert!(ran.exited(1), "n = {n}");
        assert_eq!(ran.open, vec![OWN.to_string()], "n = {n}");
        assert_eq!(
            ran.file("controller.log").lines().last(),
            Some("finished: FAIL"),
            "n = {n}"
        );
        assert!(!ran.out.contains("PASS"), "n = {n}: {}", ran.out);
        if result.steps.len() == 12 && result.steps.iter().all(|s| s.ok) {
            late += 1;
            assert_eq!(result.error.as_deref(), Some(GONE), "n = {n}");
        }
    }
    assert!(late > 0, "no loss fell after the last step began");
}

#[test]
fn a_live_origin_changes_nothing() {
    let ran = run_check(World::new(), good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    assert!(!ran.out.contains(LINE), "{}", ran.out);
}
