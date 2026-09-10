//! bench_multi_conpty — headless benchmark for concurrent ConPTY sessions.
//!
//! Purpose: measure whether the current noriba-pty implementation (one
//! reader thread per session + mpsc channel) scales cleanly to the N=5..15
//! concurrent sessions that v0.3.0's multi-terminal workspace will demand.
//!
//! Windows only — ConPTY has no equivalent on other platforms. The stub
//! main on non-Windows exists so `cargo build --examples` succeeds on CI
//! matrices that build for Linux/macOS.

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("bench_multi_conpty is Windows-only (requires ConPTY).");
    std::process::exit(1);
}

#[cfg(target_os = "windows")]
mod imp {
    use noriba_pty::{Pty, PtyError, PtySpec, WindowsPty};
    use std::ffi::OsString;
    use std::path::PathBuf;

    // `idx` is read from Task 3 onwards (scenario dispatch); silence
    // dead_code until then so `cargo clippy -- -D warnings` stays clean.
    #[allow(dead_code)]
    pub struct BenchSession {
        pub pty: WindowsPty,
        pub idx: usize,
        pub name: String,
    }

    /// Spawn one PowerShell 5 session (`powershell.exe -NoLogo -NoExit`).
    /// Uses the system-provided PowerShell binary; caller is expected to
    /// be on a machine where it is on PATH (all Windows 10/11 boxes are).
    pub fn spawn_powershell(idx: usize) -> Result<BenchSession, PtyError> {
        let spec = PtySpec {
            exe: PathBuf::from("powershell.exe"),
            args: vec![OsString::from("-NoLogo"), OsString::from("-NoExit")],
            cols: 120,
            rows: 40,
        };
        let pty = WindowsPty::spawn(spec)?;
        Ok(BenchSession {
            pty,
            idx,
            name: format!("session-{idx:02}"),
        })
    }

    pub fn run() {
        eprintln!("[bench] spawning 1 PowerShell session (skeleton)...");
        let mut session = spawn_powershell(0).expect("spawn failed");
        eprintln!("[bench] spawned: {}", session.name);

        // Give the shell time to print its banner, then send `echo hello`.
        std::thread::sleep(std::time::Duration::from_millis(500));
        session.pty.write(b"echo hello\r\n").expect("write failed");

        // Poll read for up to 2 s, collecting any bytes.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut buf = [0u8; 8192];
        let mut total = 0usize;
        while std::time::Instant::now() < deadline {
            match session.pty.read(&mut buf) {
                Ok(0) => std::thread::sleep(std::time::Duration::from_millis(20)),
                Ok(n) => {
                    total += n;
                    // Print the raw bytes as best-effort UTF-8.
                    let s = String::from_utf8_lossy(&buf[..n]);
                    print!("{s}");
                }
                Err(e) => {
                    eprintln!("[bench] read error: {e:?}");
                    break;
                }
            }
        }
        eprintln!("[bench] total bytes read: {total}");
        eprintln!("[bench] tearing down session...");
        drop(session);
        eprintln!("[bench] done.");
    }
}

#[cfg(target_os = "windows")]
fn main() {
    imp::run();
}
