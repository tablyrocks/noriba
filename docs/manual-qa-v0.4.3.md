# noriba v0.4.3 Manual QA Checklist

Reference: [`docs/superpowers/specs/2026-09-19-noriba-v0.4.3-terminal-naming-design.md`](superpowers/specs/2026-09-19-noriba-v0.4.3-terminal-naming-design.md) §6.3

Run against a `cargo run -p noriba-gui` build on Windows 11 with PowerShell 5, PowerShell 7, and at least one WSL distribution installed.

## Baseline behavior (existing rules — regression prevention)

- [ ] **1. Initial display**: Launching a fresh PowerShell shows the last folder name of the initial cwd (typically the user's home directory basename) in the Sidebar row, PreviewCard header, and MainTerminal name pill.
- [ ] **2. Normal `cd`**: `cd projects\noriba` updates all three UI surfaces to `noriba` within one frame.
- [ ] **3. Root `cd`**: `cd C:\` shows `C:\` (not `/` or empty).
- [ ] **4. Manual title**: `title my-task` (PowerShell) or `printf '\e]0;my-task\a'` (WSL bash) changes the display name to `my-task`.
- [ ] **5. Title then cd**: After setting a manual title, `cd ..` overrides the title with the new folder basename.
- [ ] **6. WSL root and home**: In a WSL session, `cd /` shows `/`; `cd ~` shows the user's Linux username.
- [ ] **7. Restore**: Close the app, reopen — `workspace.toml`-restored terminals show their previously synced names.

## v2 additions (Draft v2 features)

- [ ] **8. Spawn plant — no flash of empty**: Press `Ctrl+Shift+T`, pick any shell. Between the click and the first shell prompt, the Sidebar row / PreviewCard / name pill must show a non-empty name (basename of the spawn cwd, or the shell product name). No visible empty-string frame.
- [ ] **8b. Path-like title suppression (Draft v2 QA fix)**: After closing noriba with an open terminal in a project cwd, reopen noriba. The restored terminal must show the cwd basename (e.g. `noriba`) in Sidebar / PreviewCard / name pill immediately — NOT the shell's exe path (`...\pwsh.exe`, `...\wsl.exe`).
- [ ] **9. Shell display-name fallback**: Launch a shell configured with `-NoProfile` (PowerShell) or an empty `.bashrc` (WSL) that emits NO OSC 0/2/7 during startup. The name must read `PowerShell 5`, `PowerShell 7`, `WSL`, or `WSL (<distro>)` — never `""` or `"shell"`.
- [ ] **10. CloseTerminal modal fallback**: With the same OSC-silent shell from #9 as the active terminal, press `Ctrl+W`. The confirmation modal reads `Close "PowerShell 7"?` (or the matching product name) — NOT `Close "shell"?`.
- [ ] **11. Restore reveals cwd basename**: Manually edit `%APPDATA%\noriba\workspace.toml` so a terminal has `cwd = "C:\\projects\\noriba"` and `name = ""` (simulating a legacy or hand-edited entry). Relaunch — the terminal shows `noriba` in the Sidebar / PreviewCard immediately, before the shell finishes starting.

## Regression sweeps

- [ ] **12. Rapid `cd`**: In one shell run `cd a; cd b; cd c` where each is a real directory. UI must land on `c` without flicker.
- [ ] **13. UNC path**: `cd \\wsl$\Ubuntu\home\<user>` (Windows) shows the deepest folder name (typically the username).
- [ ] **14. Multiple projects / terminals**: Have >= 2 projects with >= 2 terminals each. `cd` in one terminal must not affect other terminals' names.
- [ ] **15. Dead session + name preservation**: Cause a shell crash (`exit 1`). The DEAD-badged terminal keeps its last known name in Sidebar and Toast (`WARN noriba` etc.).
- [ ] **16. workspace.toml round-trip**: Names/cwd persist over close/reopen (verify by inspecting `%APPDATA%\noriba\workspace.toml`).

## Sign-off

- QA date: `YYYY-MM-DD`
- Tester: `<name>`
- Build tag: `<git rev>`
- Failures: `<list any items above that FAILED>`
