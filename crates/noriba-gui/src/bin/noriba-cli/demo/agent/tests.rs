use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::message::{ready_status, review_status};
use crate::demo::test_support::ScriptedRunner;
use std::cell::Cell;
use std::sync::mpsc;

const CTRL: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
const OTHER: &str = "6f61aa13-6783-47a2-a813-9cf1a7d5fc47";

fn cfg(kind: AgentKind, idle_limit: Duration) -> AgentConfig {
    AgentConfig {
        kind,
        controller: CTRL.to_string(),
        paced: false,
        idle_limit,
    }
}

/// A delivery as the terminal reads it: header line, then the body.
fn delivery(id: &str, body: &str) -> String {
    format!("[noriba msg from fmv@host {id}]\n{body}")
}

const TASK: &str = "Task demo-1: do it.\ndemo: kind=task task=demo-1";
const FIX: &str = "Fix demo-1 round 1: do it.\ndemo: kind=fix task=demo-1 round=1";

fn review(round: u32) -> String {
    format!("Review demo-1.\ndemo: kind=review task=demo-1 round={round}")
}

fn ok(stdout: &str) -> CliOutput {
    CliOutput {
        code: 0,
        stdout: stdout.to_string(),
        stderr: String::new(),
    }
}

fn fail(stderr: &str) -> CliOutput {
    CliOutput {
        code: 1,
        stdout: String::new(),
        stderr: stderr.to_string(),
    }
}

// --- AgentState::on_message ---

fn action(state: &mut AgentState, kind: AgentKind, text: &str) -> AgentAction {
    state.on_message(&cfg(kind, Duration::from_secs(1)), text)
}

#[test]
fn a_worker_counts_its_attempts() {
    let mut s = AgentState::default();
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery(CTRL, TASK)),
        AgentAction::Reply(ready_status("demo-1", 1))
    );
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery(CTRL, FIX)),
        AgentAction::Reply(ready_status("demo-1", 2))
    );
}

#[test]
fn a_reviewer_answers_by_round() {
    let mut s = AgentState::default();
    assert_eq!(
        action(&mut s, AgentKind::Reviewer, &delivery(CTRL, &review(1))),
        AgentAction::Reply(review_status("demo-1", 1))
    );
    assert_eq!(
        action(&mut s, AgentKind::Reviewer, &delivery(CTRL, &review(2))),
        AgentAction::Reply(review_status("demo-1", 2))
    );
}

#[test]
fn the_wrong_kind_of_request_is_ignored_and_not_counted() {
    let mut s = AgentState::default();
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery(CTRL, &review(1))),
        AgentAction::Ignore("not a worker request")
    );
    assert_eq!(
        action(&mut s, AgentKind::Reviewer, &delivery(CTRL, TASK)),
        AgentAction::Ignore("not a reviewer request")
    );
    assert_eq!(
        action(&mut s, AgentKind::Reviewer, &delivery(CTRL, FIX)),
        AgentAction::Ignore("not a reviewer request")
    );
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery(CTRL, TASK)),
        AgentAction::Reply(ready_status("demo-1", 1))
    );
}

#[test]
fn a_foreign_sender_is_ignored_and_not_counted() {
    let mut s = AgentState::default();
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery(OTHER, TASK)),
        AgentAction::Ignore("not from the controller")
    );
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery(CTRL, TASK)),
        AgentAction::Reply(ready_status("demo-1", 1))
    );
}

#[test]
fn a_header_without_an_id_is_not_the_controller() {
    let mut s = AgentState::default();
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery("-", TASK)),
        AgentAction::Ignore("not from the controller")
    );
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery("not-a-uuid", TASK)),
        AgentAction::Ignore("not from the controller")
    );
}

#[test]
fn text_without_a_header_is_ignored() {
    let mut s = AgentState::default();
    assert_eq!(
        action(&mut s, AgentKind::Worker, TASK),
        AgentAction::Ignore("no sender header")
    );
}

