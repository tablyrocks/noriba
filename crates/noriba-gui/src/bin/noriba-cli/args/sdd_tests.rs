//! Tests for the `sdd` command group of `parse_args` (#382).

use super::{Cli, HelpTopic, SddCloseTarget, SddState, UsageError, parse_args};
use crate::usage::{Group, command, render_group};
use std::ffi::OsString;

fn parse(line: &[&str]) -> Result<Cli, UsageError> {
    let args: Vec<OsString> = line.iter().map(OsString::from).collect();
    parse_args(&args)
}

fn err(line: &[&str]) -> String {
    match parse(line) {
        Err(UsageError(t)) => t,
        Ok(cli) => panic!("{line:?} parsed: {cli:?}"),
    }
}

#[test]
fn hosts_parses_with_no_arguments() {
    assert_eq!(parse(&["sdd", "hosts"]), Ok(Cli::SddHosts));
}

#[test]
fn hosts_refuses_extra_words_and_flags() {
    assert!(err(&["sdd", "hosts", "extra"]).contains("unexpected argument"));
    assert!(err(&["sdd", "hosts", "--all"]).contains("--all"));
}

#[test]
fn bare_sdd_prints_the_group_help_on_stderr() {
    assert_eq!(err(&["sdd"]), render_group(Group::Sdd));
}

#[test]
fn sdd_help_forms() {
    for word in ["--help", "-h"] {
        assert_eq!(
            parse(&["sdd", word]),
            Ok(Cli::Help(HelpTopic::Group(Group::Sdd)))
        );
        assert_eq!(
            parse(&["sdd", "hosts", word]),
            Ok(Cli::Help(HelpTopic::Command(Group::Sdd, "hosts")))
        );
    }
}

#[test]
fn an_unknown_sdd_subcommand_names_the_known_ones() {
    let e = err(&["sdd", "nope"]);
    assert!(
        e.contains("unknown subcommand") && e.contains("hosts"),
        "{e}"
    );
}

#[test]
fn hosts_help_says_it_sends_nothing_and_that_rows_may_be_stale() {
    let help = command(Group::Sdd, "hosts").expect("sdd hosts row");
    let notes = help.notes.join(" ");
    assert!(notes.contains("sends nothing to any host"), "{notes}");
    assert!(
        notes.contains("stale rows look like live ones; check a host before using it"),
        "{notes}"
    );
}

use std::path::PathBuf;

#[test]
fn plan_parses_with_a_dir_and_needs_it() {
    assert_eq!(
        parse(&["sdd", "plan", "--dir", "d/x"]),
        Ok(Cli::SddPlan {
            dir: PathBuf::from("d/x")
        })
    );
    assert_eq!(
        parse(&["sdd", "plan", "--dir=d/x"]),
        Ok(Cli::SddPlan {
            dir: PathBuf::from("d/x")
        })
    );
    assert!(err(&["sdd", "plan"]).contains("--dir"));
    assert!(err(&["sdd", "plan", "--dir", "d", "extra"]).contains("unexpected argument"));
}

fn progress_of(line: &[&str]) -> (usize, SddState, Option<String>, Option<String>) {
    match parse(line) {
        Ok(Cli::SddProgress {
            n,
            state,
            url,
            reason,
            ..
        }) => (n, state, url, reason),
        other => panic!("{line:?}: {other:?}"),
    }
}

#[test]
fn progress_parses_every_state() {
    let p = |words: &[&str]| {
        let mut v = vec!["sdd", "progress", "--dir", "D"];
        v.extend_from_slice(words);
        progress_of(&v)
    };
    assert_eq!(p(&["3", "todo"]), (3, SddState::Todo, None, None));
    assert_eq!(
        p(&["1", "work:Stage 1 review, round 2"]),
        (
            1,
            SddState::Work("Stage 1 review, round 2".into()),
            None,
            None
        )
    );
    assert_eq!(
        p(&["2", "done", "--url", "https://x.example/c"]),
        (2, SddState::Done, Some("https://x.example/c".into()), None)
    );
    assert_eq!(
        p(&["2", "stopped", "--reason", "needs a call"]),
        (2, SddState::Stopped, None, Some("needs a call".into()))
    );
    // The dir may come after the positionals.
    assert_eq!(
        progress_of(&["sdd", "progress", "4", "done", "--dir", "D"]),
        (4, SddState::Done, None, None)
    );
}

