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
