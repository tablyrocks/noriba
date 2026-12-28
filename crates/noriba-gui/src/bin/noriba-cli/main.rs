//! `noriba-cli`: console front end for the viewer (files and web pages),
//! terminal tabs and cross-machine messaging.
//! A console-subsystem program so PowerShell and cmd wait for it and see
//! its output and exit code (the GUI `noriba.exe` is GUI-subsystem).
//!
//! The command line is parsed by `parse_args` into a `Cli` before anything
//! else is consulted (no environment, no stdin), so every form is unit
//! tested; `main` only maps the result onto an `IpcRequest`.
//!
//! Child modules: `usage` (the help text), `args` (the parser), `paths`
//! (making path arguments absolute), `stdin_message` (the bounded read of a
//! piped message, #294), `list_input` (sidebar list rows, #298), `web` (web
//! URL arguments, #169), `ipc` (the round trip to noriba) and `demo` (the SDD
//! terminal-flow rehearsal, #370).

mod args;
mod demo;
mod ipc;
mod list_input;
mod paths;
mod sdd;
mod send_result;
mod stdin_message;
mod usage;
mod web;

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use noriba_viewer::protocol::{IpcRequest, MAX_REQUEST_BYTES, decode_response, encode_request};

use args::{Cli, HelpTopic, MessageSource, UsageError, parse_args};
use ipc::round_trip_retrying;
use paths::{resolve_cwd, resolve_path};
use send_result::{Settled, Verdict, settle};
use stdin_message::{NoInput, StdinError, list_read_failure, read_all, read_all_strict};
use usage::{command, render_command, render_group, render_usage};
use web::{is_url_arg, url_request};

/// How long past the host's own reply deadline the CLI keeps waiting.
const TIMEOUT_SLACK_SECS: u64 = 5;

/// How long `msg send` without <MSG> and `list set` without `-` wait for stdin
/// to start (#294, #298): a heredoc, a file or an `echo` arrives in milliseconds,
/// while an agent harness may hold an open pipe that never delivers anything.
const STDIN_FIRST_WAIT: Duration = Duration::from_secs(5);

fn emit(w: &mut impl Write, text: &str) {
    let _ = w.write_all(text.as_bytes());
    let _ = w.flush();
}

fn out(text: &str) {
    emit(&mut std::io::stdout(), text);
}

/// #383: `terminal peek` prints its rows as noriba sent them (each already
/// ends with `\n`), unlike the other commands' one-line `data`.
fn peek_output(data: Option<&str>) -> &str {
    data.unwrap_or("")
}

