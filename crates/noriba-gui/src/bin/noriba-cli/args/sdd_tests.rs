//! Tests for the `sdd` command group of `parse_args` (#382).

use super::{Cli, HelpTopic, SddState, UsageError, parse_args};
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
