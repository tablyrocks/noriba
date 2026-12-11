use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;

type Call = (Vec<String>, Option<String>, CliOutput);

/// Expects an exact sequence of calls; panics on an unexpected one and checks it was drained.
struct FakeRunner {
    calls: RefCell<VecDeque<Call>>,
}

impl FakeRunner {
    fn new(calls: Vec<Call>) -> Self {
        Self {
            calls: RefCell::new(calls.into()),
        }
    }
}

impl CliRunner for FakeRunner {
    fn run(&self, args: &[String], stdin: Option<&str>) -> CliOutput {
        let (want_args, want_stdin, out) = self
            .calls
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected call: {args:?}"));
        assert_eq!(args, want_args.as_slice());
        assert_eq!(stdin, want_stdin.as_deref());
        out
    }
}

impl Drop for FakeRunner {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(self.calls.borrow().is_empty(), "scripted calls left over");
        }
    }
}

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn out(code: i32, stdout: &str, stderr: &str) -> CliOutput {
    CliOutput {
        code,
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    }
}

fn one(args: &[&str], stdin: Option<&str>, o: CliOutput) -> FakeRunner {
    FakeRunner::new(vec![(argv(args), stdin.map(str::to_string), o)])
}

fn spec(background: bool) -> OpenSpec {
    OpenSpec {
        role: "impl".into(),
        background,
        command: argv(&["noriba-cli", "demo", "x"]),
    }
}

const A: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
const B: &str = "6f61aa13-6783-47a2-a813-9cf1a7d5fc47";
const C: &str = "0e8c1f52-2f4a-4c55-9a3e-7b1d4c9a2e10";

#[test]
fn native_shell_per_os() {
    #[cfg(windows)]
    assert_eq!(native_shell(), "powershell");
    #[cfg(not(windows))]
    assert_eq!(native_shell(), "login");
}

#[test]
fn open_terminal_argv_without_background() {
    let r = one(
        &[
            "terminal",
            "open",
            "--role",
            "impl",
            "--close-on-exit",
            "--shell",
            native_shell(),
            "--",
            "noriba-cli",
            "demo",
            "x",
        ],
        None,
        out(0, "tid-1\n", ""),
    );
    assert_eq!(open_terminal(&r, &spec(false)), Ok("tid-1".to_string()));
}

#[test]
fn open_terminal_argv_with_background() {
    let r = one(
        &[
            "terminal",
            "open",
            "--role",
            "impl",
            "--close-on-exit",
            "--shell",
            native_shell(),
            "--background",
            "--",
            "noriba-cli",
            "demo",
            "x",
        ],
        None,
        out(0, "tid-1\n", ""),
    );
    assert_eq!(open_terminal(&r, &spec(true)), Ok("tid-1".to_string()));
}

#[test]
fn open_terminal_trims_crlf_from_the_tid() {
    let r = one(
        &[
            "terminal",
            "open",
            "--role",
            "impl",
            "--close-on-exit",
            "--shell",
            native_shell(),
            "--",
            "noriba-cli",
            "demo",
            "x",
        ],
        None,
        out(0, "tid-2\r\n", ""),
    );
    assert_eq!(open_terminal(&r, &spec(false)), Ok("tid-2".to_string()));
}

#[test]
fn open_terminal_failure_returns_trimmed_stderr() {
    let r = one(
        &[
            "terminal",
            "open",
            "--role",
            "impl",
            "--close-on-exit",
            "--shell",
            native_shell(),
            "--",
            "noriba-cli",
            "demo",
            "x",
        ],
        None,
        out(1, "", "no running noriba\n"),
    );
    assert_eq!(
        open_terminal(&r, &spec(false)),
        Err("no running noriba".to_string())
    );
}

#[test]
fn open_terminal_failure_with_empty_stderr_names_the_code() {
    let r = one(
        &[
            "terminal",
            "open",
            "--role",
            "impl",
            "--close-on-exit",
            "--shell",
            native_shell(),
            "--",
            "noriba-cli",
            "demo",
            "x",
        ],
        None,
        out(3, "", ""),
    );
    assert_eq!(open_terminal(&r, &spec(false)), Err("exit 3".to_string()));
}

#[test]
fn close_terminal_closed() {
    let r = one(&["terminal", "close", "t1"], None, out(0, "", ""));
    assert_eq!(close_terminal(&r, "t1"), CloseOutcome::Closed);
}

#[test]
fn close_terminal_already_gone() {
    let r = one(
        &["terminal", "close", "t1"],
        None,
        out(1, "", "error: terminal not found: t1\n"),
    );
    assert_eq!(close_terminal(&r, "t1"), CloseOutcome::AlreadyGone);
}

#[test]
fn close_terminal_other_failure() {
    let r = one(&["terminal", "close", "t1"], None, out(2, "", "boom"));
    assert_eq!(
        close_terminal(&r, "t1"),
        CloseOutcome::Failed("boom".to_string())
    );
}

