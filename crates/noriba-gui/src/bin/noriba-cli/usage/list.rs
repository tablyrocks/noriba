//! Table rows of `noriba-cli list` (#298).

use super::{ArgSpec, CommandSpec, EXIT, FlagSpec, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        group: Group::List,
        name: "set",
        summary: "set this terminal's sidebar list from stdin",
        synopsis: &["noriba-cli list set [--title <TEXT>] [--display-only] [-]"],
        args: &[ArgSpec {
            name: "-",
            help: "wait for stdin to end, however long it takes\n(without it: give up when nothing arrives within 5 s)",
        }],
        flags: &[
            FlagSpec {
                name: "--title",
                aliases: &[],
                value: Some("<TEXT>"),
                help: "the heading of the list (default: LIST)",
            },
            FlagSpec {
                name: "--display-only",
                aliases: &[],
                value: None,
                help: "show only: no insert button, no target found in a line\nwithout a tab, the scroll kept when replaced by another\ndisplay-only list (e.g. progress)",
            },
        ],
        notes: &[
            "One row per line on stdin: <label><TAB><target>. A line without",
            "a tab is its own label; its target is the whole line when that is",
            "a URL or an existing file, else the first URL or existing file in",
            "it, else none (the row opens nothing). A target is an http(s) URL,",
            "or <file> or <file>:<line>. Blank lines are skipped; no rows",
            "clears the list. Clicking a row opens its target in this",
            "terminal's viewer; the row's button types its text into this",
            "terminal (no Enter). The whole list is replaced. At most 200 rows.",
        ],
        usage_notes: &[],
        examples: &[
            "ls docs/*.md | noriba-cli list set --title Docs",
            "gh issue list --json number,title,url --jq \\",
            "  '.[] | \"#\\(.number) \\(.title)\\t\\(.url)\"' \\",
            "  | noriba-cli list set --title Issues -",
            "printf '✅ Task 1\\n🔄 Task 2\\n' \\",
            "  | noriba-cli list set --display-only --title Progress",
        ],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::List,
        name: "clear",
        summary: "remove this terminal's sidebar list",
        synopsis: &["noriba-cli list clear"],
        args: &[],
        flags: &[],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli list clear"],
        exit: EXIT,
        hidden: false,
    },
];
