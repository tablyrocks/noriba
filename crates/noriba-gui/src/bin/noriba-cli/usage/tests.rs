//! Tests for the command table and its three renderers.

use super::{Group, command, commands, flag_label, render_command, render_group, render_usage};

const GROUPS: [Group; 7] = [
    Group::View,
    Group::Msg,
    Group::Terminal,
    Group::List,
    Group::Pin,
    Group::Demo,
    Group::Sdd,
];

fn all_commands() -> Vec<&'static super::CommandSpec> {
    GROUPS.into_iter().flat_map(commands).collect()
}

#[test]
fn every_command_help_names_its_args_flags_and_examples() {
    for spec in all_commands() {
        let text = render_command(spec);
        let header = format!("noriba-cli {} {}", spec.group.word(), spec.name);
        assert!(text.contains(&header), "{header}: header\n{text}");
        for a in spec.args {
            assert!(text.contains(a.name), "{header}: arg {}", a.name);
            for line in a.help.lines() {
                assert!(text.contains(line), "{header}: arg help {line:?}");
            }
        }
        for f in spec.flags {
            assert!(text.contains(f.name), "{header}: flag {}", f.name);
            for alias in f.aliases {
                assert!(text.contains(alias), "{header}: alias {alias}");
            }
            // The flag's own row (not just its mention in the synopsis).
            let row = format!("  {}", flag_label(f));
            assert!(text.contains(&row), "{header}: flag row {row:?}");
            for line in f.help.lines() {
                assert!(text.contains(line), "{header}: flag help {line:?}");
            }
        }
        for n in spec.notes {
            assert!(text.contains(n), "{header}: note {n:?}");
        }
        for e in spec.examples {
            assert!(text.contains(e), "{header}: example {e}");
        }
        for s in spec.synopsis {
            assert!(text.contains(s), "{header}: synopsis {s}");
        }
        assert!(text.contains("EXIT:"), "{header}: EXIT");
        assert!(text.contains("-h, --help"), "{header}: -h, --help");
        assert!(!spec.examples.is_empty(), "{header}: needs an example");
    }
}

#[test]
fn help_lines_fit_in_80_columns() {
    let mut texts: Vec<String> = all_commands().into_iter().map(render_command).collect();
    texts.extend(GROUPS.into_iter().map(render_group));
    texts.push(render_usage());
    for text in texts {
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "too wide: {line:?}");
        }
    }
}

#[test]
fn group_help_lists_every_child_with_its_summary() {
    for g in GROUPS {
        let text = render_group(g);
        assert!(
            text.starts_with(&format!("noriba-cli {}: ", g.word())),
            "{text}"
        );
        assert!(text.contains("COMMANDS:"), "{text}");
        for spec in commands(g).filter(|c| !c.hidden) {
            assert!(text.contains(spec.name), "{} missing\n{text}", spec.name);
            assert!(text.contains(spec.summary), "{} summary\n{text}", spec.name);
        }
        assert!(
            text.contains(&format!("noriba-cli {} <command> --help", g.word())),
            "{text}"
        );
    }
}

#[test]
fn top_level_usage_keeps_every_synopsis_and_points_at_per_command_help() {
    let text = render_usage();
    for spec in all_commands().into_iter().filter(|c| !c.hidden) {
        for s in spec.synopsis {
            assert!(text.contains(s), "synopsis missing: {s}");
        }
    }
    for s in [
        "noriba-cli open <file>",
        "noriba-cli close",
        "noriba-cli term open ...",
        "noriba-cli term close ...",
        "noriba-cli term peek ...",
        "--help | -h",
        "--version",
        "`--` ends the",
        "noriba-cli <command> <sub> --help",
        "plain shell that runs",
        "screen private",
        "read from stdin",
        "quote copied from the viewer",
        "joins the messaging bus synchronously",
        "[noriba msg from <role>@<host> <id>]",
    ] {
        assert!(text.contains(s), "{s}\n{text}");
    }
}

#[test]
fn command_lookup_finds_every_row_and_nothing_else() {
    for spec in all_commands() {
        let found = command(spec.group, spec.name).expect("row is found");
        assert!(std::ptr::eq(found, spec));
    }
    assert!(command(Group::View, "nope").is_none());
    assert!(command(Group::Msg, "open").is_none());
    assert_eq!(commands(Group::View).count(), 6);
    assert_eq!(commands(Group::Msg).count(), 5);
    assert_eq!(commands(Group::Terminal).count(), 3);
    assert_eq!(commands(Group::List).count(), 2);
    assert_eq!(commands(Group::Pin).count(), 1);
    assert_eq!(commands(Group::Demo).count(), 3);
    assert_eq!(commands(Group::Sdd).count(), 7);
}

#[test]
fn no_flag_is_listed_twice_in_a_command() {
    for spec in all_commands() {
        let mut seen: Vec<&str> = Vec::new();
        for f in spec.flags {
            for n in std::iter::once(&f.name).chain(f.aliases) {
                assert!(
                    !seen.contains(n),
                    "{} {}: {n} listed twice",
                    spec.group.word(),
                    spec.name
                );
                assert_ne!(*n, "--help", "--help is implicit");
                assert_ne!(*n, "-h", "-h is implicit");
                seen.push(n);
            }
        }
    }
}

