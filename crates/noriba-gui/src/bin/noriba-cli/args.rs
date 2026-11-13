//! Command-line parsing: `parse_args` turns the arguments into a `Cli`
//! without consulting the environment or stdin, so every form is unit tested.

use std::ffi::OsString;
use std::path::PathBuf;

use noriba_messaging::discovery::validate_role;
use noriba_viewer::location::{Location, parse_location, split_quote};
use noriba_viewer::protocol::Slot;

use crate::usage::USAGE;
use crate::web::is_url_arg;

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Cli {
    Help,
    Version,
    Open {
        path: OsString,
        at: Option<Location>,
    },
    Goto(Location),
    Find {
        query: String,
        list: bool,
        nth: Option<u32>,
    },
    FindStep {
        forward: bool,
    },
    Outline,
    ViewStatus {
        slot: Option<Slot>,
    },
    Close {
        slot: Option<Slot>,
    },
    MsgJoin {
        role: String,
        desc: Option<String>,
        auto_enter: bool,
        raw: bool,
        share_screen: bool,
    },
    MsgLeave,
    MsgStatus,
    MsgList {
        role_filter: Option<String>,
    },
    MsgSend {
        target_id: Option<String>,
        target_role: Option<String>,
        /// `None`: read the message from stdin.
        message: Option<String>,
        no_enter: bool,
        all: bool,
        wait_secs: Option<u64>,
    },
    TerminalOpen {
        shell: Option<String>,
        cwd: Option<PathBuf>,
        close_on_exit: bool,
        role: Option<String>,
        desc: Option<String>,
        auto_enter: bool,
        raw: bool,
        share_screen: bool,
        background: bool,
        command: Vec<String>,
    },
    TerminalClose {
        target_id: String,
    },
}

/// The text to print on stderr before exiting with status 2.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UsageError(pub(crate) String);

fn usage_err(text: impl AsRef<str>) -> UsageError {
    UsageError(format!("noriba-cli: {}\n", text.as_ref()))
}

/// The flags and positionals of one `msg` / `view` subcommand.
#[derive(Default)]
struct Tokens {
    values: Vec<(String, String)>,
    switches: Vec<String>,
    positionals: Vec<String>,
}

impl Tokens {
    fn value(&self, flag: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(f, _)| f == flag)
            .map(|(_, v)| v.as_str())
    }

    fn switch(&self, flag: &str) -> bool {
        self.switches.iter().any(|f| f == flag)
    }
}

/// Split `args` into flags and positionals. A value flag takes the next
/// word (never another `--flag`) or `--flag=value`; `--` ends flag parsing;
/// anything else starting with `-` is an unknown flag.
fn tokenize(
    ns: &str,
    sub: &str,
    args: &[String],
    value_flags: &[&str],
    switches: &[&str],
) -> Result<Tokens, UsageError> {
    tokenize_with_aliases(ns, sub, args, value_flags, switches, &[])
}

/// Like [`tokenize`], but each `(alias, canonical)` pair lets the caller spell
/// a flag another way (`--bg`, `-b`). Aliases are resolved where a flag is
/// recognized, so a word consumed as a flag's value is never rewritten.
fn tokenize_with_aliases(
    ns: &str,
    sub: &str,
    args: &[String],
    value_flags: &[&str],
    switches: &[&str],
    aliases: &[(&str, &str)],
) -> Result<Tokens, UsageError> {
    let canonical = |flag: &str| -> String {
        aliases
            .iter()
            .find(|(a, _)| *a == flag)
            .map_or_else(|| flag.to_string(), |(_, c)| (*c).to_string())
    };
    let mut tokens = Tokens::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            tokens.positionals.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(flag) = arg.strip_prefix("--") {
            let (name, inline) = match flag.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (flag, None),
            };
            let full = canonical(&format!("--{name}"));
            if value_flags.contains(&full.as_str()) {
                let value = match inline {
                    Some(v) => v.to_string(),
                    None => {
                        i += 1;
                        match args.get(i) {
                            Some(v) if !v.starts_with("--") => v.clone(),
                            _ => {
                                return Err(usage_err(format!("{ns} {sub}: {full} needs a value")));
                            }
                        }
                    }
                };
                tokens.values.push((full, value));
            } else if switches.contains(&full.as_str()) {
                if inline.is_some() {
                    return Err(usage_err(format!("{ns} {sub}: {full} takes no value")));
                }
                tokens.switches.push(full);
            } else if full == "--json" {
                return Err(usage_err(format!(
                    "{ns} {sub}: --json is not implemented yet"
                )));
            } else {
                return Err(usage_err(format!("{ns} {sub}: unknown flag {full}")));
            }
        } else if let Some((_, c)) = aliases.iter().find(|(a, _)| a == arg)
            && switches.contains(c)
        {
            tokens.switches.push((*c).to_string());
        } else if arg.starts_with('-') && arg.len() > 1 {
            return Err(usage_err(format!(
                "{ns} {sub}: unknown flag {arg} (use -- before text that starts with -)"
            )));
        } else {
            tokens.positionals.push(arg.clone());
        }
        i += 1;
    }
    Ok(tokens)
}

