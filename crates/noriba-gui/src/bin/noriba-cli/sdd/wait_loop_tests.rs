//! The loop of `sdd wait` on a virtual clock: no real sleeping (#382).

use super::tests::{PREFIX, TID};
use super::*;
use crate::demo::test_support::ScriptedRunner;
use crate::sdd::handoff;
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;

/// A clock that only moves when the loop sleeps.
struct Virtual {
    now: Cell<Instant>,
    start: Instant,
}

impl Virtual {
    fn new() -> Virtual {
        let start = Instant::now();
        Virtual {
            now: Cell::new(start),
            start,
        }
    }
    fn elapsed(&self) -> Duration {
        self.now.get() - self.start
    }
}

impl Clock for Virtual {
    fn now(&self) -> Instant {
        self.now.get()
    }
}

/// A temp folder with its `SddDir`, the handoff file path and a virtual clock.
struct Fixture {
    t: tempfile::TempDir,
    d: SddDir,
    f: PathBuf,
    clock: Virtual,
}

impl Fixture {
    fn new() -> Fixture {
        let t = tempfile::tempdir().unwrap();
        let d = SddDir::open(t.path()).unwrap();
        let f = t.path().join("r.md");
        Fixture {
            t,
            d,
            f,
            clock: Virtual::new(),
        }
    }

    fn secs(&self) -> u64 {
        self.clock.elapsed().as_secs()
    }

    /// `wait` on the fixture's file, with `runner` answering the children.
    fn wait(&self, runner: &dyn CliRunner, idle: Option<u32>, max: Option<u32>) -> Out {
        self.wait_with(runner, idle, max, &|_| {})
    }

    /// `wait`, and `on_sleep` runs after every pause (the virtual clock has
    /// moved), to change the file as a worker would.
    fn wait_with(
        &self,
        runner: &dyn CliRunner,
        idle: Option<u32>,
        max: Option<u32>,
        on_sleep: &dyn Fn(&Fixture),
    ) -> Out {
        let sleep = |dur: Duration| {
            self.clock.now.set(self.clock.now.get() + dur);
            on_sleep(self);
        };
        let req = Req {
            dir: &self.d,
            file: &self.f,
            status: PREFIX,
            tid: TID,
            idle,
            max_minutes: max,
        };
        wait(
            &Seams {
                runner,
                clock: &self.clock,
                sleep: &sleep,
            },
            &req,
        )
    }
}

fn ok(stdout: &str) -> CliOutput {
    CliOutput {
        code: 0,
        stdout: stdout.into(),
        stderr: String::new(),
    }
}

fn fail(stderr: &str) -> CliOutput {
    CliOutput {
        code: 1,
        stdout: String::new(),
        stderr: stderr.into(),
    }
}

const OTHER_TAB: &str = "11111111-2222-4333-8444-555555555555  worker\n";

/// Answers `terminal peek` with `peek` and `msg list` with `list`.
fn children(
    peek: CliOutput,
    list: CliOutput,
) -> ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput> {
    ScriptedRunner::new(move |args, _| match args[0].as_str() {
        "terminal" => peek.clone(),
        _ => list.clone(),
    })
}

#[test]
fn the_loop_finishes_as_soon_as_the_status_line_appears() {
    let fx = Fixture::new();
    fs::write(&fx.f, "Status: DONE - old round\n").unwrap();
    handoff::record_baseline(&fx.d, &fx.f).unwrap();
    let runner = ScriptedRunner::new(|_, _| ok("working\n"));
    let o = fx.wait_with(&runner, None, None, &|fx| {
        if fx.secs() >= 10 {
            fs::write(&fx.f, "Status: DONE - old round\nStatus: DONE - round 2\n").unwrap();
        }
    });
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout, "Status: DONE - round 2\n");
    // Files are read every 5 s: caught on the first read after the write.
    assert_eq!(fx.secs(), 10);
}