fn err(text: &str) {
    emit(&mut std::io::stderr(), text);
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

/// The bytes read from stdin as a message. Text that is not UTF-8 becomes
/// empty, which the caller refuses as an empty message.
fn text_from_stdin(raw: Vec<u8>) -> String {
    message_from_stdin(String::from_utf8(raw).unwrap_or_default())
}

/// What to say when stdin delivered nothing within `STDIN_FIRST_WAIT`. The
/// target is shown as it was parsed: a forgotten target makes the message
/// text the <ID>, and seeing it there is what tells the user.
fn no_input_diagnostic(target_id: Option<&str>, target_role: Option<&str>) -> String {
    let target = match (target_id, target_role) {
        (Some(id), _) => format!("<ID> {id:?}"),
        (None, Some(role)) => format!("--role {role}"),
        (None, None) => "--all".to_string(),
    };
    format!(
        "noriba-cli msg send: no message arrived on stdin within {} s (target: {target})\n\
         give the message as an argument, or pass - as <MSG> to wait for stdin to end\n",
        STDIN_FIRST_WAIT.as_secs()
    )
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
        Cli::Help(topic) => {
            out(&match topic {
                HelpTopic::All => render_usage(),
                HelpTopic::Group(g) => render_group(g),
                HelpTopic::Command(g, n) => {
                    render_command(command(g, n).expect("help topics name table rows"))
                }
            });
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

    // The rehearsal commands (#370) talk to terminals themselves, never
    // through a single IpcRequest.
    if matches!(
        cli,
        Cli::DemoSdd { .. } | Cli::DemoController { .. } | Cli::DemoAgent { .. }
    ) {
        return demo::run(cli, &terminal);
    }
    // The SDD helpers (#382) also drive child `noriba-cli` processes.
    if matches!(
        cli,
        Cli::SddHosts
            | Cli::SddPlan { .. }
            | Cli::SddProgress { .. }
            | Cli::SddOpen { .. }
            | Cli::SddSend { .. }
            | Cli::SddClose { .. }
            | Cli::SddWait { .. }
    ) {
        return sdd::run(cli, &terminal);
    }

    // The viewer subcommand as typed, for naming it when an older noriba
    // rejects the op; and whether a location was asked for on `open`.
    let view_sub = match &cli {
        // A URL open sends its own op: name that form, since an older noriba
        // still supports `view open` for files.
        Cli::Open { path, at: None } if is_url_arg(path) => Some("open <URL>"),
        Cli::Open { .. } => Some("open"),
        Cli::Close { .. } => Some("close"),
        Cli::Goto(_) => Some("goto"),
        Cli::Find { .. } | Cli::FindStep { .. } => Some("find"),
        Cli::Outline => Some("outline"),
        Cli::ViewStatus { .. } => Some("status"),
        _ => None,
    };
    let terminal_sub = match &cli {
        Cli::TerminalOpen { .. } => Some("open"),
        Cli::TerminalClose { .. } => Some("close"),
        Cli::TerminalPeek { .. } => Some("peek"),
        _ => None,
    };
    let list_sub = match &cli {
        Cli::ListSet { .. } => Some("set"),
        Cli::ListClear => Some("clear"),
        _ => None,
    };
    let is_terminal_open = matches!(cli, Cli::TerminalOpen { .. });
    let is_terminal_peek = matches!(cli, Cli::TerminalPeek { .. });
    let asked_location = matches!(cli, Cli::Open { at: Some(_), .. });

    let request = match cli {
        Cli::Help(_) | Cli::Version => unreachable!("answered above"),
        Cli::DemoSdd { .. } | Cli::DemoController { .. } | Cli::DemoAgent { .. } => {
            unreachable!("dispatched above")
        }
        Cli::SddHosts
        | Cli::SddPlan { .. }
        | Cli::SddProgress { .. }
        | Cli::SddOpen { .. }
        | Cli::SddSend { .. }
        | Cli::SddClose { .. }
        | Cli::SddWait { .. } => {
            unreachable!("dispatched above")
        }
        // #169: a URL is checked here, before anything is sent; it is never
        // resolved as a path (`at` cannot reach this arm, `parse_args` refuses).
        Cli::Open { path, at: None } if is_url_arg(&path) => match url_request(terminal, &path) {
            Ok(request) => request,
            Err(text) => {
                err(&text);
                return ExitCode::from(2);
            }
        },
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
        Cli::ViewStatus { slot } => IpcRequest::ViewStatus { terminal, slot },
        Cli::Close { slot } => IpcRequest::Close { terminal, slot },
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
                MessageSource::Text(m) => m,
                MessageSource::StdinBounded if atty_stdin() => {
                    err(
                        "noriba-cli msg send: missing message text (give it as an argument or pipe it on stdin)\n",
                    );
                    return ExitCode::from(2);
                }
                // #294: a pipe nobody writes to and nobody closes must not
                // hold the command forever.
                MessageSource::StdinBounded => {
                    match read_all(std::io::stdin(), Some(STDIN_FIRST_WAIT)) {
                        Ok(raw) => text_from_stdin(raw),
                        Err(NoInput) => {
                            err(&no_input_diagnostic(
                                target_id.as_deref(),
                                target_role.as_deref(),
                            ));
                            return ExitCode::from(2);
                        }
                    }
                }
                // `-` asks for stdin however long it takes, a TTY included.
                MessageSource::StdinToEof => {
                    text_from_stdin(read_all(std::io::stdin(), None).unwrap_or_default())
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
            background,
            command,
        } => IpcRequest::TerminalOpen {
            terminal,
            shell,
            // A relative `--cwd` means relative to where the user typed it,
            // which only this process knows.
            cwd: cwd.map(|c| {
                let here = std::env::current_dir().unwrap_or_default();
                let distro = std::env::var("WSL_DISTRO_NAME").ok();
                resolve_cwd(&c, &here, distro.as_deref())
            }),
            command,
            close_on_exit,
            role,
            desc,
            auto_enter,
            raw,
            share_screen,
            background,
        },
        Cli::TerminalClose { target_id } => IpcRequest::TerminalClose {
            terminal,
            target_id,
        },
        Cli::TerminalPeek { target_id, lines } => IpcRequest::TerminalPeek {
            terminal,
            target_id,
            lines,
        },
        Cli::PinAdd { text } => IpcRequest::PinAdd { terminal, text },
        Cli::ListClear => IpcRequest::ListClear { terminal },
        Cli::ListSet {
            title,
            to_eof,
            display_only,
        } => {
            let raw = if to_eof {
                // `-` asks for stdin however long it takes, a TTY included.
                match read_all_strict(std::io::stdin(), None) {
                    Ok(raw) => raw,
                    // Without a wait there is no `NoInput`.
                    Err(StdinError::NoInput) => return list_stdin_failure("no input"),
                    Err(StdinError::Failed(reason)) => return list_stdin_failure(&reason),
                }
            } else if atty_stdin() {
                err(
                    "noriba-cli list set: pipe the rows on stdin, one per line: <label><TAB><target>\n",
                );
                return ExitCode::from(2);
            } else {
                // #294: a pipe nobody writes to and nobody closes must not
                // hold the command forever.
                match read_all_strict(std::io::stdin(), Some(STDIN_FIRST_WAIT)) {
                    Ok(raw) => raw,
                    Err(StdinError::Failed(reason)) => return list_stdin_failure(&reason),
                    Err(StdinError::NoInput) => {
                        err(&format!(
                            "noriba-cli list set: no rows arrived on stdin within {} s\n\
                             pass - to wait for stdin to end\n",
                            STDIN_FIRST_WAIT.as_secs()
                        ));
                        return ExitCode::from(2);
                    }
                }
            };
            let Ok(text) = String::from_utf8(raw) else {
                err("noriba-cli list set: the input is not valid UTF-8\n");
                return ExitCode::from(2);
            };
            let cwd = std::env::current_dir().unwrap_or_default();
            let distro = std::env::var("WSL_DISTRO_NAME").ok();
            let rows = match list_input::parse_rows(
                &text,
                &cwd,
                distro.as_deref(),
                &|p| p.is_file(),
                display_only,
            ) {
                Ok(rows) => rows,
                Err(reason) => {
                    err(&format!("noriba-cli list set: {reason}\n"));
                    return ExitCode::from(2);
                }
            };
            if let Err(e) = noriba_viewer::list::validate(title.as_deref(), &rows) {
                err(&format!("noriba-cli list set: {e}\n"));
                return ExitCode::from(2);
            }
            if rows.is_empty() {
                IpcRequest::ListClear { terminal }
            } else {
                IpcRequest::ListSet {
                    terminal,
                    title,
                    rows,
                    display_only,
                }
            }
        }
    };

    let line = match encode_request(&request) {
        Ok(line) => line,
        Err(e) => {
            err(&format!("noriba-cli: {e}\n"));
            return ExitCode::from(1);
        }
    };
    // #298: noriba reads at most this much; say so here instead of
    // letting it answer "request too large".
    if matches!(request, IpcRequest::ListSet { .. }) && line.len() > MAX_REQUEST_BYTES {
        err(&format!(
            "noriba-cli list set: the list is too large ({} bytes; {MAX_REQUEST_BYTES} at most)\n",
            line.len()
        ));
        return ExitCode::from(2);
    }

    let is_msg_send = matches!(request, IpcRequest::MsgSend { .. });
    let timeout = Duration::from_secs(request.reply_secs() + TIMEOUT_SLACK_SECS);
    let answer = match settle(round_trip_retrying(&endpoint, &line, timeout), is_msg_send) {
        Settled::Done(v) => return print_verdict(&v),
        Settled::Answer(a) => a,
    };
    // (a `msg send` answer, which carries its own exit code, was settled above)
    match decode_response(answer.trim_end()) {
        Ok(r) if r.ok => {
            if is_terminal_peek {
                out(peek_output(r.data.as_deref()));
                return ExitCode::SUCCESS;
            }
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
            match (view_sub, terminal_sub, list_sub) {
                // An older noriba does not know the op at all.
                (Some(sub), _, _) if error.starts_with("bad request: unknown variant") => {
                    err(&format!(
                        "noriba-cli: this noriba does not support `view {sub}` (update noriba)\n"
                    ))
                }
                (_, Some(sub), _) if error.starts_with("bad request: unknown variant") => {
                    err(&format!(
                        "noriba-cli: this noriba does not support `terminal {sub}` (update noriba)\n"
                    ))
                }
                (_, _, Some(sub)) if error.starts_with("bad request: unknown variant") => {
                    err(&format!(
                        "noriba-cli: this noriba does not support `list {sub}` (update noriba)\n"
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
    }
}

/// Print a `msg send` verdict and exit with its code.
fn print_verdict(v: &Verdict) -> ExitCode {
    out(&v.stdout);
    err(&v.stderr);
    ExitCode::from(v.code)
}

/// #298: a stdin that cannot be read is an error, not "no rows": the latter
/// clears the list.
fn list_stdin_failure(reason: &str) -> ExitCode {
    err(&list_read_failure(reason));
    ExitCode::from(1)
}

/// Whether the caller's stdin is a terminal. #442: the WSL script replaces a
/// terminal stdin with /dev/null and says so in NORIBA_CLI_STDIN_TTY.
fn atty_stdin() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal()
        || std::env::var_os("NORIBA_CLI_STDIN_TTY").is_some_and(|v| v == "1")
}

#[cfg(test)]
mod tests {
    use super::{emit, message_from_stdin, no_input_diagnostic, text_from_stdin};

    /// #383: the screen text already ends each row with `\n`; an empty screen prints nothing.
    #[test]
    fn peek_output_is_the_data_as_is() {
        assert_eq!(super::peek_output(Some("a\nb\n")), "a\nb\n");
        assert_eq!(super::peek_output(Some("")), "");
        assert_eq!(super::peek_output(None), "");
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

    #[test]
    fn a_piped_message_drops_exactly_one_trailing_newline() {
        assert_eq!(message_from_stdin("foo\n".into()), "foo");
        assert_eq!(message_from_stdin("foo\r\n".into()), "foo");
        assert_eq!(message_from_stdin("a\n\n".into()), "a\n");
        assert_eq!(message_from_stdin("line1\nline2".into()), "line1\nline2");
        assert_eq!(message_from_stdin(String::new()), "");
    }

    #[test]
    fn the_no_input_diagnostic_names_the_parsed_target() {
        // A forgotten target shows up as the text the user meant to send.
        assert_eq!(
            no_input_diagnostic(Some("hello"), None),
            "noriba-cli msg send: no message arrived on stdin within 5 s (target: <ID> \"hello\")\n\
             give the message as an argument, or pass - as <MSG> to wait for stdin to end\n"
        );
        assert!(no_input_diagnostic(None, Some("mac")).contains("(target: --role mac)"));
        assert!(no_input_diagnostic(None, None).contains("(target: --all)"));
    }

    #[test]
    fn stdin_bytes_become_the_message_and_bad_utf8_becomes_empty() {
        assert_eq!(text_from_stdin(b"hello\n".to_vec()), "hello");
        assert_eq!(text_from_stdin("日本語\r\n".as_bytes().to_vec()), "日本語");
        assert_eq!(text_from_stdin(vec![0xff, 0xfe]), "");
    }
}
