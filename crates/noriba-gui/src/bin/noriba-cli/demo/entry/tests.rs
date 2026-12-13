use super::*;
use crate::demo::cli_ops::{CliOutput, native_shell};
use crate::demo::report::{Mode, RunResult, StepRecord, parse_result, result_json};
use crate::demo::run_dir::RunDir;
use crate::demo::test_support::ScriptedRunner;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Instant;

const ORIGIN: &str = "44444444-4444-4444-8444-444444444444";
const CTRL: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
const AGENT: &str = "11111111-1111-4111-8111-111111111111";
const AGENT2: &str = "22222222-2222-4222-8222-222222222222";
const EXE: &str = "C:/tools/noriba-cli.exe";

/// A clock that moves one second on every reading, so deadlines age with the
/// entry's own work and no test sleeps.
struct StepClock<'a> {
    base: Instant,
    reads: Cell<u32>,
    /// Seconds the fake noriba's slow answers have added so far.
    skew: &'a Cell<u64>,
}

impl Clock for StepClock<'_> {
    fn now(&self) -> Instant {
        self.reads.set(self.reads.get() + 1);
        self.base + Duration::from_secs(u64::from(self.reads.get()) + self.skew.get())
    }
}

/// What the fake controller does at one poll of the entry (one per sleep).
enum Play {
    /// Appends this text to `controller.log` as it is (no newline added).
    Log(&'static str),
    /// Appends a line to `terminals.txt`, as the controller does for an agent.
    Register(&'static str, &'static str),
    /// Writes `result.json` through tmp + rename, as the controller does.
    Result(RunResult),
    /// The same with text that is not a result.
    Raw(&'static str),
    /// Ctrl+C.
    Interrupt,
    /// The last log line and the result in the same poll, as `RunDir::finish` writes them.
    Both(&'static str, RunResult),
    /// A directory where `result.json` should be.
    ResultDir,
    /// A directory where `terminals.txt` should be (it cannot be read).
    BreakRegistry,
}

struct Case {
    check: bool,
    json: bool,
    timeout_secs: u64,
    /// The answer to `msg status`.
    status: CliOutput,
    /// The answer to `terminal open`; the controller's ID when `None`.
    open: Option<CliOutput>,
    plays: Vec<Play>,
    /// How many `msg list` calls still list the controller after the result.
    listed_polls: u32,
    /// The terminals whose `terminal close` says "terminal not found".
    gone: Vec<&'static str>,
    /// The terminals whose `terminal close` fails for another reason.
    stuck: Vec<&'static str>,
    /// `msg status` and `terminal open` each take 30 s.
    slow_noriba: bool,
    /// Ctrl+C arrives while `terminal open` runs (which then fails).
    interrupt_on_open: bool,
    /// Ctrl+C is already there when `msg status` has answered.
    preset_interrupt: bool,
    /// Every `msg list` fails.
    list_fails: bool,
    /// The controller registers this agent while its own tab is being closed.
    late_agent: Option<&'static str>,
}

impl Case {
    fn demo() -> Self {
        Self {
            check: false,
            json: false,
            timeout_secs: 600,
            status: ok(""),
            open: None,
            plays: Vec::new(),
            listed_polls: 0,
            gone: Vec::new(),
            stuck: Vec::new(),
            slow_noriba: false,
            interrupt_on_open: false,
            preset_interrupt: false,
            list_fails: false,
            late_agent: None,
        }
    }

    fn check() -> Self {
        Self {
            check: true,
            ..Self::demo()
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

fn step(ok: bool, detail: &str) -> StepRecord {
    StepRecord {
        name: "open-worker".to_string(),
        ok,
        ms: 5,
        detail: detail.to_string(),
    }
}

fn passing() -> RunResult {
    RunResult {
        ok: true,
        mode: Mode::Demo,
        elapsed_ms: 1234,
        steps: vec![step(true, "")],
        error: None,
        run_dir: None,
    }
}

fn failing(error: &str) -> RunResult {
    RunResult {
        ok: false,
        mode: Mode::Demo,
        elapsed_ms: 99,
        steps: vec![step(false, "no reply")],
        error: Some(error.to_string()),
        run_dir: Some("kept".to_string()),
    }
}

/// The one `noriba-demo-*` directory under `base`, if any.
fn run_dir_under(base: &Path) -> Option<std::path::PathBuf> {
    fs::read_dir(base)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("noriba-demo-"))
        })
}

fn apply(play: Play, dir: &Path, flag: &AtomicBool) {
    let run = RunDir::open_existing(dir).expect("the run dir");
    match play {
        Play::Log(text) => {
            use std::io::Write;
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("controller.log"))
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
        }
        Play::Register(tid, role) => run.register(tid, role).unwrap(),
        Play::Result(result) => run.write_result(&result_json(&result)).unwrap(),
        Play::Raw(text) => {
            fs::write(dir.join("result.json.tmp"), text).unwrap();
            fs::rename(dir.join("result.json.tmp"), dir.join("result.json")).unwrap();
        }
        Play::Interrupt => flag.store(true, Ordering::SeqCst),
        Play::Both(line, result) => {
            apply(Play::Log(line), dir, flag);
            apply(Play::Result(result), dir, flag);
        }
        Play::ResultDir => fs::create_dir(dir.join("result.json")).unwrap(),
        Play::BreakRegistry => {
            fs::remove_file(dir.join("terminals.txt")).unwrap();
            fs::create_dir(dir.join("terminals.txt")).unwrap();
        }
    }
}

struct Ran {
    code: String,
    out: String,
    err: String,
    calls: Vec<Vec<String>>,
    /// The run directory, whether or not it still exists.
    dir: Option<std::path::PathBuf>,
    /// For each `msg list` call: did the run directory exist then?
    dir_at_list: Vec<bool>,
    /// `terminals.txt` as the first `msg list` call saw it.
    registry_at_list: String,
    /// `terminals.txt` as the first `terminal close` call saw it.
    registry_at_close: String,
    /// `terminals.txt` when the run ended (empty when the dir is gone).
    registry_after: String,
    /// How often the end-of-run signal was given.
    done_calls: u32,
    sleeps: usize,
    /// What is left under the base directory.
    left: Vec<String>,
    _base: tempfile::TempDir,
}

impl Ran {
    fn exited(&self, n: u8) -> bool {
        self.code == format!("{:?}", ExitCode::from(n))
    }

    fn calls_of(&self, group: &str, sub: &str) -> Vec<&Vec<String>> {
        self.calls
            .iter()
            .filter(|a| a.first().map(String::as_str) == Some(group))
            .filter(|a| a.get(1).map(String::as_str) == Some(sub))
            .collect()
    }

    fn closed(&self) -> Vec<&str> {
        self.calls_of("terminal", "close")
            .iter()
            .map(|a| a[2].as_str())
            .collect()
    }

    fn dir_exists(&self) -> bool {
        self.dir.as_ref().is_some_and(|d| d.exists())
    }
}

/// Runs the entry against a fake noriba and a fake controller, under a 10 s
/// bound so a loop that does not end fails the test and never hangs it.
fn run(case: Case) -> Ran {
    bounded(move || run_unbounded(case))
}

fn bounded<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(10))
        .expect("the entry did not return within 10 s (it is waiting where it must not)")
}