#[test]
fn a_body_without_a_demo_line_is_ignored() {
    let mut s = AgentState::default();
    assert_eq!(
        action(&mut s, AgentKind::Worker, &delivery(CTRL, "hello there")),
        AgentAction::Ignore("no demo line")
    );
    assert_eq!(
        action(
            &mut s,
            AgentKind::Worker,
            &delivery(CTRL, "demo: kind=task")
        ),
        AgentAction::Ignore("no demo line")
    );
}

#[test]
fn the_header_id_may_be_upper_case() {
    let mut s = AgentState::default();
    assert_eq!(
        action(
            &mut s,
            AgentKind::Worker,
            &delivery(&CTRL.to_uppercase(), TASK)
        ),
        AgentAction::Reply(ready_status("demo-1", 1))
    );
}

// --- the loop ---

/// Real time, short tick: for tests that do not age the idle limit.
fn sys_timing() -> Timing<'static> {
    Timing {
        tick: Duration::from_millis(20),
        thinking: Duration::ZERO,
        spinner_step: Duration::from_millis(10),
        clock: &SystemClock,
    }
}

/// A clock that moves `step` forward on every reading and never sleeps, so the
/// idle limit and the tick age with the loop's own work, not with real time.
struct StepClock {
    base: Instant,
    reads: Cell<u32>,
    step: Duration,
}

impl StepClock {
    fn new(step_ms: u64) -> Self {
        Self {
            base: Instant::now(),
            reads: Cell::new(0),
            step: Duration::from_millis(step_ms),
        }
    }
}

impl Clock for StepClock {
    fn now(&self) -> Instant {
        self.reads.set(self.reads.get() + 1);
        self.base + self.step * self.reads.get()
    }
}

fn step_timing(clock: &StepClock) -> Timing<'_> {
    Timing {
        clock,
        ..sys_timing()
    }
}

/// `msg list` shows the controller, a `msg send` is answered by `send_answer`.
fn listing_runner(
    send_answer: impl Fn() -> CliOutput,
) -> ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput> {
    ScriptedRunner::new(move |args, _| match args.get(1).map(String::as_str) {
        Some("list") => ok(&format!("{CTRL}  fmv  host  1234\n")),
        Some("send") => send_answer(),
        other => panic!("unexpected call: {other:?}"),
    })
}

struct Ran {
    code: u8,
    shown: String,
}

fn run_loop(
    kind: AgentKind,
    idle_limit: Duration,
    events: Vec<InputEvent>,
    runner: &dyn CliRunner,
) -> Ran {
    run_loop_with(kind, idle_limit, events, runner, sys_timing())
}

/// `run_loop` on a `StepClock` of `step_ms` per reading.
fn run_stepped(
    kind: AgentKind,
    idle_limit: Duration,
    events: Vec<InputEvent>,
    runner: &dyn CliRunner,
    step_ms: u64,
) -> Ran {
    let clock = StepClock::new(step_ms);
    run_loop_with(kind, idle_limit, events, runner, step_timing(&clock))
}

/// Feeds `events` and runs the loop; the sender stays alive until it returns,
/// so only the loop's own exits end it.
fn run_loop_with(
    kind: AgentKind,
    idle_limit: Duration,
    events: Vec<InputEvent>,
    runner: &dyn CliRunner,
    timing: Timing<'_>,
) -> Ran {
    let (tx, rx) = mpsc::channel();
    for e in events {
        tx.send(e).unwrap();
    }
    let mut buf = Vec::new();
    let code = agent_loop(cfg(kind, idle_limit), rx, runner, &mut buf, timing);
    drop(tx);
    Ran {
        code,
        shown: String::from_utf8(buf).expect("utf-8 output"),
    }
}

fn msg(text: String) -> InputEvent {
    InputEvent::Message(text)
}

fn sends(
    r: &ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput>,
) -> Vec<(String, String)> {
    r.calls()
        .into_iter()
        .filter(|(args, _)| args.get(1).map(String::as_str) == Some("send"))
        .map(|(args, stdin)| {
            assert_eq!(
                args,
                ["msg", "send", CTRL, "-"],
                "send goes to the controller"
            );
            (args[2].clone(), stdin.expect("the text goes on stdin"))
        })
        .collect()
}

