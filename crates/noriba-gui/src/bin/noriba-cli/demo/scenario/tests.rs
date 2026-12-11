use super::*;
use crate::demo::message::{ready_status, review_status};
use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Instant;

/// A clock the fake stage moves by known amounts; nothing ever sleeps.
struct ManualClock {
    base: Instant,
    elapsed_ms: Cell<u64>,
}

impl ManualClock {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            elapsed_ms: Cell::new(0),
        }
    }

    fn advance(&self, ms: u64) {
        self.elapsed_ms.set(self.elapsed_ms.get() + ms);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        self.base + Duration::from_millis(self.elapsed_ms.get())
    }
}

/// What each Stage call costs on the manual clock. `before_step` is the demo
/// pacing, so it is the biggest and must never show up in a step's `ms`.
const PACING_MS: u64 = 1000;
const OPEN_MS: u64 = 100;
const AWAIT_MS: u64 = 250;
const CLOSE_MS: u64 = 40;

/// A scripted stage: records every call, answers from queues, and panics when a
/// queue runs dry (the scenario made a call the test did not expect).
struct FakeStage<'a> {
    clock: &'a ManualClock,
    calls: Vec<String>,
    opens: VecDeque<Result<String, String>>,
    sends: VecDeque<Result<(), String>>,
    replies: VecDeque<Result<String, String>>,
    closes: VecDeque<CloseOutcome>,
    unlists: VecDeque<Result<(), String>>,
    /// The names of the results `before_step` was given, one entry per call.
    seen: Vec<Vec<&'static str>>,
}

const W: &str = "worker-tid";
const R1: &str = "reviewer-1-tid";
const R2: &str = "reviewer-2-tid";

impl<'a> FakeStage<'a> {
    /// The script of a run in which everything goes right.
    fn happy(clock: &'a ManualClock) -> Self {
        Self {
            clock,
            calls: Vec::new(),
            opens: [Ok(W), Ok(R1), Ok(R2)]
                .map(|r| r.map(str::to_string))
                .into(),
            sends: [Ok(()), Ok(()), Ok(()), Ok(())].into(),
            replies: [
                Ok(ready_status(TASK, 1)),
                Ok(review_status(TASK, 1)),
                Ok(ready_status(TASK, 2)),
                Ok(review_status(TASK, 2)),
            ]
            .into(),
            closes: [
                CloseOutcome::Closed,
                CloseOutcome::Closed,
                CloseOutcome::Closed,
                CloseOutcome::AlreadyGone,
            ]
            .into(),
            unlists: [Ok(()), Ok(())].into(),
            seen: Vec::new(),
        }
    }
}

impl Stage for FakeStage<'_> {
    fn open(&mut self, kind: AgentKind) -> Result<String, String> {
        self.calls.push(format!("open:{}", role(kind)));
        self.clock.advance(OPEN_MS);
        self.opens.pop_front().expect("unexpected open")
    }

    fn send(&mut self, tid: &str, req: &DemoRequest) -> Result<(), String> {
        let what = match req {
            DemoRequest::Task { task } => format!("task {task}"),
            DemoRequest::Fix { task, round } => format!("fix {task} {round}"),
            DemoRequest::Review { task, round } => format!("review {task} {round}"),
        };
        self.calls.push(format!("send:{tid}:{what}"));
        self.sends.pop_front().expect("unexpected send")
    }

    fn await_reply(&mut self, from: &str, timeout: Duration) -> Result<String, String> {
        self.calls
            .push(format!("await:{from}:{}s", timeout.as_secs()));
        self.clock.advance(AWAIT_MS);
        self.replies.pop_front().expect("unexpected await")
    }

    fn close(&mut self, tid: &str) -> CloseOutcome {
        self.calls.push(format!("close:{tid}"));
        self.clock.advance(CLOSE_MS);
        self.closes.pop_front().expect("unexpected close")
    }

    fn wait_unlisted(&mut self, tids: &[&str], timeout: Duration) -> Result<(), String> {
        self.calls
            .push(format!("unlist:{}:{}s", tids.join(","), timeout.as_secs()));
        self.unlists.pop_front().expect("unexpected unlist")
    }

    fn before_step(&mut self, step: StepName, results: &[StepResult]) {
        self.seen
            .push(results.iter().map(|r| r.name.as_str()).collect());
        self.calls.push(format!("before:{}", step.as_str()));
        self.clock.advance(PACING_MS);
    }
}

