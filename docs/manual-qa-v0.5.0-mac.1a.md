# Manual QA — v0.5.0-mac.1a (macOS Foundation, Windows non-regression)

**Build:** `cargo build -p noriba-gui --release` on branch `feature/mac-1a-foundation`
**Pre-condition:** an existing v0.4.11 `%APPDATA%\noriba\settings.toml` and `workspace.toml` with ≥ 2 projects / ≥ 3 terminals (PS5, PS7, WSL), and ≥ 1 file under `%APPDATA%\noriba\crash-reports\`.

## A. dirs migration — same paths as v0.4.11
- [ ] QA-1: Launch `target\release\noriba.exe`. All projects / terminals / sidebar width / window position from the existing workspace & settings are restored.
- [ ] QA-2: Terminal Settings (`Ctrl+,`) shows the previously saved font / color scheme (not defaults).
- [ ] QA-3: `noriba.exe --crash-reports` in PowerShell lists the existing reports.
- [ ] QA-4: Open a WSL terminal; run `true` → prompt returns, OSC 133 status label updates (hook files still found under `%LOCALAPPDATA%\noriba\wsl-hook\`).

## B. Shell launch non-regression
- [ ] QA-5: `+` button → ShellPicker shows PS 5 / PS 7 / WSL; click each → correct shell spawns.
- [ ] QA-6: `Ctrl+Shift+T` → picker focus is on the last spawned shell; digits 1 / 2 / 3 spawn PS5 / PS7 / WSL.
- [ ] QA-7: After deleting `workspace.toml`: `noriba.exe --shell powershell7` and `--shell wsl` each start the requested shell.
- [ ] QA-8: `noriba.exe --shell login` from PowerShell prints `noriba: --shell zsh is not available on this platform` (the exact format is `noriba: --shell {shell_display_name} is not available on this platform` from `validate_cli_shell` in `crates/noriba-gui/src/cli.rs`; the shell name resolves via `resolve_login_shell` [passwd → `$SHELL` → `/bin/zsh` fallback] so it is normally `zsh` on a plain PowerShell session, but may differ if `$env:SHELL` is set) and exits without opening a window; `echo $LASTEXITCODE` → `2`.
- [ ] QA-9: `noriba.exe --shell fish` starts normally with the config default (unknown values are ignored, as in v0.4.11).
- [ ] QA-10: With `[shell] kind = "login"` in `%APPDATA%\noriba\config.toml` and no workspace.toml, noriba starts PowerShell 5 (fallback) instead of failing.

## C. Defaults
- [ ] QA-11: With `[terminal.font]` removed from settings.toml, the terminal font is Cascadia Mono.

## D. Build gates (run in the worktree)
- [ ] QA-12: `cargo check-mac` → Finished, 0 warnings.
- [ ] QA-13: `cargo test --workspace` aggregate → failed=0, passed ≥ 1357.
- [ ] QA-14: The release `noriba.exe` launched from Explorer opens no extra console window (v0.4.9 GUI subsystem preserved).
