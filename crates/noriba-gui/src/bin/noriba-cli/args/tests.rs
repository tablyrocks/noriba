//! Unit tests for `parse_args`.

use super::{Cli, HelpTopic, MessageSource, UsageError, parse_args};
use crate::usage::render_usage;
use noriba_viewer::location::Location;
use noriba_viewer::protocol::Slot;
use std::ffi::OsString;
use std::path::Path;

fn parse(line: &[&str]) -> Result<Cli, UsageError> {
    let args: Vec<OsString> = line.iter().map(OsString::from).collect();
    parse_args(&args)
}

fn ok(line: &[&str]) -> Cli {
    parse(line).unwrap_or_else(|e| panic!("{line:?}: {e:?}"))
}

#[test]
fn send_with_a_positional_message_never_needs_stdin() {
    // The agent case: stdin is a pipe or /dev/null, the message is an argument.
    assert_eq!(
        ok(&["msg", "send", "--role", "mac", "cargo check"]),
        Cli::MsgSend {
            target_id: None,
            target_role: Some("mac".into()),
            message: MessageSource::Text("cargo check".into()),
            no_enter: false,
            all: false,
            wait_secs: None,
        }
    );
}

#[test]
fn send_without_a_message_defers_to_stdin() {
    assert_eq!(
        ok(&["msg", "send", "term-1"]),
        Cli::MsgSend {
            target_id: Some("term-1".into()),
            target_role: None,
            message: MessageSource::StdinBounded,
            no_enter: false,
            all: false,
            wait_secs: None,
        }
    );
}

#[test]
fn a_dash_message_reads_stdin_to_its_end() {
    // `-` asks for stdin however long it takes; it is not a flag.
    assert_eq!(
        ok(&["msg", "send", "term-1", "-"]),
        Cli::MsgSend {
            target_id: Some("term-1".into()),
            target_role: None,
            message: MessageSource::StdinToEof,
            no_enter: false,
            all: false,
            wait_secs: None,
        }
    );
    assert_eq!(
        ok(&["msg", "send", "--role", "mac", "-"]),
        Cli::MsgSend {
            target_id: None,
            target_role: Some("mac".into()),
            message: MessageSource::StdinToEof,
            no_enter: false,
            all: false,
            wait_secs: None,
        }
    );
    // After `--` it means the same: the tokenizer does not keep the side.
    assert_eq!(
        ok(&["msg", "send", "--all", "--", "-"]),
        Cli::MsgSend {
            target_id: None,
            target_role: None,
            message: MessageSource::StdinToEof,
            no_enter: false,
            all: true,
            wait_secs: None,
        }
    );
}

#[test]
fn flag_values_are_never_taken_as_positionals() {
    let expected = Cli::MsgSend {
        target_id: Some("term-1".into()),
        target_role: None,
        message: MessageSource::Text("hi".into()),
        no_enter: true,
        all: false,
        wait_secs: Some(5),
    };
    assert_eq!(
        ok(&["msg", "send", "term-1", "hi", "--wait", "5", "--no-enter"]),
        expected
    );
    assert_eq!(
        ok(&["msg", "send", "--wait", "5", "--no-enter", "term-1", "hi"]),
        expected
    );
    assert_eq!(
        ok(&["msg", "send", "term-1", "--wait=5", "--no-enter", "hi"]),
        expected
    );
    assert_eq!(
        ok(&["msg", "send", "--role", "x", "msg", "--wait", "3"]),
        Cli::MsgSend {
            target_id: None,
            target_role: Some("x".into()),
            message: MessageSource::Text("msg".into()),
            no_enter: false,
            all: false,
            wait_secs: Some(3),
        }
    );
}

#[test]
fn send_needs_a_target_unless_all() {
    assert!(parse(&["msg", "send"]).is_err());
    assert_eq!(
        ok(&["msg", "send", "--all", "hi"]),
        Cli::MsgSend {
            target_id: None,
            target_role: None,
            message: MessageSource::Text("hi".into()),
            no_enter: false,
            all: true,
            wait_secs: None,
        }
    );
}

#[test]
fn send_rejects_a_target_id_together_with_a_role_and_extra_positionals() {
    assert!(parse(&["msg", "send", "term-1", "--role", "x", "hi"]).is_err());
    assert!(parse(&["msg", "send", "term-1", "a", "b"]).is_err());
    assert!(parse(&["msg", "send", "--role", "x", "a", "b"]).is_err());
}