fn run_unbounded(case: Case) -> Ran {
    let base = tempfile::tempdir().expect("temp dir");
    let base_path = base.path().to_path_buf();
    let found: RefCell<Option<std::path::PathBuf>> = RefCell::new(None);
    let listed_left = Cell::new(case.listed_polls);
    let dir_at_list = RefCell::new(Vec::new());
    let registry_at_list = RefCell::new(None::<String>);
    let registry_at_close = RefCell::new(None::<String>);
    let flag = AtomicBool::new(false);
    let gone = case.gone.clone();
    let stuck = case.stuck.clone();
    let open_answer = case.open.clone();
    let status = case.status.clone();
    let (preset, on_open, list_fails) = (
        case.preset_interrupt,
        case.interrupt_on_open,
        case.list_fails,
    );
    let late_agent = case.late_agent;
    let plays_of_case = case.plays;
    let skew = Cell::new(0u64);
    let slow = case.slow_noriba;
    let runner = ScriptedRunner::new(|args: &[String], _stdin: Option<&str>| {
        let word = |i: usize| args.get(i).map(String::as_str);
        match (word(0), word(1)) {
            (Some("msg"), Some("status")) => {
                if preset {
                    flag.store(true, Ordering::SeqCst);
                }
                if slow {
                    skew.set(skew.get() + 30);
                }
                status.clone()
            }
            (Some("terminal"), Some("open")) => {
                *found.borrow_mut() = run_dir_under(&base_path);
                if on_open {
                    flag.store(true, Ordering::SeqCst);
                }
                if slow {
                    skew.set(skew.get() + 30);
                }
                open_answer
                    .clone()
                    .unwrap_or_else(|| ok(&format!("{CTRL}\n")))
            }
            (Some("terminal"), Some("close")) => {
                if registry_at_close.borrow().is_none() {
                    let text = found
                        .borrow()
                        .as_ref()
                        .and_then(|d| fs::read_to_string(d.join("terminals.txt")).ok())
                        .unwrap_or_default();
                    *registry_at_close.borrow_mut() = Some(text);
                }
                if word(2) == Some(CTRL)
                    && let (Some(agent), Some(dir)) = (late_agent, found.borrow().as_ref())
                {
                    RunDir::open_existing(dir)
                        .unwrap()
                        .register(agent, "demo-reviewer")
                        .unwrap();
                }
                if stuck.contains(&word(2).unwrap_or("")) {
                    fail("the tab would not close")
                } else if gone.contains(&word(2).unwrap_or("")) {
                    fail("noriba-cli: terminal not found")
                } else {
                    ok("")
                }
            }
            (Some("msg"), Some("list")) if list_fails => {
                dir_at_list.borrow_mut().push(true);
                fail("noriba is busy")
            }
            (Some("msg"), Some("list")) => {
                let dir = found.borrow().clone();
                dir_at_list
                    .borrow_mut()
                    .push(dir.as_ref().is_some_and(|d| d.exists()));
                if registry_at_list.borrow().is_none() {
                    let text = dir
                        .as_ref()
                        .and_then(|d| fs::read_to_string(d.join("terminals.txt")).ok())
                        .unwrap_or_default();
                    *registry_at_list.borrow_mut() = Some(text);
                }
                let left = listed_left.get();
                if left > 0 {
                    listed_left.set(left - 1);
                    ok(&format!(
                        "ID ROLE HOST PID\n{CTRL}  demo-controller  host  1\n"
                    ))
                } else {
                    ok("ID ROLE HOST PID\n")
                }
            }
            other => panic!("unexpected call: {other:?}"),
        }
    });
    let plays = RefCell::new(VecDeque::from(plays_of_case));
    let done = Cell::new(0u32);
    let signal_done = || done.set(done.get() + 1);
    let sleeps = Cell::new(0usize);
    let sleep = |_: Duration| {
        sleeps.set(sleeps.get() + 1);
        let next = plays.borrow_mut().pop_front();
        if let Some(play) = next {
            let dir = found.borrow().clone().expect("a sleep before the open");
            apply(play, &dir, &flag);
        }
    };
    let clock = StepClock {
        base: Instant::now(),
        reads: Cell::new(0),
        skew: &skew,
    };
    let timing = Timing {
        clock: &clock,
        sleep: &sleep,
        poll: Duration::from_millis(200),
        list_poll: Duration::from_millis(200),
        check_leave_limit: Duration::from_secs(5),
        // The look at `msg list` while waiting for a result is switched off
        // here: `entry/gone_tests.rs` covers it.
        controller_check: Duration::from_secs(86_400),
        controller_grace: Duration::from_secs(86_400),
        done: &signal_done,
    };
    let cfg = EntryConfig {
        exe: EXE.into(),
        origin: ORIGIN.to_string(),
        check: case.check,
        json: case.json,
        timeout: Duration::from_secs(case.timeout_secs),
        base: base.path().to_path_buf(),
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_entry_with(&cfg, &runner, &flag, &mut out, &mut err, &timing);
    let left = fs::read_dir(base.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    Ran {
        code: format!("{code:?}"),
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
        calls: runner.calls().into_iter().map(|(a, _)| a).collect(),
        dir: found.borrow().clone(),
        dir_at_list: dir_at_list.into_inner(),
        registry_at_list: registry_at_list.into_inner().unwrap_or_default(),
        registry_at_close: registry_at_close.into_inner().unwrap_or_default(),
        registry_after: found
            .borrow()
            .as_ref()
            .and_then(|d| fs::read_to_string(d.join("terminals.txt")).ok())
            .unwrap_or_default(),
        done_calls: done.get(),
        sleeps: sleeps.get(),
        left,
        _base: base,
    }
}

#[test]
fn a_passing_run_prints_the_summary_echoes_the_log_and_removes_the_dir_after_the_controller_left() {
    let mut case = Case::demo();
    case.listed_polls = 3;
    case.plays = vec![
        Play::Log("controller started\n"),
        Play::Log("step 1/12 open-worker\nbad\x1b[31m line\n"),
        Play::Result(passing()),
    ];
    let ran = run(case);
    assert!(ran.exited(0), "{} / {}", ran.code, ran.err);
    assert!(ran.out.contains("  > controller started\n"), "{}", ran.out);
    assert!(
        ran.out.contains("  > step 1/12 open-worker\n"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("  > bad[31m line\n"), "{}", ran.out);
    assert!(!ran.out.contains('\x1b'), "{:?}", ran.out);
    assert!(ran.out.contains("ok      open-worker"), "{}", ran.out);
    assert!(ran.out.trim_end().ends_with("PASS") || ran.out.contains("PASS\n"));
    assert_eq!(
        ran.out
            .matches("Press Enter in the demo tab to close it.")
            .count(),
        1,
        "{}",
        ran.out
    );
    // Three polls list the controller, the fourth does not; the directory is
    // there for every one of them and gone afterwards.
    assert_eq!(ran.dir_at_list, vec![true; 4]);
    assert!(!ran.dir_exists());
    assert!(ran.left.is_empty(), "{:?}", ran.left);
    assert!(ran.closed().is_empty(), "{:?}", ran.closed());
    assert_eq!(
        ran.registry_at_list.lines().next(),
        Some(format!("{CTRL} demo-controller").as_str())
    );
}

#[test]
fn a_partial_last_log_line_waits_for_its_newline() {
    let mut case = Case::demo();
    case.plays = vec![
        Play::Log("one\ntw"),
        Play::Log("o\n"),
        Play::Result(passing()),
    ];
    let ran = run(case);
    assert!(ran.exited(0), "{}", ran.err);
    assert!(ran.out.contains("  > one\n  > two\n"), "{}", ran.out);
    assert!(!ran.out.contains("> tw\n"), "{}", ran.out);
}

#[test]
fn check_mode_echoes_no_log_and_prints_no_prompt() {
    let mut case = Case::check();
    case.plays = vec![Play::Log("hidden line\n"), Play::Result(passing())];
    let ran = run(case);
    assert!(ran.exited(0), "{}", ran.err);
    assert!(!ran.out.contains("hidden line"), "{}", ran.out);
    assert!(!ran.out.contains("Press Enter"), "{}", ran.out);
    assert!(ran.out.contains("PASS"), "{}", ran.out);
}

#[test]
fn json_leaves_only_the_result_on_stdout() {
    let mut case = Case::check();
    case.json = true;
    case.plays = vec![Play::Log("a line\n"), Play::Result(passing())];
    let ran = run(case);
    assert!(ran.exited(0), "{}", ran.err);
    let parsed = parse_result(&ran.out).expect("stdout is the result JSON and nothing else");
    assert_eq!(parsed, passing());
}

#[test]
fn json_in_demo_mode_sends_the_echo_and_the_prompt_to_stderr() {
    let mut case = Case::demo();
    case.json = true;
    case.listed_polls = 1;
    case.plays = vec![Play::Log("a line\n"), Play::Result(passing())];
    let ran = run(case);
    assert!(ran.exited(0), "{}", ran.err);
    assert!(parse_result(&ran.out).is_ok(), "{}", ran.out);
    assert!(ran.err.contains("  > a line\n"), "{}", ran.err);
    assert!(
        ran.err.contains("Press Enter in the demo tab"),
        "{}",
        ran.err
    );
}

#[test]
fn a_failed_result_exits_one_keeps_the_dir_and_prints_the_sanitised_error() {
    let mut case = Case::check();
    case.plays = vec![Play::Result(failing("cleanup: boom\x1b[31m red"))];
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert!(ran.dir_exists());
    let dir = ran.dir.as_ref().unwrap().display().to_string();
    assert!(
        ran.err.contains(&format!("run dir kept: {dir}")),
        "{}",
        ran.err
    );
    assert!(ran.out.contains("FAIL"), "{}", ran.out);
    assert!(
        ran.out.contains("error   cleanup: boom[31m red"),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains('\x1b') && !ran.err.contains('\x1b'));
}

#[test]
fn a_malformed_result_is_a_defect_at_once() {
    let mut case = Case::check();
    case.plays = vec![
        Play::Register(AGENT, "demo-worker"),
        Play::Raw("{ this is not json\x1b[31m"),
        Play::Log("never read\n"),
    ];
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert_eq!(ran.closed(), vec![AGENT, CTRL]);
    assert_eq!(ran.sleeps, 2, "it kept polling after a malformed result");
    assert!(ran.dir_exists());
    let dir = ran.dir.as_ref().unwrap().display().to_string();
    assert!(ran.err.contains(&dir), "{}", ran.err);
    assert!(ran.err.contains("not valid JSON"), "{}", ran.err);
    assert!(!ran.err.contains('\x1b'), "{:?}", ran.err);
}

#[test]
fn a_timeout_closes_every_registered_terminal_newest_first_and_keeps_the_dir() {
    let mut case = Case::check();
    case.timeout_secs = 10;
    case.plays = vec![Play::Register(AGENT, "demo-worker")];
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert_eq!(ran.closed(), vec![AGENT, CTRL]);
    assert!(ran.dir_exists());
    assert!(ran.err.contains("run dir kept:"), "{}", ran.err);
    assert!(ran.err.contains("timed out"), "{}", ran.err);
}

#[test]
fn several_agents_are_closed_newest_first_with_the_controller_last() {
    let mut case = Case::check();
    case.timeout_secs = 10;
    case.plays = vec![
        Play::Register(AGENT, "demo-worker"),
        Play::Register(AGENT2, "demo-reviewer"),
    ];
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert_eq!(ran.closed(), vec![AGENT2, AGENT, CTRL]);
    // The controller was registered first, before an agent line could come.
    assert_eq!(
        ran.registry_at_close.lines().collect::<Vec<_>>(),
        vec![
            format!("{CTRL} demo-controller"),
            format!("{AGENT} demo-worker"),
            format!("{AGENT2} demo-reviewer"),
        ]
    );
}

#[test]
fn the_kept_registry_lists_only_what_may_still_be_open() {
    let mut case = Case::check();
    case.timeout_secs = 10;
    case.plays = vec![
        Play::Register(AGENT, "demo-worker"),
        Play::Register(AGENT2, "demo-reviewer"),
    ];
    // One tab closed, one was already gone, the controller would not close.
    case.gone = vec![AGENT2];
    case.stuck = vec![CTRL];
    let ran = run(case);
    assert!(ran.exited(1));
    assert_eq!(
        ran.registry_after.lines().collect::<Vec<_>>(),
        vec![format!("{CTRL} demo-controller")],
        "{}",
        ran.err
    );
    assert!(ran.err.contains("could not close"), "{}", ran.err);
}

#[test]
fn after_a_clean_interrupt_the_kept_registry_is_empty() {
    let mut case = Case::check();
    case.plays = vec![Play::Register(AGENT, "demo-worker"), Play::Interrupt];
    let ran = run(case);
    assert!(ran.exited(130));
    assert_eq!(ran.registry_after.trim(), "");
}

#[test]
fn the_interrupt_flag_closes_the_same_terminals_and_exits_130() {
    let mut case = Case::check();
    case.plays = vec![Play::Register(AGENT, "demo-worker"), Play::Interrupt];
    let ran = run(case);
    assert!(ran.exited(130), "{}", ran.code);
    assert_eq!(ran.closed(), vec![AGENT, CTRL]);
    assert!(ran.dir_exists());
    assert!(ran.err.contains("run dir kept:"), "{}", ran.err);
}

#[test]
fn a_terminal_already_gone_is_fine_and_a_failed_close_is_printed() {
    let mut case = Case::check();
    case.timeout_secs = 10;
    case.plays = vec![Play::Register(AGENT, "demo-worker")];
    case.gone = vec![AGENT];
    let ran = run(case);
    assert!(ran.exited(1));
    assert_eq!(ran.closed(), vec![AGENT, CTRL]);
    assert!(!ran.err.contains("could not close"), "{}", ran.err);
}

#[test]
fn messaging_not_ready_prints_noricas_text_then_the_hint_and_does_nothing_else() {
    let mut case = Case::demo();
    case.status = fail("the project passcode is not set\x1b[31m!\nsecond line\n");
    let ran = run(case);
    assert!(ran.exited(2), "{}", ran.code);
    assert!(
        ran.err
            .starts_with("the project passcode is not set[31m!\nsecond line\n"),
        "{}",
        ran.err
    );
    let hint = ran
        .err
        .find("noriba-cli: demo sdd needs messaging for this project (fix what the message above names in the project settings)")
        .expect("the hint");
    assert!(hint > 0, "{}", ran.err);
    assert!(!ran.err.contains('\x1b'));
    assert_eq!(
        ran.calls,
        vec![vec!["msg".to_string(), "status".to_string()]]
    );
    assert!(ran.left.is_empty(), "{:?}", ran.left);
    assert!(ran.out.is_empty());
}

#[test]
fn the_controller_is_opened_with_the_fixed_command_and_never_in_the_run_dir() {
    for check in [false, true] {
        let mut case = if check { Case::check() } else { Case::demo() };
        case.plays = vec![Play::Result(passing())];
        let ran = run(case);
        let opens = ran.calls_of("terminal", "open");
        assert_eq!(opens.len(), 1);
        let dir = ran.dir.as_ref().unwrap().display().to_string();
        let mut want: Vec<String> = [
            "terminal",
            "open",
            "--role",
            "demo-controller",
            "--close-on-exit",
            "--shell",
            native_shell(),
        ]
        .map(String::from)
        .to_vec();
        if check {
            want.push("--background".to_string());
        }
        want.extend(
            [
                "--",
                EXE,
                "demo",
                "controller",
                "--run-dir",
                &dir,
                "--origin",
                ORIGIN,
                "--origin-pid",
            ]
            .map(String::from),
        );
        want.push(std::process::id().to_string());
        if check {
            want.push("--check".to_string());
        }
        assert_eq!(opens[0], &want, "check = {check}");
        assert!(!opens[0].iter().any(|a| a == "--cwd"));
    }
}

#[test]
fn a_failed_open_prints_the_error_removes_the_dir_and_exits_one() {
    let mut case = Case::check();
    case.open = Some(fail("no room for another tab\n"));
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert!(ran.err.contains("no room for another tab"), "{}", ran.err);
    assert!(ran.left.is_empty(), "{:?}", ran.left);
    assert_eq!(ran.sleeps, 0);
}

#[test]
fn the_demo_waits_for_the_controller_without_a_limit() {
    let mut case = Case::demo();
    case.listed_polls = 30;
    case.plays = vec![Play::Result(passing())];
    let ran = run(case);
    assert!(ran.exited(0), "{}", ran.err);
    assert_eq!(ran.dir_at_list.len(), 31);
    assert!(ran.dir_at_list.iter().all(|seen| *seen));
    assert!(ran.closed().is_empty(), "{:?}", ran.closed());
    assert!(!ran.dir_exists());
}

#[test]
fn check_mode_closes_a_controller_that_is_still_listed_after_five_seconds() {
    let mut case = Case::check();
    case.listed_polls = u32::MAX;
    case.plays = vec![Play::Result(passing())];
    let ran = run(case);
    assert!(ran.exited(0), "{}", ran.err);
    assert_eq!(ran.closed(), vec![CTRL]);
    assert!(ran.dir_at_list.iter().all(|seen| *seen));
    assert!(ran.dir_at_list.len() >= 2);
    assert!(!ran.dir_exists());
}

#[test]
fn ctrl_c_while_waiting_for_the_controller_closes_it_and_keeps_the_run_code() {
    let mut case = Case::demo();
    case.listed_polls = u32::MAX;
    case.plays = vec![Play::Result(passing()), Play::Interrupt];
    let ran = run(case);
    assert!(ran.exited(0), "{} / {}", ran.code, ran.err);
    assert_eq!(ran.closed(), vec![CTRL]);
    assert!(!ran.dir_exists());
}

#[test]
fn a_failed_run_keeps_its_dir_after_the_controller_left() {
    let mut case = Case::demo();
    case.listed_polls = 2;
    case.plays = vec![Play::Result(failing("boom"))];
    let ran = run(case);
    assert!(ran.exited(1));
    assert!(ran.dir_exists());
    assert!(ran.err.contains("run dir kept:"), "{}", ran.err);
    assert!(ran.out.contains("Press Enter in the demo tab to close it."));
}

#[test]
fn remove_failure_is_a_warning() {
    let warning = removal_warning(&std::io::Error::other("in use"), Path::new("D"));
    assert!(warning.contains("could not remove"), "{warning}");
    assert!(warning.contains("in use"), "{warning}");
}

#[test]
fn json_with_a_failed_result_keeps_the_error_off_stdout() {
    let mut case = Case::check();
    case.json = true;
    case.plays = vec![Play::Result(failing("cleanup: boom"))];
    let ran = run(case);
    assert!(ran.exited(1));
    let parsed = parse_result(&ran.out).expect("stdout is the result JSON and nothing else");
    assert!(!parsed.ok);
    assert!(ran.err.contains("cleanup: boom"), "{}", ran.err);
    assert!(ran.err.contains("run dir kept:"), "{}", ran.err);
}

#[test]
fn the_last_log_lines_written_with_the_result_are_echoed() {
    let mut case = Case::demo();
    case.plays = vec![Play::Both("finished: PASS\n", passing())];
    let ran = run(case);
    assert!(ran.exited(0), "{}", ran.err);
    assert!(ran.out.contains("  > finished: PASS\n"), "{}", ran.out);
}

#[test]
fn a_result_that_is_a_directory_ends_the_run_at_once() {
    let mut case = Case::check();
    case.plays = vec![Play::Register(AGENT, "demo-worker"), Play::ResultDir];
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert_eq!(ran.sleeps, 2);
    assert!(ran.dir_exists());
    assert!(ran.err.contains("not a plain file"), "{}", ran.err);
    assert_eq!(ran.closed(), vec![AGENT, CTRL]);
}

#[test]
fn ten_failing_msg_lists_end_the_wait_for_the_controller_with_a_warning() {
    let mut case = Case::demo();
    case.list_fails = true;
    case.plays = vec![Play::Result(passing())];
    let ran = run(case);
    assert!(ran.exited(0), "{} / {}", ran.code, ran.err);
    assert_eq!(ran.dir_at_list.len(), 10);
    assert!(ran.err.contains("msg list keeps failing"), "{}", ran.err);
    assert!(!ran.dir_exists());
}

#[test]
fn the_end_of_run_signal_is_given_once_on_every_way_out() {
    let cases: Vec<Case> = {
        let mut not_ready = Case::demo();
        not_ready.status = fail("no");
        let mut passed = Case::check();
        passed.plays = vec![Play::Result(passing())];
        let mut timed_out = Case::check();
        timed_out.timeout_secs = 10;
        let mut open_failed = Case::check();
        open_failed.open = Some(fail("no"));
        vec![not_ready, passed, timed_out, open_failed]
    };
    for case in cases {
        assert_eq!(run(case).done_calls, 1);
    }
}

#[test]
fn the_timeout_runs_from_the_top_of_the_run() {
    // The preflight and the open take 60 s of the fake clock: a 10 s limit
    // that started at the top is over at the first poll; one that started
    // after the open would run for ten more polls.
    let mut case = Case::check();
    case.timeout_secs = 10;
    case.slow_noriba = true;
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert!(ran.err.contains("timed out"), "{}", ran.err);
    assert_eq!(ran.sleeps, 0);
}

#[test]
fn ctrl_c_during_the_open_exits_130_and_keeps_the_dir_for_a_tab_that_may_have_opened() {
    let mut case = Case::demo();
    case.interrupt_on_open = true;
    case.open = Some(fail("killed by the same Ctrl+C"));
    let ran = run(case);
    assert!(ran.exited(130), "{}", ran.code);
    assert!(ran.dir_exists());
    assert!(ran.err.contains("run dir kept:"), "{}", ran.err);
    assert!(ran.err.contains("may have opened"), "{}", ran.err);
}

#[test]
fn ctrl_c_before_the_open_opens_nothing_and_makes_no_dir() {
    let mut case = Case::demo();
    case.preset_interrupt = true;
    let ran = run(case);
    assert!(ran.exited(130), "{}", ran.code);
    assert!(ran.calls_of("terminal", "open").is_empty());
    assert!(ran.left.is_empty(), "{:?}", ran.left);
}

#[test]
fn an_agent_registered_while_the_controller_closes_is_closed_too() {
    let mut case = Case::check();
    case.timeout_secs = 10;
    case.late_agent = Some(AGENT2);
    case.plays = vec![Play::Register(AGENT, "demo-worker")];
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert_eq!(ran.closed(), vec![AGENT, CTRL, AGENT2]);
    assert_eq!(ran.registry_after.trim(), "");
}

#[test]
fn an_unreadable_registry_is_a_warning_and_the_controller_is_still_closed() {
    let mut case = Case::check();
    case.timeout_secs = 10;
    case.plays = vec![Play::BreakRegistry];
    let ran = run(case);
    assert!(ran.exited(1), "{}", ran.code);
    assert!(
        ran.err.contains("could not read the registry"),
        "{}",
        ran.err
    );
    assert_eq!(ran.closed(), vec![CTRL]);
}

#[test]
fn ctrl_c_during_an_open_that_succeeds_closes_the_controller_and_exits_130() {
    // The open child is in its own process group, so the Ctrl+C does not kill
    // it: the open returns the ID, and the first look at the flag closes it.
    let mut case = Case::demo();
    case.interrupt_on_open = true;
    let ran = run(case);
    assert!(ran.exited(130), "{}", ran.code);
    assert_eq!(ran.closed(), vec![CTRL]);
    assert!(ran.dir_exists());
    assert_eq!(ran.registry_after.trim(), "");
    assert!(!ran.err.contains("may have opened"), "{}", ran.err);
}

#[test]
fn the_check_mode_close_after_five_seconds_unregisters_the_controller() {
    let mut case = Case::check();
    case.listed_polls = u32::MAX;
    case.plays = vec![Play::Result(failing("boom"))];
    let ran = run(case);
    assert!(ran.exited(1));
    assert_eq!(ran.closed(), vec![CTRL]);
    assert!(ran.dir_exists());
    assert_eq!(ran.registry_after.trim(), "");
}