fn run(stage: &mut FakeStage<'_>) -> Outcome {
    let clock = stage.clock;
    run_scenario_with(stage, clock)
}

fn names(o: &Outcome) -> Vec<&'static str> {
    o.steps.iter().map(|s| s.name.as_str()).collect()
}

fn last(o: &Outcome) -> &StepResult {
    o.steps.last().expect("at least one step ran")
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

const STEP_NAMES: [&str; 12] = [
    "open-worker",
    "send-task",
    "worker-ready-1",
    "open-reviewer-1",
    "review-1",
    "close-reviewer-1",
    "send-fix",
    "worker-ready-2",
    "open-reviewer-2",
    "review-2",
    "close-all",
    "close-again",
];

// --- StepName ---

#[test]
fn as_str_gives_the_twelve_spec_names() {
    let got: Vec<_> = StepName::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(got, STEP_NAMES);
}

#[test]
fn the_constants_are_the_spec_values() {
    assert_eq!(REPLY_TIMEOUT, Duration::from_secs(30));
    assert_eq!(UNLIST_TIMEOUT, Duration::from_secs(5));
    assert_eq!(TASK, "demo-1");
    assert_eq!(WORKER_ROLE, "demo-worker");
    assert_eq!(REVIEWER_ROLE, "demo-reviewer");
}

// --- the happy path ---

#[test]
fn the_happy_path_is_twelve_ok_steps_in_order_with_nothing_left_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    let o = run(&mut s);
    assert_eq!(names(&o), STEP_NAMES);
    assert!(o.steps.iter().all(|r| r.ok), "{:?}", o.steps);
    assert!(o.open_tids.is_empty(), "{:?}", o.open_tids);
}

#[test]
fn the_happy_path_makes_exactly_these_stage_calls() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    run(&mut s);
    assert_eq!(
        s.calls,
        [
            "before:open-worker",
            "open:demo-worker",
            "before:send-task",
            "send:worker-tid:task demo-1",
            "before:worker-ready-1",
            "await:worker-tid:30s",
            "before:open-reviewer-1",
            "open:demo-reviewer",
            "before:review-1",
            "send:reviewer-1-tid:review demo-1 1",
            "await:reviewer-1-tid:30s",
            "before:close-reviewer-1",
            "close:reviewer-1-tid",
            "unlist:reviewer-1-tid:5s",
            "before:send-fix",
            "send:worker-tid:fix demo-1 1",
            "before:worker-ready-2",
            "await:worker-tid:30s",
            "before:open-reviewer-2",
            "open:demo-reviewer",
            "before:review-2",
            "send:reviewer-2-tid:review demo-1 2",
            "await:reviewer-2-tid:30s",
            "before:close-all",
            "close:reviewer-2-tid",
            "close:worker-tid",
            "unlist:reviewer-2-tid,worker-tid:5s",
            "before:close-again",
            "close:reviewer-1-tid",
        ]
    );
}

#[test]
fn the_happy_path_details() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    let o = run(&mut s);
    let detail = |i: usize| o.steps[i].detail.as_str();
    assert_eq!(detail(0), W);
    assert_eq!(detail(2), ready_status(TASK, 1));
    assert_eq!(detail(3), R1);
    assert_eq!(detail(4), review_status(TASK, 1));
    assert_eq!(detail(7), ready_status(TASK, 2));
    assert_eq!(detail(8), R2);
    assert_eq!(detail(9), review_status(TASK, 2));
    assert_eq!(detail(11), "terminal not found, as expected");
}

