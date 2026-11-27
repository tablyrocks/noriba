#![cfg(target_os = "windows")]

//! XTVERSION (`ESC [ > 0 q`) through a real ConPTY under the bundled console host (issue #7).
//!
//! A client writes the query; the host passes it to the terminal; the terminal answers with the
//! version the application passed in `TerminalDefaults::app_version`; the client reads the reply
//! from its VT input. This pins the whole path on a real console, which the unit tests of
//! `noriba-terminal` cannot: that the query survives the console host, and that the reply reaches
//! the client byte for byte (`ESC P > | noriba 9.8.7 ESC \`, 18 bytes). Measured 2026-11-27 (#7).

use noriba_pty::conpty;
use noriba_pty::{NativePty, Pty, PtySpec};
use noriba_terminal::{Terminal, TerminalDefaults};
use std::thread;
use std::time::{Duration, Instant};

/// A console client with `ENABLE_VIRTUAL_TERMINAL_INPUT` that prints `READY`, writes the
/// XTVERSION query, reads until it has 18 bytes (the length of the expected reply) and prints
/// each as two hex digits and a space, then `DONE`.
const VT_READER_18: &str = r#"
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class VtReader { [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int id); [DllImport("kernel32.dll")] static extern bool ReadFile(IntPtr handle, byte[] buffer, uint size, out uint count, IntPtr overlapped); [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr handle, uint mode); public static void Run() { if (!SetConsoleMode(GetStdHandle(-10), 0x0200)) throw new Exception("SetConsoleMode"); Console.Write("READY"); Console.Write("\u001b[>0q"); var buffer = new byte[4096]; uint count; int total=0; while(total<18) { if(!ReadFile(GetStdHandle(-10), buffer, 4096, out count, IntPtr.Zero)) throw new Exception("ReadFile"); for(int i=0;i<count;i++) Console.Write("{0:x2} ", buffer[i]); total+=(int)count; } Console.Write("DONE"); } }'
[VtReader]::Run()
"#;

/// `ESC P > | noriba 9.8.7 ESC \` as the client prints it.
const EXPECTED_HEX: &str = "1b 50 3e 7c 6e 6f 72 69 62 61 20 39 2e 38 2e 37 1b 5c";

#[test]
fn xtversion_from_a_client_is_answered_with_the_given_version() {
    conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec {
        exe: "powershell.exe".into(),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            VT_READER_18.into(),
        ],
        cols: 120,
        rows: 30,
        cwd: None,
        env: vec![],
    })
    .expect("spawn VT console reader");
    let mut term = Terminal::with_defaults(
        120,
        30,
        TerminalDefaults {
            app_version: Some("9.8.7"),
            ..TerminalDefaults::default()
        },
    );
    // The loop a real terminal runs. The console host also asks the terminal a DA1 query at
    // start-up; that reply goes to the host, so every `drain_out()` is written back as it comes.
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut output = Vec::new();
    let mut buf = [0u8; 4096];
    let mut done = false;
    while Instant::now() < deadline {
        if let Ok(n) = pty.read(&mut buf)
            && n > 0
        {
            output.extend_from_slice(&buf[..n]);
            term.feed(&buf[..n]);
        }
        let reply = term.drain_out();
        if !reply.is_empty() {
            pty.write(&reply).unwrap();
        }
        if String::from_utf8_lossy(&output).contains("DONE") {
            done = true;
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(
        done,
        "the client never printed DONE within 15 s; output: {}",
        output.escape_ascii()
    );
    assert!(
        output.windows(5).any(|w| w == b"\x1b[>0q"),
        "the XTVERSION query did not reach the terminal; output: {}",
        output.escape_ascii()
    );
    let text = String::from_utf8_lossy(&output);
    let after_ready = text.split_once("READY").map_or("", |(_, rest)| rest);
    assert!(
        after_ready.contains(EXPECTED_HEX),
        "the XTVERSION reply did not reach the client unchanged; output: {}",
        output.escape_ascii()
    );
}
