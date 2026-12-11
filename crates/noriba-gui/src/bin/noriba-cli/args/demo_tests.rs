//! Tests for the `demo` command group of `parse_args` (#370).

use super::demo::{DEFAULT_TIMEOUT_SECS, TIMEOUT_RANGE};
use super::{AgentKind, Cli, HelpTopic, UsageError, parse_args};
use crate::usage::{Group, command, commands, render_group};
use std::ffi::OsString;
use std::path::PathBuf;

const ID_A: &str = "6f61aa13-6783-47a2-a813-9cf1a7d5fc47";
const ID_B: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

fn parse(line: &[&str]) -> Result<Cli, UsageError> {
    let args: Vec<OsString> = line.iter().map(OsString::from).collect();
    parse_args(&args)
}

fn ok(line: &[&str]) -> Cli {
    parse(line).unwrap_or_else(|e| panic!("{line:?}: {e:?}"))
}

fn err(line: &[&str]) -> String {
    match parse(line) {
        Err(UsageError(t)) => t,
        Ok(cli) => panic!("{line:?} parsed: {cli:?}"),
    }
}

fn sdd(check: bool, json: bool, timeout_secs: u64) -> Cli {
    Cli::DemoSdd {
        check,
        json,
        timeout_secs,
    }
}

#[test]
fn sdd_defaults_and_flags() {
    assert_eq!(ok(&["demo", "sdd"]), sdd(false, false, 120));
    assert_eq!(
        ok(&["demo", "sdd", "--check", "--json", "--timeout", "30"]),
        sdd(true, true, 30)
    );
    assert_eq!(ok(&["demo", "sdd", "--timeout=45"]), sdd(false, false, 45));
}

#[test]
fn sdd_timeout_range_is_10_to_600() {
    assert_eq!(
        ok(&["demo", "sdd", "--timeout", "10"]),
        sdd(false, false, 10)
    );
    assert_eq!(
        ok(&["demo", "sdd", "--timeout", "600"]),
        sdd(false, false, 600)
    );
    for bad in ["9", "601", "5", "x", "-5", "1.5", ""] {
        let e = err(&["demo", "sdd", "--timeout", bad]);
        assert!(
            e.contains("--timeout") && e.contains("10") && e.contains("600"),
            "{bad}: {e}"
        );
    }
    let e = err(&["demo", "sdd", "--timeout"]);
    assert!(e.contains("--timeout needs a value"), "{e}");
}

#[test]
fn controller_parses_and_normalises_the_origin() {
    assert_eq!(
        ok(&[
            "demo",
            "controller",
            "--run-dir",
            "C:/tmp/run",
            "--origin",
            ID_A,
            "--origin-pid",
            "4242"
        ]),
        Cli::DemoController {
            run_dir: PathBuf::from("C:/tmp/run"),
            origin: ID_A.into(),
            origin_pid: 4242,
            check: false,
        }
    );
    assert_eq!(
        ok(&[
            "demo",
            "controller",
            "--check",
            "--origin",
            &ID_A.to_uppercase(),
            "--run-dir",
            "r",
            "--origin-pid",
            "7"
        ]),
        Cli::DemoController {
            run_dir: PathBuf::from("r"),
            origin: ID_A.into(),
            origin_pid: 7,
            check: true,
        }
    );
}

#[test]
fn agent_parses_both_kinds() {
    for (word, kind) in [
        ("worker", AgentKind::Worker),
        ("reviewer", AgentKind::Reviewer),
    ] {
        assert_eq!(
            ok(&[
                "demo",
                "agent",
                "--kind",
                word,
                "--run-dir",
                "d",
                "--controller",
                &ID_B.to_uppercase()
            ]),
            Cli::DemoAgent {
                kind,
                run_dir: PathBuf::from("d"),
                controller: ID_B.into(),
                check: false,
            }
        );
    }
    assert!(matches!(
        ok(&[
            "demo",
            "agent",
            "--kind",
            "worker",
            "--run-dir",
            "d",
            "--controller",
            ID_B,
            "--check"
        ]),
        Cli::DemoAgent { check: true, .. }
    ));
}