#[test]
fn ms_is_the_clock_time_of_the_step_itself_without_the_pacing() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    let o = run(&mut s);
    let ms: Vec<u64> = o.steps.iter().map(|r| r.ms).collect();
    assert_eq!(
        ms,
        [
            OPEN_MS,
            0,
            AWAIT_MS,
            OPEN_MS,
            AWAIT_MS,
            CLOSE_MS,
            0,
            AWAIT_MS,
            OPEN_MS,
            AWAIT_MS,
            2 * CLOSE_MS,
            CLOSE_MS,
        ]
    );
}

// --- step 3 / 5 / 8 / 10: the reply ---

#[test]
fn a_wrong_status_at_step_3_stops_there_and_leaves_the_worker_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[0] = Ok("Status: PASS - demo-1 (Spec)".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..3]);
    assert!(!last(&o).ok);
    assert_eq!(
        last(&o).detail,
        "unexpected reply: Status: PASS - demo-1 (Spec)"
    );
    assert_eq!(o.open_tids, strs(&[W]));
    assert!(
        !s.calls
            .iter()
            .any(|c| c.starts_with("before:open-reviewer"))
    );
}

#[test]
fn the_first_non_empty_line_of_the_reply_is_compared_trimmed() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[0] = Ok(format!("\n  {}  \nsecond line", ready_status(TASK, 1)));
    let o = run(&mut s);
    assert!(o.steps[2].ok, "{:?}", o.steps[2]);
    assert_eq!(o.steps[2].detail, ready_status(TASK, 1));
}

#[test]
fn a_reply_with_extra_text_on_its_line_is_not_the_status() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[0] = Ok(format!("{} extra", ready_status(TASK, 1)));
    let o = run(&mut s);
    assert!(!last(&o).ok);
    assert!(last(&o).detail.starts_with("unexpected reply: "));
}

#[test]
fn an_empty_reply_is_unexpected() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[0] = Ok("  \n ".into());
    let o = run(&mut s);
    assert!(!last(&o).ok);
    assert_eq!(last(&o).detail, "unexpected reply: ");
}

#[test]
fn an_unexpected_reply_is_shown_without_control_characters() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[0] = Ok("bad\x1b[31m\u{202e}!".into());
    let o = run(&mut s);
    assert_eq!(last(&o).detail, "unexpected reply: bad[31m!");
}

#[test]
fn a_reply_error_at_step_3_is_the_detail() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[0] = Err("no reply from worker-tid within 30 s".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..3]);
    assert_eq!(last(&o).detail, "no reply from worker-tid within 30 s");
    assert_eq!(o.open_tids, strs(&[W]));
}

#[test]
fn a_timeout_at_step_5_leaves_the_worker_and_reviewer_1_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[1] = Err("timed out".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..5]);
    assert!(!last(&o).ok);
    assert_eq!(o.open_tids, strs(&[W, R1]));
}

#[test]
fn a_wrong_review_status_at_step_5_fails_with_the_line() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[1] = Ok(review_status(TASK, 2));
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..5]);
    assert_eq!(
        last(&o).detail,
        format!("unexpected reply: {}", review_status(TASK, 2))
    );
}

#[test]
fn step_8_wants_attempt_2() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[2] = Ok(ready_status(TASK, 1));
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..8]);
    assert_eq!(
        last(&o).detail,
        format!("unexpected reply: {}", ready_status(TASK, 1))
    );
    assert_eq!(o.open_tids, strs(&[W]));
}

#[test]
fn step_10_wants_round_2_pass() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[3] = Ok(review_status(TASK, 1));
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..10]);
    assert!(!last(&o).ok);
    assert_eq!(o.open_tids, strs(&[W, R2]));
}

// --- the sends ---

#[test]
fn a_send_failure_at_step_2_is_one_failed_step_without_retry_or_await() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.sends[0] = Err("exit 1: no matching destination".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..2]);
    assert_eq!(last(&o).detail, "exit 1: no matching destination");
    assert_eq!(s.calls.iter().filter(|c| c.starts_with("send:")).count(), 1);
    assert!(!s.calls.iter().any(|c| c.starts_with("await:")));
    assert_eq!(o.open_tids, strs(&[W]));
}