#[test]
fn child_help_layout_follows_the_spec() {
    for spec in all_commands() {
        let text = render_command(spec);
        let header = format!("{} {}", spec.group.word(), spec.name);
        let at = |s: &str| text.find(s);
        let mut order = vec![at("USAGE:")];
        order.push(at("FLAGS:"));
        order.push(at("EXAMPLES:"));
        order.push(at("EXIT:"));
        let mut last = 0;
        for i in order {
            let i = i.unwrap_or_else(|| panic!("{header}: section missing\n{text}"));
            assert!(i >= last, "{header}: sections out of order\n{text}");
            last = i;
        }
        assert_eq!(
            at("ARGUMENTS:").is_some(),
            !spec.args.is_empty(),
            "{header}"
        );
        assert_eq!(at("NOTES:").is_some(), !spec.notes.is_empty(), "{header}");
        if let (Some(a), Some(u), Some(f)) = (at("ARGUMENTS:"), at("USAGE:"), at("FLAGS:")) {
            assert!(
                u < a && a < f,
                "{header}: ARGUMENTS between USAGE and FLAGS"
            );
        }
        if let (Some(n), Some(f), Some(e)) = (at("NOTES:"), at("FLAGS:"), at("EXAMPLES:")) {
            assert!(f < n && n < e, "{header}: NOTES between FLAGS and EXAMPLES");
        }
        // `-h, --help` is the last row of the FLAGS block.
        let flags = &text[at("FLAGS:").unwrap()..];
        let block: Vec<&str> = flags
            .lines()
            .skip(1)
            .take_while(|l| !l.is_empty())
            .collect();
        let last_row = block.iter().rev().find(|l| !l.starts_with("   ")).unwrap();
        assert!(
            last_row.trim_start().starts_with("-h, --help"),
            "{header}: {block:?}"
        );
    }
}

#[test]
fn web_page_forms_of_view_are_in_the_table() {
    let open = render_command(command(Group::View, "open").unwrap());
    assert!(open.contains("noriba-cli view open <URL>"), "{open}");
    assert!(open.contains("  <URL>"), "{open}");
    assert!(open.contains("noriba-cli view open http://"), "{open}");
    assert!(open.contains("A <URL> takes no page or line."), "{open}");
    for name in ["status", "close"] {
        let text = render_command(command(Group::View, name).unwrap());
        let synopsis = format!("noriba-cli view {name} [--web | --file]");
        assert!(text.contains(&synopsis), "{text}");
        assert!(text.contains("  --web"), "{text}");
        assert!(text.contains("  --file"), "{text}");
        assert!(text.contains("Without a flag, it"), "{text}");
        assert!(
            text.contains("--web and --file exclude each other."),
            "{text}"
        );
    }
    let usage = render_usage();
    assert!(usage.contains("noriba-cli open <file> | <URL>"), "{usage}");
}

#[test]
fn usage_notes_appear_only_in_the_top_level_help() {
    let usage = render_usage();
    let mut moved = 0;
    for spec in all_commands() {
        let child = render_command(spec);
        for line in spec.usage_notes {
            assert!(usage.contains(line), "top level lost {line:?}\n{usage}");
            assert!(
                !child.contains(line),
                "child help repeats {line:?}\n{child}"
            );
            moved += 1;
        }
    }
    assert!(moved > 0, "no usage-only notes in the table");
    // The restating lines left the child help of the rows #221 trimmed.
    let join = render_command(command(Group::Msg, "join").unwrap());
    assert!(!join.contains("--raw pastes the text as is"), "{join}");
    let send = render_command(command(Group::Msg, "send").unwrap());
    assert!(
        !send.contains("Without <MSG> the text is read from stdin"),
        "{send}"
    );
    assert!(
        send.contains("Put `--` before a message that starts with `-`."),
        "{send}"
    );
    let open = render_command(command(Group::View, "open").unwrap());
    assert!(
        !open.contains("A quote copied from the viewer works as is;"),
        "{open}"
    );
    let term = render_command(command(Group::Terminal, "open").unwrap());
    assert!(
        !term.contains("joins the messaging bus synchronously"),
        "{term}"
    );
    assert!(!term.contains("NOTES:"), "{term}");
    // ...and each moved fact is still said by a row of the child help.
    for (text, facts) in [
        (
            &join,
            &[
                "as is, without the sender line",
                "(for a plain shell that runs delivered commands)",
                "screen private",
            ][..],
        ),
        (
            &send,
            &[
                "read from stdin when omitted",
                "(one trailing newline is dropped)",
                "waits the whole window",
                "1-3 s",
            ][..],
        ),
        (
            &open,
            &["a quote copied from", "open a PDF at page <n>"][..],
        ),
        (
            &term,
            &[
                "after `--`; passed as is",
                "join messaging with this role before the command",
                "returns (implies --auto-enter)",
            ][..],
        ),
    ] {
        for fact in facts {
            assert!(
                text.contains(fact),
                "{fact:?} missing
{text}"
            );
        }
    }
}