#[test]
fn it_says_it_is_waiting_first() {
    let r = listing_runner(|| ok(""));
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![InputEvent::Interrupt],
        &r,
    );
    assert!(
        ran.shown
            .starts_with("[demo-worker] waiting for a message...\n"),
        "{:?}",
        ran.shown
    );
    let ran = run_loop(
        AgentKind::Reviewer,
        Duration::from_secs(5),
        vec![InputEvent::Interrupt],
        &r,
    );
    assert!(
        ran.shown
            .starts_with("[demo-reviewer] waiting for a message...\n"),
        "{:?}",
        ran.shown
    );
}

#[test]
fn each_accepted_message_gets_one_send_with_the_exact_status() {
    let r = listing_runner(|| ok(""));
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![
            msg(delivery(CTRL, TASK)),
            msg(delivery(CTRL, FIX)),
            InputEvent::Interrupt,
        ],
        &r,
    );
    assert_eq!(ran.code, 130);
    assert_eq!(
        sends(&r),
        vec![
            (CTRL.to_string(), ready_status("demo-1", 1)),
            (CTRL.to_string(), ready_status("demo-1", 2)),
        ]
    );
    assert!(
        ran.shown
            .contains(&format!("replied: {}", ready_status("demo-1", 1))),
        "{}",
        ran.shown
    );
}

#[test]
fn an_ignored_message_sends_nothing_and_says_why() {
    let r = listing_runner(|| ok(""));
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![
            msg(delivery(OTHER, TASK)),
            msg("no header".to_string()),
            msg(delivery(CTRL, "hello")),
            InputEvent::Interrupt,
        ],
        &r,
    );
    assert_eq!(ran.code, 130);
    assert!(sends(&r).is_empty());
    assert!(
        ran.shown.contains("ignored: not from the controller"),
        "{}",
        ran.shown
    );
    assert!(
        ran.shown
            .contains(&format!("ignored: not from the controller ({OTHER})")),
        "the foreign sender is named: {}",
        ran.shown
    );
    assert!(
        ran.shown.contains("ignored: no sender header"),
        "{}",
        ran.shown
    );
    assert!(ran.shown.contains("ignored: no demo line"), "{}", ran.shown);
}

#[test]
fn it_exits_0_when_the_controller_is_missing_from_two_lists_in_a_row() {
    let r = ScriptedRunner::new(|_, _| ok(&format!("{OTHER}  x  host  1\n")));
    let ran = run_loop(AgentKind::Worker, Duration::from_secs(5), vec![], &r);
    assert_eq!(ran.code, 0);
    assert_eq!(r.calls().len(), 2, "exactly two lists, not one");
    assert!(ran.shown.contains("controller left"), "{}", ran.shown);
    // The first miss is only a dim note.
    assert!(ran.shown.contains("not listed"), "{}", ran.shown);
}

#[test]
fn one_missing_row_does_not_end_the_agent() {
    let n = Cell::new(0);
    let r = ScriptedRunner::new(|_, _| {
        n.set(n.get() + 1);
        // absent, present, absent, present, ...: never two misses in a row.
        if n.get() % 2 == 1 {
            ok(&format!("{OTHER}  x  host  1\n"))
        } else {
            ok(&format!("{CTRL}  fmv  host  1\n"))
        }
    });
    let ran = run_stepped(
        AgentKind::Worker,
        Duration::from_millis(600),
        vec![],
        &r,
        10,
    );
    assert_eq!(ran.code, 1, "only the idle limit ends it: {}", ran.shown);
    assert!(!ran.shown.contains("controller left"), "{}", ran.shown);
    assert!(ran.shown.contains("not listed"), "{}", ran.shown);
    assert!(r.calls().len() >= 4);
}

