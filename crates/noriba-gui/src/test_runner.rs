//! A libtest-compatible runner for `harness = false` test binaries whose
//! tests must run on the process main thread (AppKit; v0.4.18 spec §3.5).
//! It speaks exactly the subset of libtest the xtask QA runner parses:
//! `--list` (`<name>: test` + `N tests, 0 benchmarks`), `--ignored`,
//! `--include-ignored`, `--exact`, name filters, `--skip` (so
//! `cargo test --workspace -- --skip X` works), `--logfile` (`ok|failed|
//! ignored <name>`) and the final `test result:` line. Output is never
//! captured (stable Rust cannot capture it), so `--nocapture` is a no-op;
//! `--format` accepts only `pretty`, the one format it prints.
//! OS-neutral so the binary links (and prints 0 tests) on every target.

use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// One main-thread test.
#[derive(Clone, Copy)]
pub struct MainThreadTest {
    pub name: &'static str,
    pub ignored: bool,
    /// The watchdog aborts the process when one test runs longer.
    pub timeout: Duration,
    pub run: fn(),
}

/// Per-test ceiling; a slow test sets its own. A hung test aborts the
/// binary within its own timeout, so xtask's 10 minute limit per test
/// binary bounds the sum of the tests' actual durations (about 20 s for
/// `macos_events` today), not the sum of their timeouts.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

pub const fn test(name: &'static str, run: fn()) -> MainThreadTest {
    MainThreadTest {
        name,
        ignored: false,
        timeout: DEFAULT_TIMEOUT,
        run,
    }
}

pub const fn ignored_test(name: &'static str, run: fn()) -> MainThreadTest {
    MainThreadTest {
        name,
        ignored: true,
        timeout: DEFAULT_TIMEOUT,
        run,
    }
}

#[derive(Debug, Default, Clone)]
pub struct Args {
    pub list: bool,
    pub ignored: bool,
    pub include_ignored: bool,
    pub exact: bool,
    pub filters: Vec<String>,
    /// `--skip <s>` (repeatable): drop tests whose names contain `s`
    /// (equal `s` with `--exact`), counted as filtered out, like libtest.
    pub skip: Vec<String>,
    pub logfile: Option<PathBuf>,
}

pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--list" => out.list = true,
            "--ignored" => out.ignored = true,
            "--include-ignored" => out.include_ignored = true,
            "--exact" => out.exact = true,
            "--nocapture" | "-q" | "--quiet" | "--show-output" => {}
            "--logfile" => out.logfile = Some(it.next().ok_or("--logfile needs a path")?.into()),
            "--skip" => out.skip.push(it.next().ok_or("--skip needs a value")?),
            "--format" => check_format(&it.next().ok_or("--format needs a value")?)?,
            "--test-threads" | "--color" => {
                it.next().ok_or(format!("{a} needs a value"))?;
            }
            s if s.starts_with("--skip=") => out.skip.push(s["--skip=".len()..].to_string()),
            s if s.starts_with("--format=") => check_format(&s["--format=".len()..])?,
            s if s.starts_with("--test-threads=") || s.starts_with("--color=") => {}
            s if s.starts_with('-') => return Err(format!("unknown argument `{s}`")),
            _ => out.filters.push(a),
        }
    }
    if out.ignored && out.include_ignored {
        // libtest refuses the pair too.
        return Err("the options --include-ignored and --ignored are mutually exclusive".into());
    }
    Ok(out)
}

/// Only libtest's default `pretty` output is implemented.
fn check_format(value: &str) -> Result<(), String> {
    if value == "pretty" {
        Ok(())
    } else {
        Err(format!("unsupported --format `{value}` (only `pretty`)"))
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
    pub filtered_out: usize,
    pub log: String,
}

fn name_matches(t: &MainThreadTest, args: &Args) -> bool {
    let hit = |f: &String| {
        if args.exact {
            t.name == f
        } else {
            t.name.contains(f.as_str())
        }
    };
    (args.filters.is_empty() || args.filters.iter().any(hit)) && !args.skip.iter().any(hit)
}

/// The tests selected by name, `--skip` and `--ignored`, plus how many were
/// filtered out (libtest counts `--ignored`'s removals as filtered).
fn select<'a>(tests: &'a [MainThreadTest], args: &Args) -> (Vec<&'a MainThreadTest>, usize) {
    let selected: Vec<_> = tests
        .iter()
        .filter(|t| name_matches(t, args) && (!args.ignored || t.ignored))
        .collect();
    let filtered = tests.len() - selected.len();
    (selected, filtered)
}

