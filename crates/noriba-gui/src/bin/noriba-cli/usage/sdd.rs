//! Table rows of `noriba-cli sdd`: helpers for the SDD skill (#382).

use super::{ArgSpec, CommandSpec, EXIT, FlagSpec, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        group: Group::Sdd,
        name: "hosts",
        summary: "list the hosts whose terminals this one can see",
        synopsis: &["noriba-cli sdd hosts"],
        args: &[],
        flags: &[],
        notes: &[
            "It runs `msg list` and groups the other rows by host and port, one",
            "block per host, with each terminal's ID and role. The rows at this",
            "terminal's own host and port (its own noriba) are left out. It sends",
            "nothing to any host.",
            "Beware: stale rows look like live ones; check a host before using it.",
        ],
        usage_notes: &[],
        examples: &["noriba-cli sdd hosts"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::Sdd,
        name: "plan",
        summary: "start the SDD progress list from task labels on stdin",
        synopsis: &["noriba-cli sdd plan --dir <DIR>"],
        args: &[],
        flags: &[FlagSpec {
            name: "--dir",
            aliases: &[],
            value: Some("<DIR>"),
            help: "the SDD scratch folder that keeps the list",
        }],
        notes: &[
            "One task label per line on stdin, blank lines skipped, tabs",
            "removed; a label is used as written (`Task 1: <name>`). Two fixed",
            "rows follow: `Final whole-branch review` and `Finish`. The rows",
            "are kept in <DIR>/progress-list.tsv and shown in this terminal's",
            "sidebar as a display-only list titled `SDD <folder name>`.",
            "A bad label (over 200 characters, a control character) stops",
            "everything before anything is stored (exit 2). When `list set`",
            "fails, a note goes to stderr and the exit status stays 0.",
        ],
        usage_notes: &[],
        examples: &[
            "printf 'Task 1: parser\\nTask 2: tests\\n' \\",
            "  | noriba-cli sdd plan --dir .superpowers/sdd/x",
        ],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::Sdd,
        name: "progress",
        summary: "set the state of one row of the SDD progress list",
        synopsis: &[
            "noriba-cli sdd progress --dir <DIR> <N> <state> [--url <URL>]",
            "                        [--reason <TEXT>]",
        ],
        args: &[
            ArgSpec {
                name: "<N>",
                help: "the row, counted from 1 over all rows (the two fixed\nrows included)",
            },
            ArgSpec {
                name: "<state>",
                help: "todo | work:<stage> | done | stopped",
            },
        ],
        flags: &[
            FlagSpec {
                name: "--dir",
                aliases: &[],
                value: Some("<DIR>"),
                help: "the folder `sdd plan` was given",
            },
            FlagSpec {
                name: "--url",
                aliases: &[],
                value: Some("<URL>"),
                help: "only with done: what a click on the row opens",
            },
            FlagSpec {
                name: "--reason",
                aliases: &[],
                value: Some("<TEXT>"),
                help: "only with stopped: a few words shown after the label",
            },
        ],
        notes: &[
            "Rows show ✅ done, 🔄 <label> — <stage>, ⬜ todo and",
            "⛔ <label> — stopped: <reason>. The read-modify-write runs under",
            "a lock in <DIR>, then the whole list is sent again. A bad URL or",
            "a label over 200 characters is refused before anything is",
            "stored (exit 2). A `list set` failure is a note on stderr, exit 0.",
        ],
        usage_notes: &[],
        examples: &[
            "noriba-cli sdd progress --dir D 1 work:worker",
            "noriba-cli sdd progress --dir D 1 done --url https://github.com/o/r/pull/1#c1",
        ],
        exit: EXIT,
        hidden: false,
    },
];
