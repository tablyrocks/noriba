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
    use noriba_pty::{NativePty, Pty, PtyError, PtySpec};
    use std::ffi::OsString;
    use std::fs::File;
    use std::io::{BufWriter, Write as _};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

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
        pub pty: NativePty,
        pub idx: usize,
        pub name: String,
    }

    #[derive(Debug, Default)]
    pub struct SessionStats {
        pub bytes: u64,
        pub lines: u64,
        pub read_calls: u64,
        pub empty_reads: u64,
        pub first_byte_ms: Option<u64>,
        pub last_byte_ms: Option<u64>,
        pub read_latencies_us: Vec<u32>,
    }

    impl SessionStats {
        pub fn new() -> Self {
            Self::default()
        }

        /// Percentile in microseconds of `read_latencies_us`. Returns None
        /// on empty. `p` in [0.0, 100.0].
        pub fn percentile_us(&self, p: f64) -> Option<u32> {
            if self.read_latencies_us.is_empty() {
                return None;
            }
            let mut v = self.read_latencies_us.clone();
            v.sort_unstable();
            let idx = ((p / 100.0) * (v.len() - 1) as f64).round() as usize;
            Some(v[idx.min(v.len() - 1)])
        }
    }

    #[derive(Debug, Clone)]
    pub struct ResourceSample {
        pub ts_ms: u64,
        pub working_set_bytes: u64,
        pub handle_count: u32,
        pub thread_count: u32,
        /// Snapshot of current-process thread IDs (Task 9: Q8 investigation).
        pub live_thread_ids: Vec<u32>,
    }

    /// Enumerate all thread IDs belonging to the current process
    /// (`Toolhelp32 SNAPTHREAD` filtered by `th32OwnerProcessID`).
    /// Returns an empty Vec on any Win32 failure so the sampler keeps
    /// running. Extracted from `sample_now` so Task 9 can label reader
    /// threads by diffing pre/post-spawn snapshots.
    pub fn snapshot_thread_ids() -> Vec<u32> {
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        };
        use windows::Win32::System::Threading::GetCurrentProcessId;
        let mut ids = Vec::new();
        unsafe {
            let my_pid = GetCurrentProcessId();
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) {
                let mut te = THREADENTRY32 {
                    dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                    ..Default::default()
                };
                if Thread32First(snap, &mut te).is_ok() {
                    loop {
                        if te.th32OwnerProcessID == my_pid {
                            ids.push(te.th32ThreadID);
                        }
                        te = THREADENTRY32 {
                            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                            ..Default::default()
                        };
                        if Thread32Next(snap, &mut te).is_err() {
                            break;
                        }
                    }
                }
                let _ = windows::Win32::Foundation::CloseHandle(snap);
            }
        }
        ids
    }

    /// Query current process metrics. Uses three separate Win32 calls
    /// (memory info, handle count, thread snapshot); on any failure the
    /// respective field is left at 0 / empty so the sampler keeps running.
    pub fn sample_now(start: Instant) -> ResourceSample {
        use windows::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

        let ts_ms = start.elapsed().as_millis() as u64;
        let mut working_set_bytes: u64 = 0;
        let mut handle_count: u32 = 0;

        unsafe {
            let hproc = GetCurrentProcess();

            let mut mem = PROCESS_MEMORY_COUNTERS::default();
            let mem_size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if K32GetProcessMemoryInfo(hproc, &mut mem, mem_size).as_bool() {
                working_set_bytes = mem.WorkingSetSize as u64;
            }

            let mut hc: u32 = 0;
            if GetProcessHandleCount(hproc, &mut hc).is_ok() {
                handle_count = hc;
            }
        }

        let live_thread_ids = snapshot_thread_ids();
        let thread_count = live_thread_ids.len() as u32;

        ResourceSample {
            ts_ms,
            working_set_bytes,
            handle_count,
            thread_count,
            live_thread_ids,
        }
    }

    pub fn write_csv(path: &Path, samples: &[ResourceSample]) -> std::io::Result<()> {
        let f = File::create(path)?;
        let mut w = BufWriter::new(f);
        writeln!(
            w,
            "ts_ms,working_set_bytes,handle_count,thread_count,live_thread_ids"
        )?;
        for s in samples {
            let ids = s
                .live_thread_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(";");
            writeln!(
                w,
                "{},{},{},{},{}",
                s.ts_ms, s.working_set_bytes, s.handle_count, s.thread_count, ids
            )?;
        }
        w.flush()
    }

    /// Post-teardown snapshot of one session, passed to `print_summary`.
    /// Lets the caller drop `sessions` (and measure real teardown time)
    /// before printing without losing per-session identity or liveness.
    pub struct SessionSummary {
        pub name: String,
        pub alive: bool,
    }

    pub fn print_summary(
        scenario: Scenario,
        sessions: &[SessionSummary],
        stats: &[SessionStats],
        samples: &[ResourceSample],
        spawn_elapsed: Duration,
        teardown_elapsed: Duration,
        baseline: &ResourceSample,
    ) {
        let peak_ws = samples
            .iter()
            .map(|s| s.working_set_bytes)
            .max()
            .unwrap_or(0);
        let peak_handles = samples.iter().map(|s| s.handle_count).max().unwrap_or(0);
        let peak_threads = samples.iter().map(|s| s.thread_count).max().unwrap_or(0);

        println!();
        println!("=== bench_multi_conpty summary ({:?}) ===", scenario);
        println!("Sessions spawned:  {}", sessions.len());
        println!("Spawn elapsed:     {:.3}s", spawn_elapsed.as_secs_f64());
        println!("Teardown elapsed:  {:.3}s", teardown_elapsed.as_secs_f64());
        println!();
        println!(
            "Baseline (N sessions, quiet): ws={:.1}MB handles={} threads={}",
            baseline.working_set_bytes as f64 / 1_048_576.0,
            baseline.handle_count,
            baseline.thread_count
        );
        println!(
            "Peak    (N sessions, busy):  ws={:.1}MB handles={} threads={}",
            peak_ws as f64 / 1_048_576.0,
            peak_handles,
            peak_threads
        );
        println!(
            "Delta:                        ws={:+.1}MB handles={:+} threads={:+}",
            (peak_ws as i64 - baseline.working_set_bytes as i64) as f64 / 1_048_576.0,
            peak_handles as i32 - baseline.handle_count as i32,
            peak_threads as i32 - baseline.thread_count as i32
        );
        println!();
        println!("Per-session stats:");
        println!(
            "  {:<12} {:>10} {:>8} {:>10} {:>10} {:>10} {:>10} {:>6}",
            "name", "bytes", "lines", "reads", "p50 (us)", "p95 (us)", "p99 (us)", "alive"
        );
        for (s, st) in sessions.iter().zip(stats.iter()) {
            let fmt_pct = |p: f64| -> String {
                st.percentile_us(p)
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into())
            };
            println!(
                "  {:<12} {:>10} {:>8} {:>10} {:>10} {:>10} {:>10} {:>6}",
                s.name,
                st.bytes,
                st.lines,
                st.read_calls,
                fmt_pct(50.0),
                fmt_pct(95.0),
                fmt_pct(99.0),
                s.alive,
            );
        }
    }

    /// Sample every 1s until `stop` becomes true. Samples flow through
    /// the returned receiver; on shutdown the sender is dropped so the
    /// receiver observes EOF.
    pub fn spawn_sampler(
        start: Instant,
        stop: Arc<AtomicBool>,
    ) -> (thread::JoinHandle<()>, mpsc::Receiver<ResourceSample>) {
        let (tx, rx) = mpsc::channel::<ResourceSample>();
        let handle = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let s = sample_now(start);
                if tx.send(s).is_err() {
                    break;
                }
                thread::sleep(std::time::Duration::from_millis(1000));
            }
        });
        (handle, rx)
    }

    /// Round-robin over all sessions, calling `pty.read` and accumulating
    /// stats until `deadline`. Sleeps briefly when nothing was read across
    /// a full round to avoid burning CPU on a busy-wait.
    pub fn pump_all(
        sessions: &mut [BenchSession],
        stats: &mut [SessionStats],
        deadline: Instant,
        start: Instant,
    ) {
        assert_eq!(sessions.len(), stats.len(), "stats must be per-session");
        let mut buf = [0u8; 8192];
        while Instant::now() < deadline {
            let mut any_bytes_this_round = false;
            for (s, st) in sessions.iter_mut().zip(stats.iter_mut()) {
                let t0 = Instant::now();
                let res = s.pty.read(&mut buf);
                let dt_us = t0.elapsed().as_micros().min(u32::MAX as u128) as u32;
                st.read_calls += 1;
                match res {
                    Ok(0) => {
                        st.empty_reads += 1;
                    }
                    Ok(n) => {
                        any_bytes_this_round = true;
                        st.bytes += n as u64;
                        st.lines += buf[..n].iter().filter(|&&b| b == b'\n').count() as u64;
                        let now_ms = start.elapsed().as_millis() as u64;
                        if st.first_byte_ms.is_none() {
                            st.first_byte_ms = Some(now_ms);
                        }
                        st.last_byte_ms = Some(now_ms);
                        st.read_latencies_us.push(dt_us);
                    }
                    Err(_) => {
                        // Ignore per-read errors here; Task 6 reports
                        // liveness via is_alive() after the loop.
                    }
                }
            }
            if !any_bytes_this_round {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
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
            cwd: None,
            env: Vec::new(),
        };
        noriba_pty::conpty::ensure_for_tests();
        let pty = NativePty::spawn(spec)?;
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

        // Task 9: snapshot thread IDs before any spawn so we can label
        // "reader threads" (added by spawn) vs "runtime threads" (present
        // from process start) after the fact.
        let pre_spawn_ids = snapshot_thread_ids();
        eprintln!(
            "[bench] pre-spawn thread ids ({}): {:?}",
            pre_spawn_ids.len(),
            pre_spawn_ids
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

        let start = Instant::now();

        // Take a baseline sample BEFORE injecting load so Q2/Q3/Q4 have
        // a "N sessions spawned, quiet" reference.
        let baseline = sample_now(start);
        eprintln!(
            "[bench] baseline: ws={:.1}MB, handles={}, threads={}",
            baseline.working_set_bytes as f64 / 1_048_576.0,
            baseline.handle_count,
            baseline.thread_count
        );

        // Task 9: derive reader-thread IDs from the baseline (post-spawn)
        // snapshot vs the pre-spawn snapshot. Any ID added between the
        // two is (with high probability) a reader thread that
        // `NativePty::spawn_with_wake` started. IDs present in both are
        // pre-existing runtime threads (main + Rust std + libpthread).
        let pre_set: std::collections::HashSet<u32> = pre_spawn_ids.iter().copied().collect();
        let post_set: std::collections::HashSet<u32> =
            baseline.live_thread_ids.iter().copied().collect();
        let reader_thread_ids: Vec<u32> = post_set.difference(&pre_set).copied().collect();
        let runtime_thread_ids: Vec<u32> = post_set.intersection(&pre_set).copied().collect();
        eprintln!(
            "[bench] reader thread ids ({}, post-spawn additions): {:?}",
            reader_thread_ids.len(),
            reader_thread_ids
        );
        eprintln!(
            "[bench] runtime thread ids ({}, present pre-spawn too): {:?}",
            runtime_thread_ids.len(),
            runtime_thread_ids
        );

        let stop = Arc::new(AtomicBool::new(false));
        let (sampler_handle, sampler_rx) = spawn_sampler(start, stop.clone());

        let deadline = start + std::time::Duration::from_secs(args.duration_secs);
        let mut stats: Vec<SessionStats> =
            (0..sessions.len()).map(|_| SessionStats::new()).collect();
        eprintln!("[bench] pumping reads for {}s...", args.duration_secs);
        pump_all(&mut sessions, &mut stats, deadline, start);

        stop.store(true, Ordering::Relaxed);
        sampler_handle.join().ok();
        let samples: Vec<ResourceSample> = sampler_rx.iter().collect();
        eprintln!("[bench] collected {} resource samples", samples.len());

        // Snapshot per-session identity + liveness BEFORE drop so we can
        // measure real teardown time and still print per-session info
        // (drop invalidates &sessions).
        let session_summaries: Vec<SessionSummary> = sessions
            .iter()
            .map(|s| SessionSummary {
                name: s.name.clone(),
                alive: s.pty.is_alive(),
            })
            .collect();

        // Teardown BEFORE summary so print_summary gets the real elapsed.
        let td_start = Instant::now();
        drop(sessions);
        let teardown_elapsed = td_start.elapsed();

        if let Some(csv_path) = args.csv.as_deref() {
            match write_csv(csv_path, &samples) {
                Ok(()) => eprintln!(
                    "[bench] wrote {} samples to {}",
                    samples.len(),
                    csv_path.display()
                ),
                Err(e) => eprintln!("[bench] csv write failed: {e}"),
            }
        }

        print_summary(
            args.scenario,
            &session_summaries,
            &stats,
            &samples,
            spawn_elapsed,
            teardown_elapsed,
            &baseline,
        );
    }
}

#[cfg(target_os = "windows")]
fn main() {
    imp::run();
}