#[test]
fn the_loop_peeks_every_60_seconds_with_40_lines() {
    let fx = Fixture::new();
    let n = Cell::new(0u32);
    let runner = ScriptedRunner::new(|_, _| {
        n.set(n.get() + 1);
        ok(&format!("frame {}\n", n.get()))
    });
    let o = fx.wait(&runner, Some(100), Some(3));
    assert_eq!(o.code, 4, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("stalled: "), "{}", o.stdout);
    assert!(o.stdout.contains("--max-minutes"), "{}", o.stdout);
    assert_eq!(fx.secs(), 180);
    let calls = runner.calls();
    let want: Vec<String> = ["terminal", "peek", TID, "--lines", "40"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(calls.iter().all(|(a, _)| *a == want), "{calls:?}");
    // At 0, 60, 120 and 180 s: a due screen check runs before a stall is
    // reported at the same tick, so a gone tab can win.
    assert_eq!(calls.len(), 4);
}

#[test]
fn an_idle_stall_prints_the_reason_and_the_last_screen_lines() {
    let fx = Fixture::new();
    let runner = ScriptedRunner::new(|_, _| ok("thinking...\nprompt> \n"));
    let o = fx.wait(&runner, Some(1), None);
    assert_eq!(o.code, 4);
    assert!(o.stdout.starts_with("stalled: "), "{}", o.stdout);
    assert!(
        o.stdout
            .contains("--- last 20 lines ---\nthinking...\nprompt> \n"),
        "{}",
        o.stdout
    );
    assert_eq!(fx.secs(), 60);
}

#[test]
fn idle_comes_from_environment_md_when_the_flag_is_absent() {
    let fx = Fixture::new();
    fs::write(fx.t.path().join("environment.md"), "- idle_minutes: 2\n").unwrap();
    let runner = ScriptedRunner::new(|_, _| ok("same\n"));
    assert_eq!(fx.wait(&runner, None, None).code, 4);
    assert_eq!(fx.secs(), 120);
    // The flag wins over the file.
    assert_eq!(fx.wait(&runner, Some(1), None).code, 4);
    assert_eq!(fx.secs() - 120, 60);
}

#[test]
fn the_loop_reports_a_gone_tab_after_two_checks_a_minute_apart() {
    let fx = Fixture::new();
    let seen: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let runner = ScriptedRunner::new(|args, _| {
        seen.borrow_mut().push(args[..2].join(" "));
        match args[0].as_str() {
            "terminal" => fail("noriba-cli: terminal not found: x\n"),
            // `msg list`: other tabs, not this one.
            _ => ok(OTHER_TAB),
        }
    });
    let o = fx.wait(&runner, Some(100), None);
    assert_eq!(o.code, 3, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("gone: "), "{}", o.stdout);
    assert!(o.stdout.contains(TID), "{}", o.stdout);
    assert_eq!(fx.secs(), 60);
    assert_eq!(
        *seen.borrow(),
        ["terminal peek", "msg list", "terminal peek", "msg list"]
    );
}

#[test]
fn a_msg_list_that_fails_never_makes_the_loop_say_gone() {
    let fx = Fixture::new();
    let runner = children(
        fail("terminal not found: x\n"),
        fail("messaging is not joined\n"),
    );
    let o = fx.wait(&runner, Some(5), None);
    assert_eq!(o.code, 4, "{}{}", o.stdout, o.stderr);
}

#[test]
fn a_corrupt_handoffs_file_is_an_error_not_a_silent_whole_file_search() {
    let fx = Fixture::new();
    fs::write(fx.t.path().join("handoffs.tsv"), "not a row\n").unwrap();
    let runner = ScriptedRunner::new(|_, _| ok("x\n"));
    let o = fx.wait(&runner, Some(1), None);
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains("handoffs.tsv"), "{}", o.stderr);
    assert!(runner.calls().is_empty());
}

