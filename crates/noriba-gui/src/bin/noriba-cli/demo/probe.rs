//! `noriba-cli demo probe` (#370): a temporary, debug-only receive loop that
//! prints every delivered event as one escaped line. Removed in Task 8.

use std::fs::OpenOptions;
use std::io::Write;
use std::process::ExitCode;

use super::inbox::spawn_inbox;
use super::paste_reader::InputEvent;
use super::raw_input::enter_raw_input;

/// Names a file the probe also appends its lines to: the probe tab's screen is
/// not readable by the agent that drives the check.
const LOG_ENV: &str = "NORIBA_DEMO_PROBE_LOG";

/// Control characters as `\n`, `\e` or `\xNN`; the rest as is.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\x1b' => out.push_str("\\e"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn describe(event: &InputEvent) -> String {
    match event {
        InputEvent::Message(text) => format!("Message: {}", escape(text)),
        InputEvent::Interrupt => "Interrupt".to_string(),
        InputEvent::Oversized => "Oversized".to_string(),
    }
}

fn emit(line: &str) {
    println!("{line}");
    if let Some(path) = std::env::var_os(LOG_ENV)
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

pub(crate) fn run() -> ExitCode {
    let _guard = match enter_raw_input() {
        Ok(guard) => guard,
        Err(e) => {
            eprintln!("noriba-cli: demo probe needs a console on stdin: {e}");
            return ExitCode::from(1);
        }
    };
    let inbox = spawn_inbox();
    emit("probe: waiting");
    while let Ok(event) = inbox.recv() {
        emit(&describe(&event));
        if event == InputEvent::Interrupt {
            break;
        }
    }
    ExitCode::SUCCESS
}
