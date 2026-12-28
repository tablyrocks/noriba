//! Table row of `noriba-cli pin` (#446 prototype).

use super::{ArgSpec, CommandSpec, EXIT, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[CommandSpec {
    group: Group::Pin,
    name: "add",
    summary: "pin a request the person must not miss",
    synopsis: &["noriba-cli pin add <TEXT>"],
    args: &[ArgSpec {
        name: "<TEXT>",
        help: "what the person must do or decide, readable on its own",
    }],
    flags: &[],
    notes: &[
        "The pin is a copy kept by noriba until the person marks it done, even",
        "after this terminal is closed. It is written to disk: no secrets.",
    ],
    usage_notes: &[],
    examples: &["noriba-cli pin add \"Review docs/plan.md and choose A or B\""],
    exit: EXIT,
    hidden: false,
}];
