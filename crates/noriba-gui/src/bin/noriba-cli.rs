//! `noriba-cli`: console front end for file viewer and cross-machine messaging.
//! A console-subsystem program so PowerShell and cmd wait for it and see
//! its output and exit code (the GUI `noriba.exe` is GUI-subsystem).

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use noriba_viewer::protocol::{IpcRequest, decode_response, encode_request};

const USAGE: &str = r#"noriba-cli: CLI interface for noriba terminal and tools

USAGE:
  File viewer:
    noriba-cli view open <file>       show <file> in this terminal's viewer
    noriba-cli view close             close this terminal's viewer
    noriba-cli open <file>            (shortcut for view open)
    noriba-cli close                  (shortcut for view close)

  Cross-machine terminal messaging:
    noriba-cli msg join --role <ROLE> [--desc <TEXT>] [--auto-enter]
                                      join terminal messaging bus
    noriba-cli msg leave              leave terminal messaging bus
    noriba-cli msg status             display current terminal bus status
    noriba-cli msg list [--role <ROLE>] [--json]
                                      discover reachable terminals on LAN
    noriba-cli msg send (<ID> | --role <ROLE>) <MSG> [--wait <SECS>] [--no-enter] [--all]
                                      send message to target terminal

  General:
    noriba-cli --help | -h            show this help message
    noriba-cli --version              show version
"#;

const TIMEOUT: Duration = Duration::from_secs(10);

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

