use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::clock::Clock;
use crate::demo::message::{ready_status, review_status};
use crate::demo::report::parse_result;
use crate::demo::scenario::StepName;
use crate::demo::scenario::TASK;
use crate::demo::test_support::ScriptedRunner;
use std::cell::{Cell, RefCell};
use std::sync::mpsc::{self, Sender};
use std::time::Instant;

const OWN: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
const WORKER: &str = "11111111-1111-4111-8111-111111111111";
const REV1: &str = "22222222-2222-4222-8222-222222222222";
const REV2: &str = "33333333-3333-4333-8333-333333333333";
const STRAY: &str = "6f61aa13-6783-47a2-a813-9cf1a7d5fc47";
const ORIGIN: &str = "44444444-4444-4444-8444-444444444444";
const EXE: &str = "C:/tools/noriba-cli.exe";

/// A clock that moves one second on every reading, so deadlines age with the
/// controller's own work and no test sleeps.
struct StepClock {
    base: Instant,
    reads: Cell<u32>,
}

impl StepClock {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            reads: Cell::new(0),
        }
    }
}

impl Clock for StepClock {
    fn now(&self) -> Instant {
        self.reads.set(self.reads.get() + 1);
        self.base + Duration::from_secs(u64::from(self.reads.get()))
    }
}

/// What noriba would know: the open terminals, answered through `msg list`,
/// `terminal close` and `terminal open`.
struct World {
    /// The IDs the next `terminal open` calls get, in order.
    to_open: RefCell<Vec<&'static str>>,
    open: RefCell<Vec<String>>,
    /// A terminal whose `terminal close` always fails.
    stuck: Option<&'static str>,
}

impl World {
    fn new() -> Self {
        Self {
            to_open: RefCell::new(vec![WORKER, REV1, REV2]),
            open: RefCell::new(vec![OWN.to_string()]),
            stuck: None,
        }
    }

    fn answer(&self, args: &[String]) -> CliOutput {
        let word = |i: usize| args.get(i).map(String::as_str);
        match (word(0), word(1)) {
            (Some("terminal"), Some("open")) => {
                let tid = self.to_open.borrow_mut().remove(0);
                self.open.borrow_mut().push(tid.to_string());
                ok(&format!("{tid}\n"))
            }
            (Some("terminal"), Some("close")) => {
                let tid = word(2).expect("a terminal ID").to_string();
                if self.stuck == Some(tid.as_str()) {
                    return fail("boom: the terminal would not close");
                }
                let mut open = self.open.borrow_mut();
                match open.iter().position(|t| *t == tid) {
                    Some(at) => {
                        open.remove(at);
                        ok("")
                    }
                    None => fail("noriba-cli: terminal not found"),
                }
            }
            (Some("msg"), Some("send")) => ok(""),
            (Some("msg"), Some("list")) => {
                let rows: String = self
                    .open
                    .borrow()
                    .iter()
                    .map(|t| format!("{t}  role  host  1\n"))
                    .collect();
                ok(&format!("ID ROLE HOST PID\n{rows}"))
            }
            other => panic!("unexpected call: {other:?}"),
        }
    }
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

/// A delivery as the terminal reads it: header line, then the body.
fn reply(from: &str, role: &str, body: &str) -> InputEvent {
    InputEvent::Message(format!("[noriba msg from {role}@host {from}]\n{body}"))
}

/// The four replies of a clean run, in the order the scenario asks for them.
fn good_replies() -> Vec<InputEvent> {
    vec![
        reply(WORKER, "demo-worker", &ready_status(TASK, 1)),
        reply(REV1, "demo-reviewer", &review_status(TASK, 1)),
        reply(WORKER, "demo-worker", &ready_status(TASK, 2)),
        reply(REV2, "demo-reviewer", &review_status(TASK, 2)),
    ]
}

/// The sender stays alive with the returned handle, so an empty inbox is a
/// timeout and never a disconnect.
fn inbox_of(events: Vec<InputEvent>) -> (Sender<InputEvent>, Receiver<InputEvent>) {
    let (tx, rx) = mpsc::channel();
    for e in events {
        tx.send(e).unwrap();
    }
    (tx, rx)
}

struct Ran {
    code: String,
    out: String,
    dir: PathBuf,
    calls: Vec<Vec<String>>,
    sleeps: Vec<Duration>,
    /// Keeps the run directory alive for the assertions.
    _base: tempfile::TempDir,
}

impl Ran {
    fn exited(&self, n: u8) -> bool {
        self.code == format!("{:?}", ExitCode::from(n))
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap_or_default()
    }