#[test]
fn missing_required_flags_name_the_flag() {
    let e = err(&["demo", "controller", "--origin", ID_A]);
    assert!(e.contains("missing required flag --run-dir"), "{e}");
    let e = err(&["demo", "controller", "--run-dir", "d"]);
    assert!(e.contains("missing required flag --origin"), "{e}");
    let e = err(&["demo", "agent", "--run-dir", "d", "--controller", ID_A]);
    assert!(e.contains("missing required flag --kind"), "{e}");
    let e = err(&["demo", "agent", "--kind", "worker", "--controller", ID_A]);
    assert!(e.contains("missing required flag --run-dir"), "{e}");
    let e = err(&["demo", "agent", "--kind", "worker", "--run-dir", "d"]);
    assert!(e.contains("missing required flag --controller"), "{e}");
}

#[test]
fn bad_values_are_usage_errors() {
    let e = err(&[
        "demo",
        "agent",
        "--kind",
        "boss",
        "--run-dir",
        "d",
        "--controller",
        ID_A,
    ]);
    assert!(
        e.contains("--kind") && e.contains("worker") && e.contains("reviewer"),
        "{e}"
    );
    let e = err(&[
        "demo",
        "controller",
        "--run-dir",
        "d",
        "--origin",
        "not-a-uuid",
    ]);
    assert!(e.contains("--origin must be a terminal ID"), "{e}");
    let e = err(&[
        "demo",
        "agent",
        "--kind",
        "worker",
        "--run-dir",
        "d",
        "--controller",
        "--all",
    ]);
    assert!(e.contains("--controller"), "{e}");
}

#[test]
fn positional_arguments_are_refused() {
    for line in [
        &["demo", "sdd", "extra"][..],
        &[
            "demo",
            "controller",
            "--run-dir",
            "d",
            "--origin",
            ID_A,
            "extra",
        ],
        &[
            "demo",
            "agent",
            "--kind",
            "worker",
            "--run-dir",
            "d",
            "--controller",
            ID_A,
            "extra",
        ],
    ] {
        assert!(err(line).contains("unexpected argument"), "{line:?}");
    }
}

#[test]
fn bare_demo_lists_only_visible_children() {
    let e = err(&["demo"]);
    assert_eq!(e, render_group(Group::Demo));
    assert!(e.contains("sdd"), "{e}");
    // The group summary says "agent", so look at the listed rows only.
    assert!(!e.contains("controller"), "{e}");
    assert!(
        e.lines().all(|l| !l.trim_start().starts_with("agent ")),
        "{e}"
    );
}

#[test]
fn help_forms() {
    assert_eq!(
        ok(&["demo", "--help"]),
        Cli::Help(HelpTopic::Group(Group::Demo))
    );
    assert_eq!(
        ok(&["demo", "-h"]),
        Cli::Help(HelpTopic::Group(Group::Demo))
    );
    assert_eq!(
        ok(&["demo", "sdd", "--help"]),
        Cli::Help(HelpTopic::Command(Group::Demo, "sdd"))
    );
    assert_eq!(
        ok(&["demo", "agent", "--help"]),
        Cli::Help(HelpTopic::Command(Group::Demo, "agent"))
    );
}

#[test]
fn unknown_subcommand_lists_visible_rows_only() {
    let e = err(&["demo", "boss"]);
    assert!(e.contains("unknown subcommand") && e.contains("sdd"), "{e}");
    assert!(!e.contains("controller") && !e.contains("agent"), "{e}");
    for g in [
        Group::View,
        Group::Msg,
        Group::Terminal,
        Group::List,
        Group::Demo,
    ] {
        let e = err(&[g.word(), "zzz"]);
        for c in commands(g).filter(|c| c.hidden) {
            assert!(
                !e.contains(c.name),
                "{} lists hidden {}: {e}",
                g.word(),
                c.name
            );
        }
    }
}