#[test]
fn progress_refuses_every_bad_form() {
    let bad = |words: &[&str], needle: &str| {
        let mut v = vec!["sdd", "progress", "--dir", "D"];
        v.extend_from_slice(words);
        let e = err(&v);
        assert!(e.contains(needle), "{words:?}: {e}");
    };
    bad(&["0", "done"], "1 or more");
    bad(&["x", "done"], "1 or more");
    bad(&["-1", "done"], "unknown flag");
    bad(&["1", "finished"], "unknown state");
    bad(&["1", "work:"], "unknown state");
    bad(&["1", "work:   "], "unknown state");
    bad(&["1"], "expected <N> <state>");
    bad(&["1", "done", "extra"], "expected <N> <state>");
    bad(&["1", "todo", "--url", "https://x.example"], "--url");
    bad(&["1", "work:w", "--url", "https://x.example"], "--url");
    bad(&["1", "done", "--reason", "r"], "--reason");
    assert!(err(&["sdd", "progress", "1", "done"]).contains("--dir"));
}

#[test]
fn plan_and_progress_help_forms() {
    for (sub, line) in [("plan", "sdd plan"), ("progress", "sdd progress")] {
        let sub: &'static str = sub;
        for word in ["--help", "-h"] {
            assert_eq!(
                parse(&["sdd", sub, word]),
                Ok(Cli::Help(HelpTopic::Command(Group::Sdd, sub))),
                "{line}"
            );
        }
    }
}

use super::SddMessage;

const TID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

fn open_line<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec!["sdd", "open", "--dir", "D", "--role", "worker"];
    v.extend_from_slice(extra);
    v
}

#[test]
fn open_parses_the_minimal_form_with_a_message_file() {
    let line = open_line(&["--message-file", "m.txt", "--", "claude", "--model", "x"]);
    assert_eq!(
        parse(&line),
        Ok(Cli::SddOpen {
            dir: PathBuf::from("D"),
            role: "worker".into(),
            desc: None,
            item: None,
            stage: None,
            handoff: None,
            fresh: false,
            message: SddMessage::File(PathBuf::from("m.txt")),
            launch: vec!["claude".into(), "--model".into(), "x".into()],
        })
    );
}

#[test]
fn open_parses_every_option_and_stdin() {
    let line = open_line(&[
        "--desc",
        "Task 1 worker",
        "--item",
        "2",
        "--stage",
        "worker",
        "--handoff",
        "h.md",
        "--fresh",
        "-",
        "--",
        "pwsh",
    ]);
    assert_eq!(
        parse(&line),
        Ok(Cli::SddOpen {
            dir: PathBuf::from("D"),
            role: "worker".into(),
            desc: Some("Task 1 worker".into()),
            item: Some(2),
            stage: Some("worker".into()),
            handoff: Some(PathBuf::from("h.md")),
            fresh: true,
            message: SddMessage::Stdin,
            launch: vec!["pwsh".into()],
        })
    );
}

