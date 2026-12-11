//! Table rows of `noriba-cli demo`: the visible `sdd` rehearsal and the two
//! internal rows its own tabs run (hidden from every listing).

use super::{CommandSpec, FlagSpec, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        group: Group::Demo,
        name: "sdd",
        summary: "rehearse the SDD terminal flow with scripted agents",
        synopsis: &["noriba-cli demo sdd [--check] [--json] [--timeout <SECS>]"],
        args: &[],
        flags: &[
            FlagSpec {
                name: "--check",
                aliases: &[],
                value: None,
                help: "no pauses, no viewer or sidebar, just the result",
            },
            FlagSpec {
                name: "--json",
                aliases: &[],
                value: None,
                help: "print the result JSON on stdout",
            },
            FlagSpec {
                name: "--timeout",
                aliases: &[],
                value: Some("<SECS>"),
                help: "limit up to the result (default 120, 10 to 600)",
            },
        ],
        notes: &[
            "It opens a worker and two reviewers in turn, swaps messages, closes.",
            "The project needs a messaging passcode. The calling terminal is",
            "never joined or changed.",
        ],
        usage_notes: &[],
        examples: &["noriba-cli demo sdd", "noriba-cli demo sdd --check --json"],
        exit: "0 rehearsal passed, 1 a step failed, it timed out or the command failed,\n      2 usage error or messaging unavailable, 130 interrupted",
        hidden: false,
    },
    CommandSpec {
        group: Group::Demo,
        name: "controller",
        summary: "internal: the rehearsal scenario in its own tab",
        synopsis: &[
            "noriba-cli demo controller --run-dir <DIR> --origin <TID>",
            "                           --origin-pid <PID> [--check]",
        ],
        args: &[],
        flags: &[
            FlagSpec {
                name: "--run-dir",
                aliases: &[],
                value: Some("<DIR>"),
                help: "the run's temporary directory",
            },
            FlagSpec {
                name: "--origin",
                aliases: &[],
                value: Some("<TID>"),
                help: "the terminal that started the rehearsal",
            },
            FlagSpec {
                name: "--origin-pid",
                aliases: &[],
                value: Some("<PID>"),
                help: "the process of the command that started it",
            },
            FlagSpec {
                name: "--check",
                aliases: &[],
                value: None,
                help: "no pauses, no viewer or sidebar",
            },
        ],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli demo controller --run-dir <DIR> --origin <TID> --origin-pid <PID>"],
        exit: "0 whenever it finished on its own (the outcome is in result.json and on\n      screen: noriba closes only a tab that exits 0), 2 usage error (bad run\n      directory or terminal ID; the entry never makes one)",
        hidden: true,
    },
    CommandSpec {
        group: Group::Demo,
        name: "agent",
        summary: "internal: a scripted agent of the rehearsal",
        synopsis: &[
            "noriba-cli demo agent --kind worker|reviewer --run-dir <DIR>",
            "                      --controller <TID> [--check]",
        ],
        args: &[],
        flags: &[
            FlagSpec {
                name: "--kind",
                aliases: &[],
                value: Some("worker|reviewer"),
                help: "which scripted agent to play",
            },
            FlagSpec {
                name: "--run-dir",
                aliases: &[],
                value: Some("<DIR>"),
                help: "the run's temporary directory",
            },
            FlagSpec {
                name: "--controller",
                aliases: &[],
                value: Some("<TID>"),
                help: "the terminal to report to",
            },
            FlagSpec {
                name: "--check",
                aliases: &[],
                value: None,
                help: "no pauses",
            },
        ],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli demo agent --kind worker --run-dir <DIR> --controller <TID>"],
        exit: "0 whenever it finished on its own (noriba closes only a tab that exits 0),\n      2 usage error (the entry never makes one)",
        hidden: true,
    },
];