#[test]
fn probe_is_an_unknown_subcommand() {
    assert!(err(&["demo", "probe"]).contains("unknown subcommand"));
}

#[test]
fn terminal_id_flags_refuse_non_ids() {
    // The inline form reaches the parser; the spaced form of `--all` is
    // already refused by the tokenizer.
    let agent = |id: &str| {
        err(&[
            "demo",
            "agent",
            "--kind",
            "worker",
            "--run-dir",
            "d",
            &format!("--controller={id}"),
        ])
    };
    for bad in ["--all", "not-a-uuid", "x; rm -rf /"] {
        let e = agent(bad);
        assert!(
            e.contains("--controller must be a terminal ID"),
            "{bad}: {e}"
        );
    }
    let e = err(&[
        "demo",
        "agent",
        "--kind",
        "worker",
        "--run-dir",
        "d",
        "--controller",
        "not-a-uuid",
    ]);
    assert!(e.contains("--controller must be a terminal ID"), "{e}");
    let e = err(&["demo", "controller", "--run-dir", "d", "--origin=--all"]);
    assert!(e.contains("--origin must be a terminal ID"), "{e}");
}

#[test]
fn kind_is_matched_exactly() {
    for bad in ["Worker", "REVIEWER", "workers", ""] {
        let e = err(&[
            "demo",
            "agent",
            "--kind",
            bad,
            "--run-dir",
            "d",
            "--controller",
            ID_A,
        ]);
        assert!(e.contains("--kind"), "{bad}: {e}");
    }
}

#[test]
fn sdd_switches_are_independent() {
    assert_eq!(ok(&["demo", "sdd", "--check"]), sdd(true, false, 120));
    assert_eq!(ok(&["demo", "sdd", "--json"]), sdd(false, true, 120));
}

#[test]
fn empty_required_values_are_refused() {
    let e = err(&["demo", "controller", "--run-dir=", "--origin", ID_A]);
    assert!(
        e.contains("demo controller: --run-dir must not be empty"),
        "{e}"
    );
    let e = err(&[
        "demo",
        "agent",
        "--kind=",
        "--run-dir",
        "d",
        "--controller",
        ID_A,
    ]);
    assert!(e.contains("demo agent: --kind must not be empty"), "{e}");
    let e = err(&["demo", "controller", "--run-dir", "d", "--origin="]);
    assert!(
        e.contains("demo controller: --origin must not be empty"),
        "{e}"
    );
}

#[test]
fn timeout_help_names_the_constants() {
    let help = command(Group::Demo, "sdd")
        .and_then(|c| c.flags.iter().find(|f| f.name == "--timeout"))
        .map(|f| f.help)
        .expect("demo sdd has --timeout");
    for n in [
        DEFAULT_TIMEOUT_SECS,
        *TIMEOUT_RANGE.start(),
        *TIMEOUT_RANGE.end(),
    ] {
        assert!(help.contains(&n.to_string()), "{help}");
    }
}

#[test]
fn controller_needs_a_positive_numeric_origin_pid() {
    let base = ["demo", "controller", "--run-dir", "r", "--origin", ID_A];
    let with = |pid: &'static str| {
        let mut line = base.to_vec();
        line.extend(["--origin-pid", pid]);
        line
    };
    assert!(err(&base).contains("--origin-pid"));
    for bad in ["0", "abc", "-1", "", "4294967296", "1.5"] {
        assert!(err(&with(bad)).contains("--origin-pid"), "{bad:?}");
    }
    assert!(matches!(
        ok(&with("4294967295")),
        Cli::DemoController {
            origin_pid: u32::MAX,
            ..
        }
    ));
}