pub fn list(tests: &[MainThreadTest], args: &Args, out: &mut dyn Write) {
    let (selected, _) = select(tests, args);
    for t in &selected {
        let _ = writeln!(out, "{}: test", t.name);
    }
    let n = selected.len();
    let _ = writeln!(
        out,
        "\n{n} {}, 0 benchmarks",
        if n == 1 { "test" } else { "tests" }
    );
}

pub fn run_with(tests: &[MainThreadTest], args: &Args, out: &mut dyn Write) -> Outcome {
    run_with_wrap(tests, args, out, |f| f(), || {})
}

/// [`run_with`], with every test body called through `wrap`, and
/// `before_first` called once, just before the watchdog is armed for the
/// first test that will actually run (never for `--list`, an empty
/// selection or a run of only skipped-as-ignored tests).
pub fn run_with_wrap(
    tests: &[MainThreadTest],
    args: &Args,
    out: &mut dyn Write,
    wrap: fn(fn()),
    before_first: fn(),
) -> Outcome {
    let (selected, filtered_out) = select(tests, args);
    let mut o = Outcome {
        filtered_out,
        ..Default::default()
    };
    let n = selected.len();
    let _ = writeln!(
        out,
        "\nrunning {n} {}",
        if n == 1 { "test" } else { "tests" }
    );
    let started = Instant::now();
    let watchdog = Watchdog::spawn();
    let mut failures: Vec<(&str, String)> = Vec::new();
    let mut warmed_up = false;
    for t in selected {
        let run_it = !t.ignored || args.ignored || args.include_ignored;
        if !run_it {
            let _ = writeln!(out, "test {} ... ignored", t.name);
            o.ignored += 1;
            o.log.push_str(&format!("ignored {}\n", t.name));
            continue;
        }
        if !warmed_up {
            before_first();
            warmed_up = true;
        }
        watchdog.arm(t.name, t.timeout);
        let run = t.run;
        let result = std::panic::catch_unwind(move || wrap(run));
        watchdog.disarm();
        match result {
            Ok(()) => {
                let _ = writeln!(out, "test {} ... ok", t.name);
                o.passed += 1;
                o.log.push_str(&format!("ok {}\n", t.name));
            }
            Err(payload) => {
                let msg = payload
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "<non-string panic>".into());
                let _ = writeln!(out, "test {} ... FAILED", t.name);
                o.failed += 1;
                o.log.push_str(&format!("failed {}\n", t.name));
                failures.push((t.name, msg));
            }
        }
    }
    if !failures.is_empty() {
        let _ = writeln!(out, "\nfailures:\n");
        for (name, msg) in &failures {
            let _ = writeln!(out, "---- {name} ----\n{msg}\n");
        }
        let _ = writeln!(out, "failures:");
        for (name, _) in &failures {
            let _ = writeln!(out, "    {name}");
        }
    }
    let _ = writeln!(
        out,
        "\ntest result: {}. {} passed; {} failed; {} ignored; 0 measured; {} filtered out; finished in {:.2}s\n",
        if o.failed == 0 { "ok" } else { "FAILED" },
        o.passed,
        o.failed,
        o.ignored,
        o.filtered_out,
        started.elapsed().as_secs_f64()
    );
    o
}

/// Entry point for a `harness = false` binary's `main`.
pub fn run(tests: &[MainThreadTest]) -> ! {
    run_wrapped(tests, |f| f(), || {})
}

/// Like [`run`], with every test body called through `wrap` (the macOS
/// binary passes an autorelease pool, so AppKit objects a test created
/// are released before the next test builds its own) and `before_first`
/// run once before the first test that will run (the macOS binary's
/// AppKit warm-up, so `--list` and empty runs never connect to the
/// window server).
pub fn run_wrapped(tests: &[MainThreadTest], wrap: fn(fn()), before_first: fn()) -> ! {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(101);
        }
    };
    let mut stdout = std::io::stdout();
    if args.list {
        list(tests, &args, &mut stdout);
        std::process::exit(0);
    }
    let o = run_with_wrap(tests, &args, &mut stdout, wrap, before_first);
    if let Some(path) = &args.logfile
        && let Err(e) = std::fs::write(path, &o.log)
    {
        eprintln!("error: cannot write {}: {e}", path.display());
        std::process::exit(101);
    }
    let _ = stdout.flush();
    std::process::exit(if o.failed == 0 { 0 } else { 101 });
}

