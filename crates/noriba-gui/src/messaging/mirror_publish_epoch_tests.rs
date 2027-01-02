//! #357 Task 26: the stale check and the insert of a subscriber's input are one critical section under the `inputs`
//! lock, so an input racing a cutover is always drained and counted or refused and counted.

use std::sync::Arc;
use std::time::Duration;

use noriba_messaging::mirror::InputAction;

use super::super::guard::{ProjectGuard, SystemClock};
use super::super::remote_input::IncomingInput;
use super::MirrorPublishers;

fn input() -> IncomingInput {
    IncomingInput {
        subscriber: 1,
        host: "h".into(),
        instance: [0; 16],
        seq: 1,
        terminal: [0; 16],
        action: InputAction::Text("x".into()),
        epoch: 0,
    }
}

#[test]
fn an_input_that_reaches_the_lock_after_the_epoch_ended_is_refused_and_counted() {
    let project = ProjectGuard::new(Arc::new(SystemClock));
    let host_guard = project.for_host();
    let publishers = Arc::new(MirrorPublishers::new(Arc::new(|| {})));
    // The producer has entered `push_input` (it waits for the lock) when the cutover moves the guard on.
    let held = publishers.inputs.lock().unwrap();
    let producer = {
        let publishers = publishers.clone();
        std::thread::spawn(move || publishers.push_input(input(), &host_guard))
    };
    std::thread::sleep(Duration::from_millis(300));
    project.advance_epoch();
    drop(held);
    assert!(!producer.join().unwrap(), "refused, not queued");
    assert!(
        publishers.take_inputs().is_empty(),
        "nothing queued under the old epoch"
    );
    assert_eq!(project.status().epoch_discards, 1, "and counted");
}

#[test]
fn an_input_of_the_live_epoch_is_queued() {
    let project = ProjectGuard::new(Arc::new(SystemClock));
    let publishers = MirrorPublishers::new(Arc::new(|| {}));
    assert!(publishers.push_input(input(), &project.for_host()));
    assert_eq!(publishers.take_inputs().len(), 1);
    assert_eq!(project.status().epoch_discards, 0);
}