#[test]
fn a_failed_list_between_two_misses_is_not_a_miss_and_does_not_clear_one() {
    let n = Cell::new(0);
    let r = ScriptedRunner::new(|_, _| {
        n.set(n.get() + 1);
        // absent, fail, absent: the fail neither counts nor resets, so two misses.
        if n.get() == 2 {
            fail("busy")
        } else {
            ok(&format!("{OTHER}  x  host  1\n"))
        }
    });
    let ran = run_loop(AgentKind::Worker, Duration::from_secs(5), vec![], &r);
    assert_eq!(ran.code, 0, "{}", ran.shown);
    assert_eq!(r.calls().len(), 3, "absent, fail, absent");
    assert!(ran.shown.contains("controller left"), "{}", ran.shown);
}

#[test]
fn a_failed_list_before_the_first_miss_is_not_a_miss() {
    let n = Cell::new(0);
    let r = ScriptedRunner::new(|_, _| {
        n.set(n.get() + 1);
        // fail, absent, present forever: the fail is no miss, so one miss only.
        match n.get() {
            1 => fail("busy"),
            2 => ok(&format!("{OTHER}  x  host  1\n")),
            _ => ok(&format!("{CTRL}  fmv  host  1\n")),
        }
    });
    let ran = run_stepped(
        AgentKind::Worker,
        Duration::from_millis(600),
        vec![],
        &r,
        10,
    );
    assert_eq!(ran.code, 1, "only the idle limit ends it: {}", ran.shown);
    assert!(!ran.shown.contains("controller left"), "{}", ran.shown);
}

#[test]
fn it_exits_0_when_the_controller_leaves_later() {
    let n = Cell::new(0);
    let r = ScriptedRunner::new(|_, _| {
        n.set(n.get() + 1);
        if n.get() < 3 {
            ok(&format!("{CTRL}  fmv  host  1\n"))
        } else {
            ok("")
        }
    });
    let ran = run_loop(AgentKind::Worker, Duration::from_secs(5), vec![], &r);
    assert_eq!(ran.code, 0);
    assert_eq!(r.calls().len(), 4, "two present, then two misses");
}

#[test]
fn it_exits_1_after_the_idle_limit() {
    let r = listing_runner(|| ok(""));
    let ran = run_stepped(
        AgentKind::Worker,
        Duration::from_millis(300),
        vec![],
        &r,
        10,
    );
    assert_eq!(ran.code, 1);
    assert!(ran.shown.contains("idle"), "{}", ran.shown);
}

/// Foreign messages do not keep the agent alive: they never reset the idle limit.
#[test]
fn a_flood_of_ignored_messages_does_not_reset_the_idle_limit() {
    let r = listing_runner(|| ok(""));
    let events = (0..50).map(|_| msg(delivery(OTHER, TASK))).collect();
    let ran = run_stepped(
        AgentKind::Worker,
        Duration::from_millis(200),
        events,
        &r,
        10,
    );
    assert_eq!(ran.code, 1);
    assert!(sends(&r).is_empty());
    // The limit ran out while foreign messages were still queued: had they
    // reset it, all 50 would have been read first.
    let read = ran
        .shown
        .matches("ignored: not from the controller")
        .count();
    assert!(read < 50, "{read} foreign messages were read");
}

/// A bare Enter in the agent's tab is neither a request nor a sign of life.
#[test]
fn enter_keys_neither_reset_the_idle_limit_nor_show_nor_send_anything() {
    let r = listing_runner(|| ok(""));
    let mut events: Vec<InputEvent> = (0..50).map(|_| InputEvent::Enter).collect();
    // A visible sentinel: had the Enters reset the limit, all 50 and this one
    // would have been read before it ran out.
    events.push(InputEvent::Oversized);
    let ran = run_stepped(
        AgentKind::Worker,
        Duration::from_millis(200),
        events,
        &r,
        10,
    );
    assert_eq!(ran.code, 1);
    assert!(sends(&r).is_empty());
    assert!(ran.shown.contains("idle for"), "{}", ran.shown);
    assert!(
        !ran.shown.contains("over the size limit"),
        "all Enters were read: {}",
        ran.shown
    );
    assert!(!ran.shown.contains("ignored"), "{}", ran.shown);
}