/// Aborts the process when the armed test overruns: a test stuck on the
/// main thread can never return to the runner.
struct Watchdog {
    tx: mpsc::Sender<Option<(&'static str, Instant)>>,
}

impl Watchdog {
    fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<Option<(&'static str, Instant)>>();
        std::thread::Builder::new()
            .name("main-thread-test-watchdog".into())
            .spawn(move || {
                let mut armed: Option<(&'static str, Instant)> = None;
                loop {
                    let msg = match armed {
                        Some((_, deadline)) => {
                            match rx
                                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                            {
                                Ok(m) => Some(m),
                                Err(mpsc::RecvTimeoutError::Timeout) => {
                                    let (name, _) = armed.expect("armed");
                                    eprintln!("test {name} timed out; aborting the test binary");
                                    std::process::abort();
                                }
                                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                            }
                        }
                        None => match rx.recv() {
                            Ok(m) => Some(m),
                            Err(_) => return,
                        },
                    };
                    if let Some(m) = msg {
                        armed = m;
                    }
                }
            })
            .expect("spawn watchdog");
        Self { tx }
    }

    fn arm(&self, name: &'static str, timeout: Duration) {
        let _ = self.tx.send(Some((name, Instant::now() + timeout)));
    }

    fn disarm(&self) {
        let _ = self.tx.send(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() {}
    fn boom() {
        panic!("boom");
    }

    const TESTS: &[MainThreadTest] = &[
        test("smoke::alpha", ok),
        test("smoke::beta", boom),
        ignored_test("smoke::slow", ok),
    ];

    fn args(v: &[&str]) -> Args {
        parse_args(v.iter().map(|s| s.to_string())).unwrap()
    }

    fn run_text(a: &Args) -> (Outcome, String) {
        let mut out = Vec::new();
        let o = run_with(TESTS, a, &mut out);
        (o, String::from_utf8(out).unwrap())
    }

    #[test]
    fn default_run_reports_ok_failed_and_ignored_like_libtest() {
        let (o, text) = run_text(&args(&[]));
        assert_eq!(
            (o.passed, o.failed, o.ignored, o.filtered_out),
            (1, 1, 1, 0)
        );
        assert!(text.contains("running 3 tests\n"));
        assert!(text.contains("test smoke::alpha ... ok\n"));
        assert!(text.contains("test smoke::beta ... FAILED\n"));
        assert!(text.contains("test smoke::slow ... ignored\n"));
        assert!(text.contains("\nfailures:\n"));
        assert!(text.contains(
            "test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out;"
        ));
        assert_eq!(
            o.log,
            "ok smoke::alpha\nfailed smoke::beta\nignored smoke::slow\n"
        );
    }

    #[test]
    fn list_and_list_ignored_match_libtest() {
        let mut out = Vec::new();
        list(TESTS, &args(&["--list"]), &mut out);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "smoke::alpha: test\nsmoke::beta: test\nsmoke::slow: test\n\n3 tests, 0 benchmarks\n"
        );
        let mut out = Vec::new();
        list(TESTS, &args(&["--list", "--ignored"]), &mut out);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "smoke::slow: test\n\n1 test, 0 benchmarks\n"
        );
    }

    #[test]
    fn ignored_exact_runs_only_that_ignored_test() {
        let (o, text) = run_text(&args(&["--ignored", "--exact", "smoke::slow"]));
        assert_eq!(
            (o.passed, o.failed, o.ignored, o.filtered_out),
            (1, 0, 0, 2)
        );
        assert!(text.contains("test smoke::slow ... ok\n"));
        assert!(text.contains(
            "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out;"
        ));
    }

    #[test]
    fn substring_filter_and_exact_filter() {
        let (o, _) = run_text(&args(&["alpha"]));
        assert_eq!((o.passed, o.filtered_out), (1, 2));
        let (o, _) = run_text(&args(&["--exact", "smoke::alph"]));
        assert_eq!(
            (o.passed, o.failed, o.ignored, o.filtered_out),
            (0, 0, 0, 3)
        );
    }

    #[test]
    fn accepted_and_rejected_flags() {
        assert!(
            parse_args(
                [
                    "--test-threads",
                    "4",
                    "--color",
                    "never",
                    "-q",
                    "--nocapture",
                    "--format",
                    "pretty"
                ]
                .iter()
                .map(|s| s.to_string())
            )
            .is_ok()
        );
        assert!(parse_args(["--bogus"].iter().map(|s| s.to_string())).is_err());
        let a = args(&["--logfile", "/tmp/x.log", "--include-ignored"]);
        assert_eq!(
            a.logfile.as_deref(),
            Some(std::path::Path::new("/tmp/x.log"))
        );
        assert!(a.include_ignored);
    }

    #[test]
    fn skip_is_a_repeatable_substring_filter_counted_as_filtered_out() {
        let a = args(&["--skip", "beta", "--skip", "slow"]);
        assert_eq!(a.skip, vec!["beta".to_string(), "slow".to_string()]);
        let (o, text) = run_text(&a);
        assert_eq!(
            (o.passed, o.failed, o.ignored, o.filtered_out),
            (1, 0, 0, 2)
        );
        assert!(text.contains("running 1 test\n"));
        assert!(!text.contains("smoke::beta"));
        // `--skip smoke` skips every test (substring).
        let (o, _) = run_text(&args(&["--skip", "smoke"]));
        assert_eq!((o.passed + o.failed + o.ignored, o.filtered_out), (0, 3));
        // With `--exact` the skip must match the whole name.
        let (o, _) = run_text(&args(&["--exact", "--skip", "smoke::bet"]));
        assert_eq!(
            (o.passed, o.failed, o.ignored, o.filtered_out),
            (1, 1, 1, 0)
        );
        let (o, _) = run_text(&args(&["--exact", "--skip", "smoke::beta"]));
        assert_eq!(
            (o.passed, o.failed, o.ignored, o.filtered_out),
            (1, 0, 1, 1)
        );
        // Combined with a name filter, and listed the same way.
        let (o, _) = run_text(&args(&["smoke", "--skip=beta"]));
        assert_eq!(
            (o.passed, o.failed, o.ignored, o.filtered_out),
            (1, 0, 1, 1)
        );
        let mut out = Vec::new();
        list(TESTS, &args(&["--list", "--skip", "a"]), &mut out);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "smoke::slow: test\n\n1 test, 0 benchmarks\n"
        );
        assert!(parse_args(["--skip"].iter().map(|s| s.to_string())).is_err());
    }

