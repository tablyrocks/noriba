use super::*;
mod origin;
mod present;
use crate::demo::cli_ops::CliOutput;
use crate::demo::clock::Clock;
use crate::demo::message::{ready_status, review_status};
use crate::demo::origin::OriginWatch;
use crate::demo::report::parse_result;
use crate::demo::scenario::StepName;
use crate::demo::scenario::TASK;
use crate::demo::test_support::{ScriptedRunner, not_unicode};
use std::cell::{Cell, RefCell};
use std::io::Write;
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
    /// Every `msg send` fails.
    send_fails: bool,
    /// How many `msg list` calls fail first (`u32::MAX`: all of them).
    list_failures: Cell<u32>,
    /// The display call that always fails: `list set`, `view open` or `view find`.
    display_fails: Option<&'static str>,
    /// A terminal `msg list` shows whatever happens to it.
    ghost: Option<&'static str>,
    /// The path of the executable, when it is not `EXE`.
    exe: Option<std::ffi::OsString>,
    /// The display calls and the pauses, in the order they happened.
    trace: RefCell<Vec<String>>,
}

impl World {
    fn new() -> Self {
        Self {
            to_open: RefCell::new(vec![WORKER, REV1, REV2]),
            open: RefCell::new(vec![OWN.to_string()]),
            stuck: None,
            exe: None,
            send_fails: false,
            list_failures: Cell::new(0),
            display_fails: None,
            ghost: None,
            trace: RefCell::new(Vec::new()),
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
                    return fail("boom: the terminal would not close\nsecond line\x1b[31m red");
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
            (Some("msg"), Some("send")) if self.send_fails => fail("no route to the terminal"),
            (Some("msg"), Some("send")) => ok(""),
            (Some("msg"), Some("list")) if self.list_failures.get() > 0 => {
                self.list_failures
                    .set(self.list_failures.get().saturating_sub(1));
                fail("noriba is busy")
            }
            (Some("msg"), Some("list")) => {
                let rows: String = self
                    .open
                    .borrow()
                    .iter()
                    .map(String::as_str)
                    .chain(self.ghost)
                    .map(|t| format!("{t}  role  host  1\n"))
                    .collect();
                ok(&format!("ID ROLE HOST PID\n{rows}"))
            }
            (Some(group @ ("list" | "view")), Some(sub)) => {
                let what = format!("{group} {sub}");
                self.trace.borrow_mut().push(what.clone());
                if self.display_fails == Some(what.as_str()) {
                    return fail(&format!("{what}: noriba said no\nsecond line\x1b[31m red"));
                }
                ok("")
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
    /// The stdin of each call in `calls`.
    stdins: Vec<Option<String>>,
    /// `World::trace` at the end of the run.
    trace: Vec<String>,
    sleeps: Vec<Duration>,
    /// The terminals still open in the fake noriba when the run ended.
    open: Vec<String>,
    /// Keeps the run directory alive for the assertions.
    _base: tempfile::TempDir,
}

impl Ran {
    fn exited(&self, n: u8) -> bool {
        self.code == n.to_string()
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

/// Fails the test, by name, when `f` has not returned within 10 s: a
/// controller that waits where it must not is a failure, not a hung test run.
fn bounded<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(10))
        .expect("the controller did not return within 10 s (it is waiting where it must not)")
}

/// The screen of a run; `on_prompt` runs once when the final prompt is written.
struct Screen {
    text: Vec<u8>,
    on_prompt: Option<Box<dyn FnOnce() + Send>>,
}

impl Write for Screen {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.text.extend_from_slice(buf);
        if String::from_utf8_lossy(&self.text).contains("Press Enter")
            && let Some(hook) = self.on_prompt.take()
        {
            hook();
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// When the fake origin process goes away.
#[derive(Clone)]
enum Gone {
    Never,
    /// Alive for this many `alive` calls, gone from the next one on.
    AfterCalls(u32),
    /// Gone as soon as `result.json` exists.
    AfterResult,
}

struct FakeWatch {
    gone: Gone,
    result: PathBuf,
    calls: Cell<u32>,
}

impl OriginWatch for FakeWatch {
    fn alive(&self) -> bool {
        let n = self.calls.get();
        self.calls.set(n + 1);
        match &self.gone {
            Gone::Never => true,
            Gone::AfterCalls(k) => n < *k,
            Gone::AfterResult => !self.result.exists(),
        }
    }
}

/// Runs the controller on `world` with `inbox`; `prepare` may touch the run dir first.
fn run_in(
    world: World,
    inbox: Receiver<InputEvent>,
    check: bool,
    prepare: impl FnOnce(&RunDir) + Send + 'static,
) -> Ran {
    run_core(world, inbox, check, prepare, None)
}

fn run_core(
    world: World,
    inbox: Receiver<InputEvent>,
    check: bool,
    prepare: impl FnOnce(&RunDir) + Send + 'static,
    on_prompt: Option<Box<dyn FnOnce() + Send>>,
) -> Ran {
    run_watched(world, inbox, check, prepare, on_prompt, Gone::Never)
}

fn run_watched(
    world: World,
    inbox: Receiver<InputEvent>,
    check: bool,
    prepare: impl FnOnce(&RunDir) + Send + 'static,
    on_prompt: Option<Box<dyn FnOnce() + Send>>,
    gone: Gone,
) -> Ran {
    bounded(move || {
        let base = tempfile::tempdir().unwrap();
        let dir = RunDir::create(base.path()).unwrap();
        prepare(&dir);
        let path = dir.path().to_path_buf();
        let runner = ScriptedRunner::new(|args, _| world.answer(args));
        let cfg = ControllerConfig {
            exe: world
                .exe
                .clone()
                .map_or_else(|| PathBuf::from(EXE), PathBuf::from),
            own_tid: OWN.to_string(),
            origin: ORIGIN.to_string(),
            check,
        };
        let clock = StepClock::new();
        let sleeps = RefCell::new(Vec::new());
        let sleep = |d: Duration| {
            world.trace.borrow_mut().push("sleep".to_string());
            sleeps.borrow_mut().push(d);
        };
        let timing = Timing {
            clock: &clock,
            sleep: &sleep,
            step_pause: Duration::from_millis(1500),
            list_poll: Duration::from_millis(200),
            recv_slice: Duration::from_millis(1),
        };
        let mut screen = Screen {
            text: Vec::new(),
            on_prompt,
        };
        let watch = FakeWatch {
            gone,
            result: path.join("result.json"),
            calls: Cell::new(0),
        };
        let code = run_controller_with(dir, &cfg, &runner, inbox, &mut screen, &timing, &watch);
        let (calls, stdins): (Vec<_>, Vec<_>) = runner.calls().into_iter().unzip();
        let sleeps = sleeps.into_inner();
        let open = world.open.borrow().clone();
        Ran {
            code: code.to_string(),
            out: String::from_utf8(screen.text).unwrap(),
            dir: path,
            calls,
            stdins,
            trace: world.trace.borrow().clone(),
            sleeps,
            open,
            _base: base,
        }
    })
}

/// A demo run whose user presses Enter once the prompt is on the screen.
fn run_demo(world: World, events: Vec<InputEvent>) -> Ran {
    let (tx, rx) = inbox_of(events);
    let hook: Box<dyn FnOnce() + Send> = Box::new(move || {
        let _ = tx.send(InputEvent::Enter);
    });
    run_core(world, rx, false, |_| {}, Some(hook))
}

fn run_check(world: World, events: Vec<InputEvent>) -> Ran {
    let (_tx, rx) = inbox_of(events);
    run_in(world, rx, true, |_| {})
}

#[test]
fn a_clean_run_passes_and_closes_everything() {
    let world = World::new();
    let ran = run_check(world, good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    let result = ran.result();
    assert!(result.ok);
    assert_eq!(result.steps.len(), 12);
    assert!(result.steps.iter().all(|s| s.ok));
    assert_eq!(result.run_dir, None);
    assert_eq!(result.error, None);
    assert_eq!(ran.open, vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
    assert!(ran.out.trim_end().ends_with("PASS"), "{}", ran.out);
    // Reviewer 1, reviewer 2, the worker, then reviewer 1 again: the scenario's own closes, no more.
    assert_eq!(ran.calls_of("terminal close").len(), 4);
}

#[test]
fn the_agent_commands_carry_the_run_dir_and_the_controller() {
    let world = World::new();
    let ran = run_check(world, good_replies());
    let opens = ran.calls_of("terminal open");
    assert_eq!(opens.len(), 3);
    let dir = ran.dir.to_string_lossy().into_owned();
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
        assert_eq!(*run_dir, dir);
        let controller = &command[command.iter().position(|a| a == "--controller").unwrap() + 1];
        assert_eq!(controller, OWN);
        assert_eq!(command.last().map(String::as_str), Some("--check"));
        let role_at = open.iter().position(|a| a == "--role").unwrap();
        assert_eq!(open[role_at + 1], role);
        assert!(open.contains(&"--background".to_string()));
    }
}

#[test]
fn an_executable_path_that_is_not_unicode_fails_the_step_and_opens_nothing() {
    let mut world = World::new();
    world.exe = Some(not_unicode());
    let ran = run_check(world, vec![]);
    assert!(ran.exited(1), "{}", ran.out);
    let last = ran.result().steps.last().unwrap().clone();
    assert!(!last.ok);
    assert!(last.detail.contains("not valid Unicode"), "{}", last.detail);
    assert!(ran.calls_of("terminal open").is_empty());
}

#[test]
fn demo_mode_opens_foreground_and_without_check() {
    let ran = run_demo(World::new(), good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    for open in ran.calls_of("terminal open") {
        assert!(!open.contains(&"--background".to_string()), "{open:?}");
        assert!(!open.contains(&"--check".to_string()), "{open:?}");
    }
}

#[test]
fn every_step_is_logged_and_shown_and_check_mode_never_sleeps() {
    let world = World::new();
    let ran = run_check(world, good_replies());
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
    let ran = run_check(world, vec![]);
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
    assert_eq!(ran.open, vec![OWN.to_string()], "the worker is closed");
    assert!(ran.registered().is_empty());
    assert!(result.run_dir.is_some(), "a failed run keeps its directory");
    assert!(ran.out.trim_end().ends_with("FAIL"), "{}", ran.out);
}

#[test]
fn a_message_from_another_terminal_is_dropped_and_logged() {
    let world = World::new();
    let mut events = vec![reply(STRAY, "intruder", &ready_status(TASK, 1))];
    events.extend(good_replies());
    let ran = run_check(world, events);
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
    // The same wait with and without a flood of strangers must take the same time.
    let waited = |strays: usize| {
        let events = (0..strays)
            .map(|_| reply(STRAY, "intruder", "noise"))
            .collect();
        let ran = run_check(World::new(), events);
        assert!(ran.exited(1), "{}", ran.out);
        let step = ran.result().steps.last().unwrap().clone();
        assert!(
            step.detail.contains("no reply within 30 s"),
            "{}",
            step.detail
        );
        step.ms
    };
    let quiet = waited(0);
    let flooded = waited(50);
    assert!(
        flooded <= quiet + 1000,
        "a stranger moved the deadline: {quiet} ms quiet, {flooded} ms flooded"
    );
}

#[test]
fn an_oversized_input_is_logged_and_the_wait_goes_on() {
    let world = World::new();
    let mut events = vec![InputEvent::Oversized];
    events.extend(good_replies());
    let ran = run_check(world, events);
    assert!(ran.exited(0), "{}", ran.out);
    assert!(ran.file("controller.log").contains("over the size limit"));
}

#[test]
fn an_unexpected_reply_text_fails_the_step_and_the_run() {
    let world = World::new();
    let ran = run_check(
        world,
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
    let ran = run_check(world, vec![InputEvent::Interrupt]);
    assert!(ran.exited(130), "{}", ran.out);
    let result = ran.result();
    assert!(!result.ok);
    let last = result.steps.last().unwrap();
    assert_eq!(last.name, "worker-ready-1");
    assert_eq!(last.detail, "interrupted");
    assert_eq!(ran.open, vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
}

#[test]
fn a_closed_input_fails_the_step() {
    let world = World::new();
    let (tx, rx) = inbox_of(vec![]);
    drop(tx);
    let ran = run_in(world, rx, true, |_| {});
    assert!(ran.exited(1));
    assert_eq!(ran.result().steps.last().unwrap().detail, "input closed");
    // The cleanup ran: only the controller's own tab is left open, and the
    // registry holds nothing.
    assert_eq!(ran.open, vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
}

#[test]
fn a_close_that_fails_in_cleanup_is_an_error_and_fails_the_run() {
    let mut world = World::new();
    world.stuck = Some(WORKER);
    let ran = run_check(world, good_replies());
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
    let ran = run_in(world, rx, true, |dir| {
        std::fs::create_dir(dir.path().join("terminals.txt")).unwrap();
    });
    assert!(ran.exited(0), "{}", ran.out);
    assert!(ran.result().ok);
    assert_eq!(ran.open, vec![OWN.to_string()]);
    assert!(ran.file("controller.log").contains("could not register"));
}

#[test]
fn a_terminal_left_in_the_registry_is_closed_in_cleanup() {
    let world = World::new();
    world.open.borrow_mut().push(STRAY.to_string());
    let (_tx, rx) = inbox_of(good_replies());
    let ran = run_in(world, rx, true, |dir| {
        dir.register(STRAY, "demo-worker").unwrap();
    });
    assert!(ran.exited(0), "{}", ran.out);
    assert_eq!(ran.open, vec![OWN.to_string()]);
    assert!(ran.registered().is_empty());
}

#[test]
fn demo_mode_paces_every_step_and_waits_for_enter() {
    let ran = run_demo(World::new(), good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    assert_eq!(ran.sleeps, vec![Duration::from_millis(1500); 12]);
    assert!(ran.file("controller.log").contains("mode demo"));
    assert!(
        ran.out.contains("Press Enter to close this demo"),
        "{}",
        ran.out
    );
    assert!(ran.result().ok);
    assert_eq!(ran.result().mode, crate::demo::report::Mode::Demo);
}

#[test]
fn an_interrupt_queued_before_the_prompt_is_kept_by_the_drain_and_ends_the_demo() {
    // It is the drain that sees this one, not the final wait.
    let mut events = good_replies();
    events.push(InputEvent::Interrupt);
    let (_tx, rx) = inbox_of(events);
    let ran = run_in(World::new(), rx, false, |_| {});
    assert!(ran.exited(0), "{}", ran.out);
}

#[test]
fn a_closed_input_ends_the_demo() {
    let (tx, rx) = inbox_of(good_replies());
    drop(tx);
    let ran = run_in(World::new(), rx, false, |_| {});
    assert!(ran.exited(0), "{}", ran.out);
}

#[test]
fn a_ctrl_c_pressed_at_the_prompt_ends_the_demo() {
    // `keep` holds the input open: only the Ctrl+C may end the wait.
    let (keep, rx) = inbox_of(good_replies());
    let tx = keep.clone();
    let hook: Box<dyn FnOnce() + Send> = Box::new(move || {
        let _ = tx.send(InputEvent::Interrupt);
    });
    let ran = run_core(World::new(), rx, false, |_| {}, Some(hook));
    assert!(ran.exited(0), "{}", ran.out);
    assert!(
        ran.out.contains("Press Enter to close this demo"),
        "{}",
        ran.out
    );
}

/// `wait_for_enter` on `events`, under the watchdog; what is still queued afterwards.
fn wait_over(events: Vec<InputEvent>, close_input: bool) -> Result<InputEvent, mpsc::TryRecvError> {
    bounded(move || {
        let (tx, rx) = mpsc::channel();
        for e in events {
            tx.send(e).unwrap();
        }
        if close_input {
            drop(tx);
        }
        wait_for_enter(&rx);
        rx.try_recv()
    })
}

#[test]
fn the_final_wait_skips_messages_and_stops_at_the_enter() {
    let left = wait_over(
        vec![
            reply(STRAY, "x", "late"),
            InputEvent::Oversized,
            InputEvent::Enter,
            reply(STRAY, "x", "sentinel"),
        ],
        false,
    );
    // It stopped at the Enter: what came after it is still queued.
    assert_eq!(left, Ok(reply(STRAY, "x", "sentinel")));
}

#[test]
fn the_final_wait_stops_at_an_interrupt() {
    let left = wait_over(
        vec![
            reply(STRAY, "x", "late"),
            InputEvent::Oversized,
            InputEvent::Interrupt,
            reply(STRAY, "x", "sentinel"),
        ],
        false,
    );
    assert_eq!(left, Ok(reply(STRAY, "x", "sentinel")));
}

#[test]
fn the_final_wait_ends_on_a_closed_input() {
    let left = wait_over(vec![reply(STRAY, "x", "late")], true);
    assert_eq!(left, Err(mpsc::TryRecvError::Disconnected));
}

#[test]
fn draining_drops_what_was_typed_early_and_keeps_an_interrupt() {
    let (tx, rx) = mpsc::channel();
    for e in [
        InputEvent::Enter,
        reply(STRAY, "x", "early"),
        InputEvent::Oversized,
        reply(STRAY, "x", "early too"),
    ] {
        tx.send(e).unwrap();
    }
    assert!(!drain_queued(&rx));
    assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
    for e in [InputEvent::Enter, InputEvent::Interrupt, InputEvent::Enter] {
        tx.send(e).unwrap();
    }
    assert!(drain_queued(&rx));
    assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
}

#[test]
fn an_enter_typed_before_the_prompt_does_not_answer_it() {
    let mut events = good_replies();
    // Typed during the closes or the summary, long before the prompt.
    events.push(InputEvent::Enter);
    let (tx, rx) = inbox_of(events);
    // The hook runs when the prompt is on the screen; time from there, not
    // from the start of the run (which also holds the whole scenario).
    let prompted = std::sync::Arc::new(std::sync::Mutex::new(None::<Instant>));
    let prompted_in = prompted.clone();
    // The real Enter arrives 200 ms after the prompt is on the screen.
    let hook: Box<dyn FnOnce() + Send> = Box::new(move || {
        *prompted_in.lock().unwrap() = Some(Instant::now());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = tx.send(InputEvent::Enter);
        });
    });
    let ran = run_core(World::new(), rx, false, |_| {}, Some(hook));
    assert!(ran.exited(0), "{}", ran.out);
    let prompted_at = prompted.lock().unwrap().expect("the prompt hook ran");
    assert!(
        prompted_at.elapsed() >= Duration::from_millis(150),
        "the early Enter answered the prompt"
    );
}

#[test]
fn a_failed_demo_run_also_waits_for_enter_before_closing_its_tab() {
    let ran = run_demo(
        World::new(),
        vec![reply(WORKER, "demo-worker", "Status: BLOCKED - demo-1")],
    );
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
    let ran = run_in(world, rx, false, |_| {});
    assert!(ran.exited(130), "{}", ran.out);
    assert!(!ran.out.contains("Press Enter"), "{}", ran.out);
}

#[test]
fn a_send_that_fails_is_never_retried() {
    let mut world = World::new();
    world.send_fails = true;
    let ran = run_check(world, vec![]);
    assert!(ran.exited(1), "{}", ran.out);
    let last = ran.result().steps.last().unwrap().clone();
    assert_eq!(last.name, "send-task");
    assert!(last.detail.contains("exit 1"), "{}", last.detail);
    assert!(last.detail.contains("no route"), "{}", last.detail);
    assert_eq!(ran.calls_of("msg send").len(), 1);
}

#[test]
fn a_header_id_in_another_spelling_is_still_the_sender() {
    let mut events = good_replies();
    events[0] = reply(
        &WORKER.to_uppercase(),
        "demo-worker",
        &ready_status(TASK, 1),
    );
    events[2] = reply(
        &WORKER.replace('-', ""),
        "demo-worker",
        &ready_status(TASK, 2),
    );
    let ran = run_check(World::new(), events);
    assert!(ran.exited(0), "{}", ran.out);
}

#[test]
fn a_failing_msg_list_is_retried_until_the_deadline() {
    let world = World::new();
    world.list_failures.set(2);
    let ran = run_check(world, good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    assert!(ran.result().ok);
}

#[test]
fn a_msg_list_that_always_fails_ends_the_unlist_wait_with_its_error() {
    let world = World::new();
    world.list_failures.set(u32::MAX);
    let ran = run_check(world, good_replies());
    assert!(ran.exited(1), "{}", ran.out);
    let last = ran.result().steps.last().unwrap().clone();
    assert_eq!(last.name, "close-reviewer-1");
    assert!(
        last.detail.contains("msg list failed: noriba is busy"),
        "{}",
        last.detail
    );
}

#[test]
fn an_enter_pressed_during_a_wait_is_not_a_reply_and_not_an_error() {
    let mut events = vec![InputEvent::Enter];
    events.extend(good_replies());
    let ran = run_check(World::new(), events);
    assert!(ran.exited(0), "{}", ran.out);
}

#[test]
fn cleanup_closes_the_newest_terminal_first() {
    // Reviewer 1 never answers: the worker and reviewer 1 are open at the failure.
    let ran = run_check(
        World::new(),
        vec![reply(WORKER, "demo-worker", &ready_status(TASK, 1))],
    );
    assert!(ran.exited(1), "{}", ran.out);
    let closed: Vec<&str> = ran
        .calls_of("terminal close")
        .iter()
        .map(|a| a[2].as_str())
        .collect();
    assert_eq!(closed, vec![REV1, WORKER]);
}

#[test]
fn a_terminal_that_closed_by_itself_is_still_unregistered() {
    // Registered, but noriba no longer knows it: `terminal not found`.
    let (_tx, rx) = inbox_of(good_replies());
    let ran = run_in(World::new(), rx, true, |dir| {
        dir.register(STRAY, "demo-worker").unwrap();
    });
    assert!(ran.exited(0), "{}", ran.out);
    assert!(ran.registered().is_empty());
}

#[test]
fn the_cleanup_error_is_one_clean_line() {
    let mut world = World::new();
    world.stuck = Some(WORKER);
    let ran = run_check(world, good_replies());
    let error = ran.result().error.expect("an error");
    assert!(!error.contains(['\n', '\x1b']), "{error:?}");
    assert!(error.contains("second line"), "{error:?}");
}

#[test]
fn the_sweep_leaves_the_controllers_own_tab_alone() {
    // The entry registers the controller's own tab on line 1 of the registry.
    let (_tx, rx) = inbox_of(good_replies());
    let ran = run_in(World::new(), rx, true, |dir| {
        dir.register(OWN, "demo-controller").unwrap();
    });
    assert!(ran.exited(0), "{}", ran.out);
    assert!(
        ran.calls_of("terminal close").iter().all(|a| a[2] != OWN),
        "the controller closed its own tab"
    );
    assert_eq!(ran.open, vec![OWN.to_string()]);
    assert_eq!(ran.registered(), vec![OWN.to_string()]);
}

#[test]
fn the_sweep_knows_its_own_tab_in_any_spelling() {
    let (_tx, rx) = inbox_of(good_replies());
    let ran = run_in(World::new(), rx, true, |dir| {
        dir.register(&OWN.to_uppercase(), "demo-controller")
            .unwrap();
    });
    assert!(ran.exited(0), "{}", ran.out);
    assert_eq!(ran.open, vec![OWN.to_string()]);
}

#[test]
fn the_finished_line_is_the_last_line_of_the_log() {
    let ran = run_check(World::new(), good_replies());
    let log = ran.file("controller.log");
    assert_eq!(log.lines().last(), Some("finished: PASS"), "{log}");
    let ran = run_check(World::new(), vec![]);
    assert_eq!(
        ran.file("controller.log").lines().last(),
        Some("finished: FAIL")
    );
}

#[test]
fn the_finished_line_is_logged_even_when_result_json_cannot_be_written() {
    // `result.json.tmp` cannot be written: the write fails, and the log still
    // says how the scenario ended (the exit code is 1 for the write).
    let (_tx, rx) = inbox_of(good_replies());
    let ran = run_in(World::new(), rx, true, |dir| {
        std::fs::create_dir(dir.path().join("result.json.tmp")).unwrap();
    });
    assert!(ran.exited(1), "{}", ran.out);
    assert!(
        ran.out.contains("could not write result.json"),
        "{}",
        ran.out
    );
    assert_eq!(
        ran.file("controller.log").lines().last(),
        Some("finished: PASS")
    );
}

#[test]
fn a_demo_waits_for_enter_after_result_json_could_not_be_written() {
    let (tx, rx) = inbox_of(good_replies());
    let hook: Box<dyn FnOnce() + Send> = Box::new(move || {
        let _ = tx.send(InputEvent::Enter);
    });
    let ran = run_core(
        World::new(),
        rx,
        false,
        |dir| std::fs::create_dir(dir.path().join("result.json.tmp")).unwrap(),
        Some(hook),
    );
    assert!(ran.exited(1), "{}", ran.out);
    let shown = &ran.out;
    let failed = shown
        .find("could not write result.json")
        .expect("the error");
    let prompt = shown
        .find("Press Enter to close this demo")
        .expect("the prompt");
    assert!(failed < prompt, "{shown}");
}
