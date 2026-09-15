//! cwd_probe — spike/cwd-detection: measure what each shell emits on `cd`.
//!
//! THROWAWAY. This probe exists to answer Open Item #1 of
//! `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`
//! (v0.3.2 / P5): which cwd-detection mechanism — OSC 7 injection,
//! custom OSC hook, or title parse — works cleanly across PowerShell,
//! cmd, and WSL bash on Windows. Findings feed
//! `docs/superpowers/spikes/2026-09-15-cwd-detection.md`; the code
//! itself is spike-branch-only and will be deleted before P5 lands.
//!
//! Windows only (ConPTY).
//!
//! Run: `cargo run -p noriba-pty --example cwd_probe`

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("cwd_probe is Windows-only (requires ConPTY).");
    std::process::exit(1);
}

#[cfg(target_os = "windows")]
mod imp {
    use noriba_pty::{Pty, PtyError, PtySpec, WindowsPty};
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, Instant};

    #[derive(Debug, Clone)]
    struct Shell {
        exe: PathBuf,
        args: Vec<OsString>,
        // Command sequence to send after the banner drains (each entry
        // is followed by CRLF).
        commands: Vec<String>,
        // Milliseconds to wait after each command before draining output.
        per_command_ms: u64,
    }

    /// All probe scenarios. Each name maps to one shell + one injection
    /// strategy so the report table is one row per scenario.
    fn scenarios() -> Vec<(&'static str, Shell)> {
        // OSC 7 payload for PowerShell: emit ESC ] 7 ; file://<host><path> ESC \
        // Uses [char]27 so we don't have to smuggle a raw ESC through argv.
        let ps_osc7_prompt = concat!(
            "function prompt { ",
            "$p = (Get-Location).Path; ",
            "$h = [System.Net.Dns]::GetHostName(); ",
            "Write-Host -NoNewline \"$([char]27)]7;file://$h$p$([char]27)\\\"; ",
            "\"PS $p> \" ",
            "}",
        );

        vec![
            (
                "powershell-bare",
                Shell {
                    exe: PathBuf::from("powershell.exe"),
                    args: vec![OsString::from("-NoLogo"), OsString::from("-NoExit")],
                    commands: vec![
                        "cd C:\\".into(),
                        "cd $env:USERPROFILE".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 600,
                },
            ),
            (
                "powershell-osc7",
                Shell {
                    exe: PathBuf::from("powershell.exe"),
                    args: vec![
                        OsString::from("-NoLogo"),
                        OsString::from("-NoExit"),
                        OsString::from("-Command"),
                        OsString::from(ps_osc7_prompt),
                    ],
                    commands: vec![
                        "cd C:\\".into(),
                        "cd $env:USERPROFILE".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 600,
                },
            ),
            (
                "cmd-bare",
                Shell {
                    exe: PathBuf::from("cmd.exe"),
                    args: vec![OsString::from("/K")],
                    commands: vec![
                        "cd C:\\".into(),
                        "cd %USERPROFILE%".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 400,
                },
            ),
            (
                "cmd-osc7-prompt",
                Shell {
                    exe: PathBuf::from("cmd.exe"),
                    // cmd's `prompt` command supports `$E` (ESC), `$P` (cwd),
                    // `$G` (>). $E\ = ESC \ = ST terminator.
                    args: vec![
                        OsString::from("/K"),
                        OsString::from(r"prompt $E]7;file://%COMPUTERNAME%$P$E\$P$G"),
                    ],
                    commands: vec![
                        "cd C:\\".into(),
                        "cd %USERPROFILE%".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 400,
                },
            ),
            (
                "wsl-bare",
                Shell {
                    exe: PathBuf::from("wsl.exe"),
                    args: vec![],
                    commands: vec![
                        "cd /".into(),
                        "cd ~".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 600,
                },
            ),
            (
                "wsl-osc7-prompt-command",
                Shell {
                    exe: PathBuf::from("wsl.exe"),
                    args: vec![],
                    // Inject PROMPT_COMMAND at runtime — bash-specific.
                    // Fails silently if the default distro's shell is not
                    // bash (e.g. zsh with a fancy prompt).
                    commands: vec![
                        r#"echo "detected: $SHELL bash=$BASH_VERSION zsh=$ZSH_VERSION""#.into(),
                        r#"export PROMPT_COMMAND='printf "\e]7;file://%s%s\e\\" "$HOSTNAME" "$PWD"'"#.into(),
                        "cd /".into(),
                        "cd ~".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 700,
                },
            ),
            (
                "wsl-bash-explicit-osc7",
                Shell {
                    // Force bash so PROMPT_COMMAND is actually consulted,
                    // regardless of the distro's login-shell default.
                    exe: PathBuf::from("wsl.exe"),
                    args: vec![OsString::from("-e"), OsString::from("bash"), OsString::from("-i")],
                    commands: vec![
                        r#"echo "detected: $SHELL bash=$BASH_VERSION""#.into(),
                        r#"export PROMPT_COMMAND='printf "\e]7;file://%s%s\e\\" "$HOSTNAME" "$PWD"'"#.into(),
                        "cd /".into(),
                        "cd ~".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 700,
                },
            ),
            (
                "wsl-zsh-explicit-osc7-precmd",
                Shell {
                    // Try zsh explicitly; use precmd_functions (zsh's
                    // equivalent of bash's PROMPT_COMMAND).
                    exe: PathBuf::from("wsl.exe"),
                    args: vec![OsString::from("-e"), OsString::from("zsh"), OsString::from("-i")],
                    commands: vec![
                        r#"echo "detected: $SHELL zsh=$ZSH_VERSION""#.into(),
                        r#"noriba_osc7() { printf "\e]7;file://%s%s\e\\" "$HOST" "$PWD"; }"#.into(),
                        r#"precmd_functions+=(noriba_osc7)"#.into(),
                        "cd /".into(),
                        "cd ~".into(),
                        "exit".into(),
                    ],
                    per_command_ms: 700,
                },
            ),
        ]
    }

    pub fn run() {
        eprintln!("=== cwd_probe / spike:cwd-detection ===\n");
        let mut summary: Vec<(String, ProbeReport)> = Vec::new();
        for (label, shell) in scenarios() {
            eprintln!("--- probe: {label} ---");
            match probe_one(&shell) {
                Ok(report) => {
                    print_report(label, &report);
                    summary.push((label.to_string(), report));
                }
                Err(e) => {
                    eprintln!("  FAILED to spawn/run: {e:?}");
                    summary.push((
                        label.to_string(),
                        ProbeReport {
                            byte_count: 0,
                            osc7: vec![],
                            osc0: vec![],
                            osc2: vec![],
                            failed: Some(format!("{e:?}")),
                            tail: vec![],
                        },
                    ));
                }
            }
        }

        print_summary_table(&summary);
    }

    struct ProbeReport {
        byte_count: usize,
        osc7: Vec<String>,
        osc0: Vec<String>,
        osc2: Vec<String>,
        failed: Option<String>,
        tail: Vec<u8>,
    }

    fn probe_one(shell: &Shell) -> Result<ProbeReport, PtyError> {
        let spec = PtySpec {
            exe: shell.exe.clone(),
            args: shell.args.clone(),
            cols: 120,
            rows: 40,
            cwd: None,
        };
        let mut pty = WindowsPty::spawn(spec)?;
        // Allow banner / login prompt to appear, then drain.
        thread::sleep(Duration::from_millis(1200));
        let mut all = Vec::new();
        drain(&mut pty, &mut all, Duration::from_millis(500));

        for cmd in &shell.commands {
            let mut line = cmd.clone();
            line.push_str("\r\n");
            if let Err(e) = pty.write(line.as_bytes()) {
                // Shell may have exited (e.g. after `exit` in prior iteration).
                eprintln!("    write '{cmd}' failed: {e:?}");
                break;
            }
            thread::sleep(Duration::from_millis(shell.per_command_ms));
            drain(&mut pty, &mut all, Duration::from_millis(200));
        }

        // Final drain to catch trailing prompt output.
        thread::sleep(Duration::from_millis(300));
        drain(&mut pty, &mut all, Duration::from_millis(300));

        let osc7 = find_osc(&all, b"7;");
        let osc0 = find_osc(&all, b"0;");
        let osc2 = find_osc(&all, b"2;");
        let tail_start = all.len().saturating_sub(400);
        let tail = all[tail_start..].to_vec();

        Ok(ProbeReport {
            byte_count: all.len(),
            osc7,
            osc0,
            osc2,
            failed: None,
            tail,
        })
    }

    fn drain(pty: &mut WindowsPty, out: &mut Vec<u8>, budget: Duration) {
        let deadline = Instant::now() + budget;
        let mut buf = [0u8; 4096];
        while Instant::now() < deadline {
            match pty.read(&mut buf) {
                Ok(0) => {
                    thread::sleep(Duration::from_millis(15));
                }
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
    }

    fn print_report(label: &str, r: &ProbeReport) {
        if let Some(err) = &r.failed {
            eprintln!("  {label}: ERROR {err}");
            return;
        }
        eprintln!("  bytes captured        : {}", r.byte_count);
        eprintln!("  OSC 7 (cwd)   payloads: {} → {:?}", r.osc7.len(), r.osc7);
        eprintln!("  OSC 0 (title) payloads: {} → {:?}", r.osc0.len(), r.osc0);
        eprintln!("  OSC 2 (title) payloads: {} → {:?}", r.osc2.len(), r.osc2);
        // Tail dump: last N bytes as hex + printable ascii (ESC → ^).
        let hex: String = r
            .tail
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<Vec<_>>()
            .join(" ");
        let ascii: String = r
            .tail
            .iter()
            .map(|b| {
                if (0x20..0x7f).contains(b) {
                    *b as char
                } else if *b == 0x1b {
                    '^'
                } else {
                    '.'
                }
            })
            .collect();
        eprintln!(
            "  tail hex ({} bytes)   :\n    {hex}\n    {ascii}\n",
            r.tail.len()
        );
    }

    fn print_summary_table(summary: &[(String, ProbeReport)]) {
        eprintln!("\n=== summary ===");
        eprintln!(
            "  {:<28} {:>6} {:>6} {:>6} {:>8}",
            "scenario", "OSC7", "OSC0", "OSC2", "bytes"
        );
        for (label, r) in summary {
            eprintln!(
                "  {:<28} {:>6} {:>6} {:>6} {:>8}",
                label,
                r.osc7.len(),
                r.osc0.len(),
                r.osc2.len(),
                r.byte_count
            );
        }
    }

    /// Scan for OSC sequences starting with the given numeric prefix
    /// bytes (e.g. `b"7;"` for OSC 7). Terminator is BEL (0x07) or
    /// ST (ESC `\`). Best-effort — a payload without a terminator in
    /// the captured window is truncated at 200 bytes.
    fn find_osc(dump: &[u8], prefix: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 0;
        while i + 2 + prefix.len() < dump.len() {
            if dump[i] == 0x1b && dump[i + 1] == 0x5d {
                let after = &dump[i + 2..];
                if after.starts_with(prefix) {
                    let payload_start = i + 2 + prefix.len();
                    let rest = &dump[payload_start..];
                    let end = find_terminator(rest).unwrap_or_else(|| rest.len().min(200));
                    let payload = &dump[payload_start..payload_start + end];
                    out.push(String::from_utf8_lossy(payload).to_string());
                    i = payload_start + end + 1;
                    continue;
                }
            }
            i += 1;
        }
        out
    }

    fn find_terminator(s: &[u8]) -> Option<usize> {
        for (i, w) in s.windows(2).enumerate() {
            if w[0] == 0x1b && w[1] == b'\\' {
                return Some(i);
            }
        }
        s.iter().position(|&b| b == 0x07)
    }
}

#[cfg(target_os = "windows")]
fn main() {
    imp::run();
}
