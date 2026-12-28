//! The command table and the help renderers. Every child command of
//! `view`, `msg`, `terminal`, `list`, `demo` and `sdd` is described once in a `CommandSpec`;
//! the child help, the group help and the top-level `--help` are all built from it.

mod demo;
mod list;
mod msg;
mod pin;
mod sdd;
mod terminal;
mod view;

use std::fmt::Write as _;

/// The command groups (`term` is an alias of `terminal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    View,
    Msg,
    Terminal,
    List,
    Pin,
    Demo,
    Sdd,
}

impl Group {
    /// The word typed on the command line.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Group::View => "view",
            Group::Msg => "msg",
            Group::Terminal => "terminal",
            Group::List => "list",
            Group::Pin => "pin",
            Group::Demo => "demo",
            Group::Sdd => "sdd",
        }
    }

    /// One line for the group help.
    pub(crate) fn summary(self) -> &'static str {
        match self {
            Group::View => "show and navigate files and web pages in this terminal's viewer",
            Group::Msg => "cross-machine terminal messaging",
            Group::Terminal => "open and close terminal tabs of this project",
            Group::List => "set or clear this terminal's sidebar list",
            Group::Pin => "add to the person's pins (prototype)",
            Group::Demo => "rehearse noriba's multi-terminal agent workflow",
            Group::Sdd => "helpers for the SDD skill: tabs, waits and progress",
        }
    }
}

/// One flag of a child command. `--help` / `-h` is implicit and never listed.
pub(crate) struct FlagSpec {
    /// The canonical spelling, e.g. `--role`.
    pub(crate) name: &'static str,
    /// Other spellings, e.g. `["--bg", "-b"]`.
    pub(crate) aliases: &'static [&'static str],
    /// `Some("<ROLE>")` for a value flag, `None` for a switch.
    pub(crate) value: Option<&'static str>,
    /// One or more lines (`\n` separated, wrapped by hand).
    pub(crate) help: &'static str,
}

/// One positional argument of a child command.
pub(crate) struct ArgSpec {
    pub(crate) name: &'static str,
    /// One or more lines (`\n` separated, wrapped by hand).
    pub(crate) help: &'static str,
}

/// Everything the help of one child command says.
pub(crate) struct CommandSpec {
    pub(crate) group: Group,
    pub(crate) name: &'static str,
    /// One line, also used by the group and top-level lists.
    pub(crate) summary: &'static str,
    /// Usage lines; a continuation line carries its own alignment spaces.
    pub(crate) synopsis: &'static [&'static str],
    pub(crate) args: &'static [ArgSpec],
    pub(crate) flags: &'static [FlagSpec],
    /// Lines under NOTES in the child help and under the row in the top-level help.
    pub(crate) notes: &'static [&'static str],
    /// Lines shown only under the row in the top-level help: the child help
    /// already says them in its ARGUMENTS / FLAGS rows.
    pub(crate) usage_notes: &'static [&'static str],
    pub(crate) examples: &'static [&'static str],
    pub(crate) exit: &'static str,
    /// Internal rows: left out of the group help and the top-level help, but
    /// their own help still renders (`noriba-cli demo agent --help`).
    pub(crate) hidden: bool,
}

/// The exit-code line shared by the rows that do not need their own.
pub(super) const EXIT: &str = "0 done, 1 refused or no answer, 2 usage error";

/// Every row of the table, grouped in display order.
fn table() -> impl Iterator<Item = &'static CommandSpec> {
    view::COMMANDS
        .iter()
        .chain(terminal::COMMANDS)
        .chain(msg::COMMANDS)
        .chain(list::COMMANDS)
        .chain(pin::COMMANDS)
        .chain(demo::COMMANDS)
        .chain(sdd::COMMANDS)
}

/// The child commands of one group, in display order.
pub(crate) fn commands(group: Group) -> impl Iterator<Item = &'static CommandSpec> {
    table().filter(move |c| c.group == group)
}

/// One child command, if the group has it.
pub(crate) fn command(group: Group, name: &str) -> Option<&'static CommandSpec> {
    commands(group).find(|c| c.name == name)
}

/// Append `rows` as an indented two-column block; a multi-line help keeps its
/// continuation lines under the first one.
fn push_columns(out: &mut String, rows: &[(String, &str)]) {
    let width = rows
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0);
    for (label, help) in rows {
        let mut lines = help.lines();
        let first = lines.next().unwrap_or("");
        let _ = writeln!(out, "  {label:<width$}  {first}");
        for more in lines {
            let _ = writeln!(out, "  {:<width$}  {more}", "");
        }
    }
}

