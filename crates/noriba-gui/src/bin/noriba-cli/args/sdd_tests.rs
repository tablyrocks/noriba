//! Tests for the `sdd` command group of `parse_args` (#382).

use super::{Cli, HelpTopic, UsageError, parse_args};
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