#[test]
fn wait_must_be_a_number_and_a_value_flag_needs_its_value() {
    assert!(parse(&["msg", "send", "term-1", "hi", "--wait", "abc"]).is_err());
    assert!(parse(&["msg", "send", "term-1", "hi", "--wait"]).is_err());
    assert!(parse(&["msg", "join", "--role", "--auto-enter"]).is_err());
    assert!(parse(&["msg", "join", "--role"]).is_err());
}

#[test]
fn double_dash_ends_flag_parsing() {
    assert_eq!(
        ok(&["msg", "send", "term-1", "--", "-v"]),
        Cli::MsgSend {
            target_id: Some("term-1".into()),
            target_role: None,
            message: MessageSource::Text("-v".into()),
            no_enter: false,
            all: false,
            wait_secs: None,
        }
    );
    assert_eq!(
        ok(&["msg", "send", "--role", "x", "--", "--no-enter"]),
        Cli::MsgSend {
            target_id: None,
            target_role: Some("x".into()),
            message: MessageSource::Text("--no-enter".into()),
            no_enter: false,
            all: false,
            wait_secs: None,
        }
    );
}

#[test]
fn unknown_flags_subcommands_and_stray_arguments_are_usage_errors() {
    assert!(parse(&["msg", "frob"]).is_err());
    assert!(parse(&["msg"]).is_err());
    assert!(parse(&["bogus"]).is_err());
    assert!(parse(&[]).is_err());
    assert!(parse(&["msg", "send", "term-1", "hi", "--bogus"]).is_err());
    assert!(parse(&["msg", "leave", "junk"]).is_err());
    assert!(parse(&["msg", "status", "junk"]).is_err());
    assert!(parse(&["msg", "join", "--role", "dev", "junk"]).is_err());
    assert!(parse(&["view", "close", "junk"]).is_err());
    assert!(parse(&["close", "junk"]).is_err());
    assert!(parse(&["open"]).is_err());
    assert!(parse(&["open", "a.md", "b.md"]).is_err());
}

#[test]
fn json_is_refused_as_not_implemented() {
    let e = parse(&["msg", "list", "--json"]).unwrap_err();
    assert!(e.0.contains("--json"), "{e:?}");
    assert!(parse(&["msg", "status", "--json"]).is_err());
}

#[test]
fn join_takes_role_desc_and_auto_enter() {
    assert_eq!(
        ok(&[
            "msg",
            "join",
            "--role",
            "win-dev",
            "--desc",
            "Windows UI",
            "--auto-enter"
        ]),
        Cli::MsgJoin {
            role: "win-dev".into(),
            desc: Some("Windows UI".into()),
            auto_enter: true,
            raw: false,
            share_screen: true,
        }
    );
    assert_eq!(
        ok(&["msg", "join", "--role=dev"]),
        Cli::MsgJoin {
            role: "dev".into(),
            desc: None,
            auto_enter: false,
            raw: false,
            share_screen: true,
        }
    );
    assert!(parse(&["msg", "join"]).is_err());
}

/// #44 cycle 2: roles that must be refused by every `--role` flag.
fn invalid_roles() -> Vec<String> {
    vec![
        String::new(),
        " ".into(),
        "bad role".into(),
        "  padded".into(),
        "bad@role".into(),
        "@".into(),
        "bad[role".into(),
        "bad]role".into(),
        "dev\u{7}".into(),
        "dev\u{1b}[0m".into(),
        "dev\u{0}".into(),
        "a".repeat(65),
    ]
}

/// #44 cycle 2: `msg join --role` refuses every invalid role shape.
#[test]
fn join_rejects_every_invalid_role_shape() {
    for role in invalid_roles() {
        assert!(
            parse(&["msg", "join", "--role", role.as_str()]).is_err(),
            "msg join role {role:?} should be rejected"
        );
    }
}

/// #44 cycle 2: `terminal open --role` refuses the same invalid roles.
#[test]
fn terminal_open_rejects_invalid_roles() {
    for role in invalid_roles() {
        assert!(
            parse(&["terminal", "open", "--role", role.as_str()]).is_err(),
            "terminal open role {role:?} should be rejected"
        );
    }
}

/// #44 cycle 2: the 64-character limit is inclusive; 64 is still a valid role.
#[test]
fn join_accepts_a_role_of_exactly_64_characters() {
    let role = "a".repeat(64);
    assert!(
        parse(&["msg", "join", "--role", role.as_str()]).is_ok(),
        "a 64-character role should be accepted"
    );
}

