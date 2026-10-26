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

/// Runs a command with CREATE_NO_WINDOW and waits up to `timeout`.
fn run_command_with_timeout(mut cmd: Command, timeout: Duration) -> Option<std::process::Output> {
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());

    let child = cmd.spawn().ok()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let res = child.wait_with_output();
        let _ = tx.send(res);
    });

    match rx.recv_timeout(timeout) {
        Ok(Ok(output)) => {
            let _ = thread.join();
            Some(output)
        }
        _ => None,
    }
}
