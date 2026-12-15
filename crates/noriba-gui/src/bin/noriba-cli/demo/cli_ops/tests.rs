use super::*;
use crate::demo::test_support::FakeRunner;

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
        close_on_exit: true,
        shell: Some(native_shell().to_string()),
        desc: None,
    }
}

/// The argv `open_terminal` must build for `spec(background)`.
fn open_argv(background: bool) -> Vec<&'static str> {
    let mut v = vec![
        "terminal",
        "open",
        "--role",
        "impl",
        "--close-on-exit",
        "--shell",
        native_shell(),
    ];
    if background {
        v.push("--background");
    }
    v.extend(["--", "noriba-cli", "demo", "x"]);
    v
}

#[test]
fn open_terminal_argv_of_the_new_options() {
    // sdd's spec: no --close-on-exit, no --shell, a description.
    let mut sdd = spec(true);
    sdd.close_on_exit = false;
    sdd.shell = None;
    sdd.desc = Some("task 3".into());
    let r = one(
        &[
            "terminal",
            "open",
            "--role",
            "impl",
            "--desc",
            "task 3",
            "--background",
            "--",
            "noriba-cli",
            "demo",
            "x",
        ],
        None,
        out(0, &format!("{A}\n"), ""),
    );
    assert_eq!(open_terminal(&r, &sdd), Ok(A.to_string()));
}

#[test]
fn open_terminal_shell_and_close_on_exit_are_independent() {
    let mut only_shell = spec(false);
    only_shell.close_on_exit = false;
    let want = [
        "terminal",
        "open",
        "--role",
        "impl",
        "--shell",
        native_shell(),
    ];
    let mut args: Vec<&str> = want.to_vec();
    args.extend(["--", "noriba-cli", "demo", "x"]);
    let r = one(&args, None, out(0, &format!("{A}\n"), ""));
    assert_eq!(open_terminal(&r, &only_shell), Ok(A.to_string()));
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
    let r = one(&open_argv(false), None, out(0, &format!("{A}\n"), ""));
    assert_eq!(open_terminal(&r, &spec(false)), Ok(A.to_string()));
}

#[test]
fn open_terminal_argv_with_background() {
    let r = one(&open_argv(true), None, out(0, &format!("{A}\n"), ""));
    assert_eq!(open_terminal(&r, &spec(true)), Ok(A.to_string()));
}

#[test]
fn open_terminal_trims_crlf_from_the_tid() {
    let r = one(&open_argv(false), None, out(0, &format!("{B}\r\n"), ""));
    assert_eq!(open_terminal(&r, &spec(false)), Ok(B.to_string()));
}

#[test]
fn open_terminal_failure_returns_trimmed_stderr() {
    let r = one(&open_argv(false), None, out(1, "", "no running noriba\n"));
    assert_eq!(
        open_terminal(&r, &spec(false)),
        Err("no running noriba".to_string())
    );
}

#[test]
fn open_terminal_failure_with_empty_stderr_names_the_code() {
    let r = one(&open_argv(false), None, out(3, "", ""));
    assert_eq!(open_terminal(&r, &spec(false)), Err("exit 3".to_string()));
}

#[test]
fn close_terminal_closed() {
    let r = one(&["terminal", "close", A], None, out(0, "", ""));
    assert_eq!(close_terminal(&r, A), CloseOutcome::Closed);
}

#[test]
fn close_terminal_already_gone() {
    let r = one(
        &["terminal", "close", A],
        None,
        out(1, "", "error: terminal not found: t1\n"),
    );
    assert_eq!(close_terminal(&r, A), CloseOutcome::AlreadyGone);
}

#[test]
fn close_terminal_other_failure() {
    let r = one(&["terminal", "close", A], None, out(2, "", "boom"));
    assert_eq!(
        close_terminal(&r, A),
        CloseOutcome::Failed("boom".to_string())
    );
}

#[test]
fn send_pipes_the_text_on_stdin() {
    let r = one(
        &["msg", "send", A, "-"],
        Some("hello\nworld"),
        out(0, "", ""),
    );
    assert_eq!(send(&r, A, "hello\nworld"), Ok(()));
}

#[test]
fn send_any_non_zero_is_err_and_never_retried() {
    for code in [1, 2, 3, 7, -1, 255, -1073741510] {
        let r = one(&["msg", "send", A, "-"], Some("x"), out(code, "", "no"));
        assert!(send(&r, A, "x").is_err(), "code {code}");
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
    // The success path is `process_runner_pipes_stdin_and_returns_the_exit_code`
    // and tests/noriba_cli_demo.rs (the entry's own children).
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
    let r = one(&["msg", "send", A, "-"], Some("x"), out(3, "", "no\n"));
    assert_eq!(send(&r, A, "x"), Err("exit 3: no".to_string()));
    let r = one(&["msg", "send", A, "-"], Some("x"), out(2, "", ""));
    assert_eq!(send(&r, A, "x"), Err("exit 2".to_string()));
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
        &["terminal", "close", A],
        None,
        out(1, "", "noriba-cli: command not found"),
    );
    assert_eq!(
        close_terminal(&r, A),
        CloseOutcome::Failed("noriba-cli: command not found".to_string())
    );
}

