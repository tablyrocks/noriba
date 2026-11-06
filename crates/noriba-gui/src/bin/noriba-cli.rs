//! `noriba-cli`: console front end for file viewer and cross-machine messaging.
//! A console-subsystem program so PowerShell and cmd wait for it and see
//! its output and exit code (the GUI `noriba.exe` is GUI-subsystem).
//!
//! The command line is parsed by `parse_args` into a `Cli` before anything
//! else is consulted (no environment, no stdin), so every form is unit
//! tested; `main` only maps the result onto an `IpcRequest`.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use noriba_viewer::location::{Location, parse_location, split_quote};
use noriba_viewer::protocol::{IpcRequest, MSG_STARTING, decode_response, encode_request};

const USAGE: &str = r#"noriba-cli: CLI interface for noriba terminal and tools

USAGE:
  File viewer:
    noriba-cli view open <file>[:<line>[-<line>]]
                                      show a Markdown, PDF or source <file> in this terminal's
                                      viewer (a quote copied from the viewer works as is)
    noriba-cli view open <file> p.<n> show a PDF at page <n>
    noriba-cli view goto <line>[-<line>] | p.<n>
                                      move the viewer to a line, a line range or a PDF page
    noriba-cli view find <text>... [--list | --nth <n>]
                                      search the document and jump to the first (or n-th) match
    noriba-cli view find --next | --prev
                                      jump to the next / previous match of the last find
    noriba-cli view outline           list the headings (Markdown) or bookmarks (PDF)
    noriba-cli view status            which file and which line / page is on screen
    noriba-cli view close             close this terminal's viewer
    noriba-cli open <file>            (shortcut for view open)
    noriba-cli close                  (shortcut for view close)

  Terminal management:
    noriba-cli terminal open [--shell <SHELL>] [--cwd <PATH>] [--close-on-exit]
                             [--role <ROLE>] [--desc <TEXT>] [--auto-enter]
                             [--raw] [--no-screen] [-- <command>...]
                                      open a new terminal tab in this project and print
                                      its ID; if --role is given, joins messaging
                                      bus synchronously upon creation
    noriba-cli terminal close <ID>    close a terminal tab by ID or prefix
    noriba-cli term open ...          (shortcut for terminal open)
    noriba-cli term close ...         (shortcut for terminal close)

  Cross-machine terminal messaging:
    noriba-cli msg join --role <ROLE> [--desc <TEXT>] [--auto-enter] [--raw] [--no-screen]
                                      join terminal messaging bus; a delivered
                                      message is pasted after a line naming its
                                      sender ("[noriba msg from <role>@<host> <id>]"),
                                      --raw pastes the message text as is (for a
                                      plain shell that runs delivered commands);
                                      only a joined terminal receives messages, so
                                      join before expecting a reply;
                                      --no-screen   keep this terminal's screen private (state only)
    noriba-cli msg leave              leave terminal messaging bus
    noriba-cli msg status             display current terminal bus status
    noriba-cli msg list [--role <ROLE>]
                                      discover reachable terminals on LAN
    noriba-cli msg send (<ID> | --role <ROLE> | --all) [<MSG>] [--wait <SECS>] [--no-enter]
                                      send <MSG> to the target terminal(s); without
                                      <MSG> the message is read from stdin (one
                                      trailing newline is dropped); --all waits the
                                      whole discovery window (1-3 s) before delivering

  A flag takes its value as the next word or as --flag=value; `--` ends the
  flags so a message may start with `-`.

  General:
    noriba-cli --help | -h            show this help message
    noriba-cli --version              show version
"#;

/// How long past the host's own reply deadline the CLI keeps waiting.
const TIMEOUT_SLACK_SECS: u64 = 5;

fn emit(w: &mut impl Write, text: &str) {
    let _ = w.write_all(text.as_bytes());
    let _ = w.flush();
}

fn out(text: &str) {
    emit(&mut std::io::stdout(), text);
}

fn err(text: &str) {
    emit(&mut std::io::stderr(), text);
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Cli {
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
    ViewStatus,
    Close,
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
        command: Vec<String>,
    },
    TerminalClose {
        target_id: String,
    },
}

/// The text to print on stderr before exiting with status 2.
#[derive(Debug, PartialEq, Eq)]
struct UsageError(String);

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
            let full = format!("--{name}");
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