#[test]
fn a_send_failure_at_step_5_does_not_wait_for_a_reply() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.sends[1] = Err("exit 3: busy".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..5]);
    assert_eq!(last(&o).detail, "exit 3: busy");
    assert_eq!(
        s.calls.iter().filter(|c| c.starts_with("await:")).count(),
        1
    );
    assert_eq!(s.calls.iter().filter(|c| c.starts_with("send:")).count(), 2);
    assert_eq!(o.open_tids, strs(&[W, R1]));
}

#[test]
fn a_send_failure_at_step_7_is_not_retried_and_nothing_is_awaited_after_it() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.sends[2] = Err("exit 1: x".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..7]);
    assert_eq!(s.calls.iter().filter(|c| c.starts_with("send:")).count(), 3);
    assert_eq!(
        s.calls.iter().filter(|c| c.starts_with("await:")).count(),
        2
    );
    assert_eq!(o.open_tids, strs(&[W]));
}

#[test]
fn a_send_failure_at_step_10_does_not_wait_for_a_reply() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.sends[3] = Err("exit 1: x".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..10]);
    assert_eq!(
        s.calls.iter().filter(|c| c.starts_with("await:")).count(),
        3
    );
    assert_eq!(o.open_tids, strs(&[W, R2]));
}

// --- the opens ---

#[test]
fn an_open_failure_at_step_1_leaves_nothing_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.opens[0] = Err("exit 1: cannot open".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..1]);
    assert_eq!(last(&o).detail, "exit 1: cannot open");
    assert!(o.open_tids.is_empty());
}

#[test]
fn an_open_failure_at_step_4_leaves_only_the_worker() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.opens[1] = Err("exit 1: cannot open".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..4]);
    assert_eq!(o.open_tids, strs(&[W]));
}

#[test]
fn reviewer_2_with_the_tid_of_reviewer_1_fails_and_is_still_listed_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.opens[2] = Ok(R1.to_string());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..9]);
    assert!(!last(&o).ok);
    assert!(last(&o).detail.contains(R1), "{}", last(&o).detail);
    assert!(
        last(&o).detail.contains("reviewer 1"),
        "{}",
        last(&o).detail
    );
    // Reviewer 1 was closed at step 6; the reused TID is open again and the caller closes it.
    assert_eq!(o.open_tids, strs(&[W, R1]));
}

// --- step 6 ---

#[test]
fn step_6_closed_but_still_listed_fails_and_the_tid_is_no_longer_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.unlists[0] = Err("still listed after 5 s".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..6]);
    assert!(!last(&o).ok);
    assert_eq!(last(&o).detail, "still listed after 5 s");
    assert_eq!(o.open_tids, strs(&[W]));
}

#[test]
fn step_6_already_gone_fails_and_leaves_open_tids() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.closes[0] = CloseOutcome::AlreadyGone;
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..6]);
    assert!(!last(&o).ok);
    assert_eq!(
        last(&o).detail,
        "closed by itself before the controller closed it"
    );
    assert_eq!(o.open_tids, strs(&[W]));
    assert!(!s.calls.iter().any(|c| c.starts_with("unlist:")));
}

#[test]
fn step_6_failed_close_fails_and_keeps_the_tid_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.closes[0] = CloseOutcome::Failed("exit 1: busy".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..6]);
    assert!(!last(&o).ok);
    assert_eq!(last(&o).detail, "exit 1: busy");
    assert_eq!(o.open_tids, strs(&[W, R1]));
    assert!(!s.calls.iter().any(|c| c.starts_with("unlist:")));
}

// --- step 11 ---

#[test]
fn step_11_attempts_the_worker_even_when_closing_reviewer_2_failed() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.closes[1] = CloseOutcome::Failed("exit 1: busy".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..11]);
    assert!(!last(&o).ok);
    assert!(
        last(&o).detail.contains("exit 1: busy"),
        "{}",
        last(&o).detail
    );
    assert!(s.calls.contains(&"close:worker-tid".to_string()));
    assert_eq!(o.open_tids, strs(&[R2]));
    assert!(!s.calls.iter().any(|c| c.starts_with("unlist:reviewer-2")));
}