#[test]
fn close_terminal_failed_carries_trimmed_stderr() {
    let r = one(&["terminal", "close", A], None, out(2, "", "boom\n"));
    assert_eq!(
        close_terminal(&r, A),
        CloseOutcome::Failed("boom".to_string())
    );
}

#[test]
fn open_terminal_without_a_uuid_on_stdout_is_an_error() {
    for stdout in ["\n", "", "not-an-id\n"] {
        let r = one(&open_argv(false), None, out(0, stdout, ""));
        let e = open_terminal(&r, &spec(false)).unwrap_err();
        assert!(
            e.starts_with("terminal open printed no terminal ID: "),
            "{e}"
        );
    }
}

#[test]
fn open_terminal_returns_the_tid_hyphenated_lowercase() {
    let r = one(
        &open_argv(false),
        None,
        out(0, &format!("{}\n", A.to_uppercase()), ""),
    );
    assert_eq!(open_terminal(&r, &spec(false)), Ok(A.to_string()));
}

#[test]
fn send_refuses_a_tid_that_is_not_a_uuid_without_spawning() {
    // An empty FakeRunner panics on any call.
    let r = FakeRunner::new(vec![]);
    for tid in ["--all", "--role", "", "tid-1"] {
        let e = send(&r, tid, "x").expect_err(tid);
        assert!(e.contains("not a terminal ID"), "{tid}: {e}");
    }
}

#[test]
fn close_terminal_refuses_a_tid_that_is_not_a_uuid_without_spawning() {
    let r = FakeRunner::new(vec![]);
    for tid in ["--all", "", "tid-1"] {
        match close_terminal(&r, tid) {
            CloseOutcome::Failed(e) => assert!(e.contains("not a terminal ID"), "{tid}: {e}"),
            other => panic!("{tid}: {other:?}"),
        }
    }
}

#[test]
fn send_and_close_pass_the_hyphenated_lowercase_tid_to_argv() {
    let raw = [
        A.to_uppercase(),
        A.replace('-', ""),
        format!("{{{}}}", A.to_uppercase()),
    ];
    for tid in raw {
        let r = one(&["msg", "send", A, "-"], Some("x"), out(0, "", ""));
        assert_eq!(send(&r, &tid, "x"), Ok(()), "{tid}");
        let r = one(&["terminal", "close", A], None, out(0, "", ""));
        assert_eq!(close_terminal(&r, &tid), CloseOutcome::Closed, "{tid}");
    }
}

#[test]
fn listed_ids_failure_without_stderr_says_the_exit_code() {
    let r = one(&["msg", "list"], None, out(3, "", ""));
    assert_eq!(listed_ids(&r), Err("exit 3".to_string()));
}

/// A child that echoes its stdin to stdout and exits with 3: the runner pipes
/// the text in, collects the output and returns the child's own exit code.
#[test]
fn process_runner_pipes_stdin_and_returns_the_exit_code() {
    let (exe, args) = if cfg!(windows) {
        (
            "powershell",
            argv(&["-NoProfile", "-Command", "$input | Write-Output; exit 3"]),
        )
    } else {
        ("sh", argv(&["-c", "cat; exit 3"]))
    };
    let runner = ProcessRunner::with_exe(PathBuf::from(exe));
    let o = runner.run(&args, Some("hello\nworld"));
    assert_eq!(o.code, 3, "{o:?}");
    assert_eq!(o.stdout.replace("\r\n", "\n").trim_end(), "hello\nworld");
    // With no stdin the child gets a closed one and does not hang.
    let o = runner.run(&args, None);
    assert_eq!(o.code, 3, "{o:?}");
    assert_eq!(o.stdout.trim(), "");
}

#[test]
fn a_unicode_path_is_one_word_unchanged() {
    let p = std::path::Path::new("C:/Users/a b/O’Brien$x");
    assert_eq!(path_arg(p).unwrap(), "C:/Users/a b/O’Brien$x");
}

#[test]
fn a_path_that_is_not_unicode_is_refused_not_rewritten() {
    let bad = crate::demo::test_support::not_unicode();
    let e = path_arg(std::path::Path::new(&bad)).unwrap_err();
    assert!(e.contains("not valid Unicode"), "{e}");
}