fn no_positionals(ns: &str, sub: &str, tokens: &Tokens) -> Result<(), UsageError> {
    match tokens.positionals.first() {
        None => Ok(()),
        Some(extra) => Err(usage_err(format!(
            "{ns} {sub}: unexpected argument {extra:?}"
        ))),
    }
}

fn parse_msg(sub: &str, rest: &[String]) -> Result<Cli, UsageError> {
    match sub {
        "join" => {
            let t = tokenize(
                "msg",
                sub,
                rest,
                &["--role", "--desc"],
                &["--auto-enter", "--raw", "--no-screen"],
            )?;
            no_positionals("msg", sub, &t)?;
            let Some(role) = t.value("--role") else {
                return Err(usage_err("msg join: missing required flag --role <ROLE>"));
            };
            if let Err(reason) = validate_role(role) {
                return Err(usage_err(format!("msg join: invalid --role: {reason}")));
            }
            Ok(Cli::MsgJoin {
                role: role.to_string(),
                desc: t.value("--desc").map(str::to_string),
                auto_enter: t.switch("--auto-enter"),
                raw: t.switch("--raw"),
                share_screen: !t.switch("--no-screen"),
            })
        }
        "leave" => {
            let t = tokenize("msg", sub, rest, &[], &[])?;
            no_positionals("msg", sub, &t)?;
            Ok(Cli::MsgLeave)
        }
        "status" => {
            let t = tokenize("msg", sub, rest, &[], &[])?;
            no_positionals("msg", sub, &t)?;
            Ok(Cli::MsgStatus)
        }
        "list" => {
            let t = tokenize("msg", sub, rest, &["--role"], &[])?;
            no_positionals("msg", sub, &t)?;
            Ok(Cli::MsgList {
                role_filter: t.value("--role").map(str::to_string),
            })
        }
        "send" => {
            let t = tokenize(
                "msg",
                sub,
                rest,
                &["--role", "--wait"],
                &["--no-enter", "--all"],
            )?;
            let target_role = t.value("--role").map(str::to_string);
            let all = t.switch("--all");
            let wait_secs = match t.value("--wait") {
                None => None,
                Some(w) => Some(w.parse::<u64>().map_err(|_| {
                    usage_err("msg send: --wait must be a whole number of seconds")
                })?),
            };
            let mut positionals = t.positionals.iter();
            // With a role or --all the only positional is the message; otherwise
            // the first one is the target id.
            let target_id = if target_role.is_none() && !all {
                let Some(id) = positionals.next() else {
                    return Err(usage_err(
                        "msg send: specify a target <ID>, --role <ROLE> or --all",
                    ));
                };
                Some(id.clone())
            } else {
                None
            };
            let message = positionals.next().cloned();
            if let Some(extra) = positionals.next() {
                let hint = if target_role.is_some() {
                    " (a target <ID> cannot be combined with --role)"
                } else {
                    ""
                };
                return Err(usage_err(format!(
                    "msg send: unexpected argument {extra:?}{hint}"
                )));
            }
            Ok(Cli::MsgSend {
                target_id,
                target_role,
                message,
                no_enter: t.switch("--no-enter"),
                all,
                wait_secs,
            })
        }
        other => Err(usage_err(format!(
            "msg: unknown subcommand {other:?} (join, leave, status, list, send)"
        ))),
    }
}

