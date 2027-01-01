//! Table rows of `noriba-cli terminal` (`term` is an alias).

use super::{ArgSpec, CommandSpec, FlagSpec, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        group: Group::Terminal,
        name: "open",
        summary: "open a new terminal tab and print its ID",
        synopsis: &[
            "noriba-cli terminal open [--shell <SHELL>] [--cwd <PATH>] [--close-on-exit]",
            "                         [--role <ROLE>] [--desc <TEXT>] [--auto-enter]",
            "                         [--raw] [--no-screen] [--background|-b|--bg]",
            "                         [-- <command>...]",
        ],
        args: &[ArgSpec {
            name: "<command>...",
            help: "run this in the tab (after `--`; passed as is)",
        }],
        flags: &[
            FlagSpec {
                name: "--shell",
                aliases: &[],
                value: Some("<SHELL>"),
                help: "pwsh, powershell, wsl, wsl:<distro> or login\n(default: the caller's own shell)",
            },
            FlagSpec {
                name: "--cwd",
                aliases: &[],
                value: Some("<PATH>"),
                help: "working directory (default: the caller's)",
            },
            FlagSpec {
                name: "--close-on-exit",
                aliases: &[],
                value: None,
                help: "close the tab when the command exits with 0",
            },
            FlagSpec {
                name: "--role",
                aliases: &[],
                value: Some("<ROLE>"),
                help: "join messaging with this role before the command\nreturns (implies --auto-enter)",
            },
            FlagSpec {
                name: "--desc",
                aliases: &[],
                value: Some("<TEXT>"),
                help: "a description, shown in `msg status`",
            },
            FlagSpec {
                name: "--auto-enter",
                aliases: &[],
                value: None,
                help: "submit a delivered message with Enter right away",
            },
            FlagSpec {
                name: "--raw",
                aliases: &[],
                value: None,
                help: "paste messages as is, without the sender line",
            },
            FlagSpec {
                name: "--no-screen",
                aliases: &[],
                value: None,
                help: "with --role, keep the tab's screen private and its\nsidebar list on this PC (state only)",
            },
            FlagSpec {
                name: "--background",
                aliases: &["--bg", "-b"],
                value: None,
                help: "open the tab without taking focus",
            },
        ],
        notes: &[],
        usage_notes: &[
            "With --role the tab joins the messaging bus synchronously upon",
            "creation.",
            "`--` ends the flags; everything after it is the command.",
        ],
        examples: &[
            "noriba-cli terminal open --background --role worker",
            "noriba-cli terminal open --close-on-exit -- cargo test",
        ],
        exit: "0 opened (ID on stdout), 1 refused or no answer, 2 usage error",
        hidden: false,
    },
    CommandSpec {
        group: Group::Terminal,
        name: "close",
        summary: "close a terminal tab by ID or prefix",
        synopsis: &["noriba-cli terminal close <ID>"],
        args: &[ArgSpec {
            name: "<ID>",
            help: "terminal ID or a unique prefix (8+ chars)",
        }],
        flags: &[],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli terminal close 4c5ce1f8"],
        exit: "0 closed, 1 refused or no answer, 2 usage error",
        hidden: false,
    },
    CommandSpec {
        group: Group::Terminal,
        name: "peek",
        summary: "print the screen of a terminal of this project",
        synopsis: &["noriba-cli terminal peek <ID> [--lines <N>]"],
        args: &[ArgSpec {
            name: "<ID>",
            help: "terminal ID or a unique prefix (8+ chars)",
        }],
        flags: &[FlagSpec {
            name: "--lines",
            aliases: &[],
            value: Some("<N>"),
            help: "print the last N rows (default and maximum: the screen height)",
        }],
        notes: &[
            "Prints the live screen as plain text, one row per line, after",
            "dropping the blank rows at the bottom. Only terminals of this",
            "project on this PC; a terminal joined with --no-screen is refused.",
        ],
        usage_notes: &[],
        examples: &["noriba-cli terminal peek 4c5ce1f8 --lines 20"],
        exit: "0 printed, 1 refused or no answer, 2 usage error",
        hidden: false,
    },
];