#[test]
fn an_accepted_message_resets_the_idle_limit() {
    let r = listing_runner(|| ok(""));
    let events = (0..30).map(|_| msg(delivery(CTRL, TASK))).collect();
    let ran = run_stepped(
        AgentKind::Worker,
        Duration::from_millis(400),
        events,
        &r,
        10,
    );
    assert_eq!(ran.code, 1);
    // Reading 30 messages takes far more fake time than the limit, so every
    // one was answered only if each accepted message reset it.
    assert_eq!(sends(&r).len(), 30);
}

#[test]
fn ctrl_c_exits_130() {
    let r = listing_runner(|| ok(""));
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![InputEvent::Interrupt],
        &r,
    );
    assert_eq!(ran.code, 130);
}

#[test]
fn an_oversized_message_is_a_warning_and_the_loop_goes_on() {
    let r = listing_runner(|| ok(""));
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![
            InputEvent::Oversized,
            msg(delivery(CTRL, TASK)),
            InputEvent::Interrupt,
        ],
        &r,
    );
    assert_eq!(ran.code, 130);
    assert!(ran.shown.contains("size limit"), "{}", ran.shown);
    assert_eq!(sends(&r).len(), 1);
}

#[test]
fn a_failed_send_is_shown_and_never_resent() {
    let attempt = std::cell::Cell::new(0);
    let r = listing_runner(|| {
        attempt.set(attempt.get() + 1);
        if attempt.get() == 1 {
            fail("no matching destination")
        } else {
            ok("")
        }
    });
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![
            msg(delivery(CTRL, TASK)),
            msg(delivery(CTRL, FIX)),
            InputEvent::Interrupt,
        ],
        &r,
    );
    assert_eq!(ran.code, 130);
    // One send per message, the first failure not retried; the second message still answered.
    assert_eq!(
        sends(&r),
        vec![
            (CTRL.to_string(), ready_status("demo-1", 1)),
            (CTRL.to_string(), ready_status("demo-1", 2)),
        ]
    );
    assert!(
        ran.shown
            .contains("reply failed: exit 1: no matching destination"),
        "{}",
        ran.shown
    );
}

#[test]
fn three_failed_lists_in_a_row_end_the_agent_with_1() {
    let r = ScriptedRunner::new(|_, _| fail("cannot communicate with noriba"));
    let ran = run_loop(AgentKind::Worker, Duration::from_secs(5), vec![], &r);
    assert_eq!(ran.code, 1);
    assert_eq!(r.calls().len(), 3);
    assert!(
        ran.shown.contains("cannot communicate with noriba"),
        "{}",
        ran.shown
    );
}

#[test]
fn a_list_failure_counts_only_when_consecutive() {
    let n = Cell::new(0);
    let r = ScriptedRunner::new(|_, _| {
        n.set(n.get() + 1);
        // fail, fail, ok, fail, fail, ok, ...
        if n.get() % 3 == 0 {
            ok(&format!("{CTRL}  fmv  host  1\n"))
        } else {
            fail("busy")
        }
    });
    let ran = run_stepped(
        AgentKind::Worker,
        Duration::from_millis(600),
        vec![],
        &r,
        10,
    );
    // Never three failures in a row, so only the idle limit ends it.
    assert_eq!(ran.code, 1);
    assert!(ran.shown.contains("idle"), "{}", ran.shown);
    assert!(!ran.shown.contains("3/3"), "{}", ran.shown);
    assert!(r.calls().len() > 3);
}

#[test]
fn a_closed_input_ends_the_agent_with_1() {
    let r = listing_runner(|| ok(""));
    let (tx, rx) = mpsc::channel::<InputEvent>();
    drop(tx);
    let mut buf = Vec::new();
    let code = agent_loop(
        cfg(AgentKind::Worker, Duration::from_secs(5)),
        rx,
        &r,
        &mut buf,
        sys_timing(),
    );
    assert_eq!(code, 1);
}

#[test]
fn the_received_text_is_shown_without_control_or_format_characters() {
    let r = listing_runner(|| ok(""));
    let evil = delivery(
        CTRL,
        "x\x1b[31mred\u{202e}gnp\u{200b}!\ndemo: kind=task task=demo-1",
    );
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![msg(evil), InputEvent::Interrupt],
        &r,
    );
    assert!(!ran.shown.contains("\x1b[31mred"), "{:?}", ran.shown);
    assert!(
        !ran.shown.contains('\u{202e}') && !ran.shown.contains('\u{200b}'),
        "{:?}",
        ran.shown
    );
    assert!(ran.shown.contains("[31mredgnp!"), "{:?}", ran.shown);
}