/// `--web` / `--file` of `view close` / `view status`: both is an error.
fn parse_slot(sub: &str, rest: &[String]) -> Result<Option<Slot>, UsageError> {
    let t = tokenize("view", sub, rest, &[], &["--web", "--file"])?;
    no_positionals("view", sub, &t)?;
    match (t.switch("--web"), t.switch("--file")) {
        (true, true) => Err(usage_err(format!(
            "view {sub}: --web and --file exclude each other"
        ))),
        (true, false) => Ok(Some(Slot::Web)),
        (false, true) => Ok(Some(Slot::File)),
        (false, false) => Ok(None),
    }
}

/// `view open`: one argument that may be a quote (`path:12`, `path p.3 "text"`),
/// or `<file> p.<n>` as two words. A non-UTF-8 argument is a bare path.
fn parse_view_open(rest: &[OsString]) -> Result<Cli, UsageError> {
    match rest {
        // #169: a web URL is never split as a `path:line` quote.
        [arg] if is_url_arg(arg) => Ok(Cli::Open {
            path: arg.clone(),
            at: None,
        }),
        [arg, _] if is_url_arg(arg) => Err(usage_err(
            "view open: a URL takes no page or line (open it, then use the page)",
        )),
        [arg] => Ok(match arg.to_str().map(split_quote) {
            Some((path, at)) => Cli::Open {
                path: OsString::from(path),
                at,
            },
            None => Cli::Open {
                path: arg.clone(),
                at: None,
            },
        }),
        [path, page] => match page.to_str().and_then(parse_location) {
            Some(at @ Location::Pages { .. }) => Ok(Cli::Open {
                path: path.clone(),
                at: Some(at),
            }),
            _ => Err(usage_err("view open: expected <file> or <file> p.<n>")),
        },
        _ => Err(UsageError(USAGE.into())),
    }
}

fn parse_view(sub: &str, rest: &[OsString]) -> Result<Cli, UsageError> {
    let rest: Option<Vec<String>> = rest
        .iter()
        .map(|w| w.to_str().map(str::to_string))
        .collect();
    let Some(rest) = rest else {
        return Err(usage_err("view: arguments must be valid UTF-8"));
    };
    match sub {
        "close" => Ok(Cli::Close {
            slot: parse_slot(sub, &rest)?,
        }),
        "goto" => {
            let t = tokenize("view", sub, &rest, &[], &[])?;
            let [loc] = t.positionals.as_slice() else {
                return Err(usage_err(
                    "view goto: expected one location (<line>[-<line>] or p.<n>)",
                ));
            };
            match parse_location(loc) {
                Some(at) => Ok(Cli::Goto(at)),
                None => Err(usage_err(format!(
                    "view goto: {loc:?} is not a location (<line>[-<line>] or p.<n>)"
                ))),
            }
        }
        "find" => {
            let t = tokenize(
                "view",
                sub,
                &rest,
                &["--nth"],
                &["--list", "--next", "--prev"],
            )?;
            let (next, prev) = (t.switch("--next"), t.switch("--prev"));
            if next || prev {
                if next && prev {
                    return Err(usage_err("view find: --next and --prev exclude each other"));
                }
                if !t.positionals.is_empty() || t.switch("--list") || t.value("--nth").is_some() {
                    return Err(usage_err(
                        "view find: --next / --prev take no text, --list or --nth",
                    ));
                }
                return Ok(Cli::FindStep { forward: next });
            }
            if t.positionals.is_empty() {
                return Err(usage_err("view find: missing text to search for"));
            }
            let list = t.switch("--list");
            let nth = match t.value("--nth") {
                None => None,
                Some(n) => Some(
                    n.parse::<u32>()
                        .map_err(|_| usage_err("view find: --nth must be a whole number"))?,
                ),
            };
            if list && nth.is_some() {
                return Err(usage_err("view find: --list and --nth exclude each other"));
            }
            Ok(Cli::Find {
                query: t.positionals.join(" "),
                list,
                nth,
            })
        }
        "outline" => {
            let t = tokenize("view", sub, &rest, &[], &[])?;
            no_positionals("view", sub, &t)?;
            Ok(Cli::Outline)
        }
        "status" => Ok(Cli::ViewStatus {
            slot: parse_slot(sub, &rest)?,
        }),
        other => Err(usage_err(format!(
            "view: unknown subcommand {other:?} (open, goto, find, outline, status, close)"
        ))),
    }
}

