//! Table rows of `noriba-cli view`.

use super::{ArgSpec, CommandSpec, EXIT, FlagSpec, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        group: Group::View,
        name: "open",
        summary: "show a Markdown, PDF or source file, or a web page",
        synopsis: &[
            "noriba-cli view open <file>[:<line>[-<line>]]",
            "noriba-cli view open <file> p.<n>",
            "noriba-cli view open <URL>",
        ],
        args: &[
            ArgSpec {
                name: "<file>",
                help: "Markdown, PDF or source file; a quote copied from\nthe viewer works as is",
            },
            ArgSpec {
                name: "p.<n>",
                help: "open a PDF at page <n>",
            },
            ArgSpec {
                name: "<URL>",
                help: "a web page (an http:// or https:// address), shown in\nthis terminal's browser",
            },
        ],
        flags: &[],
        notes: &[
            "A <URL> takes no page or line.",
            "`noriba-cli open <file> | <URL>` is a shortcut that takes the path",
            "as is.",
        ],
        usage_notes: &[
            "A quote copied from the viewer works as is; p.<n> shows a PDF",
            "at page <n>.",
        ],
        examples: &[
            "noriba-cli view open docs/plan.md:12-20",
            "noriba-cli view open paper.pdf p.3",
            "noriba-cli view open http://localhost:3000",
        ],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::View,
        name: "goto",
        summary: "move the viewer to a line, a line range or a PDF page",
        synopsis: &["noriba-cli view goto <line>[-<line>] | p.<n>"],
        args: &[
            ArgSpec {
                name: "<line>[-<line>]",
                help: "a line or a line range (Markdown, source)",
            },
            ArgSpec {
                name: "p.<n>",
                help: "a PDF page",
            },
        ],
        flags: &[],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli view goto 40-52", "noriba-cli view goto p.7"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::View,
        name: "find",
        summary: "search the document and jump to the first (or n-th) match",
        synopsis: &[
            "noriba-cli view find <text>... [--list | --nth <n>]",
            "noriba-cli view find --next | --prev",
        ],
        args: &[ArgSpec {
            name: "<text>...",
            help: "the text to search for (words are joined with spaces)",
        }],
        flags: &[
            FlagSpec {
                name: "--list",
                aliases: &[],
                value: None,
                help: "only list the matches, do not jump",
            },
            FlagSpec {
                name: "--nth",
                aliases: &[],
                value: Some("<n>"),
                help: "jump to the n-th match instead of the first",
            },
            FlagSpec {
                name: "--next",
                aliases: &[],
                value: None,
                help: "jump to the next match of the last find",
            },
            FlagSpec {
                name: "--prev",
                aliases: &[],
                value: None,
                help: "jump to the previous match of the last find",
            },
        ],
        notes: &["--next and --prev take no text, --list or --nth."],
        usage_notes: &[],
        examples: &[
            "noriba-cli view find --nth 2 install",
            "noriba-cli view find --next",
        ],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::View,
        name: "outline",
        summary: "list the headings (Markdown) or bookmarks (PDF)",
        synopsis: &["noriba-cli view outline"],
        args: &[],
        flags: &[],
        notes: &[],
        usage_notes: &[],
        examples: &["noriba-cli view outline"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::View,
        name: "status",
        summary: "which file (line / page) or web page is on screen",
        synopsis: &["noriba-cli view status [--web | --file]"],
        args: &[],
        flags: &[
            FlagSpec {
                name: "--web",
                aliases: &[],
                value: None,
                help: "ask about this terminal's web page",
            },
            FlagSpec {
                name: "--file",
                aliases: &[],
                value: None,
                help: "ask about this terminal's file viewer",
            },
        ],
        notes: &[
            "Without a flag, it asks about the one in front.",
            "--web and --file exclude each other.",
        ],
        usage_notes: &[],
        examples: &["noriba-cli view status", "noriba-cli view status --web"],
        exit: EXIT,
        hidden: false,
    },
    CommandSpec {
        group: Group::View,
        name: "close",
        summary: "close this terminal's viewer or web page",
        synopsis: &["noriba-cli view close [--web | --file]"],
        args: &[],
        flags: &[
            FlagSpec {
                name: "--web",
                aliases: &[],
                value: None,
                help: "close this terminal's web page",
            },
            FlagSpec {
                name: "--file",
                aliases: &[],
                value: None,
                help: "close this terminal's file viewer",
            },
        ],
        notes: &[
            "Without a flag, it closes the one in front.",
            "--web and --file exclude each other.",
        ],
        usage_notes: &[],
        examples: &["noriba-cli view close", "noriba-cli view close --web"],
        exit: EXIT,
        hidden: false,
    },
];