    static BEFORE_FIRST_CALLS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    fn count_before_first() {
        BEFORE_FIRST_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// The calls `run_with_wrap` made to `before_first` for `a`.
    fn before_first_calls(a: &Args) -> usize {
        BEFORE_FIRST_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
        let mut out = Vec::new();
        run_with_wrap(TESTS, a, &mut out, |f| f(), count_before_first);
        BEFORE_FIRST_CALLS.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[test]
    fn before_first_runs_once_and_only_when_a_test_will_run() {
        // One test function at a time touches the static counter.
        assert_eq!(before_first_calls(&args(&[])), 1, "three tests, one call");
        assert_eq!(before_first_calls(&args(&["alpha"])), 1);
        assert_eq!(before_first_calls(&args(&["nothing-matches"])), 0);
        // Only an ignored test selected, and not run: no warm-up.
        assert_eq!(before_first_calls(&args(&["slow"])), 0);
        assert_eq!(before_first_calls(&args(&["--ignored", "slow"])), 1);
        assert_eq!(before_first_calls(&args(&["--skip", "smoke"])), 0);
    }

    #[test]
    fn format_other_than_pretty_and_ignored_with_include_ignored_are_rejected() {
        let parse = |v: &[&str]| parse_args(v.iter().map(|s| s.to_string()));
        assert!(parse(&["--format", "pretty"]).is_ok());
        assert!(parse(&["--format=pretty"]).is_ok());
        assert!(parse(&["--format", "json"]).is_err());
        assert!(parse(&["--format=terse"]).is_err());
        assert!(parse(&["--format"]).is_err());
        assert!(parse(&["--ignored"]).is_ok());
        assert!(parse(&["--include-ignored"]).is_ok());
        assert!(parse(&["--ignored", "--include-ignored"]).is_err());
    }

    #[test]
    fn empty_table_prints_a_zero_summary() {
        let mut out = Vec::new();
        let o = run_with(&[], &args(&[]), &mut out);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(o.passed + o.failed + o.ignored, 0);
        assert!(text.contains("running 0 tests\n"));
        assert!(text.contains(
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;"
        ));
    }
}