/// v0.5.7: `--raw` is a switch; it takes no value and leaves no positional.
#[test]
fn join_takes_raw_as_a_switch() {
    assert_eq!(
        ok(&["msg", "join", "--role", "shell", "--auto-enter", "--raw"]),
        Cli::MsgJoin {
            role: "shell".into(),
            desc: None,
            auto_enter: true,
            raw: true,
            share_screen: true,
        }
    );
    assert_eq!(
        ok(&["msg", "join", "--raw", "--role=shell"]),
        Cli::MsgJoin {
            role: "shell".into(),
            desc: None,
            auto_enter: false,
            raw: true,
            share_screen: true,
        }
    );
    assert!(parse(&["msg", "join", "--role", "shell", "--raw=1"]).is_err());
    assert!(parse(&["msg", "join", "--role", "shell", "--raw", "extra"]).is_err());
}

/// #87: `--no-screen` is a switch; without it the screen is shared.
#[test]
fn join_takes_no_screen_as_a_switch() {
    assert_eq!(
        ok(&["msg", "join", "--role", "mac", "--no-screen"]),
        Cli::MsgJoin {
            role: "mac".into(),
            desc: None,
            auto_enter: false,
            raw: false,
            share_screen: false,
        }
    );
    assert!(matches!(
        ok(&["msg", "join", "--role", "mac"]),
        Cli::MsgJoin {
            share_screen: true,
            ..
        }
    ));
    assert!(parse(&["msg", "join", "--role", "mac", "--no-screen=1"]).is_err());
}

#[test]
fn leave_status_and_list_parse() {
    assert_eq!(ok(&["msg", "leave"]), Cli::MsgLeave);
    assert_eq!(ok(&["msg", "status"]), Cli::MsgStatus);
    assert_eq!(ok(&["msg", "list"]), Cli::MsgList { role_filter: None });
    assert_eq!(
        ok(&["msg", "list", "--role", "mac"]),
        Cli::MsgList {
            role_filter: Some("mac".into())
        }
    );
}

#[test]
fn viewer_aliases_parse_like_the_namespaced_form() {
    let plain = Cli::Open {
        path: OsString::from("a.md"),
        at: None,
    };
    assert_eq!(ok(&["open", "a.md"]), plain);
    assert_eq!(ok(&["view", "open", "a.md"]), plain);
    assert_eq!(ok(&["close"]), Cli::Close { slot: None });
    assert_eq!(ok(&["view", "close"]), Cli::Close { slot: None });
}