#[test]
fn the_loop_prints_why_the_screen_was_not_read_on_a_stall() {
    let fx = Fixture::new();
    let runner = ScriptedRunner::new(|_, _| {
        fail("noriba-cli: this noriba does not support `terminal peek` (update noriba)\n")
    });
    let o = fx.wait(&runner, Some(1), None);
    assert_eq!(o.code, 4);
    assert_eq!(
        o.stdout,
        "stalled: no activity for 1 minute\nscreen: not read (noriba-cli: this noriba does not support `terminal peek` (update noriba))\n"
    );
}

#[test]
fn gone_at_the_same_tick_wins_over_an_idle_stall() {
    let fx = Fixture::new();
    let runner = children(fail("terminal not found: x\n"), ok(OTHER_TAB));
    let o = fx.wait(&runner, Some(1), None);
    assert_eq!(o.code, 3, "{}{}", o.stdout, o.stderr);
    assert_eq!(fx.secs(), 60);
}

#[test]
fn done_written_at_the_gone_tick_still_wins_over_gone() {
    let fx = Fixture::new();
    // At 60 s the tab is gone for the second time (not found, not listed) ...
    let runner = children(fail("terminal not found: x\n"), ok(OTHER_TAB));
    // ... and the worker wrote its status line just before that tick.
    let o = fx.wait_with(&runner, Some(100), None, &|fx| {
        if fx.secs() >= 60 {
            fs::write(&fx.f, "Status: DONE - x\n").unwrap();
        }
    });
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout, "Status: DONE - x\n");
    assert_eq!(fx.secs(), 60);
}

#[test]
fn a_screen_change_seen_at_the_stall_tick_keeps_the_wait_alive() {
    let fx = Fixture::new();
    let n = Cell::new(0u32);
    // "a" at 0 s, then "b" from the peek at 60 s on.
    let runner = ScriptedRunner::new(|_, _| {
        n.set(n.get() + 1);
        ok(if n.get() == 1 { "a\n" } else { "b\n" })
    });
    let o = fx.wait(&runner, Some(1), None);
    assert_eq!(o.code, 4);
    // The change at 60 s is activity: the first stall is a minute later.
    assert_eq!(fx.secs(), 120);
    assert!(
        o.stdout.contains("--- last 20 lines ---\nb\n"),
        "{}",
        o.stdout
    );
}

#[test]
fn the_loop_prints_a_cleaned_status_line_end_to_end() {
    let fx = Fixture::new();
    fs::write(&fx.f, "Status: DONE\x1b[2K\u{202e}x\r\n").unwrap();
    let runner = ScriptedRunner::new(|_, _| ok("x\n"));
    let o = fx.wait(&runner, None, None);
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, "Status: DONE[2Kx\n");
}

#[test]
fn a_missing_baseline_row_is_noted_on_stderr_and_the_wait_goes_on() {
    let fx = Fixture::new();
    // A store that has a row for another file but none for this one.
    let other = fx.t.path().join("other.md");
    fs::write(&other, "x\n").unwrap();
    handoff::record_baseline(&fx.d, &other).unwrap();
    fs::write(&fx.f, "Status: DONE - whole file\n").unwrap();
    let runner = ScriptedRunner::new(|_, _| ok("x\n"));
    let o = fx.wait(&runner, None, None);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout, "Status: DONE - whole file\n");
    assert!(o.stderr.contains("no baseline for"), "{}", o.stderr);
    assert!(o.stderr.contains("--handoff"), "{}", o.stderr);
    assert_eq!(o.stderr.matches("no baseline").count(), 1);
}

#[test]
fn no_handoffs_file_at_all_prints_no_baseline_note() {
    let fx = Fixture::new();
    fs::write(&fx.f, "Status: DONE - x\n").unwrap();
    let runner = ScriptedRunner::new(|_, _| ok("x\n"));
    let o = fx.wait(&runner, None, None);
    assert_eq!(o.code, 0);
    assert!(o.stderr.is_empty(), "{}", o.stderr);
}
