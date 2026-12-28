//! Tests for `--help` / `-h` handling and the table-driven flag parsing.

use super::{Cli, HelpTopic, UsageError, parse_args};
use crate::usage::{Group, command, commands, render_command, render_group};
use std::ffi::OsString;

fn parse(line: &[&str]) -> Result<Cli, UsageError> {
    let args: Vec<OsString> = line.iter().map(OsString::from).collect();
    parse_args(&args)
}

fn ok(line: &[&str]) -> Cli {
    parse(line).unwrap_or_else(|e| panic!("{line:?}: {e:?}"))
}

fn err_of(r: Result<Cli, UsageError>) -> String {
    match r {
        Err(UsageError(t)) => t,
        Ok(cli) => panic!("parsed: {cli:?}"),
    }
}

fn err(line: &[&str]) -> String {
    err_of(parse(line))
}

const GROUPS: [Group; 7] = [
    Group::View,
    Group::Msg,
    Group::Terminal,
    Group::List,
    Group::Pin,
    Group::Demo,
    Group::Sdd,
];

#[test]
fn every_child_answers_help_and_h() {
    for g in GROUPS {
        for c in commands(g) {
            for word in ["--help", "-h"] {
                assert_eq!(
                    ok(&[g.word(), c.name, word]),
                    Cli::Help(HelpTopic::Command(g, c.name)),
                    "{} {} {word}",
                    g.word(),
                    c.name
                );
            }
        }
    }
    assert_eq!(
        ok(&["term", "open", "-h"]),
        Cli::Help(HelpTopic::Command(Group::Terminal, "open"))
    );
}

#[test]
fn help_wins_over_other_flags_and_missing_arguments() {
    assert_eq!(
        ok(&["msg", "send", "--help"]),
        Cli::Help(HelpTopic::Command(Group::Msg, "send"))
    );
    assert_eq!(
        ok(&["msg", "join", "--help"]),
        Cli::Help(HelpTopic::Command(Group::Msg, "join"))
    );
    assert_eq!(
        ok(&["msg", "send", "--role", "--help"]),
        Cli::Help(HelpTopic::Command(Group::Msg, "send"))
    );
    assert_eq!(
        ok(&["view", "find", "--next", "--prev", "--help"]),
        Cli::Help(HelpTopic::Command(Group::View, "find"))
    );
    // A bad flag AFTER --help does not matter: help wins as soon as it is seen.
    assert_eq!(
        ok(&["terminal", "open", "--help", "--bogus"]),
        Cli::Help(HelpTopic::Command(Group::Terminal, "open"))
    );
}

#[test]
fn an_unknown_flag_before_help_is_still_a_usage_error() {
    // Rule: words are read left to right; whichever of "unknown flag" and
    // "--help" is seen first decides.
    assert!(err(&["terminal", "open", "--bogus", "--help"]).contains("unknown flag --bogus"));
}

#[test]
fn help_after_double_dash_is_an_argument() {
    assert_eq!(
        ok(&["msg", "send", "abcdef12", "--", "--help"]),
        Cli::MsgSend {
            target_id: Some("abcdef12".into()),
            target_role: None,
            message: super::MessageSource::Text("--help".into()),
            no_enter: false,
            all: false,
            wait_secs: None,
        }
    );
    match ok(&["terminal", "open", "--", "cmd", "--help"]) {
        Cli::TerminalOpen { command, .. } => assert_eq!(command, ["cmd", "--help"]),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        ok(&["view", "find", "--", "--help"]),
        Cli::Find {
            query: "--help".into(),
            list: false,
            nth: None
        }
    );
}