#[test]
fn send_pipes_the_text_on_stdin() {
    let r = one(
        &["msg", "send", "t1", "-"],
        Some("hello\nworld"),
        out(0, "", ""),
    );
    assert_eq!(send(&r, "t1", "hello\nworld"), Ok(()));
}

#[test]
fn send_any_non_zero_is_err_and_never_retried() {
    for code in [1, 2, 3, 7, -1, 255, -1073741510] {
        let r = one(&["msg", "send", "t1", "-"], Some("x"), out(code, "", "no"));
        assert!(send(&r, "t1", "x").is_err(), "code {code}");
        // FakeRunner drop asserts exactly one call was made and none were left.
    }
}

#[test]
fn listed_ids_reads_the_table_rows() {
    let table = format!(
        "ID                                    ROLE  HOST\n\
         ------------------------------------  ----  ----\n\
         {A}  impl  AKICHI\n\
         {B}  fmv   AKICHI\n\
         {C}  rev  * AKICHI\n\
         \n\
         2 unauthenticated candidates\n\
         \n"
    );
    let r = one(&["msg", "list"], None, out(0, &table, ""));
    assert_eq!(
        listed_ids(&r),
        Ok(vec![A.to_string(), B.to_string(), C.to_string()])
    );
}

#[test]
fn listed_ids_skips_a_line_whose_first_field_is_not_a_uuid() {
    let text = format!("not-a-uuid  impl  H\n{A}  impl  H\n");
    let r = one(&["msg", "list"], None, out(0, &text, ""));
    assert_eq!(listed_ids(&r), Ok(vec![A.to_string()]));
}

#[test]
fn listed_ids_non_zero_is_err_with_stderr() {
    let r = one(&["msg", "list"], None, out(1, "", "not joined"));
    assert_eq!(listed_ids(&r), Err("not joined".to_string()));
}

#[test]
fn messaging_ready_ok_on_zero() {
    let r = one(&["msg", "status"], None, out(0, "joined\n", ""));
    assert_eq!(messaging_ready(&r), Ok(()));
}

#[test]
fn messaging_ready_err_keeps_stderr_verbatim() {
    let r = one(&["msg", "status"], None, out(1, "", "line one\nline two\n"));
    assert_eq!(messaging_ready(&r), Err("line one\nline two\n".to_string()));
}

#[test]
fn process_runner_spawn_failure_is_code_minus_one() {
    // Only the failure path is tested here; the success path is covered by
    // Task 13's integration test against the real binary.
    let exe = format!("definitely-not-here-{}", uuid::Uuid::new_v4());
    let runner = ProcessRunner::with_exe(PathBuf::from(exe));
    let o = runner.run(&argv(&["msg", "status"]), None);
    assert_eq!(o.code, -1);
    assert!(!o.stderr.is_empty());
}

#[test]
fn process_runner_current_points_at_this_executable() {
    let runner = ProcessRunner::current().expect("current_exe");
    assert_eq!(runner.exe, std::env::current_exe().unwrap());
}

#[test]
fn send_err_keeps_the_exit_code_and_the_trimmed_stderr() {
    let r = one(&["msg", "send", "t1", "-"], Some("x"), out(3, "", "no\n"));
    assert_eq!(send(&r, "t1", "x"), Err("exit 3: no".to_string()));
    let r = one(&["msg", "send", "t1", "-"], Some("x"), out(2, "", ""));
    assert_eq!(send(&r, "t1", "x"), Err("exit 2".to_string()));
}

#[test]
fn listed_ids_ignores_a_uuid_in_a_later_field() {
    let text = format!("note: {B} is stale\n{A}  impl  H\n");
    let r = one(&["msg", "list"], None, out(0, &text, ""));
    assert_eq!(listed_ids(&r), Ok(vec![A.to_string()]));
}

#[test]
fn listed_ids_returns_hyphenated_lowercase() {
    let text = format!("{}  impl  H\n", A.to_uppercase());
    let r = one(&["msg", "list"], None, out(0, &text, ""));
    assert_eq!(listed_ids(&r), Ok(vec![A.to_string()]));
}

#[test]
fn close_terminal_other_not_found_text_is_a_failure() {
    let r = one(
        &["terminal", "close", "t1"],
        None,
        out(1, "", "noriba-cli: command not found"),
    );
    assert_eq!(
        close_terminal(&r, "t1"),
        CloseOutcome::Failed("noriba-cli: command not found".to_string())
    );
}

#[test]
fn close_terminal_failed_carries_trimmed_stderr() {
    let r = one(&["terminal", "close", "t1"], None, out(2, "", "boom\n"));
    assert_eq!(
        close_terminal(&r, "t1"),
        CloseOutcome::Failed("boom".to_string())
    );
}
