//! Tests for the command table and its three renderers.

use super::{Group, command, commands, render_command, render_group, render_usage};

const GROUPS: [Group; 3] = [Group::View, Group::Msg, Group::Terminal];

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
        }
        for f in spec.flags {
            assert!(text.contains(f.name), "{header}: flag {}", f.name);
            for alias in f.aliases {
                assert!(text.contains(alias), "{header}: alias {alias}");
            }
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
        for spec in commands(g) {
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
    for spec in all_commands() {
        for s in spec.synopsis {
            assert!(text.contains(s), "synopsis missing: {s}");
        }
    }
    for s in [
        "noriba-cli open <file>",
        "noriba-cli close",
        "noriba-cli term open ...",
        "noriba-cli term close ...",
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
    assert_eq!(commands(Group::Terminal).count(), 2);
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
