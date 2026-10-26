//! Real detection probe for Windows.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::probe::DetectionProbe;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsDetectionProbe;

impl DetectionProbe for WindowsDetectionProbe {
    fn has_powershell7(&self) -> bool {
        if is_command_in_path("pwsh.exe") {
            return true;
        }
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            let p = Path::new(&pf).join("PowerShell").join("7").join("pwsh.exe");
            if p.is_file() {
                return true;
            }
        }
        false
    }

    fn has_powershell5(&self) -> bool {
        if let Some(sys_root) = std::env::var_os("SystemRoot") {
            let p = Path::new(&sys_root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            if p.is_file() {
                return true;
            }
        }
        is_command_in_path("powershell.exe")
    }

    fn wsl_distros(&self) -> Vec<String> {
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["-l", "-q"]);
        let Some(output) = run_command_with_timeout(cmd, Duration::from_secs(2)) else {
            return Vec::new();
        };
        if !output.status.success() {
            return Vec::new();
        }
        let text = decode_utf16_or_utf8(&output.stdout);
        text.lines()
            .map(|line| line.trim_matches(|c: char| c.is_whitespace() || c == '\0'))
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }

    fn has_agent_on_host(&self, command: &str) -> bool {
        let extensions = [".exe", ".cmd", ".bat", ""];
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                for ext in extensions {
                    let candidate = dir.join(format!("{command}{ext}"));
                    if candidate.is_file() {
                        return true;
                    }
                }
            }
        }

        // Fallback: check %APPDATA%\npm
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let npm_dir = Path::new(&appdata).join("npm");
            for ext in extensions {
                let candidate = npm_dir.join(format!("{command}{ext}"));
                if candidate.is_file() {
                    return true;
                }
            }
        }

        false
    }

    fn has_agent_in_wsl(&self, distro: &str, command: &str) -> bool {
        let mut cmd = Command::new("wsl.exe");
        cmd.args([
            "-d",
            distro,
            "--",
            "sh",
            "-c",
            &format!("command -v {command}"),
        ]);
        match run_command_with_timeout(cmd, Duration::from_secs(2)) {
            Some(output) => output.status.success(),
            None => false,
        }
    }

    fn has_login_shell(&self) -> bool {
        false
    }
}

/// Checks whether an executable filename is present in %PATH%.
fn is_command_in_path(file_name: &str) -> bool {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(file_name);
            if candidate.is_file() {
                return true;
            }
        }
    }
    false
}

/// Decodes command output as UTF-16LE or UTF-8.
pub fn decode_utf16_or_utf8(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let (chunks, _) = bytes[2..].as_chunks::<2>();
        let u16_chars: Vec<u16> = chunks
            .iter()
            .map(|&chunk| u16::from_le_bytes(chunk))
            .collect();
        return String::from_utf16_lossy(&u16_chars);
    }
    if bytes.len() >= 2 && bytes[1] == 0x00 {
        let (chunks, _) = bytes.as_chunks::<2>();
        let u16_chars: Vec<u16> = chunks
            .iter()
            .map(|&chunk| u16::from_le_bytes(chunk))
            .collect();
        return String::from_utf16_lossy(&u16_chars);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs a command with CREATE_NO_WINDOW and waits up to `timeout`. A
/// child still running at the deadline is killed, so a hung `wsl.exe`
/// (first boot, a broken distro) never outlives the scan or leaks a
/// thread; stdin is `null` so the child inherits no console handle.
/// stdout is drained on a helper thread the whole time, so a chatty
/// child cannot block on a full pipe before it is reaped.
fn run_command_with_timeout(mut cmd: Command, timeout: Duration) -> Option<std::process::Output> {
    use std::io::Read;

    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());

    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });

    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = reader.join().unwrap_or_default();
                return Some(std::process::Output {
                    status,
                    stdout,
                    stderr: Vec::new(),
                });
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                // Not joined: a grandchild (wsl's relay, `cmd` → `ping`)
                // may still hold the pipe, and the reader ends by itself
                // once the last writer closes it.
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fast_command_returns_its_output() {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/c", "echo hello"]);
        let out = run_command_with_timeout(cmd, Duration::from_secs(5)).expect("output");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hello");
    }

    #[test]
    fn a_hung_command_is_killed_at_the_deadline() {
        // `ping -n 6` sleeps about 5 s; the deadline is 300 ms.
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/c", "ping -n 6 127.0.0.1 > nul"]);
        let started = std::time::Instant::now();
        let out = run_command_with_timeout(cmd, Duration::from_millis(300));
        assert!(out.is_none(), "a timed-out command yields no output");
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "the child was killed instead of being waited for: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn utf16le_with_bom_is_decoded() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "Ubuntu\r\n".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_utf16_or_utf8(&bytes), "Ubuntu\r\n");
    }

    #[test]
    fn utf16le_without_bom_is_decoded() {
        let mut bytes = Vec::new();
        for u in "Ubuntu".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_utf16_or_utf8(&bytes), "Ubuntu");
    }

    #[test]
    fn plain_utf8_is_passed_through() {
        assert_eq!(decode_utf16_or_utf8("Ubuntu".as_bytes()), "Ubuntu");
    }
}