fn parse_terminal(sub: &str, rest: &[String]) -> Result<Cli, UsageError> {
    match sub {
        "open" => {
            let t = tokenize_with_aliases(
                "terminal",
                sub,
                rest,
                &["--shell", "--cwd", "--role", "--desc"],
                &[
                    "--close-on-exit",
                    "--auto-enter",
                    "--raw",
                    "--no-screen",
                    "--background",
                ],
                &[("--bg", "--background"), ("-b", "--background")],
            )?;
            let background = t.switch("--background");
            let shell = t.value("--shell").map(str::to_string);
            let cwd = t.value("--cwd").map(PathBuf::from);
            let close_on_exit = t.switch("--close-on-exit");
            let role = t.value("--role").map(str::to_string);
            if let Some(r) = role.as_deref()
                && let Err(reason) = validate_role(r)
            {
                return Err(usage_err(format!(
                    "terminal open: invalid --role: {reason}"
                )));
            }
            let desc = t.value("--desc").map(str::to_string);
            let auto_enter = t.switch("--auto-enter") || role.is_some();
            let raw = t.switch("--raw");
            let share_screen = !t.switch("--no-screen");
            let command = t.positionals;
            Ok(Cli::TerminalOpen {
                shell,
                cwd,
                close_on_exit,
                role,
                desc,
                auto_enter,
                raw,
                share_screen,
                background,
                command,
            })
        }
        "close" => {
            let t = tokenize("terminal", sub, rest, &[], &[])?;
            let [target_id] = t.positionals.as_slice() else {
                return Err(usage_err("terminal close: expected <TERMINAL_ID>"));
            };
            Ok(Cli::TerminalClose {
                target_id: target_id.clone(),
            })
        }
        other => Err(usage_err(format!(
            "terminal: unknown subcommand {other:?} (open, close)"
        ))),
    }
}

/// Parse the command line (without the program name).
pub(crate) fn parse_args(args: &[OsString]) -> Result<Cli, UsageError> {
    let words: Vec<Option<&str>> = args.iter().map(|a| a.to_str()).collect();
    match words.as_slice() {
        [] => Err(UsageError(USAGE.into())),
        [Some("--help"), ..] | [Some("-h"), ..] => Ok(Cli::Help),
        [Some("--version"), ..] => Ok(Cli::Version),
        // Viewer shortcuts and namespaced forms (the path stays an OsString).
        // The bare alias never takes a location: its argument is the path.
        [Some("open"), _] => Ok(Cli::Open {
            path: args[1].clone(),
            at: None,
        }),
        [Some("close")] => Ok(Cli::Close { slot: None }),
        [Some("view"), Some("open"), ..] => parse_view_open(&args[2..]),
        [Some("view"), Some(sub), ..] => parse_view(sub, &args[2..]),
        [Some("terminal"), Some(sub), rest @ ..] | [Some("term"), Some(sub), rest @ ..] => {
            let rest: Option<Vec<String>> = rest.iter().map(|w| w.map(str::to_string)).collect();
            let Some(rest) = rest else {
                return Err(usage_err("terminal: arguments must be valid UTF-8"));
            };
            parse_terminal(sub, &rest)
        }
        [Some("msg"), Some(sub), rest @ ..] => {
            let rest: Option<Vec<String>> = rest.iter().map(|w| w.map(str::to_string)).collect();
            let Some(rest) = rest else {
                return Err(usage_err("msg: arguments must be valid UTF-8"));
            };
            parse_msg(sub, &rest)
        }
        _ => Err(UsageError(USAGE.into())),
    }
}

#[cfg(test)]
mod tests;