/// `view open`: one argument that may be a quote (`path:12`, `path p.3 "text"`),
/// or `<file> p.<n>` as two words. A non-UTF-8 argument is a bare path.
fn parse_view_open(rest: &[OsString]) -> Result<Cli, UsageError> {
    match rest {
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
        "close" => {
            let t = tokenize("view", sub, &rest, &[], &[])?;
            no_positionals("view", sub, &t)?;
            Ok(Cli::Close)
        }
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
        "status" => {
            let t = tokenize("view", sub, &rest, &[], &[])?;
            no_positionals("view", sub, &t)?;
            Ok(Cli::ViewStatus)
        }
        other => Err(usage_err(format!(
            "view: unknown subcommand {other:?} (open, goto, find, outline, status, close)"
        ))),
    }
}

fn parse_terminal(sub: &str, rest: &[String]) -> Result<Cli, UsageError> {
    match sub {
        "open" => {
            let t = tokenize(
                "terminal",
                sub,
                rest,
                &["--shell", "--cwd", "--role", "--desc"],
                &["--close-on-exit", "--auto-enter", "--raw", "--no-screen"],
            )?;
            let shell = t.value("--shell").map(str::to_string);
            let cwd = t.value("--cwd").map(PathBuf::from);
            let close_on_exit = t.switch("--close-on-exit");
            let role = t.value("--role").map(str::to_string);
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
fn parse_args(args: &[OsString]) -> Result<Cli, UsageError> {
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
        [Some("close")] => Ok(Cli::Close),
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

/// A message piped through stdin: `echo` and most shells add one newline the
/// user did not type, so exactly one trailing newline is dropped.
fn message_from_stdin(raw: String) -> String {
    let trimmed = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(&raw);
    trimmed.to_string()
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let cli = match parse_args(&args) {
        Ok(cli) => cli,
        Err(UsageError(text)) => {
            err(&text);
            return ExitCode::from(2);
        }
    };
    match cli {
        Cli::Help => {
            out(USAGE);
            return ExitCode::SUCCESS;
        }
        Cli::Version => {
            out(&format!("noriba-cli {}\n", env!("CARGO_PKG_VERSION")));
            return ExitCode::SUCCESS;
        }
        _ => {}
    }

    let (Ok(terminal), Ok(endpoint)) = (
        std::env::var("NORIBA_TERMINAL_ID"),
        std::env::var("NORIBA_IPC"),
    ) else {
        err(
            "noriba-cli: run this inside a noriba terminal (NORIBA_TERMINAL_ID / NORIBA_IPC are not set)\n",
        );
        return ExitCode::from(2);
    };

    // The viewer subcommand as typed, for naming it when an older noriba
    // rejects the op; and whether a location was asked for on `open`.
    let view_sub = match &cli {
        Cli::Open { .. } => Some("open"),
        Cli::Close => Some("close"),
        Cli::Goto(_) => Some("goto"),
        Cli::Find { .. } | Cli::FindStep { .. } => Some("find"),
        Cli::Outline => Some("outline"),
        Cli::ViewStatus => Some("status"),
        _ => None,
    };
    let terminal_sub = match &cli {
        Cli::TerminalOpen { .. } => Some("open"),
        Cli::TerminalClose { .. } => Some("close"),
        _ => None,
    };
    let is_terminal_open = matches!(cli, Cli::TerminalOpen { .. });
    let asked_location = matches!(cli, Cli::Open { at: Some(_), .. });

    let request = match cli {
        Cli::Help | Cli::Version => unreachable!("answered above"),
        Cli::Open { path, at } => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let distro = std::env::var("WSL_DISTRO_NAME").ok();
            IpcRequest::Open {
                terminal,
                path: resolve_path(&path, &cwd, distro.as_deref()),
                at,
            }
        }
        Cli::Goto(at) => IpcRequest::Goto { terminal, at },
        Cli::Find { query, list, nth } => IpcRequest::Find {
            terminal,
            query,
            list,
            nth,
        },
        Cli::FindStep { forward } => IpcRequest::FindStep { terminal, forward },
        Cli::Outline => IpcRequest::Outline { terminal },
        Cli::ViewStatus => IpcRequest::ViewStatus { terminal },
        Cli::Close => IpcRequest::Close { terminal },
        Cli::MsgJoin {
            role,
            desc,
            auto_enter,
            raw,
            share_screen,
        } => IpcRequest::MsgJoin {
            terminal,
            role,
            desc,
            auto_enter,
            raw,
            share_screen,
        },
        Cli::MsgLeave => IpcRequest::MsgLeave { terminal },
        Cli::MsgStatus => IpcRequest::MsgStatus { terminal },
        Cli::MsgList { role_filter } => IpcRequest::MsgList {
            terminal,
            role_filter,
        },
        Cli::MsgSend {
            target_id,
            target_role,
            message,
            no_enter,
            all,
            wait_secs,
        } => {
            // A message given as an argument is used as is, whatever stdin
            // is: agents and scripts never have a TTY on stdin.
            let message = match message {
                Some(m) => m,
                None if atty_stdin() => {
                    err(
                        "noriba-cli msg send: missing message text (give it as an argument or pipe it on stdin)\n",
                    );
                    return ExitCode::from(2);
                }
                None => {
                    let mut raw = String::new();
                    let _ = std::io::stdin().read_to_string(&mut raw);
                    message_from_stdin(raw)
                }
            };
            if message.is_empty() {
                err("noriba-cli msg send: the message is empty\n");
                return ExitCode::from(2);
            }
            IpcRequest::MsgSend {
                terminal,
                target_id,
                target_role,
                message,
                no_enter,
                all,
                wait_secs,
            }
        }
        Cli::TerminalOpen {
            shell,
            cwd,
            close_on_exit,
            role,
            desc,
            auto_enter,
            raw,
            share_screen,
            command,
        } => IpcRequest::TerminalOpen {
            terminal,
            shell,
            cwd,
            command,
            close_on_exit,
            role,
            desc,
            auto_enter,
            raw,
            share_screen,
        },
        Cli::TerminalClose { target_id } => IpcRequest::TerminalClose {
            terminal,
            target_id,
        },
    };

    let line = match encode_request(&request) {
        Ok(line) => line,
        Err(e) => {
            err(&format!("noriba-cli: {e}\n"));
            return ExitCode::from(1);
        }
    };

    let timeout = Duration::from_secs(request.reply_secs() + TIMEOUT_SLACK_SECS);
    match round_trip_retrying(&endpoint, &line, timeout) {
        Ok(answer) => match decode_response(answer.trim_end()) {
            Ok(r) if r.ok => {
                match r.data {
                    Some(data) => out(&format!("{}\n", data)),
                    None if is_terminal_open => out("\n"),
                    // An older noriba drops the unknown `at` field and opens
                    // the file without answering where it landed.
                    None if asked_location => {
                        err("noriba-cli: this noriba ignored the location (update noriba)\n");
                    }
                    None => {}
                }
                ExitCode::SUCCESS
            }
            Ok(r) => {
                let error = r.error.unwrap_or_else(|| "refused".into());
                match (view_sub, terminal_sub) {
                    // An older noriba does not know the op at all.
                    (Some(sub), _) if error.starts_with("bad request: unknown variant") => {
                        err(&format!(
                            "noriba-cli: this noriba does not support `view {sub}` (update noriba)\n"
                        ))
                    }
                    (_, Some(sub)) if error.starts_with("bad request: unknown variant") => {
                        err(&format!(
                            "noriba-cli: this noriba does not support `terminal {sub}` (update noriba)\n"
                        ))
                    }
                    _ => err(&format!("noriba-cli: {error}\n")),
                }
                ExitCode::from(1)
            }
            Err(e) => {
                err(&format!(
                    "noriba-cli: corrupted response from noriba: {e}\n"
                ));
                ExitCode::from(1)
            }
        },
        Err(e) => {
            err(&format!(
                "noriba-cli: cannot communicate with noriba: {e}\n"
            ));
            ExitCode::from(1)
        }
    }
}

/// How long a request answered "messaging is starting, retry" is resent
/// (the host of its project is still being built, #74).
const STARTING_RETRY_BUDGET: Duration = Duration::from_secs(5);

/// `round_trip`, resending every 100 ms while noriba answers that the
/// project's messaging host is still starting, up to `STARTING_RETRY_BUDGET`;
/// the last answer is returned as usual after that.
fn round_trip_retrying(endpoint: &str, line: &str, timeout: Duration) -> std::io::Result<String> {
    let deadline = std::time::Instant::now() + STARTING_RETRY_BUDGET;
    loop {
        let answer = round_trip(endpoint, line, timeout)?;
        let starting = decode_response(answer.trim_end())
            .is_ok_and(|r| !r.ok && r.error.as_deref() == Some(MSG_STARTING));
        if !starting || std::time::Instant::now() >= deadline {
            return Ok(answer);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn atty_stdin() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal()
}

/// The file argument as noriba must see it. From WSL (`distro` set) the
/// argument is the path the WSL shell typed while `cwd` is the Windows form
/// of that shell's cwd, so an absolute WSL path is translated on its own and
/// a relative one is joined with the Windows cwd — never both
/// (`noriba_viewer::resolve::absolutize`, VIEW-004).
fn resolve_path(arg: &OsString, cwd: &Path, distro: Option<&str>) -> PathBuf {
    match arg.to_str() {
        Some(s) => noriba_viewer::resolve::absolutize(s, cwd, distro),
        None => cwd.join(arg),
    }
}

/// `ERROR_PIPE_BUSY`: every instance of the pipe is connected to another
/// client.
#[cfg(windows)]
const ERROR_PIPE_BUSY: i32 = 231;

/// Whether a failed pipe open is worth another try: only a busy pipe, and
/// only while the budget lasts. Without the deadline a wedged noriba (or a
/// crowd of agents) would spin the caller forever instead of failing with
/// "cannot communicate with noriba".
#[cfg(windows)]
fn retry_busy_pipe(err: &std::io::Error, deadline: std::time::Instant) -> bool {
    err.raw_os_error() == Some(ERROR_PIPE_BUSY) && std::time::Instant::now() < deadline
}

#[cfg(windows)]
fn round_trip(endpoint: &str, line: &str, timeout: Duration) -> std::io::Result<String> {
    use std::fs::OpenOptions;
    // Several clients at once can find every pipe instance taken until the
    // server has created the next one: retry a busy pipe within the budget.
    let deadline = std::time::Instant::now() + timeout;
    let mut pipe = loop {
        match OpenOptions::new().read(true).write(true).open(endpoint) {
            Ok(f) => break f,
            Err(e) if retry_busy_pipe(&e, deadline) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    };
    pipe.write_all(line.as_bytes())?;
    read_line_with_timeout(pipe, timeout)
}

#[cfg(unix)]
fn round_trip(endpoint: &str, line: &str, timeout: Duration) -> std::io::Result<String> {
    let mut s = std::os::unix::net::UnixStream::connect(endpoint)?;
    s.set_read_timeout(Some(timeout + Duration::from_secs(1)))?;
    s.write_all(line.as_bytes())?;
    read_line_with_timeout(s, timeout)
}

fn read_line_with_timeout<R: std::io::Read + Send + 'static>(
    r: R,
    timeout: Duration,
) -> std::io::Result<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let res = BufReader::new(r).read_line(&mut out).map(|_| out);
        let _ = tx.send(res);
    });
    rx.recv_timeout(timeout + Duration::from_secs(1))
        .unwrap_or_else(|_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "noriba is not responding",
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::{Cli, USAGE, UsageError, emit, message_from_stdin, parse_args};
    use noriba_viewer::location::Location;
    use std::ffi::OsString;
    use std::path::Path;

    /// v0.5.8: from WSL, `noriba-cli.exe` runs with the Windows form of the
    /// shell's cwd (`\\wsl.localhost\<distro>\…` or `C:\…`) and gets the
    /// argument as the WSL shell typed it. Each case is translated exactly
    /// once (v0.5.4 joined first and translated the joined Windows path
    /// again, sending `\\wsl$\<distro>\\\wsl.localhost\…` to noriba).
    #[cfg(windows)]
    #[test]
    fn wsl_arguments_are_translated_once() {
        use super::resolve_path;
        use std::path::Path;
        let home = Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\yoichiro");
        let mnt = Path::new(r"C:\Users");
        let d = Some("Ubuntu_24.04");
        let r = |arg: &str, cwd: &Path| resolve_path(&OsString::from(arg), cwd, d);
        assert_eq!(
            r("/home/u/x.md", home),
            Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\u\x.md")
        );
        assert_eq!(
            r("x.md", home),
            Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\yoichiro\x.md")
        );
        assert_eq!(
            r("docs/a.md", home),
            Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\yoichiro\docs\a.md")
        );
        assert_eq!(r("x.md", mnt), Path::new(r"C:\Users\x.md"));
        assert_eq!(r("/mnt/c/x.md", home), Path::new(r"C:\x.md"));
    }

    /// Outside WSL the argument is only made absolute against the cwd.
    #[cfg(windows)]
    #[test]
    fn windows_arguments_are_only_made_absolute() {
        use super::resolve_path;
        use std::path::Path;
        let cwd = Path::new(r"C:\w");
        let r = |arg: &str| resolve_path(&OsString::from(arg), cwd, None);
        assert_eq!(r(r"docs\a.md"), Path::new(r"C:\w\docs\a.md"));
        assert_eq!(r(r"D:\x\a.md"), Path::new(r"D:\x\a.md"));
    }

    #[cfg(windows)]
    #[test]
    fn a_busy_pipe_is_retried_only_until_the_deadline() {
        use super::{ERROR_PIPE_BUSY, retry_busy_pipe};
        use std::time::{Duration, Instant};
        let busy = std::io::Error::from_raw_os_error(ERROR_PIPE_BUSY);
        let other = std::io::Error::from_raw_os_error(2);
        let later = Instant::now() + Duration::from_secs(60);
        let passed = Instant::now() - Duration::from_millis(1);
        assert!(retry_busy_pipe(&busy, later));
        assert!(!retry_busy_pipe(&busy, passed));
        assert!(!retry_busy_pipe(&other, later));
    }

    struct Broken;
    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn emit_ignores_write_errors() {
        emit(&mut Broken, "hello\n");
    }

    fn parse(line: &[&str]) -> Result<Cli, UsageError> {
        let args: Vec<OsString> = line.iter().map(OsString::from).collect();
        parse_args(&args)
    }

    fn ok(line: &[&str]) -> Cli {
        parse(line).unwrap_or_else(|e| panic!("{line:?}: {e:?}"))
    }

    #[test]
    fn send_with_a_positional_message_never_needs_stdin() {
        // The agent case: stdin is a pipe or /dev/null, the message is an argument.
        assert_eq!(
            ok(&["msg", "send", "--role", "mac", "cargo check"]),
            Cli::MsgSend {
                target_id: None,
                target_role: Some("mac".into()),
                message: Some("cargo check".into()),
                no_enter: false,
                all: false,
                wait_secs: None,
            }
        );
    }

    #[test]
    fn send_without_a_message_defers_to_stdin() {
        assert_eq!(
            ok(&["msg", "send", "term-1"]),
            Cli::MsgSend {
                target_id: Some("term-1".into()),
                target_role: None,
                message: None,
                no_enter: false,
                all: false,
                wait_secs: None,
            }
        );
    }

    #[test]
    fn flag_values_are_never_taken_as_positionals() {
        let expected = Cli::MsgSend {
            target_id: Some("term-1".into()),
            target_role: None,
            message: Some("hi".into()),
            no_enter: true,
            all: false,
            wait_secs: Some(5),
        };
        assert_eq!(
            ok(&["msg", "send", "term-1", "hi", "--wait", "5", "--no-enter"]),
            expected
        );
        assert_eq!(
            ok(&["msg", "send", "--wait", "5", "--no-enter", "term-1", "hi"]),
            expected
        );
        assert_eq!(
            ok(&["msg", "send", "term-1", "--wait=5", "--no-enter", "hi"]),
            expected
        );
        assert_eq!(
            ok(&["msg", "send", "--role", "x", "msg", "--wait", "3"]),
            Cli::MsgSend {
                target_id: None,
                target_role: Some("x".into()),
                message: Some("msg".into()),
                no_enter: false,
                all: false,
                wait_secs: Some(3),
            }
        );
    }

    #[test]
    fn send_needs_a_target_unless_all() {
        assert!(parse(&["msg", "send"]).is_err());
        assert_eq!(
            ok(&["msg", "send", "--all", "hi"]),
            Cli::MsgSend {
                target_id: None,
                target_role: None,
                message: Some("hi".into()),
                no_enter: false,
                all: true,
                wait_secs: None,
            }
        );
    }

    #[test]
    fn send_rejects_a_target_id_together_with_a_role_and_extra_positionals() {
        assert!(parse(&["msg", "send", "term-1", "--role", "x", "hi"]).is_err());
        assert!(parse(&["msg", "send", "term-1", "a", "b"]).is_err());
        assert!(parse(&["msg", "send", "--role", "x", "a", "b"]).is_err());
    }

    #[test]
    fn wait_must_be_a_number_and_a_value_flag_needs_its_value() {
        assert!(parse(&["msg", "send", "term-1", "hi", "--wait", "abc"]).is_err());
        assert!(parse(&["msg", "send", "term-1", "hi", "--wait"]).is_err());
        assert!(parse(&["msg", "join", "--role", "--auto-enter"]).is_err());
        assert!(parse(&["msg", "join", "--role"]).is_err());
    }

    #[test]
    fn double_dash_ends_flag_parsing() {
        assert_eq!(
            ok(&["msg", "send", "term-1", "--", "-v"]),
            Cli::MsgSend {
                target_id: Some("term-1".into()),
                target_role: None,
                message: Some("-v".into()),
                no_enter: false,
                all: false,
                wait_secs: None,
            }
        );
        assert_eq!(
            ok(&["msg", "send", "--role", "x", "--", "--no-enter"]),
            Cli::MsgSend {
                target_id: None,
                target_role: Some("x".into()),
                message: Some("--no-enter".into()),
                no_enter: false,
                all: false,
                wait_secs: None,
            }
        );
    }

    #[test]
    fn unknown_flags_subcommands_and_stray_arguments_are_usage_errors() {
        assert!(parse(&["msg", "frob"]).is_err());
        assert!(parse(&["msg"]).is_err());
        assert!(parse(&["bogus"]).is_err());
        assert!(parse(&[]).is_err());
        assert!(parse(&["msg", "send", "term-1", "hi", "--bogus"]).is_err());
        assert!(parse(&["msg", "leave", "junk"]).is_err());
        assert!(parse(&["msg", "status", "junk"]).is_err());
        assert!(parse(&["msg", "join", "--role", "dev", "junk"]).is_err());
        assert!(parse(&["view", "close", "junk"]).is_err());
        assert!(parse(&["close", "junk"]).is_err());
        assert!(parse(&["open"]).is_err());
        assert!(parse(&["open", "a.md", "b.md"]).is_err());
    }

    #[test]
    fn json_is_refused_as_not_implemented() {
        let e = parse(&["msg", "list", "--json"]).unwrap_err();
        assert!(e.0.contains("--json"), "{e:?}");
        assert!(parse(&["msg", "status", "--json"]).is_err());
    }

    #[test]
    fn join_takes_role_desc_and_auto_enter() {
        assert_eq!(
            ok(&[
                "msg",
                "join",
                "--role",
                "win-dev",
                "--desc",
                "Windows UI",
                "--auto-enter"
            ]),
            Cli::MsgJoin {
                role: "win-dev".into(),
                desc: Some("Windows UI".into()),
                auto_enter: true,
                raw: false,
                share_screen: true,
            }
        );
        assert_eq!(
            ok(&["msg", "join", "--role=dev"]),
            Cli::MsgJoin {
                role: "dev".into(),
                desc: None,
                auto_enter: false,
                raw: false,
                share_screen: true,
            }
        );
        assert!(parse(&["msg", "join"]).is_err());
    }

    /// v0.5.7: `--raw` is a switch; it takes no value and leaves no positional.
    #[test]
    fn join_takes_raw_as_a_switch() {
        assert_eq!(
            ok(&["msg", "join", "--role", "shell", "--auto-enter", "--raw"]),
            Cli::MsgJoin {
                role: "shell".into(),
                desc: None,
                auto_enter: true,
                raw: true,
                share_screen: true,
            }
        );
        assert_eq!(
            ok(&["msg", "join", "--raw", "--role=shell"]),
            Cli::MsgJoin {
                role: "shell".into(),
                desc: None,
                auto_enter: false,
                raw: true,
                share_screen: true,
            }
        );
        assert!(parse(&["msg", "join", "--role", "shell", "--raw=1"]).is_err());
        assert!(parse(&["msg", "join", "--role", "shell", "--raw", "extra"]).is_err());
    }

    /// #87: `--no-screen` is a switch; without it the screen is shared.
    #[test]
    fn join_takes_no_screen_as_a_switch() {
        assert_eq!(
            ok(&["msg", "join", "--role", "mac", "--no-screen"]),
            Cli::MsgJoin {
                role: "mac".into(),
                desc: None,
                auto_enter: false,
                raw: false,
                share_screen: false,
            }
        );
        assert!(matches!(
            ok(&["msg", "join", "--role", "mac"]),
            Cli::MsgJoin {
                share_screen: true,
                ..
            }
        ));
        assert!(parse(&["msg", "join", "--role", "mac", "--no-screen=1"]).is_err());
    }

    #[test]
    fn leave_status_and_list_parse() {
        assert_eq!(ok(&["msg", "leave"]), Cli::MsgLeave);
        assert_eq!(ok(&["msg", "status"]), Cli::MsgStatus);
        assert_eq!(ok(&["msg", "list"]), Cli::MsgList { role_filter: None });
        assert_eq!(
            ok(&["msg", "list", "--role", "mac"]),
            Cli::MsgList {
                role_filter: Some("mac".into())
            }
        );
    }

    #[test]
    fn viewer_aliases_parse_like_the_namespaced_form() {
        let plain = Cli::Open {
            path: OsString::from("a.md"),
            at: None,
        };
        assert_eq!(ok(&["open", "a.md"]), plain);
        assert_eq!(ok(&["view", "open", "a.md"]), plain);
        assert_eq!(ok(&["close"]), Cli::Close);
        assert_eq!(ok(&["view", "close"]), Cli::Close);
    }

    #[test]
    fn view_subcommands_parse() {
        let lines = |first, last| Location::Lines { first, last };
        let page = |n| Location::Pages { first: n, last: n };
        assert_eq!(ok(&["view", "goto", "12-20"]), Cli::Goto(lines(12, 20)));
        assert_eq!(ok(&["view", "goto", "p.3"]), Cli::Goto(page(3)));
        assert!(parse(&["view", "goto", "x"]).is_err());
        assert!(parse(&["view", "goto"]).is_err());
        assert_eq!(
            ok(&["view", "find", "quick", "brown", "--nth", "2"]),
            Cli::Find {
                query: "quick brown".into(),
                list: false,
                nth: Some(2)
            }
        );
        assert_eq!(
            ok(&["view", "find", "--list", "--", "--dashes"]),
            Cli::Find {
                query: "--dashes".into(),
                list: true,
                nth: None
            }
        );
        assert_eq!(
            ok(&["view", "find", "--next"]),
            Cli::FindStep { forward: true }
        );
        assert_eq!(
            ok(&["view", "find", "--prev"]),
            Cli::FindStep { forward: false }
        );
        assert!(parse(&["view", "find"]).is_err());
        assert!(parse(&["view", "find", "x", "--list", "--nth", "2"]).is_err());
        assert!(parse(&["view", "find", "x", "--next"]).is_err());
        assert!(parse(&["view", "find", "--nth", "abc", "x"]).is_err());
        assert!(parse(&["view", "find", "--bogus", "x"]).is_err());
        assert_eq!(ok(&["view", "outline"]), Cli::Outline);
        assert_eq!(ok(&["view", "status"]), Cli::ViewStatus);
        assert!(parse(&["view", "outline", "junk"]).is_err());
        assert!(parse(&["view", "status", "junk"]).is_err());
        assert!(parse(&["view", "frob"]).is_err());
        assert_eq!(
            ok(&["view", "open", "docs/plan.md:12"]),
            Cli::Open {
                path: "docs/plan.md".into(),
                at: Some(lines(12, 12))
            }
        );
        assert_eq!(
            ok(&["view", "open", r#"paper.pdf p.3 "quoted""#]),
            Cli::Open {
                path: "paper.pdf".into(),
                at: Some(page(3))
            }
        );
        assert_eq!(
            ok(&["view", "open", "paper.pdf", "p.3"]),
            Cli::Open {
                path: "paper.pdf".into(),
                at: Some(page(3))
            }
        );
        assert_eq!(
            ok(&["open", "docs/plan.md:12"]),
            Cli::Open {
                path: "docs/plan.md:12".into(),
                at: None
            },
            "the bare alias takes no location"
        );
        assert!(parse(&["view", "open", "a.md", "b.md"]).is_err());
        assert!(parse(&["view", "open", "a.md", "12"]).is_err());
    }

    #[test]
    fn errors_name_their_namespace() {
        let e = parse(&["view", "goto", "x"]).unwrap_err();
        assert!(e.0.contains("view goto"), "{e:?}");
        let e = parse(&["msg", "leave", "junk"]).unwrap_err();
        assert!(e.0.contains("msg leave"), "{e:?}");
        let e = parse(&["terminal", "close"]).unwrap_err();
        assert!(e.0.contains("terminal close"), "{e:?}");
    }

    #[test]
    fn usage_mentions_every_view_subcommand() {
        for s in [
            "view goto <line>[-<line>] | p.<n>",
            "view find <text>... [--list | --nth <n>]",
            "view find --next | --prev",
            "view outline",
            "view status",
            "view open <file>[:<line>[-<line>]]",
            "view open <file> p.<n>",
        ] {
            assert!(USAGE.contains(s), "{s}");
        }
    }

    #[test]
    fn help_and_version_parse_first() {
        assert_eq!(ok(&["--help"]), Cli::Help);
        assert_eq!(ok(&["-h"]), Cli::Help);
        assert_eq!(ok(&["--version"]), Cli::Version);
    }

    #[test]
    fn a_piped_message_drops_exactly_one_trailing_newline() {
        assert_eq!(message_from_stdin("foo\n".into()), "foo");
        assert_eq!(message_from_stdin("foo\r\n".into()), "foo");
        assert_eq!(message_from_stdin("a\n\n".into()), "a\n");
        assert_eq!(message_from_stdin("line1\nline2".into()), "line1\nline2");
        assert_eq!(message_from_stdin(String::new()), "");
    }

    fn to_os(args: Vec<&str>) -> Vec<OsString> {
        args.into_iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_args_terminal_open_full_options() {
        let args = vec![
            "terminal",
            "open",
            "--shell",
            "pwsh",
            "--cwd",
            "C:\\test",
            "--role",
            "coder",
            "--desc",
            "worker",
            "--close-on-exit",
            "--no-screen",
            "--",
            "claude",
            "--model",
            "sonnet",
        ];
        let cli = parse_args(&to_os(args)).unwrap();
        match cli {
            Cli::TerminalOpen {
                shell,
                cwd,
                close_on_exit,
                role,
                desc,
                auto_enter,
                raw,
                share_screen,
                command,
            } => {
                assert_eq!(shell.as_deref(), Some("pwsh"));
                assert_eq!(cwd.as_deref(), Some(Path::new("C:\\test")));
                assert!(close_on_exit);
                assert_eq!(role.as_deref(), Some("coder"));
                assert_eq!(desc.as_deref(), Some("worker"));
                assert!(auto_enter);
                assert!(!raw);
                assert!(!share_screen);
                assert_eq!(command, vec!["claude", "--model", "sonnet"]);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn parse_args_terminal_close_with_id() {
        let args = vec!["term", "close", "4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d"];
        let cli = parse_args(&to_os(args)).unwrap();
        assert_eq!(
            cli,
            Cli::TerminalClose {
                target_id: "4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d".into(),
            }
        );
    }

    #[test]
    fn parse_args_terminal_open_defaults() {
        let args = vec!["terminal", "open"];
        let cli = parse_args(&to_os(args)).unwrap();
        match cli {
            Cli::TerminalOpen {
                shell,
                cwd,
                close_on_exit,
                role,
                desc,
                auto_enter,
                raw,
                share_screen,
                command,
            } => {
                assert_eq!(shell, None);
                assert_eq!(cwd, None);
                assert!(!close_on_exit);
                assert_eq!(role, None);
                assert_eq!(desc, None);
                assert!(!auto_enter);
                assert!(!raw);
                assert!(share_screen);
                assert!(command.is_empty());
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn parse_args_terminal_open_auto_enter_without_role() {
        let args = vec!["term", "open", "--auto-enter", "--raw"];
        let cli = parse_args(&to_os(args)).unwrap();
        match cli {
            Cli::TerminalOpen {
                auto_enter,
                raw,
                share_screen,
                ..
            } => {
                assert!(auto_enter);
                assert!(raw);
                assert!(share_screen);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn parse_args_terminal_close_variants_and_errors() {
        assert_eq!(
            ok(&["terminal", "close", "abc-123"]),
            Cli::TerminalClose {
                target_id: "abc-123".into(),
            }
        );
        assert!(parse(&["terminal", "close"]).is_err());
        assert!(parse(&["term", "close", "id1", "id2"]).is_err());
        assert!(parse(&["terminal", "frob"]).is_err());
    }

    #[test]
    fn usage_mentions_terminal_subcommands() {
        for s in [
            "terminal open",
            "terminal close <ID>",
            "term open",
            "term close",
        ] {
            assert!(USAGE.contains(s), "{s}");
        }
    }
}