fn get_flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|idx| args.get(idx + 1))
        .cloned()
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn main() -> ExitCode {
    let raw_args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let words: Vec<Option<&str>> = raw_args.iter().map(|a| a.to_str()).collect();

    if words.is_empty() {
        err(USAGE);
        return ExitCode::from(2);
    }

    match words[0] {
        Some("--help") | Some("-h") => {
            out(USAGE);
            return ExitCode::SUCCESS;
        }
        Some("--version") => {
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

    let str_args: Vec<String> = raw_args
        .iter()
        .filter_map(|s| s.to_str().map(|s| s.to_string()))
        .collect();

    let request = match words.as_slice() {
        // Viewer shortcuts: open, close
        [Some("open"), _] => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let distro = std::env::var("WSL_DISTRO_NAME").ok();
            IpcRequest::Open {
                terminal,
                path: resolve_path(&raw_args[1], &cwd, distro.as_deref()),
            }
        }
        [Some("close")] => IpcRequest::Close { terminal },

        // Viewer namespaced: view open, view close
        [Some("view"), Some("open"), _] => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let distro = std::env::var("WSL_DISTRO_NAME").ok();
            IpcRequest::Open {
                terminal,
                path: resolve_path(&raw_args[2], &cwd, distro.as_deref()),
            }
        }
        [Some("view"), Some("close")] => IpcRequest::Close { terminal },

        // Messaging namespaced: msg <subcommand>
        [Some("msg"), Some("join"), ..] => {
            let sub = &str_args[2..];
            let Some(role) = get_flag_value(sub, "--role") else {
                err("noriba-cli msg join: missing required flag --role <ROLE>\n");
                return ExitCode::from(2);
            };
            let desc = get_flag_value(sub, "--desc");
            let auto_enter = has_flag(sub, "--auto-enter");
            IpcRequest::MsgJoin {
                terminal,
                role,
                desc,
                auto_enter,
            }
        }
        [Some("msg"), Some("leave")] => IpcRequest::MsgLeave { terminal },
        [Some("msg"), Some("status"), ..] => IpcRequest::MsgStatus { terminal },
        [Some("msg"), Some("list"), ..] => {
            let sub = &str_args[2..];
            let role_filter = get_flag_value(sub, "--role");
            IpcRequest::MsgList {
                terminal,
                role_filter,
            }
        }
        [Some("msg"), Some("send"), ..] => {
            let sub = &str_args[2..];
            let target_role = get_flag_value(sub, "--role");
            let target_id = if target_role.is_none() {
                // First non-flag argument is target_id
                sub.iter().find(|a| !a.starts_with('-')).cloned()
            } else {
                None
            };

            let wait_secs = get_flag_value(sub, "--wait").and_then(|w| w.parse().ok());
            let no_enter = has_flag(sub, "--no-enter");
            let all = has_flag(sub, "--all");

            // Message text is either the last positional argument or read from stdin if piped
            let mut message = String::new();
            if !atty_stdin() {
                let _ = std::io::stdin().read_to_string(&mut message);
            } else {
                // Find message from positional arguments
                let mut positionals: Vec<_> = sub.iter().filter(|a| !a.starts_with('-')).collect();
                if target_id.is_some() && !positionals.is_empty() {
                    positionals.remove(0); // remove target_id
                }
                if let Some(msg) = positionals.last() {
                    message = (*msg).clone();
                }
            }

            if message.is_empty() {
                err(
                    "noriba-cli msg send: missing message text (specify as argument or pipe via stdin)\n",
                );
                return ExitCode::from(2);
            }

            if target_id.is_none() && target_role.is_none() {
                err("noriba-cli msg send: specify either target ID or --role <ROLE>\n");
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

        _ => {
            err(USAGE);
            return ExitCode::from(2);
        }
    };

    let line = match encode_request(&request) {
        Ok(line) => line,
        Err(e) => {
            err(&format!("noriba-cli: {e}\n"));
            return ExitCode::from(1);
        }
    };

    match round_trip(&endpoint, &line) {
        Ok(answer) => match decode_response(answer.trim_end()) {
            Ok(r) if r.ok => {
                if let Some(data) = r.data {
                    out(&format!("{}\n", data));
                }
                ExitCode::SUCCESS
            }
            Ok(r) => {
                err(&format!(
                    "noriba-cli: {}\n",
                    r.error.unwrap_or_else(|| "refused".into())
                ));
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

fn atty_stdin() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal()
}

fn resolve_path(arg: &OsString, cwd: &Path, distro: Option<&str>) -> PathBuf {
    let p = Path::new(arg);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    };
    #[cfg(windows)]
    {
        if let Some(distro) = distro {
            return translate_wsl_path(&abs, distro);
        }
    }
    let _ = distro;
    abs
}

#[cfg(windows)]
fn translate_wsl_path(path: &Path, distro: &str) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix("/mnt/")
        && let Some((drive, after)) = rest.split_once('/')
        && drive.len() == 1
        && drive
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
    {
        let drive_upper = drive.to_ascii_uppercase();
        let backslash_tail = after.replace('/', "\\");
        return PathBuf::from(format!(r"{}:\{}", drive_upper, backslash_tail));
    }
    let unc_tail = s.trim_start_matches('/').replace('/', "\\");
    PathBuf::from(format!(r"\\wsl$\{}\{}", distro, unc_tail))
}

#[cfg(windows)]
fn round_trip(endpoint: &str, line: &str) -> std::io::Result<String> {
    use std::fs::OpenOptions;
    let mut pipe = loop {
        match OpenOptions::new().read(true).write(true).open(endpoint) {
            Ok(f) => break f,
            Err(e) if e.raw_os_error() == Some(231) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    };
    pipe.write_all(line.as_bytes())?;
    read_line_with_timeout(pipe)
}

#[cfg(unix)]
fn round_trip(endpoint: &str, line: &str) -> std::io::Result<String> {
    let mut s = std::os::unix::net::UnixStream::connect(endpoint)?;
    s.set_read_timeout(Some(TIMEOUT + Duration::from_secs(1)))?;
    s.write_all(line.as_bytes())?;
    read_line_with_timeout(s)
}

fn read_line_with_timeout<R: std::io::Read + Send + 'static>(r: R) -> std::io::Result<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let res = BufReader::new(r).read_line(&mut out).map(|_| out);
        let _ = tx.send(res);
    });
    rx.recv_timeout(TIMEOUT + Duration::from_secs(1))
        .unwrap_or_else(|_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "noriba is not responding",
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::emit;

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
}
