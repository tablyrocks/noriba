//! Command-line parsing: `parse_args` turns the arguments into a `Cli`
//! without consulting the environment or stdin, so every form is unit tested.

use std::ffi::OsString;
use std::path::PathBuf;

use noriba_messaging::discovery::validate_role;
use noriba_viewer::location::{Location, parse_location, split_quote};
use noriba_viewer::protocol::Slot;

use crate::usage::{
    CommandSpec, Group, command, commands, render_command, render_group, render_usage,
};
use crate::web::is_url_arg;

mod demo;
mod sdd;
use demo::parse_demo;
use sdd::parse_sdd;

/// Which help text was asked for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HelpTopic {
    All,
    Group(Group),
    Command(Group, &'static str),
}

/// Where the text of `msg send` comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MessageSource {
    /// Given as an argument: stdin is never read.
    Text(String),
    /// No <MSG>: stdin, waiting a bounded time for the first data or EOF.
    StdinBounded,
    /// <MSG> is `-`: stdin until EOF, however long it takes.
    StdinToEof,
}

/// Which scripted agent `demo agent` plays (#370).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentKind {
    Worker,
    Reviewer,
}

/// The state `sdd progress` gives a row of the progress list (#382).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SddState {
    Todo,
    /// Working, with the stage shown after the label.
    Work(String),
    Done,
    Stopped,
}

/// Where `sdd open` / `sdd send` read their message from (#382).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SddMessage {
    File(PathBuf),
    /// `-`: standard input.
    Stdin,
}

/// What `sdd close` closes (#382).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SddCloseTarget {
    /// One terminal ID, normalised.
    Tid(String),
    /// Every tab in the registry.
    All,
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Cli {
    Help(HelpTopic),
    Version,
    /// `demo sdd` (#370): the rehearsal started from the user's terminal.
    DemoSdd {
        check: bool,
        json: bool,
        timeout_secs: u64,
    },
    /// `demo controller` (#370, internal): the scenario in its own tab.
    DemoController {
        run_dir: PathBuf,
        origin: String,
        origin_pid: u32,
        check: bool,
    },
    /// `demo agent` (#370, internal): a scripted worker or reviewer.
    DemoAgent {
        kind: AgentKind,
        run_dir: PathBuf,
        controller: String,
        check: bool,
    },
    /// `sdd hosts` (#382): the hosts this terminal can see, grouped.
    SddHosts,
    /// `sdd plan` (#382): the task labels on stdin become the progress list.
    SddPlan {
        dir: PathBuf,
    },
    /// `sdd progress` (#382): set the state of row `n` (1-based) and redraw.
    SddProgress {
        dir: PathBuf,
        n: usize,
        state: SddState,
        url: Option<String>,
        reason: Option<String>,
    },
    /// `sdd open` (#382): a background tab for one agent, registered, with its first message.
    SddOpen {
        dir: PathBuf,
        role: String,
        desc: Option<String>,
        item: Option<usize>,
        stage: Option<String>,
        handoff: Option<PathBuf>,
        fresh: bool,
        message: SddMessage,
        launch: Vec<String>,
    },
    /// `sdd send` (#382): one more message to a registered tab.
    SddSend {
        dir: PathBuf,
        tid: String,
        handoff: Option<PathBuf>,
        message: SddMessage,
    },
    /// `sdd close` (#382): close one registered tab, or all of them.
    SddClose {
        dir: PathBuf,
        target: SddCloseTarget,
    },
    /// `sdd wait` (#382): the watchdog over one handoff file and one tab.
    SddWait {
        dir: PathBuf,
        file: PathBuf,
        status: String,
        tid: String,
        idle: Option<u32>,
        max_minutes: Option<u32>,
    },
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
        message: MessageSource,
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
    /// #383: `terminal peek`.
    TerminalPeek {
        target_id: String,
        lines: Option<u16>,
    },
    /// #298: `list set`; `to_eof` when `-` asks for stdin with no bound.
    /// #318: `display_only` for `--display-only` (a list that only shows).
    ListSet {
        title: Option<String>,
        to_eof: bool,
        display_only: bool,
    },
    ListClear,
    /// #446 prototype: `pin add`.
    PinAdd {
        text: String,
    },
}

/// The text to print on stderr before exiting with status 2.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UsageError(pub(crate) String);

