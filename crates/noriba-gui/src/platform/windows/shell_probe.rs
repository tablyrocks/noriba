//! #359: the Windows shell probe (PATH search + WSL registry).

use std::path::{Path, PathBuf};

use super::wsl_registry::count_distributions;
use crate::shell_probe::{ShellProbe, find_on_path};
use crate::state::shell_choice::ShellAvailability;

/// Windows probe: PowerShell 5 / 7 by file lookup, WSL by registered distributions.
pub struct WindowsShellProbe;

impl ShellProbe for WindowsShellProbe {
    fn probe(&mut self) -> ShellAvailability {
        // The Microsoft Store PowerShell 7 `pwsh.exe` in `WindowsApps` is an App
        // Execution Alias reparse point that `metadata` / `Path::exists` cannot
        // follow, so only `symlink_metadata` sees it.
        let exists = |p: &Path| std::fs::symlink_metadata(p).is_ok();
        // The spawn searches the PATH portable-pty rebuilds from the registry, not this process's own.
        let path_var = noriba_pty::child_base_env("PATH")
            .or_else(|| std::env::var_os("PATH"))
            .unwrap_or_default();
        let system_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let ps5_home = system_root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let ps5 = exists(&ps5_home) || find_on_path("powershell.exe", &path_var, &exists);
        let ps7 = find_on_path("pwsh.exe", &path_var, &exists);
        let wsl = count_distributions() > 0;
        ShellAvailability {
            ps5: Some(ps5),
            ps7: Some(ps7),
            wsl: Some(wsl),
        }
    }
}
