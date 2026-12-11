//! A rehearsal whose controller tab left `msg list` without a result (#370).

use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::report::{Mode, RunResult, result_json};
use crate::demo::test_support::ScriptedRunner;
use std::cell::{Cell, RefCell};

const ORIGIN: &str = "44444444-4444-4444-8444-444444444444";
const CTRL: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

/// A clock that moves by the length of every sleep and never on a reading.
struct SleepClock {
    base: Instant,
    millis: Cell<u64>,
}

impl Clock for SleepClock {
    fn now(&self) -> Instant {
        self.base + Duration::from_millis(self.millis.get())
    }
}

fn out(code: i32, stdout: &str) -> CliOutput {
    CliOutput {
        code,
        stdout: stdout.to_string(),
        stderr: String::new(),
    }
}

/// What `msg list` answers at its nth call (from 0).
#[derive(Clone, Copy, PartialEq)]
enum Listing {
    Listed,
    Absent,
    Fails,
}

struct Ran {
    code: String,
    err: String,
    lists: usize,
    closed: Vec<String>,
    dir_kept: bool,
    secs: u64,
}

/// Runs the entry with a controller that writes `log` and then follows
/// `listing`; `result_at` is the second at which `result.json` appears.
fn run(
    listing: impl Fn(usize) -> Listing,
    log: &str,
    result_at: Option<u64>,
    timeout_secs: u64,
) -> Ran {
    let base = tempfile::tempdir().unwrap();
    let found: RefCell<Option<PathBuf>> = RefCell::new(None);
    let lists = Cell::new(0usize);
    let clock = SleepClock {
        base: Instant::now(),
        millis: Cell::new(0),
    };
    let runner = ScriptedRunner::new(|args: &[String], _stdin: Option<&str>| {
        let word = |i: usize| args.get(i).map(String::as_str);
        match (word(0), word(1)) {
            (Some("msg"), Some("status")) => out(0, ""),
            (Some("terminal"), Some("open")) => {
                *found.borrow_mut() = fs::read_dir(base.path())
                    .unwrap()
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .next();
                if !log.is_empty() {
                    let dir = found.borrow().clone().unwrap();
                    fs::write(dir.join("controller.log"), log).unwrap();
                }
                out(0, &format!("{CTRL}\n"))
            }
            (Some("terminal"), Some("close")) => out(0, ""),
            (Some("msg"), Some("list")) => {
                let n = lists.get();
                lists.set(n + 1);
                match listing(n) {
                    Listing::Listed => out(
                        0,
                        &format!("ID ROLE HOST PID\n{CTRL}  demo-controller  h  1\n"),
                    ),
                    Listing::Absent => out(0, "ID ROLE HOST PID\n"),
                    Listing::Fails => out(1, ""),
                }
            }
            other => panic!("unexpected call: {other:?}"),
        }
    });
    let written = Cell::new(false);
    let sleep = |d: Duration| {
        clock.millis.set(clock.millis.get() + d.as_millis() as u64);
        if !written.get() && result_at.is_some_and(|s| clock.millis.get() >= s * 1000) {
            written.set(true);
            let dir = found.borrow().clone().unwrap();
            let result = RunResult {
                ok: true,
                mode: Mode::Demo,
                elapsed_ms: 1,
                steps: Vec::new(),
                error: None,
                run_dir: None,
            };
            fs::write(dir.join("result.json"), result_json(&result).to_string()).unwrap();
        }
    };
    let timing = Timing {
        clock: &clock,
        sleep: &sleep,
        poll: Duration::from_millis(200),
        list_poll: Duration::from_millis(100),
        check_leave_limit: Duration::from_secs(5),
        controller_check: Duration::from_secs(1),
        controller_grace: Duration::from_secs(15),
        done: &|| {},
    };
    let cfg = EntryConfig {
        exe: "C:/tools/noriba-cli.exe".into(),
        origin: ORIGIN.to_string(),
        check: true,
        json: false,
        timeout: Duration::from_secs(timeout_secs),
        base: base.path().to_path_buf(),
    };
    let flag = AtomicBool::new(false);
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let code = run_entry_with(&cfg, &runner, &flag, &mut o, &mut e, &timing);
    let closed = runner
        .calls()
        .into_iter()
        .filter(|(a, _)| {
            a.first().map(String::as_str) == Some("terminal")
                && a.get(1).map(String::as_str) == Some("close")
        })
        .map(|(a, _)| a[2].clone())
        .collect();
    Ran {
        code: format!("{code:?}"),
        err: String::from_utf8_lossy(&e).into_owned(),
        lists: lists.get(),
        closed,
        dir_kept: fs::read_dir(base.path()).unwrap().count() == 1,
        secs: clock.millis.get() / 1000,
    }
}