    fn result(&self) -> crate::demo::report::RunResult {
        parse_result(&self.file("result.json")).expect("result.json parses")
    }

    fn registered(&self) -> Vec<String> {
        RunDir::open_existing(&self.dir)
            .unwrap()
            .registered()
            .unwrap()
    }

    fn calls_of(&self, sub: &str) -> Vec<&Vec<String>> {
        self.calls
            .iter()
            .filter(|a| {
                a.first().map(String::as_str) == Some(sub.split(' ').next().unwrap())
                    && a.get(1).map(String::as_str) == sub.split(' ').nth(1)
            })
            .collect()
    }
}

/// Runs the controller on `world` with `inbox`; `prepare` may touch the run dir first.
fn run_in(
    world: &World,
    inbox: Receiver<InputEvent>,
    check: bool,
    prepare: impl FnOnce(&RunDir),
) -> Ran {
    let base = tempfile::tempdir().unwrap();
    let dir = RunDir::create(base.path()).unwrap();
    prepare(&dir);
    let path = dir.path().to_path_buf();
    let runner = ScriptedRunner::new(|args, _| world.answer(args));
    let cfg = ControllerConfig {
        exe: PathBuf::from(EXE),
        own_tid: OWN.to_string(),
        origin: ORIGIN.to_string(),
        check,
    };
    let clock = StepClock::new();
    let sleeps = RefCell::new(Vec::new());
    let sleep = |d: Duration| sleeps.borrow_mut().push(d);
    let timing = Timing {
        clock: &clock,
        sleep: &sleep,
        step_pause: Duration::from_millis(1500),
        list_poll: Duration::from_millis(200),
        recv_slice: Duration::from_millis(1),
    };
    let mut out = Vec::new();
    let code = run_controller_with(dir, &cfg, &runner, inbox, &mut out, &timing);
    Ran {
        code: format!("{code:?}"),
        out: String::from_utf8(out).unwrap(),
        dir: path,
        calls: runner.calls().into_iter().map(|(a, _)| a).collect(),
        sleeps: sleeps.into_inner(),
        _base: base,
    }
}

fn run_check(world: &World, events: Vec<InputEvent>) -> Ran {
    let (_tx, rx) = inbox_of(events);
    run_in(world, rx, true, |_| {})
}

#[test]
fn a_clean_run_passes_and_closes_everything() {
    let world = World::new();
    let ran = run_check(&world, good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    let result = ran.result();
    assert!(result.ok);
    assert_eq!(result.steps.len(), 12);
    assert!(result.steps.iter().all(|s| s.ok));
    assert_eq!(result.run_dir, None);
    assert_eq!(result.error, None);
    assert_eq!(*world.open.borrow(), vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
    assert!(ran.out.trim_end().ends_with("PASS"), "{}", ran.out);
    // Reviewer 1, reviewer 2, the worker, then reviewer 1 again: the scenario's own closes, no more.
    assert_eq!(ran.calls_of("terminal close").len(), 4);
}

#[test]
fn the_agent_commands_carry_the_run_dir_and_the_controller() {
    let world = World::new();
    let ran = run_check(&world, good_replies());
    let opens = ran.calls_of("terminal open");
    assert_eq!(opens.len(), 3);
    let dir = ran.dir.to_string_lossy().into_owned();
    // The run dir was copied for reading: compare on its name.
    let name = ran.dir.file_name().unwrap().to_string_lossy().into_owned();
    for (open, kind, role) in [
        (opens[0], "worker", "demo-worker"),
        (opens[1], "reviewer", "demo-reviewer"),
        (opens[2], "reviewer", "demo-reviewer"),
    ] {
        let at = open
            .iter()
            .position(|a| a == "--")
            .expect("a command after --");
        let command = &open[at + 1..];
        assert_eq!(
            command[..5],
            [EXE, "demo", "agent", "--kind", kind],
            "{command:?}"
        );
        let run_dir = &command[command.iter().position(|a| a == "--run-dir").unwrap() + 1];
        assert!(run_dir.contains(&name) || *run_dir == dir, "{run_dir}");
        let controller = &command[command.iter().position(|a| a == "--controller").unwrap() + 1];
        assert_eq!(controller, OWN);
        assert_eq!(command.last().map(String::as_str), Some("--check"));
        let role_at = open.iter().position(|a| a == "--role").unwrap();
        assert_eq!(open[role_at + 1], role);
        assert!(open.contains(&"--background".to_string()));
    }
}

#[test]
fn demo_mode_opens_foreground_and_without_check() {
    let world = World::new();
    let mut events = good_replies();
    events.push(InputEvent::Enter);
    let (_tx, rx) = inbox_of(events);
    let ran = run_in(&world, rx, false, |_| {});
    assert!(ran.exited(0), "{}", ran.out);
    for open in ran.calls_of("terminal open") {
        assert!(!open.contains(&"--background".to_string()), "{open:?}");
        assert!(!open.contains(&"--check".to_string()), "{open:?}");
    }
}

#[test]
fn every_step_is_logged_and_shown_and_check_mode_never_sleeps() {
    let world = World::new();
    let ran = run_check(&world, good_replies());
    let log = ran.file("controller.log");
    assert!(
        log.contains(&format!("controller started (origin {ORIGIN}")),
        "{log}"
    );
    assert!(log.contains("mode check"), "{log}");
    for (i, name) in StepName::ALL.iter().enumerate() {
        let line = format!("step {}/12 {}", i + 1, name.as_str());
        assert!(log.contains(&line), "{line} in {log}");
        assert!(ran.out.contains(&line), "{line} in {}", ran.out);
    }
    assert!(ran.sleeps.is_empty(), "{:?}", ran.sleeps);
    assert!(!ran.out.contains("Press Enter"), "{}", ran.out);
}

#[test]
fn a_worker_that_never_replies_fails_step_3_and_still_cleans_up() {
    let world = World::new();
    let ran = run_check(&world, vec![]);
    assert!(ran.exited(1), "{}", ran.out);
    let result = ran.result();
    assert!(!result.ok);
    let last = result.steps.last().unwrap();
    assert_eq!(last.name, "worker-ready-1");
    assert!(!last.ok);
    assert!(
        last.detail.contains("no reply within 30 s"),
        "{}",
        last.detail
    );
    assert_eq!(result.steps.len(), 3);
    assert_eq!(
        *world.open.borrow(),
        vec![OWN.to_string()],
        "the worker is closed"
    );
    assert!(ran.registered().is_empty());
    assert!(result.run_dir.is_some(), "a failed run keeps its directory");
    assert!(ran.out.trim_end().ends_with("FAIL"), "{}", ran.out);
}

#[test]
fn a_message_from_another_terminal_is_dropped_and_logged() {
    let world = World::new();
    let mut events = vec![reply(STRAY, "intruder", &ready_status(TASK, 1))];
    events.extend(good_replies());
    let ran = run_check(&world, events);
    assert!(ran.exited(0), "{}", ran.out);
    assert!(ran.result().ok);
    let log = ran.file("controller.log");
    assert!(
        log.contains(&format!("dropped a message from {STRAY}")),
        "{log}"
    );
}

#[test]
fn a_foreign_message_does_not_move_the_deadline() {
    let world = World::new();
    // Only strangers talk: the wait must still end at the deadline.
    let strays: Vec<InputEvent> = (0..5).map(|_| reply(STRAY, "intruder", "noise")).collect();
    let ran = run_check(&world, strays);
    assert!(ran.exited(1), "{}", ran.out);
    let detail = ran.result().steps.last().unwrap().detail.clone();
    assert!(detail.contains("no reply within 30 s"), "{detail}");
}

#[test]
fn an_oversized_input_is_logged_and_the_wait_goes_on() {
    let world = World::new();
    let mut events = vec![InputEvent::Oversized];
    events.extend(good_replies());
    let ran = run_check(&world, events);
    assert!(ran.exited(0), "{}", ran.out);
    assert!(ran.file("controller.log").contains("over the size limit"));
}

#[test]
fn an_unexpected_reply_text_fails_the_step_and_the_run() {
    let world = World::new();
    let ran = run_check(
        &world,
        vec![reply(WORKER, "demo-worker", "Status: BLOCKED - demo-1")],
    );
    assert!(ran.exited(1));
    assert!(
        ran.result()
            .steps
            .last()
            .unwrap()
            .detail
            .contains("unexpected reply")
    );
}

#[test]
fn an_interrupt_while_waiting_cleans_up_and_exits_130() {
    let world = World::new();
    let ran = run_check(&world, vec![InputEvent::Interrupt]);
    assert!(ran.exited(130), "{}", ran.out);
    let result = ran.result();
    assert!(!result.ok);
    let last = result.steps.last().unwrap();
    assert_eq!(last.name, "worker-ready-1");
    assert_eq!(last.detail, "interrupted");
    assert_eq!(*world.open.borrow(), vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
}

#[test]
fn a_closed_input_fails_the_step() {
    let world = World::new();
    let (tx, rx) = inbox_of(vec![]);
    drop(tx);
    let ran = run_in(&world, rx, true, |_| {});
    assert!(ran.exited(1));
    assert_eq!(ran.result().steps.last().unwrap().detail, "input closed");
}

#[test]
fn a_close_that_fails_in_cleanup_is_an_error_and_fails_the_run() {
    let mut world = World::new();
    world.stuck = Some(WORKER);
    let ran = run_check(&world, good_replies());
    assert!(ran.exited(1), "{}", ran.out);
    let result = ran.result();
    assert!(!result.ok);
    let error = result.error.expect("an error");
    assert!(error.starts_with("cleanup: could not close"), "{error}");
    assert!(error.contains(WORKER), "{error}");
    assert!(error.contains("boom"), "{error}");
    assert!(result.run_dir.is_some());
}

#[test]
fn a_register_failure_after_open_still_returns_the_tid_and_it_gets_closed() {
    let world = World::new();
    let (_tx, rx) = inbox_of(good_replies());
    // A directory where the registry file belongs: every register fails.
    let ran = run_in(&world, rx, true, |dir| {
        std::fs::create_dir(dir.path().join("terminals.txt")).unwrap();
    });
    assert!(ran.exited(0), "{}", ran.out);
    assert!(ran.result().ok);
    assert_eq!(*world.open.borrow(), vec![OWN.to_string()]);
    assert!(ran.file("controller.log").contains("could not register"));
}

#[test]
fn a_terminal_left_in_the_registry_is_closed_in_cleanup() {
    let world = World::new();
    world.open.borrow_mut().push(STRAY.to_string());
    let (_tx, rx) = inbox_of(good_replies());
    let ran = run_in(&world, rx, true, |dir| {
        dir.register(STRAY, "demo-worker").unwrap();
    });
    assert!(ran.exited(0), "{}", ran.out);
    assert_eq!(*world.open.borrow(), vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
}

#[test]
fn demo_mode_paces_every_step_and_waits_for_enter() {
    let world = World::new();
    let mut events = good_replies();
    events.push(InputEvent::Enter);
    let (_tx, rx) = inbox_of(events);
    let ran = run_in(&world, rx, false, |_| {});
    assert!(ran.exited(0), "{}", ran.out);
    assert_eq!(ran.sleeps, vec![Duration::from_millis(1500); 12]);
    assert!(ran.out.contains("mode demo") || ran.file("controller.log").contains("mode demo"));
    assert!(
        ran.out.contains("Press Enter to close this demo"),
        "{}",
        ran.out
    );
    assert!(ran.result().ok);
    assert_eq!(ran.result().mode, crate::demo::report::Mode::Demo);
}

#[test]
fn the_final_wait_ends_on_interrupt_and_on_a_closed_input() {
    let world = World::new();
    let mut events = good_replies();
    events.push(InputEvent::Interrupt);
    let (_tx, rx) = inbox_of(events);
    let ran = run_in(&world, rx, false, |_| {});
    assert!(ran.exited(0), "{}", ran.out);

    let world = World::new();
    let (tx, rx) = inbox_of(good_replies());
    drop(tx);
    let ran = run_in(&world, rx, false, |_| {});
    assert!(ran.exited(0), "{}", ran.out);
}

#[test]
fn the_final_wait_skips_messages_and_waits_for_the_enter() {
    let world = World::new();
    let mut events = good_replies();
    events.push(reply(STRAY, "x", "late"));
    events.push(InputEvent::Oversized);
    events.push(InputEvent::Enter);
    let (tx, rx) = inbox_of(events);
    // Anything after the Enter proves it stopped there.
    tx.send(InputEvent::Interrupt).unwrap();
    let ran = run_in(&world, rx, false, |_| {});
    assert!(ran.exited(0), "{}", ran.out);
}

#[test]
fn a_failed_demo_run_also_waits_for_enter_before_closing_its_tab() {
    let world = World::new();
    let (_tx, rx) = inbox_of(vec![
        reply(WORKER, "demo-worker", "Status: BLOCKED - demo-1"),
        InputEvent::Enter,
    ]);
    let ran = run_in(&world, rx, false, |_| {});
    assert!(ran.exited(1), "{}", ran.out);
    assert!(
        ran.out.contains("Press Enter to close this demo"),
        "{}",
        ran.out
    );
}

#[test]
fn an_interrupted_demo_run_does_not_ask_for_an_enter() {
    let world = World::new();
    let (_tx, rx) = inbox_of(vec![InputEvent::Interrupt]);
    let ran = run_in(&world, rx, false, |_| {});
    assert!(ran.exited(130), "{}", ran.out);
    assert!(!ran.out.contains("Press Enter"), "{}", ran.out);
}
