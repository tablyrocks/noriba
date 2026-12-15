//! Table rows of `noriba-cli sdd`: helpers for the SDD skill (#382).

use super::{CommandSpec, EXIT, Group};

pub(super) static COMMANDS: &[CommandSpec] = &[CommandSpec {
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
}];
