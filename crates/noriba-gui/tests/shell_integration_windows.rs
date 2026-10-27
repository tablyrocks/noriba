#![cfg(target_os = "windows")]
//! QA SHELL-015: PowerShell 5 / 7 launched with the shell-integration hook
//! still emit OSC 133 A/B/C/D and OSC 7 through a real ConPTY, and UTF-8
//! output round-trips. Drives `ShellChoice::to_pty_spec` exactly as the app
//! does, but with the real `NativePty` instead of a session.

use noriba_gui::state::shell_choice::ShellChoice;
use noriba_pty::{NativePty, Pty};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(45);

const OSC_133_A: &str = "\x1b]133;A\x1b\\";
const OSC_133_B: &str = "\x1b]133;B\x1b\\";
const OSC_133_C: &str = "\x1b]133;C\x1b\\";
const OSC_133_D_OK: &str = "\x1b]133;D;0\x1b\\";

/// Read from `pty` into `acc` until `done` accepts the text received since
/// byte offset `from`, or the deadline passes.
fn read_until(
    pty: &mut NativePty,
    acc: &mut Vec<u8>,
    from: usize,
    what: &str,
    done: impl Fn(&str) -> bool,
) {
    let deadline = Instant::now() + DEADLINE;
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) => thread::sleep(Duration::from_millis(30)),
            Ok(n) => {
                acc.extend_from_slice(&buf[..n]);
                if done(&String::from_utf8_lossy(&acc[from..])) {
                    return;
                }
            }
            Err(_) => break,
        }
    }
    panic!(
        "timed out waiting for {what}; output so far: {:?}",
        String::from_utf8_lossy(acc)
    );
}

/// Keep the test away from the user's data: skip `$PROFILE`, and turn off
/// PSReadLine's history file before any interactive line is typed, so the
/// commands the test sends never reach `ConsoleHost_history.txt`. The product
/// argv is otherwise untouched (`-Command` still ends with the hook script).
fn hermetic(spec: &mut noriba_pty::PtySpec) {
    make_hermetic(&mut spec.args);
}

/// Panics unless the last argument is the payload of a `-Command` switch: if
/// the product argv ever changes shape, patching the wrong element would
/// silently stop protecting the user's history.
fn make_hermetic(args: &mut Vec<std::ffi::OsString>) {
    let n = args.len();
    assert!(
        n >= 2
            && args[n - 2]
                .to_string_lossy()
                .eq_ignore_ascii_case("-Command"),
        "hermetic(): expected `-Command <payload>` at the end of the PowerShell argv, got {args:?}; \
         refusing to run a shell that could write the user's PSReadLine history"
    );
    args.insert(0, "-NoProfile".into());
    let command = args.last_mut().expect("a -Command payload");
    let mut patched = std::ffi::OsString::from(
        "Set-PSReadLineOption -HistorySaveStyle SaveNothing -ErrorAction SilentlyContinue; ",
    );
    patched.push(&*command);
    *command = patched;
}

#[test]
fn hermetic_patches_only_a_command_payload() {
    let mut args: Vec<std::ffi::OsString> =
        vec!["-NoLogo".into(), "-Command".into(), "hook".into()];
    make_hermetic(&mut args);
    assert_eq!(args[0], "-NoProfile");
    assert_eq!(args[2], "-Command");
    assert!(args[3].to_string_lossy().ends_with("; hook"));
}

#[test]
#[should_panic(expected = "expected `-Command <payload>`")]
fn hermetic_refuses_an_argv_that_does_not_end_in_a_command_payload() {
    let mut args: Vec<std::ffi::OsString> =
        vec!["-Command".into(), "hook".into(), "-NoExit".into()];
    make_hermetic(&mut args);
}

fn run_integrated_session(choice: ShellChoice) {
    let (mut spec, _init) = choice.to_pty_spec(120, 30, None, true, None, None);
    hermetic(&mut spec);
    // v0.5.23 (#124): the product runs on the bundled console host, so do we.
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(spec).expect("spawn the integrated shell");
    let mut out = Vec::new();

    // First prompt: A then B.
    read_until(
        &mut pty,
        &mut out,
        0,
        "the first prompt (133;A, 133;B)",
        |s| s.contains(OSC_133_A) && s.contains(OSC_133_B),
    );

    // A directory change is reported through OSC 7 at the next prompt.
    let mark = out.len();
    pty.write(b"cd C:\\Windows\r").unwrap();
    read_until(&mut pty, &mut out, mark, "OSC 7 for C:\\Windows", |s| {
        s.contains("\x1b]7;file://") && s.contains("C:\\Windows\x1b\\")
    });

    // The literal is split so the echoed command line cannot match the
    // joined word: only the command's own output does.
    let mark = out.len();
    pty.write("echo ('日本' + '語')\r".as_bytes()).unwrap();
    read_until(
        &mut pty,
        &mut out,
        mark,
        "133;C, 133;D;0 and the Japanese output",
        |s| s.contains(OSC_133_C) && s.contains(OSC_133_D_OK) && s.contains("日本語"),
    );
}

fn pwsh7_installed() -> bool {
    Command::new("pwsh.exe")
        .args(["-NoProfile", "-Command", "exit 0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[test]
fn powershell5_with_integration_emits_osc_133_and_7_and_round_trips_utf8() {
    run_integrated_session(ShellChoice::PowerShell5);
}

#[test]
fn powershell7_with_integration_emits_osc_133_and_7_and_round_trips_utf8() {
    if !pwsh7_installed() {
        eprintln!("skipping: pwsh.exe is not installed");
        return;
    }
    run_integrated_session(ShellChoice::PowerShell7);
}