#[test]
fn send_help_tells_about_the_stdin_wait_and_the_dash() {
    let send = render_command(command(Group::Msg, "send").unwrap());
    for fact in [
        "Without <MSG>, stdin must deliver its first data or end within 5 s.",
        "Pass `-` as <MSG> to wait for stdin however long it takes.",
        "slow-command | noriba-cli msg send --role mac -",
    ] {
        assert!(send.contains(fact), "{fact}\n{send}");
    }
    // The same notes reach the top-level help.
    let all = render_usage();
    assert!(all.contains("Pass `-` as <MSG>"), "{all}");
}

#[test]
fn send_help_lists_exit_code_three_for_an_uncertain_delivery() {
    let send = render_command(command(Group::Msg, "send").unwrap());
    assert!(
        send.contains("EXIT: 0 delivered, 1 not delivered, 2 usage error, 3 delivery uncertain"),
        "{send}"
    );
}

#[test]
fn list_set_help_explains_the_row_format_and_the_stdin_wait() {
    let set = render_command(command(Group::List, "set").unwrap());
    for needle in [
        "<label><TAB><target>",
        "--title <TEXT>",
        "--display-only",
        "no insert button",
        "within 5 s",
        "200 rows",
        "its own label",
        "the row opens nothing)",
        "gh issue list",
    ] {
        assert!(set.contains(needle), "{needle}\n{set}");
    }
    let usage = render_usage();
    assert!(usage.contains("  Sidebar list:\n"), "{usage}");
    assert!(
        usage.contains("noriba-cli list set [--title <TEXT>] [--display-only] [-]"),
        "{usage}"
    );
}

#[test]
fn top_level_help_lists_demo_sdd_with_its_summary_and_hides_the_internal_rows() {
    let usage = render_usage();
    let sdd = command(Group::Demo, "sdd").expect("demo sdd row");
    assert!(!sdd.hidden);
    assert!(usage.contains("noriba-cli demo sdd"), "{usage}");
    assert!(usage.contains(sdd.summary), "{usage}");
    for hidden in ["demo agent", "demo controller", "--run-dir"] {
        assert!(!usage.contains(hidden), "{hidden} leaked\n{usage}");
    }
}

#[test]
fn demo_group_help_lists_sdd_only() {
    let text = render_group(Group::Demo);
    assert!(text.contains("rehearse noriba's multi-terminal agent workflow"));
    assert!(text.contains("  sdd  "), "{text}");
    // The group summary says "agent", so look at the command rows.
    for row in ["  agent", "  controller"] {
        assert!(!text.contains(row), "{row:?} leaked\n{text}");
    }
    assert!(!text.contains("--run-dir"), "{text}");
}

#[test]
fn a_hidden_row_still_renders_its_own_help() {
    let agent = render_command(command(Group::Demo, "agent").expect("demo agent row"));
    for needle in [
        "noriba-cli demo agent: internal: a scripted agent of the rehearsal",
        "--kind worker|reviewer",
        "--run-dir <DIR>",
        "--controller <TID>",
        "--check",
    ] {
        assert!(agent.contains(needle), "{needle}\n{agent}");
    }
    let controller =
        render_command(command(Group::Demo, "controller").expect("demo controller row"));
    for needle in [
        "internal: the rehearsal scenario in its own tab",
        "--run-dir <DIR>",
        "--origin <TID>",
        "--check",
    ] {
        assert!(controller.contains(needle), "{needle}\n{controller}");
    }
}

#[test]
fn demo_sdd_help_states_flags_exit_codes_and_the_passcode_note() {
    let sdd = render_command(command(Group::Demo, "sdd").unwrap());
    for needle in [
        "--check",
        "--json",
        "--timeout <SECS>",
        "default 120, 10 to 600",
        "0 rehearsal passed",
        "130 interrupted",
        "messaging passcode",
        "never joined or changed",
        "two reviewers",
        "noriba-cli demo sdd --check --json",
    ] {
        assert!(sdd.contains(needle), "{needle}\n{sdd}");
    }
}

#[test]
fn hiding_is_a_demo_only_exception() {
    for g in GROUPS.into_iter().filter(|g| *g != Group::Demo) {
        for spec in commands(g) {
            assert!(!spec.hidden, "{} {} is hidden", g.word(), spec.name);
        }
    }
    let hidden: Vec<&str> = commands(Group::Demo)
        .filter(|c| c.hidden)
        .map(|c| c.name)
        .collect();
    assert_eq!(hidden, ["controller", "agent"]);
}

/// #383: peek's scope and refusal rules live in its own help, not only the top level.
#[test]
fn peek_child_help_states_its_scope_and_the_no_screen_refusal() {
    let text = render_command(command(Group::Terminal, "peek").unwrap());
    assert!(text.contains("--no-screen is refused"), "{text}");
    assert!(text.contains("project on this PC"), "{text}");
}