#[test]
fn a_flag_value_that_looks_like_help_stays_a_value() {
    match ok(&["msg", "join", "--role", "r", "--desc", "-h"]) {
        Cli::MsgJoin { desc, .. } => assert_eq!(desc.as_deref(), Some("-h")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn group_help_and_bare_group() {
    for (line, g) in [
        (&["view", "--help"][..], Group::View),
        (&["view", "-h"][..], Group::View),
        (&["msg", "-h"][..], Group::Msg),
        (&["term", "--help"][..], Group::Terminal),
        (&["terminal", "-h"][..], Group::Terminal),
        (&["list", "--help"][..], Group::List),
        (&["list", "-h"][..], Group::List),
    ] {
        assert_eq!(ok(line), Cli::Help(HelpTopic::Group(g)), "{line:?}");
    }
    assert_eq!(ok(&["--help"]), Cli::Help(HelpTopic::All));
    for g in GROUPS {
        assert_eq!(err(&[g.word()]), render_group(g));
    }
    assert_eq!(err(&["term"]), render_group(Group::Terminal));
}

#[test]
fn view_open_help_and_paths() {
    let help = Cli::Help(HelpTopic::Command(Group::View, "open"));
    assert_eq!(ok(&["view", "open", "--help"]), help);
    assert_eq!(ok(&["view", "open", "-h"]), help);
    assert_eq!(
        ok(&["view", "open", "./--help"]),
        Cli::Open {
            path: "./--help".into(),
            at: None
        }
    );
    assert_eq!(
        ok(&["open", "--help"]),
        Cli::Open {
            path: "--help".into(),
            at: None
        }
    );
    // No argument, or too many, prints the view-open help as the usage error.
    let open_help = render_command(command(Group::View, "open").unwrap());
    assert_eq!(err(&["view", "open"]), open_help);
    assert_eq!(err(&["view", "open", "a.pdf", "p.3", "extra"]), open_help);
}

/// Parse `<g> <name> <extra...>` with the arguments each row needs satisfied,
/// so that only the flag under test can fail.
fn run_flag(g: Group, name: &str, extra: &[&str]) -> Result<Cli, UsageError> {
    let mut line = vec![g.word(), name];
    match (g, name) {
        (Group::Msg, "join") => line.extend(["--role", "r"]),
        (Group::Msg, "send") | (Group::Terminal, "close") | (Group::Terminal, "peek") => {
            line.push("abcdef12")
        }
        (Group::View, "goto") => line.push("3"),
        (Group::View, "find") | (Group::Pin, "add") => line.push("x"),
        _ => {}
    }
    line.extend(extra);
    parse(&line)
}

fn assert_recognized(r: Result<Cli, UsageError>, what: &str) {
    if let Err(UsageError(t)) = r {
        assert!(
            !t.contains("unknown flag") && !t.contains("needs a value"),
            "{what}: {t}"
        );
    }
}

#[test]
fn table_and_parser_agree() {
    for g in GROUPS {
        for c in commands(g) {
            let at = format!("{} {}", g.word(), c.name);
            for f in c.flags {
                for spelling in std::iter::once(&f.name).chain(f.aliases) {
                    assert!(
                        !["-h", "--help"].contains(spelling),
                        "{at}: {spelling} is reserved for help"
                    );
                    let long = spelling.starts_with("--");
                    if f.value.is_some() {
                        assert_recognized(run_flag(g, c.name, &[spelling, "v"]), &at);
                        if long {
                            let inline = format!("{spelling}=v");
                            assert_recognized(run_flag(g, c.name, &[&inline]), &at);
                        }
                    } else {
                        assert_recognized(run_flag(g, c.name, &[spelling]), &at);
                        if long {
                            let inline = format!("{spelling}=x");
                            let t = err_of(run_flag(g, c.name, &[&inline]));
                            assert!(t.contains("takes no value"), "{at} {inline}: {t}");
                        }
                    }
                }
            }
            // `view open` has no flags: a lone word is a path or a URL, whatever it looks like.
            if (g, c.name) == (Group::View, "open") {
                continue;
            }
            let t = err_of(run_flag(g, c.name, &["--not-a-flag"]));
            assert!(t.contains("unknown flag --not-a-flag"), "{at}: {t}");
        }
    }
}

#[test]
fn unknown_subcommand_lists_come_from_the_table() {
    assert!(
        err(&["view", "x"])
            .contains("view: unknown subcommand \"x\" (open, goto, find, outline, status, close)")
    );
    assert!(
        err(&["msg", "x"])
            .contains("msg: unknown subcommand \"x\" (join, leave, status, list, send)")
    );
    assert!(
        err(&["terminal", "x"]).contains("terminal: unknown subcommand \"x\" (open, close, peek)")
    );
}

#[test]
fn help_with_a_value_is_an_error() {
    assert!(err(&["view", "find", "--help=x"]).contains("view find: --help takes no value"));
}

#[test]
fn a_flag_value_equal_to_an_alias_stays_a_value() {
    match ok(&["terminal", "open", "--desc", "-b"]) {
        Cli::TerminalOpen {
            desc, background, ..
        } => {
            assert_eq!(desc.as_deref(), Some("-b"));
            assert!(!background);
        }
        other => panic!("{other:?}"),
    }
}
