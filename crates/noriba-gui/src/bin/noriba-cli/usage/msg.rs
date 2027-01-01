//! Table rows of `noriba-cli msg`.

use super::{ArgSpec, CommandSpec, EXIT, FlagSpec, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        group: Group::Msg,
        name: "join",
        summary: "join the messaging bus (required to receive)",
        synopsis: &[
            "noriba-cli msg join --role <ROLE> [--desc <TEXT>] [--auto-enter]",
            "                    [--raw] [--no-screen]",
        ],
        args: &[],
        flags: &[
            FlagSpec {
                name: "--role",
                aliases: &[],
                value: Some("<ROLE>"),
                help: "the role other terminals address (required)",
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
                help: "paste the message text as is, without the sender line\n(for a plain shell that runs delivered commands)",
            },
            FlagSpec {
                name: "--no-screen",
                aliases: &[],
                value: None,
                help: "keep this terminal's screen private and its sidebar\nlist on this PC (state only)",
            },
        ],
        notes: &[
            "A delivered message is pasted after a line naming its sender:",
            "  [noriba msg from <role>@<host> <id>]",
            "Only a joined terminal receives messages, so join before",
            "expecting a reply.",
        ],
        usage_notes: &[
            "--raw pastes the text as is (for a plain shell that runs",
            "delivered commands); --no-screen keeps this terminal's",
            "screen private and its sidebar list on this PC (state only).",
        ],
        examples: &["noriba-cli msg join --role mac --auto-enter"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::Msg,
        name: "leave",
        summary: "leave the messaging bus",
        synopsis: &["noriba-cli msg leave"],
        args: &[],
        flags: &[],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli msg leave"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::Msg,
        name: "status",
        summary: "show this terminal's messaging state",
        synopsis: &["noriba-cli msg status"],
        args: &[],
        flags: &[],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli msg status"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::Msg,
        name: "list",
        summary: "list the joined terminals of the project",
        synopsis: &["noriba-cli msg list [--role <ROLE>]"],
        args: &[],
        flags: &[FlagSpec {
            name: "--role",
            aliases: &[],
            value: Some("<ROLE>"),
            help: "only the terminals of that role",
        }],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli msg list", "noriba-cli msg list --role mac"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::Msg,
        name: "send",
        summary: "send a message to other noriba terminals",
        synopsis: &[
            "noriba-cli msg send (<ID> | --role <ROLE> | --all) [<MSG>]",
            "                    [--wait <SECS>] [--no-enter]",
        ],
        args: &[
            ArgSpec {
                name: "<ID>",
                help: "terminal ID or a unique prefix (8+ chars)",
            },
            ArgSpec {
                name: "<MSG>",
                help: "the message; read from stdin when omitted\n(one trailing newline is dropped)",
            },
        ],
        flags: &[
            FlagSpec {
                name: "--role",
                aliases: &[],
                value: Some("<ROLE>"),
                help: "the first joined terminal of that role",
            },
            FlagSpec {
                name: "--all",
                aliases: &[],
                value: None,
                help: "every joined terminal (waits the whole window)",
            },
            FlagSpec {
                name: "--wait",
                aliases: &[],
                value: Some("<SECS>"),
                help: "discovery wait, 1-3 s (default 2)",
            },
            FlagSpec {
                name: "--no-enter",
                aliases: &[],
                value: None,
                help: "paste without pressing Enter",
            },
        ],
        notes: &[
            "Put `--` before a message that starts with `-`.",
            "Without <MSG>, stdin must deliver its first data or end within 5 s.",
            "Pass `-` as <MSG> to wait for stdin however long it takes.",
        ],
        usage_notes: &[
            "Without <MSG> the text is read from stdin (one trailing newline",
            "is dropped). --all waits the whole discovery window (1-3 s)",
            "before delivering.",
        ],
        examples: &[
            "noriba-cli msg send --role mac \"run the tests\"",
            "noriba-cli msg send 4c5ce1f8 < prompt.md",
            "slow-command | noriba-cli msg send --role mac -",
        ],
        exit: "0 delivered, 1 not delivered, 2 usage error, 3 delivery uncertain",
        hidden: false,
    },
];
