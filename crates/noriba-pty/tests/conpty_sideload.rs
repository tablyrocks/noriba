#![cfg(target_os = "windows")]

//! The bundled console host (v0.5.23, issue #124): the files are written once and
//! verified on every start, `conpty.dll` is loaded once per process, and a client
//! under that host receives the terminal's OSC 7501 reply (the inbox host drops it).

use noriba_pty::conpty::{self, Host, LoadError};
use noriba_pty::{NativePty, Pty, PtySpec};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const DLL: &[u8] = include_bytes!("../conpty/x64/conpty.dll");
const HOST: &[u8] = include_bytes!("../conpty/x64/OpenConsole.exe");

fn mtime(dir: &Path, name: &str) -> SystemTime {
    fs::metadata(dir.join(name)).unwrap().modified().unwrap()
}

#[test]
fn write_files_writes_both_files_once_and_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(fs::read(dir.path().join("conpty.dll")).unwrap(), DLL);
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
    let before = [
        mtime(dir.path(), "conpty.dll"),
        mtime(dir.path(), "OpenConsole.exe"),
    ];
    std::thread::sleep(std::time::Duration::from_millis(20));
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(
        [
            mtime(dir.path(), "conpty.dll"),
            mtime(dir.path(), "OpenConsole.exe")
        ],
        before
    );
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temp files left behind: {leftovers:?}"
    );
}

#[test]
fn write_files_replaces_a_damaged_file() {
    let dir = tempfile::tempdir().unwrap();
    conpty::write_files(dir.path()).unwrap();
    fs::write(dir.path().join("OpenConsole.exe"), b"damaged").unwrap();
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
}

#[test]
fn write_files_tolerates_a_concurrent_writer() {
    let dir = tempfile::tempdir().unwrap();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let p = dir.path().to_path_buf();
            std::thread::spawn(move || conpty::write_files(&p))
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }
    assert_eq!(fs::read(dir.path().join("conpty.dll")).unwrap(), DLL);
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
}

#[test]
fn load_after_the_host_is_loaded_reports_already_loaded() {
    let first = conpty::ensure_for_tests();
    let other = tempfile::tempdir().unwrap();
    conpty::write_files(other.path()).unwrap();
    match conpty::load(other.path()) {
        Err(LoadError::AlreadyLoaded(p)) => assert_eq!(p, first.join("conpty.dll")),
        other => panic!("expected AlreadyLoaded, got {other:?}"),
    }
    assert_eq!(
        conpty::active_host(),
        Host::Bundled(first.join("conpty.dll"))
    );
}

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

/// A console client with `ENABLE_VIRTUAL_TERMINAL_INPUT` (like Claude Code's
/// stdin) that prints the first 9 bytes it reads as hex: exactly the length
/// of noriba's probe reply `ESC ] 7501 ; ? BEL`.
const VT_READER_9: &str = r#"
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class VtReader { [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int id); [DllImport("kernel32.dll")] static extern bool ReadFile(IntPtr handle, byte[] buffer, uint size, out uint count, IntPtr overlapped); [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr handle, uint mode); public static void Run() { if (!SetConsoleMode(GetStdHandle(-10), 0x0200)) throw new Exception("SetConsoleMode"); Console.Write("READY"); var buffer = new byte[4096]; uint count; int total=0; while(total<9) { if(!ReadFile(GetStdHandle(-10), buffer, 4096, out count, IntPtr.Zero)) throw new Exception("ReadFile"); for(int i=0;i<count;i++) Console.Write("{0:x2} ", buffer[i]); total+=(int)count; } Console.Write("DONE"); } }'
[VtReader]::Run()
"#;

#[test]
fn a_client_under_the_bundled_host_receives_the_terminal_osc_7501_reply() {
    conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(PtySpec {
        exe: "powershell.exe".into(),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            VT_READER_9.into(),
        ],
        cols: 120,
        rows: 30,
        cwd: None,
        env: vec![],
    })
    .expect("spawn VT console reader");
    let mut output = Vec::new();
    wait_for(&mut pty, &mut output, "READY");
    pty.write(b"\x1b]7501;?\x07").unwrap();
    wait_for(&mut pty, &mut output, "DONE");
    let text = String::from_utf8_lossy(&output);
    assert!(
        text.contains("1b 5d 37 35 30 31 3b 3f 07"),
        "the OSC 7501 reply did not reach the client: {text:?}"
    );
}