#[test]
fn view_subcommands_parse() {
    let lines = |first, last| Location::Lines { first, last };
    let page = |n| Location::Pages { first: n, last: n };
    assert_eq!(ok(&["view", "goto", "12-20"]), Cli::Goto(lines(12, 20)));
    assert_eq!(ok(&["view", "goto", "p.3"]), Cli::Goto(page(3)));
    assert!(parse(&["view", "goto", "x"]).is_err());
    assert!(parse(&["view", "goto"]).is_err());
    assert_eq!(
        ok(&["view", "find", "quick", "brown", "--nth", "2"]),
        Cli::Find {
            query: "quick brown".into(),
            list: false,
            nth: Some(2)
        }
    );
    assert_eq!(
        ok(&["view", "find", "--list", "--", "--dashes"]),
        Cli::Find {
            query: "--dashes".into(),
            list: true,
            nth: None
        }
    );
    assert_eq!(
        ok(&["view", "find", "--next"]),
        Cli::FindStep { forward: true }
    );
    assert_eq!(
        ok(&["view", "find", "--prev"]),
        Cli::FindStep { forward: false }
    );
    assert!(parse(&["view", "find"]).is_err());
    assert!(parse(&["view", "find", "x", "--list", "--nth", "2"]).is_err());
    assert!(parse(&["view", "find", "x", "--next"]).is_err());
    assert!(parse(&["view", "find", "--nth", "abc", "x"]).is_err());
    assert!(parse(&["view", "find", "--bogus", "x"]).is_err());
    assert_eq!(ok(&["view", "outline"]), Cli::Outline);
    assert_eq!(ok(&["view", "status"]), Cli::ViewStatus { slot: None });
    assert!(parse(&["view", "outline", "junk"]).is_err());
    assert!(parse(&["view", "status", "junk"]).is_err());
    assert!(parse(&["view", "frob"]).is_err());
    assert_eq!(
        ok(&["view", "open", "docs/plan.md:12"]),
        Cli::Open {
            path: "docs/plan.md".into(),
            at: Some(lines(12, 12))
        }
    );
    assert_eq!(
        ok(&["view", "open", r#"paper.pdf p.3 "quoted""#]),
        Cli::Open {
            path: "paper.pdf".into(),
            at: Some(page(3))
        }
    );
    assert_eq!(
        ok(&["view", "open", "paper.pdf", "p.3"]),
        Cli::Open {
            path: "paper.pdf".into(),
            at: Some(page(3))
        }
    );
    assert_eq!(
        ok(&["open", "docs/plan.md:12"]),
        Cli::Open {
            path: "docs/plan.md:12".into(),
            at: None
        },
        "the bare alias takes no location"
    );
    assert!(parse(&["view", "open", "a.md", "b.md"]).is_err());
    assert!(parse(&["view", "open", "a.md", "12"]).is_err());
}

#[test]
fn errors_name_their_namespace() {
    let e = parse(&["view", "goto", "x"]).unwrap_err();
    assert!(e.0.contains("view goto"), "{e:?}");
    let e = parse(&["msg", "leave", "junk"]).unwrap_err();
    assert!(e.0.contains("msg leave"), "{e:?}");
    let e = parse(&["terminal", "close"]).unwrap_err();
    assert!(e.0.contains("terminal close"), "{e:?}");
}

#[test]
fn usage_mentions_every_view_subcommand() {
    for s in [
        "view goto <line>[-<line>] | p.<n>",
        "view find <text>... [--list | --nth <n>]",
        "view find --next | --prev",
        "view outline",
        "view status",
        "view open <file>[:<line>[-<line>]]",
        "view open <file> p.<n>",
    ] {
        assert!(render_usage().contains(s), "{s}");
    }
}

#[test]
fn help_and_version_parse_first() {
    assert_eq!(ok(&["--help"]), Cli::Help(HelpTopic::All));
    assert_eq!(ok(&["-h"]), Cli::Help(HelpTopic::All));
    assert_eq!(ok(&["--version"]), Cli::Version);
}

fn to_os(args: Vec<&str>) -> Vec<OsString> {
    args.into_iter().map(OsString::from).collect()
}

#[test]
fn parse_args_terminal_open_full_options() {
    let args = vec![
        "terminal",
        "open",
        "--shell",
        "pwsh",
        "--cwd",
        "C:\\test",
        "--role",
        "coder",
        "--desc",
        "worker",
        "--close-on-exit",
        "--no-screen",
        "--",
        "claude",
        "--model",
        "sonnet",
    ];
    let cli = parse_args(&to_os(args)).unwrap();
    match cli {
        Cli::TerminalOpen {
            shell,
            cwd,
            close_on_exit,
            role,
            desc,
            auto_enter,
            raw,
            share_screen,
            background: _,
            command,
        } => {
            assert_eq!(shell.as_deref(), Some("pwsh"));
            assert_eq!(cwd.as_deref(), Some(Path::new("C:\\test")));
            assert!(close_on_exit);
            assert_eq!(role.as_deref(), Some("coder"));
            assert_eq!(desc.as_deref(), Some("worker"));
            assert!(auto_enter);
            assert!(!raw);
            assert!(!share_screen);
            assert_eq!(command, vec!["claude", "--model", "sonnet"]);
        }
        other => panic!("unexpected: {other:?}"),
    }
}

/// #383: `terminal peek <ID> [--lines <N>]`; `term` is an alias.
#[test]
fn terminal_peek_parses_its_id_and_lines() {
    assert_eq!(
        ok(&["terminal", "peek", "abcdef12"]),
        Cli::TerminalPeek {
            target_id: "abcdef12".into(),
            lines: None
        }
    );
    assert_eq!(
        ok(&["term", "peek", "abcdef12", "--lines", "5"]),
        Cli::TerminalPeek {
            target_id: "abcdef12".into(),
            lines: Some(5)
        }
    );
    // Above the screen height is clamped by noriba; above u16 here.
    assert_eq!(
        ok(&["terminal", "peek", "abcdef12", "--lines", "99999999"]),
        Cli::TerminalPeek {
            target_id: "abcdef12".into(),
            lines: Some(u16::MAX)
        }
    );
    // All digits but too big for u64 still clamps.
    assert_eq!(
        ok(&[
            "terminal",
            "peek",
            "abcdef12",
            "--lines",
            "999999999999999999999999"
        ]),
        Cli::TerminalPeek {
            target_id: "abcdef12".into(),
            lines: Some(u16::MAX)
        }
    );
}

#[test]
fn terminal_peek_rejects_bad_lines_and_a_missing_id() {
    for line in [
        &["terminal", "peek"][..],
        &["terminal", "peek", "a", "b"],
        &["terminal", "peek", "abcdef12", "--lines", "0"],
        &["terminal", "peek", "abcdef12", "--lines", "000"],
        &["terminal", "peek", "abcdef12", "--lines", "-1"],
        &["terminal", "peek", "abcdef12", "--lines", "x"],
        &["terminal", "peek", "abcdef12", "--lines"],
    ] {
        assert!(parse(line).is_err(), "{line:?}");
    }
}

/// #383: `--no-screen` is a join flag; without `--role` it would promise nothing.
#[test]
fn terminal_open_no_screen_needs_a_role() {
    let e = parse(&["terminal", "open", "--no-screen"]).unwrap_err();
    assert!(e.0.contains("--no-screen needs --role"), "{e:?}");
    assert!(parse(&["terminal", "open", "--role", "w", "--no-screen"]).is_ok());
}

#[test]
fn parse_args_terminal_close_with_id() {
    let args = vec!["term", "close", "4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d"];
    let cli = parse_args(&to_os(args)).unwrap();
    assert_eq!(
        cli,
        Cli::TerminalClose {
            target_id: "4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d".into(),
        }
    );
}

#[test]
fn parse_args_terminal_open_defaults() {
    let args = vec!["terminal", "open"];
    let cli = parse_args(&to_os(args)).unwrap();
    match cli {
        Cli::TerminalOpen {
            shell,
            cwd,
            close_on_exit,
            role,
            desc,
            auto_enter,
            raw,
            share_screen,
            background: _,
            command,
        } => {
            assert_eq!(shell, None);
            assert_eq!(cwd, None);
            assert!(!close_on_exit);
            assert_eq!(role, None);
            assert_eq!(desc, None);
            assert!(!auto_enter);
            assert!(!raw);
            assert!(share_screen);
            assert!(command.is_empty());
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn parse_terminal_open_background() {
    for flag in ["--background", "--bg", "-b"] {
        match parse_args(&to_os(vec!["terminal", "open", flag])).unwrap() {
            Cli::TerminalOpen { background, .. } => assert!(background, "{flag}"),
            other => panic!("unexpected: {other:?}"),
        }
    }
    match parse_args(&to_os(vec!["terminal", "open"])).unwrap() {
        Cli::TerminalOpen { background, .. } => assert!(!background),
        other => panic!("unexpected: {other:?}"),
    }
    // After `--`, `-b` belongs to the command.
    match parse_args(&to_os(vec!["terminal", "open", "--", "ls", "-b"])).unwrap() {
        Cli::TerminalOpen {
            background,
            command,
            ..
        } => {
            assert!(!background);
            assert_eq!(command, vec!["ls", "-b"]);
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn parse_terminal_open_background_alias_is_not_a_value() {
    match parse_args(&to_os(vec!["terminal", "open", "--desc", "-b"])).unwrap() {
        Cli::TerminalOpen {
            desc, background, ..
        } => {
            assert_eq!(desc.as_deref(), Some("-b"));
            assert!(!background);
        }
        other => panic!("unexpected: {other:?}"),
    }
    match parse_args(&to_os(vec!["terminal", "open", "--cwd", "-b"])).unwrap() {
        Cli::TerminalOpen {
            cwd, background, ..
        } => {
            assert_eq!(cwd.as_deref(), Some(Path::new("-b")));
            assert!(!background);
        }
        other => panic!("unexpected: {other:?}"),
    }
    let err = parse_args(&to_os(vec!["terminal", "open", "--bg=1"])).unwrap_err();
    assert!(err.0.contains("takes no value"), "{err:?}");
}

#[test]
fn parse_args_terminal_open_auto_enter_without_role() {
    let args = vec!["term", "open", "--auto-enter", "--raw"];
    let cli = parse_args(&to_os(args)).unwrap();
    match cli {
        Cli::TerminalOpen {
            auto_enter,
            raw,
            share_screen,
            ..
        } => {
            assert!(auto_enter);
            assert!(raw);
            assert!(share_screen);
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn parse_args_terminal_close_variants_and_errors() {
    assert_eq!(
        ok(&["terminal", "close", "abc-123"]),
        Cli::TerminalClose {
            target_id: "abc-123".into(),
        }
    );
    assert!(parse(&["terminal", "close"]).is_err());
    assert!(parse(&["term", "close", "id1", "id2"]).is_err());
    assert!(parse(&["terminal", "frob"]).is_err());
}

#[test]
fn usage_mentions_terminal_subcommands() {
    for s in [
        "terminal open",
        "terminal close <ID>",
        "term open",
        "term close",
        "term peek",
    ] {
        assert!(render_usage().contains(s), "{s}");
    }
}

#[test]
fn view_close_and_status_take_web_or_file() {
    assert_eq!(
        parse(&["view", "close", "--web"]),
        Ok(Cli::Close {
            slot: Some(Slot::Web)
        })
    );
    assert_eq!(
        parse(&["view", "close", "--file"]),
        Ok(Cli::Close {
            slot: Some(Slot::File)
        })
    );
    assert_eq!(
        parse(&["view", "status", "--file"]),
        Ok(Cli::ViewStatus {
            slot: Some(Slot::File)
        })
    );
    assert_eq!(
        parse(&["view", "status", "--web"]),
        Ok(Cli::ViewStatus {
            slot: Some(Slot::Web)
        })
    );
    assert_eq!(parse(&["close"]), Ok(Cli::Close { slot: None }));
    // The `close` shortcut takes the same flags as `view close`.
    assert_eq!(
        parse(&["close", "--web"]),
        Ok(Cli::Close {
            slot: Some(Slot::Web)
        })
    );
    assert!(parse(&["close", "--web", "--file"]).is_err());
    assert!(parse(&["view", "close", "--web", "--file"]).is_err());
    assert!(parse(&["view", "status", "--file", "--web"]).is_err());
    assert!(parse(&["view", "close", "--web", "junk"]).is_err());
}

#[test]
fn a_url_after_open_is_kept_whole_and_never_split_as_a_quote() {
    for url in [
        "https://a.example:8080/x",
        "http://a.example/x:12",
        "HTTPS://A.example/",
    ] {
        assert_eq!(
            ok(&["view", "open", url]),
            Cli::Open {
                path: OsString::from(url),
                at: None
            },
            "{url}"
        );
    }
    let e = parse(&["view", "open", "https://a.example/x", "p.3"]).unwrap_err();
    assert!(e.0.contains("URL"), "{e:?}");
}

#[test]
fn list_set_takes_a_title_and_an_optional_dash() {
    assert_eq!(
        ok(&["list", "set"]),
        Cli::ListSet {
            title: None,
            to_eof: false,
            display_only: false
        }
    );
    assert_eq!(
        ok(&["list", "set", "--title", "Open issues"]),
        Cli::ListSet {
            title: Some("Open issues".into()),
            to_eof: false,
            display_only: false
        }
    );
    assert_eq!(
        ok(&["list", "set", "--title=PRs", "-"]),
        Cli::ListSet {
            title: Some("PRs".into()),
            to_eof: true,
            display_only: false
        }
    );
    assert_eq!(ok(&["list", "clear"]), Cli::ListClear);
}

#[test]
fn list_set_takes_display_only() {
    assert_eq!(
        ok(&["list", "set", "--display-only"]),
        Cli::ListSet {
            title: None,
            to_eof: false,
            display_only: true
        }
    );
    assert_eq!(
        ok(&["list", "set", "--title", "SDD", "--display-only", "-"]),
        Cli::ListSet {
            title: Some("SDD".into()),
            to_eof: true,
            display_only: true
        }
    );
}

#[test]
fn list_refuses_extra_words_and_unknown_children() {
    let err = |line: &[&str]| parse(line).unwrap_err().0;
    assert!(
        err(&["list", "set", "rows.txt"]).contains("list set: unexpected argument \"rows.txt\"")
    );
    assert!(err(&["list", "set", "-", "-"]).contains("list set: unexpected argument \"-\""));
    assert!(err(&["list", "clear", "x"]).contains("list clear: unexpected argument \"x\""));
    assert!(err(&["list", "show"]).contains("list: unknown subcommand \"show\" (set, clear)"));
}
