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

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Scenario {
        Idle,
        NormalLoad,
        BurstLoad,
        Runaway,
    }

    impl Scenario {
        pub fn from_arg(s: &str) -> Option<Self> {
            match s {
                "idle" => Some(Self::Idle),
                "normal" => Some(Self::NormalLoad),
                "burst" => Some(Self::BurstLoad),
                "runaway" => Some(Self::Runaway),
                _ => None,
            }
        }
    }

    #[derive(Debug)]
    pub struct Args {
        pub sessions: usize,
        pub duration_secs: u64,
        pub csv: Option<PathBuf>,
        pub scenario: Scenario,
    }

    impl Default for Args {
        fn default() -> Self {
            Self {
                sessions: 5,
                duration_secs: 30,
                csv: None,
                scenario: Scenario::NormalLoad,
            }
        }
    }

    /// Hand-rolled CLI (no clap — see CLAUDE.md rust-version pin at 1.80).
    /// Supported flags:
    ///   --sessions N       number of PTYs (default 5)
    ///   --duration-secs S  test length (default 30)
    ///   --csv PATH         write per-second sample CSV (default: no CSV)
    ///   --scenario NAME    idle | normal | burst | runaway (default normal)
    ///   -h | --help        print usage and exit(0)
    pub fn parse_args() -> Args {
        let mut a = Args::default();
        let mut it = std::env::args().skip(1);
        while let Some(flag) = it.next() {
            match flag.as_str() {
                "-h" | "--help" => {
                    print_usage();
                    std::process::exit(0);
                }
                "--sessions" => {
                    let v = it.next().expect("--sessions requires a value");
                    a.sessions = v.parse().expect("--sessions must be a positive integer");
                }
                "--duration-secs" => {
                    let v = it.next().expect("--duration-secs requires a value");
                    a.duration_secs = v
                        .parse()
                        .expect("--duration-secs must be a positive integer");
                }
                "--csv" => {
                    let v = it.next().expect("--csv requires a path");
                    a.csv = Some(PathBuf::from(v));
                }
                "--scenario" => {
                    let v = it.next().expect("--scenario requires a name");
                    a.scenario = Scenario::from_arg(&v).unwrap_or_else(|| {
                        eprintln!("unknown scenario: {v}");
                        std::process::exit(2);
                    });
                }
                other => {
                    eprintln!("unknown argument: {other}");
                    print_usage();
                    std::process::exit(2);
                }
            }
        }
        a
    }

    fn print_usage() {
        eprintln!(
            "usage: bench_multi_conpty [--sessions N] [--duration-secs S] \
             [--csv PATH] [--scenario idle|normal|burst|runaway]"
        );
    }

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

    /// Return the PowerShell script to feed into `session_idx` under
    /// `scenario`. Scripts terminate on their own except `Runaway`,
    /// which relies on the harness teardown to kill the child.
    pub fn script_for(scenario: Scenario, session_idx: usize, _total_sessions: usize) -> String {
        match scenario {
            Scenario::Idle => String::new(),
            Scenario::NormalLoad => {
                // ~100 lines/s for 30 s. Start-Sleep at 10ms is coarse
                // enough that PowerShell's scheduler dominates, so treat
                // "100 lines/s" as target, not guarantee.
                "1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n".to_string()
            }
            Scenario::BurstLoad => {
                // No sleep — as fast as PowerShell can emit. Expect
                // several MB of output per session.
                "1..30000 | ForEach-Object { Write-Host \"burst-line $_\" }\r\n".to_string()
            }
            Scenario::Runaway => {
                if session_idx == 0 {
                    // Never terminates on its own.
                    "while ($true) { Write-Host \"runaway\" }\r\n".to_string()
                } else {
                    "1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n".to_string()
                }
            }
        }
    }

    pub fn send_load(
        session: &mut BenchSession,
        scenario: Scenario,
        total_sessions: usize,
    ) -> Result<(), PtyError> {
        let script = script_for(scenario, session.idx, total_sessions);
        if script.is_empty() {
            return Ok(());
        }
        session.pty.write(script.as_bytes())
    }

    /// Spawn `n` PowerShell sessions concurrently (from this thread, in a
    /// tight loop). Returns the successfully-spawned sessions plus any
    /// errors — the caller decides whether partial success is acceptable.
    pub fn spawn_sessions(n: usize) -> (Vec<BenchSession>, Vec<PtyError>) {
        let mut sessions = Vec::with_capacity(n);
        let mut errors = Vec::new();
        for idx in 0..n {
            match spawn_powershell(idx) {
                Ok(s) => sessions.push(s),
                Err(e) => errors.push(e),
            }
        }
        (sessions, errors)
    }

    pub fn run() {
        let args = parse_args();
        eprintln!(
            "[bench] config: sessions={}, duration={}s, scenario={:?}, csv={:?}",
            args.sessions, args.duration_secs, args.scenario, args.csv
        );

        let spawn_start = std::time::Instant::now();
        let (mut sessions, errors) = spawn_sessions(args.sessions);
        let spawn_elapsed = spawn_start.elapsed();
        eprintln!(
            "[bench] spawn: {} succeeded, {} failed in {:.3}s",
            sessions.len(),
            errors.len(),
            spawn_elapsed.as_secs_f64()
        );
        for e in &errors {
            eprintln!("[bench]   spawn error: {e:?}");
        }
        if sessions.is_empty() {
            eprintln!("[bench] no sessions spawned; aborting.");
            std::process::exit(1);
        }

        // Placeholder: Task 3 will send load; Task 4 will pump reads.
        // For now, wait 500ms and drain any startup banner bytes.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let mut buf = [0u8; 8192];
        let mut total = 0usize;
        for s in sessions.iter_mut() {
            while let Ok(n) = s.pty.read(&mut buf) {
                if n == 0 {
                    break;
                }
                total += n;
            }
        }
        eprintln!(
            "[bench] drained {total} startup bytes across {} sessions",
            sessions.len()
        );

        eprintln!("[bench] injecting scenario {:?}...", args.scenario);
        for s in sessions.iter_mut() {
            if let Err(e) = send_load(s, args.scenario, args.sessions.max(1)) {
                eprintln!("[bench] send_load {}: {e:?}", s.name);
            }
        }

        let td_start = std::time::Instant::now();
        drop(sessions);
        eprintln!("[bench] teardown: {:.3}s", td_start.elapsed().as_secs_f64());
    }
}

#[cfg(target_os = "windows")]
fn main() {
    imp::run();
}
