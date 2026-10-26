//! Unicode text must reach a real Windows console as text, without synthetic modifiers.
#![cfg(target_os = "windows")]

use noriba_pty::{NativePty, Pty, PtySpec};
use std::thread;
use std::time::{Duration, Instant};

fn wait_for(pty: &mut NativePty, out: &mut Vec<u8>, marker: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        if let Ok(n) = pty.read(&mut buf) {
            out.extend_from_slice(&buf[..n]);
            if String::from_utf8_lossy(out).contains(marker) {
                return;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!(
        "missing {marker}; console output: {:?}",
        String::from_utf8_lossy(out)
    );
}

#[test]
fn enclosed_input_reaches_console_without_ctrl_or_alt() {
    let script = "[Console]::InputEncoding=[Text.UTF8Encoding]::new($false); [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); [Console]::Write('READY'); for($i=0;$i -lt 3;$i++){ $key=[Console]::ReadKey($true); [Console]::WriteLine(('KEY:{0}:{1}:{2}' -f [int]$key.KeyChar,[int]$key.Modifiers,[int]$key.Key)) }; [Console]::Write('DONE')";
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec {
        exe: "powershell.exe".into(),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            script.into(),
        ],
        cols: 120,
        rows: 30,
        cwd: None,
        env: vec![],
    })
    .expect("spawn hermetic console reader");
    let mut output = Vec::new();
    wait_for(&mut pty, &mut output, "READY");
    pty.write("①あ⑳".as_bytes()).unwrap();
    wait_for(&mut pty, &mut output, "DONE");
    let text = String::from_utf8_lossy(&output);
    eprintln!("console keys: {text:?}");
    for expected in ["KEY:9312:0:0", "KEY:12354:0:0", "KEY:9331:0:0"] {
        assert!(
            text.contains(expected),
            "expected Unicode text without a virtual modifier key {expected}, received {text:?}"
        );
    }
}

#[test]
fn unicode_paste_and_meta_text_round_trip_through_vt_console() {
    // ReadFile with ENABLE_VIRTUAL_TERMINAL_INPUT mirrors WSL / VT clients.
    // Includes BMP Unicode, paste markers, and Alt's ESC prefix.
    let script = r#"
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class VtReader { [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int id); [DllImport("kernel32.dll")] static extern bool ReadFile(IntPtr handle, byte[] buffer, uint size, out uint count, IntPtr overlapped); [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr handle, uint mode); public static void Run() { if (!SetConsoleMode(GetStdHandle(-10), 0x0200)) throw new Exception("SetConsoleMode"); Console.Write("READY"); var buffer = new byte[4096]; uint count; int total=0; while(total<25) { if(!ReadFile(GetStdHandle(-10), buffer, 4096, out count, IntPtr.Zero)) throw new Exception("ReadFile"); for(int i=0;i<count;i++) Console.Write("{0:x2} ", buffer[i]); total+=(int)count; } Console.Write("DONE"); } }'
[VtReader]::Run()
"#;
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec {
        exe: "powershell.exe".into(),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            script.into(),
        ],
        cols: 120,
        rows: 30,
        cwd: None,
        env: vec![],
    })
    .expect("spawn VT console reader");
    let mut output = Vec::new();
    wait_for(&mut pty, &mut output, "READY");
    pty.write("\x1b[200~①あ⑳\x1b[201~\x1b①".as_bytes()).unwrap();
    wait_for(&mut pty, &mut output, "DONE");
    let text = String::from_utf8_lossy(&output);
    assert!(
        text.contains("1b 5b 32 30 30 7e e2 91 a0 e3 81 82 e2 91 b3"),
        "lost pasted Unicode: {text:?}"
    );
    assert!(
        text.contains("1b 5b 32 30 31 7e 1b e2 91 a0"),
        "lost paste end or meta prefix: {text:?}"
    );
}

/// Optional live compatibility check; normal Windows gates do not require WSL.
#[test]
#[ignore = "requires a configured WSL distribution"]
fn unicode_paste_and_meta_text_round_trip_through_wsl() {
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec {
        exe: "wsl.exe".into(),
        args: vec![
            "--exec".into(),
            "sh".into(),
            "-c".into(),
            "stty raw -echo; printf READY; head -c 26 | od -An -tx1; printf DONE".into(),
        ],
        cols: 120,
        rows: 30,
        cwd: None,
        env: vec![],
    })
    .expect("spawn WSL VT reader");
    let mut output = Vec::new();
    wait_for(&mut pty, &mut output, "READY");
    pty.write("\x1b[200~①あ😀\x1b[201~\x1b①".as_bytes())
        .unwrap();
    wait_for(&mut pty, &mut output, "DONE");
    let text = String::from_utf8_lossy(&output);
    assert!(
        text.contains("1b 5b 32 30 30 7e e2 91 a0 e3 81 82 f0 9f 98 80"),
        "lost pasted Unicode: {text:?}"
    );
    assert!(
        text.contains("1b 5b 32 30 31 7e 1b e2 91 a0"),
        "lost paste end or meta prefix: {text:?}"
    );
}