#[test]
fn open_launch_words_that_look_like_flags_stay_in_the_launch() {
    let line = open_line(&["-", "--", "tool", "--dir", "x", "--fresh", "-"]);
    match parse(&line) {
        Ok(Cli::SddOpen {
            launch,
            fresh,
            dir,
            message,
            ..
        }) => {
            assert_eq!(launch, ["tool", "--dir", "x", "--fresh", "-"]);
            assert!(!fresh);
            assert_eq!(dir, PathBuf::from("D"));
            assert_eq!(message, SddMessage::Stdin);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn open_refuses_every_bad_form() {
    let bad = |extra: &[&str], needle: &str| {
        let e = err(&open_line(extra));
        assert!(e.contains(needle), "{extra:?}: {e}");
    };
    // No launch command.
    bad(&["-m"], "unknown flag");
    bad(&["--message-file", "m"], "--");
    bad(&["--message-file", "m", "--"], "launch");
    // No message, or two.
    bad(&["--", "x"], "message");
    bad(&["--message-file", "m", "-", "--", "x"], "message");
    // The option pairs.
    bad(&["--fresh", "-", "--", "x"], "--handoff");
    bad(&["--item", "1", "-", "--", "x"], "--stage");
    bad(&["--stage", "s", "-", "--", "x"], "--item");
    bad(
        &["--item", "0", "--stage", "s", "-", "--", "x"],
        "1 or more",
    );
    bad(
        &["--item", "z", "--stage", "s", "-", "--", "x"],
        "1 or more",
    );
    bad(&["--item", "1", "--stage", "  ", "-", "--", "x"], "--stage");
    // Stray words.
    bad(&["extra", "-", "--", "x"], "unexpected argument");
}

#[test]
fn open_needs_dir_and_a_valid_role() {
    assert!(err(&["sdd", "open", "--role", "r", "-", "--", "x"]).contains("--dir"));
    assert!(err(&["sdd", "open", "--dir", "D", "-", "--", "x"]).contains("--role"));
    let e = err(&[
        "sdd",
        "open",
        "--dir",
        "D",
        "--role",
        "bad role!",
        "-",
        "--",
        "x",
    ]);
    assert!(e.contains("invalid --role"), "{e}");
}

#[test]
fn send_parses_with_and_without_a_handoff() {
    assert_eq!(
        parse(&["sdd", "send", "--dir", "D", "--tid", TID, "-"]),
        Ok(Cli::SddSend {
            dir: PathBuf::from("D"),
            tid: TID.into(),
            handoff: None,
            message: SddMessage::Stdin,
        })
    );
    assert_eq!(
        parse(&[
            "sdd",
            "send",
            "--dir",
            "D",
            "--tid",
            &TID.to_uppercase(),
            "--handoff",
            "h.md",
            "--message-file",
            "m.txt"
        ]),
        Ok(Cli::SddSend {
            dir: PathBuf::from("D"),
            tid: TID.into(),
            handoff: Some(PathBuf::from("h.md")),
            message: SddMessage::File(PathBuf::from("m.txt")),
        })
    );
}

#[test]
fn send_refuses_every_bad_form() {
    assert!(err(&["sdd", "send", "--tid", TID, "-"]).contains("--dir"));
    assert!(err(&["sdd", "send", "--dir", "D", "-"]).contains("--tid"));
    assert!(err(&["sdd", "send", "--dir", "D", "--tid", "--all", "-"]).contains("--tid"));
    assert!(err(&["sdd", "send", "--dir", "D", "--tid", "nope", "-"]).contains("terminal ID"));
    assert!(err(&["sdd", "send", "--dir", "D", "--tid", TID]).contains("message"));
    assert!(
        err(&[
            "sdd",
            "send",
            "--dir",
            "D",
            "--tid",
            TID,
            "-",
            "--message-file",
            "m"
        ])
        .contains("message")
    );
    assert!(err(&["sdd", "send", "--dir", "D", "--tid", TID, "-", "extra"]).contains("unexpected"));
}

#[test]
fn open_and_send_help_forms() {
    for sub in ["open", "send"] {
        assert_eq!(
            parse(&["sdd", sub, "--help"]),
            Ok(Cli::Help(HelpTopic::Command(Group::Sdd, sub)))
        );
    }
}

#[test]
fn message_file_dash_is_refused_with_a_stdin_hint() {
    let e = err(&open_line(&["--message-file", "-", "--", "x"]));
    assert!(e.contains("use a lone - for stdin"), "{e}");
    let e = err(&[
        "sdd",
        "send",
        "--dir",
        "D",
        "--tid",
        TID,
        "--message-file",
        "-",
    ]);
    assert!(e.contains("use a lone - for stdin"), "{e}");
}

#[test]
fn close_parses_one_tid_or_all() {
    assert_eq!(
        parse(&["sdd", "close", "--dir", "D", &TID.to_uppercase()]),
        Ok(Cli::SddClose {
            dir: PathBuf::from("D"),
            target: SddCloseTarget::Tid(TID.into()),
        })
    );
    assert_eq!(
        parse(&["sdd", "close", "--dir", "D", "--all"]),
        Ok(Cli::SddClose {
            dir: PathBuf::from("D"),
            target: SddCloseTarget::All,
        })
    );
}

#[test]
fn close_refuses_every_bad_form() {
    assert!(err(&["sdd", "close", TID]).contains("--dir"));
    assert!(err(&["sdd", "close", "--dir", "D"]).contains("<ID>"));
    assert!(err(&["sdd", "close", "--dir", "D", TID, "--all"]).contains("not both"));
    assert!(err(&["sdd", "close", "--dir", "D", "nope"]).contains("terminal ID"));
    assert!(err(&["sdd", "close", "--dir", "D", "a-b", "c"]).contains("one terminal ID"));
    assert_eq!(
        parse(&["sdd", "close", "--help"]),
        Ok(Cli::Help(HelpTopic::Command(Group::Sdd, "close")))
    );
}

fn wait_line<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec![
        "sdd",
        "wait",
        "--dir",
        "D",
        "--file",
        "F.md",
        "--status",
        "Status: DONE",
        "--tid",
        TID,
    ];
    v.extend_from_slice(extra);
    v
}

/// `wait_line` with the value of `flag` replaced.
fn wait_line_with<'a>(flag: &str, value: &'a str) -> Vec<&'a str> {
    let mut line = wait_line(&[]);
    let i = line
        .iter()
        .position(|w| *w == flag)
        .expect("a flag of the line");
    line[i + 1] = value;
    line
}