fn usage_err(text: impl AsRef<str>) -> UsageError {
    UsageError(format!("noriba-cli: {}\n", text.as_ref()))
}

/// The flags and positionals of one `view` / `msg` / `terminal` subcommand.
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

/// Why parsing stopped before a `Cli` was built: a usage error, or `--help`
/// seen in a child command's flags.
enum Stop {
    Usage(UsageError),
    Help(HelpTopic),
}

impl From<UsageError> for Stop {
    fn from(e: UsageError) -> Self {
        Stop::Usage(e)
    }
}

fn stop_err(text: impl AsRef<str>) -> Stop {
    Stop::Usage(usage_err(text))
}

fn spec(group: Group, sub: &str) -> &'static CommandSpec {
    command(group, sub).expect("every parsed subcommand is in the table")
}

/// The child names of `group` as listed by "unknown subcommand" errors.
fn names(group: Group) -> String {
    commands(group)
        .filter(|c| !c.hidden)
        .map(|c| c.name)
        .collect::<Vec<_>>()
        .join(", ")
}

fn unknown_sub(group: Group, other: &str) -> Stop {
    Stop::Usage(usage_err(format!(
        "{}: unknown subcommand {other:?} ({})",
        group.word(),
        names(group)
    )))
}

/// Split `args` into flags and positionals using the flags of `spec`. A value
/// flag takes the next word (never another `--flag`) or `--flag=value`; `--`
/// ends flag parsing; anything else starting with `-` is an unknown flag.
/// `--help` / `-h` before `--` is an implicit switch of every child: words
/// are read left to right, so an unknown flag seen first is still an error.
/// Aliases from `spec.flags` are resolved only where a flag is recognized, so
/// a word consumed as a flag's value is never rewritten (`--desc -b` and
/// `--desc -h` keep the word).
fn tokenize(spec: &'static CommandSpec, args: &[String]) -> Result<Tokens, Stop> {
    let ns = spec.group.word();
    let sub = spec.name;
    let help = || Stop::Help(HelpTopic::Command(spec.group, spec.name));
    let find = |word: &str| {
        spec.flags
            .iter()
            .find(|f| f.name == word || f.aliases.contains(&word))
    };
    let mut tokens = Tokens::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            tokens.positionals.extend(args[i + 1..].iter().cloned());
            break;
        }
        if arg == "-h" {
            return Err(help());
        }
        if let Some(flag) = arg.strip_prefix("--") {
            let (name, inline) = match flag.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (flag, None),
            };
            let word = format!("--{name}");
            if word == "--help" {
                if inline.is_some() {
                    return Err(stop_err(format!("{ns} {sub}: --help takes no value")));
                }
                return Err(help());
            }
            let Some(f) = find(&word) else {
                if word == "--json" {
                    return Err(stop_err(format!(
                        "{ns} {sub}: --json is not implemented yet"
                    )));
                }
                return Err(stop_err(format!("{ns} {sub}: unknown flag {word}")));
            };
            let full = f.name;
            if f.value.is_some() {
                let value = match inline {
                    Some(v) => v.to_string(),
                    None => {
                        i += 1;
                        match args.get(i) {
                            Some(v) if v == "--help" => return Err(help()),
                            Some(v) if !v.starts_with("--") => v.clone(),
                            _ => {
                                return Err(stop_err(format!("{ns} {sub}: {full} needs a value")));
                            }
                        }
                    }
                };
                tokens.values.push((full.to_string(), value));
            } else {
                if inline.is_some() {
                    return Err(stop_err(format!("{ns} {sub}: {full} takes no value")));
                }
                tokens.switches.push(full.to_string());
            }
        } else if let Some(f) = find(arg).filter(|f| f.value.is_none()) {
            tokens.switches.push(f.name.to_string());
        } else if arg.starts_with('-') && arg.len() > 1 {
            return Err(stop_err(format!(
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

fn parse_msg(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    match sub {
        "join" => {
            let t = tokenize(spec(Group::Msg, sub), rest)?;
            no_positionals("msg", sub, &t)?;
            let Some(role) = t.value("--role") else {
                return Err(stop_err("msg join: missing required flag --role <ROLE>"));
            };
            if let Err(reason) = validate_role(role) {
                return Err(stop_err(format!("msg join: invalid --role: {reason}")));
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
            let t = tokenize(spec(Group::Msg, sub), rest)?;
            no_positionals("msg", sub, &t)?;
            Ok(Cli::MsgLeave)
        }
        "status" => {
            let t = tokenize(spec(Group::Msg, sub), rest)?;
            no_positionals("msg", sub, &t)?;
            Ok(Cli::MsgStatus)
        }
        "list" => {
            let t = tokenize(spec(Group::Msg, sub), rest)?;
            no_positionals("msg", sub, &t)?;
            Ok(Cli::MsgList {
                role_filter: t.value("--role").map(str::to_string),
            })
        }
        "send" => {
            let t = tokenize(spec(Group::Msg, sub), rest)?;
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
                    return Err(stop_err(
                        "msg send: specify a target <ID>, --role <ROLE> or --all",
                    ));
                };
                Some(id.clone())
            } else {
                None
            };
            let message = match positionals.next() {
                None => MessageSource::StdinBounded,
                Some(m) if m == "-" => MessageSource::StdinToEof,
                Some(m) => MessageSource::Text(m.clone()),
            };
            if let Some(extra) = positionals.next() {
                let hint = if target_role.is_some() {
                    " (a target <ID> cannot be combined with --role)"
                } else {
                    ""
                };
                return Err(stop_err(format!(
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
        other => Err(unknown_sub(Group::Msg, other)),
    }
}

/// `--web` / `--file` of `view close` / `view status`: both is an error.
fn parse_slot(sub: &str, rest: &[String]) -> Result<Option<Slot>, Stop> {
    let t = tokenize(spec(Group::View, sub), rest)?;
    no_positionals("view", sub, &t)?;
    match (t.switch("--web"), t.switch("--file")) {
        (true, true) => Err(stop_err(format!(
            "view {sub}: --web and --file exclude each other"
        ))),
        (true, false) => Ok(Some(Slot::Web)),
        (false, true) => Ok(Some(Slot::File)),
        (false, false) => Ok(None),
    }
}

/// `view open`: one argument that may be a quote (`path:12`, `path p.3 "text"`),
/// or `<file> p.<n>` as two words. A non-UTF-8 argument is a bare path.
fn parse_view_open(rest: &[OsString]) -> Result<Cli, Stop> {
    match rest {
        [arg] if arg == "--help" || arg == "-h" => {
            Err(Stop::Help(HelpTopic::Command(Group::View, "open")))
        }
        // #169: a web URL is never split as a `path:line` quote.
        [arg] if is_url_arg(arg) => Ok(Cli::Open {
            path: arg.clone(),
            at: None,
        }),
        [arg, _] if is_url_arg(arg) => {
            Err(stop_err("view open: a URL takes no page or line number"))
        }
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
            _ => Err(stop_err("view open: expected <file> or <file> p.<n>")),
        },
        _ => Err(Stop::Usage(UsageError(render_command(spec(
            Group::View,
            "open",
        ))))),
    }
}

fn parse_view(sub: &str, rest: &[OsString]) -> Result<Cli, Stop> {
    let rest: Option<Vec<String>> = rest
        .iter()
        .map(|w| w.to_str().map(str::to_string))
        .collect();
    let Some(rest) = rest else {
        return Err(stop_err("view: arguments must be valid UTF-8"));
    };
    match sub {
        "close" => Ok(Cli::Close {
            slot: parse_slot(sub, &rest)?,
        }),
        "goto" => {
            let t = tokenize(spec(Group::View, sub), &rest)?;
            let [loc] = t.positionals.as_slice() else {
                return Err(stop_err(
                    "view goto: expected one location (<line>[-<line>] or p.<n>)",
                ));
            };
            match parse_location(loc) {
                Some(at) => Ok(Cli::Goto(at)),
                None => Err(stop_err(format!(
                    "view goto: {loc:?} is not a location (<line>[-<line>] or p.<n>)"
                ))),
            }
        }
        "find" => {
            let t = tokenize(spec(Group::View, sub), &rest)?;
            let (next, prev) = (t.switch("--next"), t.switch("--prev"));
            if next || prev {
                if next && prev {
                    return Err(stop_err("view find: --next and --prev exclude each other"));
                }
                if !t.positionals.is_empty() || t.switch("--list") || t.value("--nth").is_some() {
                    return Err(stop_err(
                        "view find: --next / --prev take no text, --list or --nth",
                    ));
                }
                return Ok(Cli::FindStep { forward: next });
            }
            if t.positionals.is_empty() {
                return Err(stop_err("view find: missing text to search for"));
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
                return Err(stop_err("view find: --list and --nth exclude each other"));
            }
            Ok(Cli::Find {
                query: t.positionals.join(" "),
                list,
                nth,
            })
        }
        "outline" => {
            let t = tokenize(spec(Group::View, sub), &rest)?;
            no_positionals("view", sub, &t)?;
            Ok(Cli::Outline)
        }
        "status" => Ok(Cli::ViewStatus {
            slot: parse_slot(sub, &rest)?,
        }),
        other => Err(unknown_sub(Group::View, other)),
    }
}

fn parse_terminal(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    match sub {
        "open" => {
            let t = tokenize(spec(Group::Terminal, sub), rest)?;
            let background = t.switch("--background");
            let shell = t.value("--shell").map(str::to_string);
            let cwd = t.value("--cwd").map(PathBuf::from);
            let close_on_exit = t.switch("--close-on-exit");
            let role = t.value("--role").map(str::to_string);
            if let Some(r) = role.as_deref()
                && let Err(reason) = validate_role(r)
            {
                return Err(stop_err(format!("terminal open: invalid --role: {reason}")));
            }
            let desc = t.value("--desc").map(str::to_string);
            let auto_enter = t.switch("--auto-enter") || role.is_some();
            let raw = t.switch("--raw");
            let no_screen = t.switch("--no-screen");
            if no_screen && role.is_none() {
                return Err(stop_err("terminal open: --no-screen needs --role"));
            }
            let share_screen = !no_screen;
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
            let t = tokenize(spec(Group::Terminal, sub), rest)?;
            let [target_id] = t.positionals.as_slice() else {
                return Err(stop_err("terminal close: expected <ID>"));
            };
            Ok(Cli::TerminalClose {
                target_id: target_id.clone(),
            })
        }
        "peek" => {
            let t = tokenize(spec(Group::Terminal, sub), rest)?;
            let [target_id] = t.positionals.as_slice() else {
                return Err(stop_err("terminal peek: expected <ID>"));
            };
            let lines = match t.value("--lines") {
                None => None,
                Some(v) => match v.parse::<u64>() {
                    Ok(n) if n > 0 => Some(n.min(u64::from(u16::MAX)) as u16),
                    // All digits but too big for u64 (and not all zeros): clamp too.
                    Err(_)
                        if v.bytes().all(|b| b.is_ascii_digit())
                            && v.bytes().any(|b| b != b'0') =>
                    {
                        Some(u16::MAX)
                    }
                    _ => return Err(stop_err("terminal peek: --lines needs a positive number")),
                },
            };
            Ok(Cli::TerminalPeek {
                target_id: target_id.clone(),
                lines,
            })
        }
        other => Err(unknown_sub(Group::Terminal, other)),
    }
}

fn parse_list(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    match sub {
        "set" => {
            let t = tokenize(spec(Group::List, sub), rest)?;
            let to_eof = match t.positionals.as_slice() {
                [] => false,
                [dash] if dash == "-" => true,
                [dash, extra, ..] if dash == "-" => {
                    return Err(stop_err(format!("list set: unexpected argument {extra:?}")));
                }
                [extra, ..] => {
                    return Err(stop_err(format!("list set: unexpected argument {extra:?}")));
                }
            };
            Ok(Cli::ListSet {
                title: t.value("--title").map(|s| s.trim().to_string()),
                to_eof,
                display_only: t.switch("--display-only"),
            })
        }
        "clear" => {
            let t = tokenize(spec(Group::List, sub), rest)?;
            no_positionals("list", sub, &t)?;
            Ok(Cli::ListClear)
        }
        other => Err(unknown_sub(Group::List, other)),
    }
}

fn parse_pin(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    match sub {
        "add" => {
            let t = tokenize(spec(Group::Pin, sub), rest)?;
            match t.positionals.as_slice() {
                [text] if !text.trim().is_empty() => Ok(Cli::PinAdd { text: text.clone() }),
                _ => Err(stop_err("pin add: expected one non-empty <TEXT>")),
            }
        }
        other => Err(unknown_sub(Group::Pin, other)),
    }
}

/// Parse the command line (without the program name).
pub(crate) fn parse_args(args: &[OsString]) -> Result<Cli, UsageError> {
    match parse_words(args) {
        Ok(cli) => Ok(cli),
        Err(Stop::Usage(e)) => Err(e),
        Err(Stop::Help(topic)) => Ok(Cli::Help(topic)),
    }
}

fn utf8_words(rest: &[Option<&str>], group: Group) -> Result<Vec<String>, Stop> {
    rest.iter()
        .map(|w| w.map(str::to_string))
        .collect::<Option<Vec<String>>>()
        .ok_or_else(|| stop_err(format!("{}: arguments must be valid UTF-8", group.word())))
}

fn parse_words(args: &[OsString]) -> Result<Cli, Stop> {
    let words: Vec<Option<&str>> = args.iter().map(|a| a.to_str()).collect();
    let group_help = |g| Err(Stop::Help(HelpTopic::Group(g)));
    let bare_group = |g| Err(Stop::Usage(UsageError(render_group(g))));
    match words.as_slice() {
        [] => Err(Stop::Usage(UsageError(render_usage()))),
        [Some("--help"), ..] | [Some("-h"), ..] => Err(Stop::Help(HelpTopic::All)),
        [Some("--version"), ..] => Ok(Cli::Version),
        // Viewer shortcuts and namespaced forms (the path stays an OsString).
        // The bare alias never takes a location: its argument is the path.
        [Some("open"), _] => Ok(Cli::Open {
            path: args[1].clone(),
            at: None,
        }),
        // The `close` shortcut takes the same flags as `view close`.
        [Some("close"), ..] => parse_view("close", &args[1..]),
        [Some("view"), Some("--help" | "-h"), ..] => group_help(Group::View),
        [Some("msg"), Some("--help" | "-h"), ..] => group_help(Group::Msg),
        [Some("terminal" | "term"), Some("--help" | "-h"), ..] => group_help(Group::Terminal),
        [Some("list"), Some("--help" | "-h"), ..] => group_help(Group::List),
        [Some("pin"), Some("--help" | "-h"), ..] => group_help(Group::Pin),
        [Some("demo"), Some("--help" | "-h"), ..] => group_help(Group::Demo),
        [Some("sdd"), Some("--help" | "-h"), ..] => group_help(Group::Sdd),
        [Some("view"), Some("open"), ..] => parse_view_open(&args[2..]),
        [Some("view"), Some(sub), ..] => parse_view(sub, &args[2..]),
        [Some("terminal"), Some(sub), rest @ ..] | [Some("term"), Some(sub), rest @ ..] => {
            parse_terminal(sub, &utf8_words(rest, Group::Terminal)?)
        }
        [Some("msg"), Some(sub), rest @ ..] => parse_msg(sub, &utf8_words(rest, Group::Msg)?),
        [Some("list"), Some(sub), rest @ ..] => parse_list(sub, &utf8_words(rest, Group::List)?),
        [Some("pin"), Some(sub), rest @ ..] => parse_pin(sub, &utf8_words(rest, Group::Pin)?),
        [Some("demo"), Some(sub), rest @ ..] => parse_demo(sub, &utf8_words(rest, Group::Demo)?),
        [Some("sdd"), Some(sub), rest @ ..] => parse_sdd(sub, &utf8_words(rest, Group::Sdd)?),
        // A bare group names its children on stderr (exit 2).
        [Some("view")] => bare_group(Group::View),
        [Some("msg")] => bare_group(Group::Msg),
        [Some("terminal")] | [Some("term")] => bare_group(Group::Terminal),
        [Some("list")] => bare_group(Group::List),
        [Some("pin")] => bare_group(Group::Pin),
        [Some("demo")] => bare_group(Group::Demo),
        [Some("sdd")] => bare_group(Group::Sdd),
        _ => Err(Stop::Usage(UsageError(render_usage()))),
    }
}

#[cfg(test)]
mod demo_tests;
#[cfg(test)]
mod help_tests;
#[cfg(test)]
mod sdd_tests;
#[cfg(test)]
mod tests;