/// Spawn a console reader with ENABLE_VIRTUAL_TERMINAL_INPUT (like WSL /
/// Node CLIs) that echoes every input byte as `<xx>`.
fn spawn_vt_byte_echo() -> (NativePty, Vec<u8>) {
    let script = r#"
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class VtEcho { [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int id); [DllImport("kernel32.dll")] static extern bool ReadFile(IntPtr handle, byte[] buffer, uint size, out uint count, IntPtr overlapped); [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr handle, uint mode); public static void Run() { if (!SetConsoleMode(GetStdHandle(-10), 0x0200)) throw new Exception("SetConsoleMode"); Console.Write("READY"); var buffer = new byte[4096]; uint count; while(true) { if(!ReadFile(GetStdHandle(-10), buffer, 4096, out count, IntPtr.Zero)) throw new Exception("ReadFile"); for(int i=0;i<count;i++) Console.Write("<{0:x2}>", buffer[i]); } } }'
[VtEcho]::Run()
"#;
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec {
        exe: "powershell.exe".into(),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            script.into(),
        ],
        cols: 200,
        rows: 30,
        cwd: None,
        env: vec![],
    })
    .expect("spawn VT byte echo");
    let mut output = Vec::new();
    wait_for(&mut pty, &mut output, "READY");
    (pty, output)
}

#[test]
fn lone_escape_after_unicode_input_reaches_vt_console() {
    // Once a win32-input-mode sequence was written, ConPTY no longer turns a
    // trailing lone ESC into an Escape key; it must still arrive.
    let (mut pty, mut output) = spawn_vt_byte_echo();
    pty.write("あ".as_bytes()).unwrap();
    wait_for(&mut pty, &mut output, "<e3><81><82>");
    pty.write(b"\x1b").unwrap();
    wait_for(&mut pty, &mut output, "<e3><81><82><1b>");
    // Alt+letter and a cursor key keep their VT form after the Unicode input.
    pty.write(b"\x1bb").unwrap();
    wait_for(&mut pty, &mut output, "<1b><62>");
    pty.write(b"\x1b[A").unwrap();
    wait_for(&mut pty, &mut output, "<1b><62><1b><5b><41>");
    // A second lone ESC still works.
    pty.write(b"\x1b").unwrap();
    wait_for(&mut pty, &mut output, "<1b><5b><41><1b>");
}

#[test]
fn alt_introducers_and_alt_escape_after_unicode_input_reach_vt_console() {
    // Alt+[ / ] / O / P / X / ^ / _ end a write in an unfinished VT
    // introducer; ConPTY must neither drop them nor swallow later typing.
    let (mut pty, mut output) = spawn_vt_byte_echo();
    pty.write("あ".as_bytes()).unwrap();
    wait_for(&mut pty, &mut output, "<e3><81><82>");
    let mut expected = String::from("<e3><81><82>");
    for (alt_key, hex) in [
        (b'[', "5b"),
        (b']', "5d"),
        (b'O', "4f"),
        (b'P', "50"),
        (b'X', "58"),
        (b'^', "5e"),
        (b'_', "5f"),
    ] {
        pty.write(&[0x1b, alt_key]).unwrap();
        pty.write(b"x").unwrap();
        expected.push_str(&format!("<1b><{hex}><78>"));
        wait_for(&mut pty, &mut output, &expected);
    }
    // Alt+Esc keeps both ESC bytes.
    pty.write(b"\x1b\x1b").unwrap();
    pty.write(b"y").unwrap();
    expected.push_str("<1b><1b><79>");
    wait_for(&mut pty, &mut output, &expected);
    // Alt+Backspace (backward-kill-word) keeps ESC DEL.
    pty.write(b"\x1b\x7f").unwrap();
    pty.write(b"z").unwrap();
    expected.push_str("<1b><7f><7a>");
    wait_for(&mut pty, &mut output, &expected);
}

#[test]
fn lone_escape_after_unicode_input_reaches_console_as_escape_key() {
    let script = "[Console]::InputEncoding=[Text.UTF8Encoding]::new($false); [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); [Console]::Write('READY'); while($true){ $key=[Console]::ReadKey($true); [Console]::WriteLine(('KEY:{0}:{1}:{2}' -f [int]$key.KeyChar,[int]$key.Modifiers,[int]$key.Key)) }";
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec {
        exe: "powershell.exe".into(),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            script.into(),
        ],
        cols: 120,
        rows: 30,
        cwd: None,
        env: vec![],
    })
    .expect("spawn hermetic console reader");
    let mut output = Vec::new();
    wait_for(&mut pty, &mut output, "READY");
    pty.write("あ".as_bytes()).unwrap();
    wait_for(&mut pty, &mut output, "KEY:12354:0:0");
    pty.write(b"\x1b").unwrap();
    // KeyChar 27, no modifiers, ConsoleKey.Escape.
    wait_for(&mut pty, &mut output, "KEY:27:0:27");
    // Alt+Backspace stays one Alt+Backspace key and leaves the next key plain.
    pty.write(b"\x1b\x7f").unwrap();
    pty.write(b"x").unwrap();
    wait_for(
        &mut pty,
        &mut output,
        "KEY:27:0:27\r\nKEY:8:1:8\r\nKEY:120:0:88",
    );
}