#[test]
fn a_controller_absent_after_being_listed_fails_the_run_fast() {
    let ran = run(
        |n| {
            if n < 2 {
                Listing::Listed
            } else {
                Listing::Absent
            }
        },
        "controller started\nstep 1/12 open-worker\n",
        None,
        600,
    );
    assert!(ran.code.contains('1'), "{} / {}", ran.code, ran.err);
    assert!(
        ran.err
            .contains("the controller tab ended without a result"),
        "{}",
        ran.err
    );
    // Two listed looks, then three absent ones in a row; nowhere near 600 s.
    assert_eq!(ran.lists, 5);
    assert!(ran.secs < 10, "{} s", ran.secs);
    assert_eq!(ran.closed, vec![CTRL.to_string()]);
    assert!(ran.dir_kept);
    assert!(ran.err.contains("step 1/12 open-worker"), "{}", ran.err);
}

#[test]
fn absence_must_be_seen_three_times_in_a_row() {
    // Absent, listed, absent, absent, listed ...: never three in a row.
    let ran = run(
        |n| match n {
            0 | 3 | 4 | 6 => Listing::Listed,
            1 | 2 | 5 => Listing::Absent,
            _ => Listing::Listed,
        },
        "",
        Some(20),
        600,
    );
    assert!(ran.code.contains('0'), "{} / {}", ran.code, ran.err);
}

#[test]
fn a_list_failure_is_not_absence() {
    let ran = run(
        |n| {
            if n == 0 {
                Listing::Listed
            } else {
                Listing::Fails
            }
        },
        "",
        Some(30),
        600,
    );
    assert!(ran.code.contains('0'), "{} / {}", ran.code, ran.err);
    assert!(!ran.err.contains("ended without a result"), "{}", ran.err);
}

#[test]
fn a_failure_between_absences_breaks_the_run_of_three() {
    let ran = run(
        |n| match n {
            0 => Listing::Listed,
            1 | 2 | 4 | 5 => Listing::Absent,
            3 => Listing::Fails,
            _ => Listing::Listed,
        },
        "",
        Some(30),
        600,
    );
    assert!(ran.code.contains('0'), "{} / {}", ran.code, ran.err);
}

#[test]
fn a_controller_never_listed_fails_only_after_the_grace() {
    let ran = run(|_| Listing::Absent, "", None, 600);
    assert!(ran.code.contains('1'), "{} / {}", ran.code, ran.err);
    assert!(ran.err.contains("ended without a result"), "{}", ran.err);
    // Counted from the 15th second, then three looks.
    assert!((15..=19).contains(&ran.secs), "{} s", ran.secs);
}

#[test]
fn a_result_appearing_wins_over_absence() {
    // The controller leaves right after writing the result: the result is
    // read before the third absent look, so the run passes. (The extra read
    // after the third absent look is not reached by this script.)
    let ran = run(
        |n| {
            if n < 1 {
                Listing::Listed
            } else {
                Listing::Absent
            }
        },
        "",
        Some(3),
        600,
    );
    assert!(ran.code.contains('0'), "{} / {}", ran.code, ran.err);
    assert!(!ran.err.contains("ended without a result"), "{}", ran.err);
}

#[test]
fn msg_list_is_asked_about_once_a_second_not_every_poll() {
    // 200 ms polls: about ten looks in ten seconds, not fifty.
    let ran = run(
        |n| {
            if n < 10 {
                Listing::Listed
            } else {
                Listing::Absent
            }
        },
        "",
        Some(10),
        600,
    );
    assert!(ran.code.contains('0'), "{} / {}", ran.code, ran.err);
    assert!((9..=13).contains(&ran.lists), "{} lists", ran.lists);
}

#[test]
fn the_production_controller_check_timing_is_pinned() {
    // MSG-102 names these values.
    assert_eq!(TIMING.controller_grace, Duration::from_secs(15));
    assert_eq!(TIMING.controller_check, Duration::from_secs(1));
}