#[test]
fn step_11_a_failed_worker_close_keeps_only_the_worker_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.closes[2] = CloseOutcome::Failed("exit 1: busy".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..11]);
    assert!(!last(&o).ok);
    assert_eq!(o.open_tids, strs(&[W]));
}

#[test]
fn step_11_an_already_gone_terminal_fails_the_step_but_is_no_longer_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.closes[1] = CloseOutcome::AlreadyGone;
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..11]);
    assert!(!last(&o).ok);
    assert!(o.open_tids.is_empty(), "{:?}", o.open_tids);
}

#[test]
fn step_11_still_listed_after_closing_fails() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.unlists[1] = Err("still listed after 5 s".into());
    let o = run(&mut s);
    assert_eq!(names(&o), &STEP_NAMES[..11]);
    assert_eq!(last(&o).detail, "still listed after 5 s");
    assert!(o.open_tids.is_empty());
}

// --- step 12 ---

#[test]
fn step_12_closed_again_is_a_failure() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.closes[3] = CloseOutcome::Closed;
    let o = run(&mut s);
    assert_eq!(names(&o), STEP_NAMES);
    assert!(!last(&o).ok);
    assert!(o.steps[..11].iter().all(|r| r.ok));
    // Step 12 closes a tab that is already closed: a failure there must not
    // put a tab back on the list the caller closes.
    assert!(o.open_tids.is_empty(), "{:?}", o.open_tids);
}

#[test]
fn step_12_failed_is_a_failure() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.closes[3] = CloseOutcome::Failed("exit 1: busy".into());
    let o = run(&mut s);
    assert_eq!(names(&o), STEP_NAMES);
    assert!(!last(&o).ok);
    assert!(o.open_tids.is_empty(), "{:?}", o.open_tids);
    assert!(
        last(&o).detail.contains("exit 1: busy"),
        "{}",
        last(&o).detail
    );
}

#[test]
fn step_12_already_gone_is_the_only_success() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    let o = run(&mut s);
    assert!(last(&o).ok);
    assert_eq!(last(&o).detail, "terminal not found, as expected");
}

// --- the scenario touches only what it opened ---

#[test]
fn every_tid_the_scenario_uses_came_from_open() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    run(&mut s);
    for call in &s.calls {
        let tid = call
            .strip_prefix("send:")
            .or_else(|| call.strip_prefix("await:"))
            .or_else(|| call.strip_prefix("close:"))
            .map(|rest| rest.split(':').next().unwrap());
        if let Some(tid) = tid {
            assert!([W, R1, R2].contains(&tid), "{call}");
        }
    }
}

#[test]
fn before_step_is_called_once_per_step_in_order_and_only_for_steps_that_run() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[1] = Err("timed out".into());
    let o = run(&mut s);
    let before: Vec<&str> = s
        .calls
        .iter()
        .filter_map(|c| c.strip_prefix("before:"))
        .collect();
    assert_eq!(before, names(&o));
    assert_eq!(before, &STEP_NAMES[..5]);
}

#[test]
fn run_scenario_runs_the_same_steps_on_the_system_clock() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    let o = run_scenario(&mut s);
    assert_eq!(names(&o), STEP_NAMES);
    assert!(o.steps.iter().all(|r| r.ok));
    assert!(o.open_tids.is_empty());
}

#[test]
fn before_step_is_given_the_results_of_the_steps_before_it() {
    let clock = ManualClock::new();
    let mut s = FakeStage::happy(&clock);
    s.replies[1] = Err("timed out".into());
    run(&mut s);
    assert_eq!(s.seen.len(), 5);
    for (i, seen) in s.seen.iter().enumerate() {
        assert_eq!(seen.as_slice(), &STEP_NAMES[..i]);
    }
}