#[test]
fn wait_parses_the_required_flags() {
    assert_eq!(
        parse(&wait_line(&[])),
        Ok(Cli::SddWait {
            dir: PathBuf::from("D"),
            file: PathBuf::from("F.md"),
            status: "Status: DONE".to_string(),
            tid: TID.to_string(),
            idle: None,
            max_minutes: None,
        })
    );
}

#[test]
fn wait_parses_idle_and_max_minutes_and_normalises_the_tid() {
    let upper = TID.to_uppercase();
    let mut line = wait_line_with("--tid", &upper);
    line.extend(["--idle", "60", "--max-minutes", "240"]);
    let Ok(Cli::SddWait {
        idle,
        max_minutes,
        tid,
        ..
    }) = parse(&line)
    else {
        panic!("did not parse");
    };
    assert_eq!((idle, max_minutes), (Some(60), Some(240)));
    assert_eq!(tid, TID);
}

#[test]
fn wait_refuses_every_bad_form() {
    for flag in ["--dir", "--file", "--status", "--tid"] {
        let mut line = wait_line(&[]);
        let i = line.iter().position(|w| *w == flag).unwrap();
        line.drain(i..i + 2);
        assert!(err(&line).contains(flag), "{flag}");
    }
    assert!(err(&wait_line(&["extra"])).contains("unexpected argument"));
    for bad in ["0", "-1", "x", "", "1.5", "99999999999"] {
        assert!(
            err(&wait_line(&["--idle", bad])).contains("--idle"),
            "idle {bad:?}"
        );
        assert!(
            err(&wait_line(&["--max-minutes", bad])).contains("--max-minutes"),
            "max {bad:?}"
        );
    }
    assert!(err(&wait_line_with("--status", " ")).contains("--status"));
    assert!(err(&wait_line_with("--tid", "nope")).contains("terminal ID"));
}

#[test]
fn wait_help_says_how_it_ends_and_what_it_never_does() {
    assert_eq!(
        parse(&["sdd", "wait", "--help"]),
        Ok(Cli::Help(HelpTopic::Command(Group::Sdd, "wait")))
    );
    let text = crate::usage::render_command(command(Group::Sdd, "wait").unwrap());
    for needle in [
        "stays listed",
        "stalled (4), not gone (3)",
        "only this PC's tabs",
        "never runs git",
        "exit 3 here means the tab is gone",
        "0 done",
        "4 stalled",
    ] {
        assert!(text.contains(needle), "{needle}\n{text}");
    }
}