fn flag_label(f: &FlagSpec) -> String {
    let mut label = f.name.to_string();
    for alias in f.aliases {
        label.push_str(", ");
        label.push_str(alias);
    }
    if let Some(v) = f.value {
        label.push(' ');
        label.push_str(v);
    }
    label
}

/// The help of one child command (`noriba-cli msg send --help`).
pub(crate) fn render_command(spec: &CommandSpec) -> String {
    let mut out = format!(
        "noriba-cli {} {}: {}\n\nUSAGE:\n",
        spec.group.word(),
        spec.name,
        spec.summary
    );
    for line in spec.synopsis {
        let _ = writeln!(out, "  {line}");
    }
    if !spec.args.is_empty() {
        out.push_str("\nARGUMENTS:\n");
        let rows: Vec<(String, &str)> = spec
            .args
            .iter()
            .map(|a| (a.name.to_string(), a.help))
            .collect();
        push_columns(&mut out, &rows);
    }
    out.push_str("\nFLAGS:\n");
    let mut rows: Vec<(String, &str)> =
        spec.flags.iter().map(|f| (flag_label(f), f.help)).collect();
    rows.push(("-h, --help".to_string(), "show this help"));
    push_columns(&mut out, &rows);
    if !spec.notes.is_empty() {
        out.push_str("\nNOTES:\n");
        for note in spec.notes {
            let _ = writeln!(out, "  {note}");
        }
    }
    out.push_str("\nEXAMPLES:\n");
    for example in spec.examples {
        let _ = writeln!(out, "  {example}");
    }
    let _ = write!(out, "\nEXIT: {}\n", spec.exit);
    out
}

/// The help of one group (`noriba-cli msg --help`).
pub(crate) fn render_group(group: Group) -> String {
    let word = group.word();
    let mut out = format!("noriba-cli {word}: {}\n\nCOMMANDS:\n", group.summary());
    let rows: Vec<(String, &str)> = commands(group)
        .filter(|c| !c.hidden)
        .map(|c| (c.name.to_string(), c.summary))
        .collect();
    push_columns(&mut out, &rows);
    let _ = write!(
        out,
        "\nRun `noriba-cli {word} <command> --help` for the flags of one command.\n"
    );
    out
}

/// One section of the top-level help: every row of the group, its summary,
/// usage-only notes and notes under the usage lines.
fn push_section(out: &mut String, title: &str, group: Group, shortcuts: &[&str]) {
    let _ = writeln!(out, "  {title}:");
    for spec in commands(group).filter(|c| !c.hidden) {
        for line in spec.synopsis {
            let _ = writeln!(out, "    {line}");
        }
        let _ = writeln!(out, "        {}", spec.summary);
        for note in spec.usage_notes.iter().chain(spec.notes) {
            let _ = writeln!(out, "        {note}");
        }
    }
    for line in shortcuts {
        let _ = writeln!(out, "    {line}");
    }
    out.push('\n');
}

/// The top-level `--help`.
pub(crate) fn render_usage() -> String {
    let mut out =
        String::from("noriba-cli: CLI interface for noriba terminal and tools\n\nUSAGE:\n");
    push_section(
        &mut out,
        "File viewer",
        Group::View,
        &[
            "noriba-cli open <file> | <URL>    (shortcut for view open)",
            "noriba-cli close                  (shortcut for view close)",
        ],
    );
    push_section(
        &mut out,
        "Terminal management",
        Group::Terminal,
        &[
            "noriba-cli term open ...          (shortcut for terminal open)",
            "noriba-cli term close ...         (shortcut for terminal close)",
            "noriba-cli term peek ...          (shortcut for terminal peek)",
        ],
    );
    push_section(
        &mut out,
        "Cross-machine terminal messaging",
        Group::Msg,
        &[],
    );
    push_section(&mut out, "Sidebar list", Group::List, &[]);
    push_section(&mut out, "Pins (prototype)", Group::Pin, &[]);
    push_section(&mut out, "Rehearsal", Group::Demo, &[]);
    push_section(&mut out, "SDD helpers", Group::Sdd, &[]);
    out.push_str("  A flag takes its value as the next word or as --flag=value; `--` ends the\n");
    out.push_str("  flags so a message may start with `-`.\n\n");
    out.push_str("  General:\n");
    out.push_str("    noriba-cli --help | -h            show this help message\n");
    out.push_str("    noriba-cli --version              show version\n\n");
    out.push_str("Run `noriba-cli <command> <sub> --help` for one command's flags and examples.\n");
    out
}

#[cfg(test)]
mod tests;