#[test]
fn a_paced_agent_shows_the_spinner_before_it_replies() {
    let r = listing_runner(|| ok(""));
    let timing = Timing {
        thinking: Duration::from_millis(30),
        ..sys_timing()
    };
    let mut c = cfg(AgentKind::Worker, Duration::from_secs(5));
    c.paced = true;
    let (code, shown) = run_paced(c, &r, timing);
    assert_eq!(code, 130);
    assert!(shown.contains("thinking..."), "{shown:?}");
    let spin = shown.find("thinking...").unwrap();
    assert!(shown.find("replied:").unwrap() > spin);
}

/// One accepted message, then Ctrl+C.
fn run_paced(c: AgentConfig, r: &dyn CliRunner, timing: Timing<'_>) -> (u8, String) {
    let (tx, rx) = mpsc::channel();
    tx.send(msg(delivery(CTRL, TASK))).unwrap();
    tx.send(InputEvent::Interrupt).unwrap();
    let mut buf = Vec::new();
    let code = agent_loop(c, rx, r, &mut buf, timing);
    (code, String::from_utf8(buf).unwrap())
}

#[test]
fn an_unpaced_agent_never_spins() {
    let r = listing_runner(|| ok(""));
    let timing = Timing {
        thinking: Duration::from_millis(30),
        ..sys_timing()
    };
    let (code, shown) = run_paced(cfg(AgentKind::Worker, Duration::from_secs(5)), &r, timing);
    assert_eq!(code, 130);
    assert!(shown.contains("replied:"), "{shown:?}");
    assert!(!shown.contains("thinking..."), "{shown:?}");
    assert!(!shown.contains("\r\x1b[2K"), "{shown:?}");
}

#[test]
fn the_controller_is_looked_for_before_the_first_wait() {
    let r = listing_runner(|| ok(""));
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![InputEvent::Interrupt],
        &r,
    );
    assert_eq!(ran.code, 130);
    let calls = r.calls();
    assert_eq!(calls.len(), 1, "one msg list before the Ctrl+C was read");
    assert_eq!(calls[0].0, ["msg", "list"]);
}

#[test]
fn a_foreign_sender_id_is_shown_without_control_or_format_characters() {
    let r = listing_runner(|| ok(""));
    let text =
        "[noriba msg from fmv@host x\x1b[31m\u{202e}y]\ndemo: kind=task task=demo-1".to_string();
    let ran = run_loop(
        AgentKind::Worker,
        Duration::from_secs(5),
        vec![msg(text), InputEvent::Interrupt],
        &r,
    );
    assert!(
        ran.shown
            .contains("ignored: not from the controller (x[31my)"),
        "{:?}",
        ran.shown
    );
    assert!(!ran.shown.contains("x\x1b[31m"), "{:?}", ran.shown);
    assert!(!ran.shown.contains('\u{202e}'), "{:?}", ran.shown);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "hyphenated lowercase")]
fn a_controller_in_another_spelling_is_a_caller_bug() {
    let r = listing_runner(|| ok(""));
    let (_tx, rx) = mpsc::channel::<InputEvent>();
    let mut c = cfg(AgentKind::Worker, Duration::from_secs(5));
    c.controller = CTRL.to_uppercase();
    agent_loop(c, rx, &r, &mut Vec::new(), sys_timing());
}

#[test]
fn run_agent_returns_the_loop_code() {
    let r = listing_runner(|| ok(""));
    let (tx, rx) = mpsc::channel();
    tx.send(InputEvent::Interrupt).unwrap();
    let mut buf = Vec::new();
    let code = run_agent(
        cfg(AgentKind::Worker, Duration::from_secs(5)),
        rx,
        &r,
        &mut buf,
    );
    assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::from(130)));
}
