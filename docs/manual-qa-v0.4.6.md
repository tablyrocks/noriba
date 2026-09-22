# noriba v0.4.6 Manual QA Checklist

**Target build:** `feature/v0.4.6-shell-integration` branch, `cargo build --release -p noriba-gui`
**Baseline for perf comparison:** git tag `v0.4.5` (`git checkout v0.4.5 && cargo build --release -p noriba-gui`)
**Test environment:** Windows 11 or Windows 10 22H2, WSL2 with Ubuntu (or user's default distro)

## Functional (12 items)

- [ ] **QA-1**: Launch noriba with a PowerShell 5 session. Execute `sleep 6; echo done`. Switch to another terminal (or another window) while it runs. When it finishes, verify:
  - Toast appears bottom-right: `✓ <terminal-name> — sleep 6; echo done (exit 0 in 6s)` (or similar)
  - Taskbar button flashes (`FlashWindowEx`) if noriba is not the foreground window
  - Sidebar spinner clears
  - Clicking the toast card selects the terminal
  - Clicking `[✕]` dismisses only that toast

- [ ] **QA-2**: Same as QA-1 with PowerShell 7 (`pwsh.exe`).

- [ ] **QA-3**: Same as QA-1 with WSL bash. Command: `sleep 6 && echo done`.

- [ ] **QA-4**: Same as QA-1 with WSL zsh in an Oh-My-Zsh environment. Command: `sleep 6 && echo done`.

- [ ] **QA-5**: PowerShell — run `while ($true) { Start-Sleep -Seconds 1 }` (interrupt with Ctrl+C after 10s). Verify:
  - Sidebar spinner ⏳ appears next to the terminal name for the whole run
  - PreviewCard overlay strip shows `⏳ while (True) ... (Ns)` (or similar)
  - MainTerminal header pill neighbour shows `⏳ Running — Ns`
  - Sidebar row label elision is consistent with no-badge terminals (minimal ~20px margin regression)

- [ ] **QA-6**: Same as QA-5 with WSL bash `while true; do sleep 1; done`.

- [ ] **QA-7**: PowerShell — run `1 / 0` (throws divide-by-zero). Verify:
  - Sidebar shows red ❌ badge next to the terminal name
  - PreviewCard shows red ❌ badge in header
  - Selecting the terminal (click or `Alt+N`) clears the badge

- [ ] **QA-8**: PowerShell — with only one terminal, active + foreground, run `sleep 6; echo done`. Verify:
  - NO toast appears (Q1 rule: active + foreground suppresses notification)
  - Overlay strip still shows the residual `✓ exit 0 in 6s` for ~3s

- [ ] **QA-9**: Edit `%APPDATA%\noriba\settings.toml`, add `[shell_integration]\nenabled = false`. Restart noriba. Launch PowerShell. Verify:
  - Prompt shows only the plain `PS C:\...>` — no OSC 7 title, no OSC 133 status
  - Sidebar name for the terminal falls back to the shell display name (`PowerShell 5`) since no title / cwd is tracked
  - No spinner, no failure badge, no completion toast

- [ ] **QA-10**: Reset `enabled = true`. Change `long_command_threshold_secs = 0`. Restart. Run `echo hi` in an inactive terminal. Verify a toast appears (threshold-free). Change to `long_command_threshold_secs = 999999`. Restart. Run `sleep 30 && echo done` in an inactive terminal. Verify NO toast.

- [ ] **QA-11**: Open `Ctrl+,` Terminal Settings modal. Verify the modal looks identical to v0.4.5: 2-column bottom row (Drag & Drop / Bell Notification), no new controls. Change a Bell Notification option and verify it still works (regression check).

- [ ] **QA-12**: Trigger a crash by killing the shell process externally (`taskkill /F /PID <pid>` for PowerShell). Also trigger a background completion in a different terminal. Verify:
  - Crash toast for the killed terminal appears with `[Reconnect] [Delete] [✕]`
  - Completion toast for the finished terminal appears with `[✕]` only
  - Both toasts stack together at bottom-right in creation order
  - Dismissing the completion toast does not remove the crash toast
  - Kill a shell in an inactive terminal and confirm the Sidebar DEAD badge displays as a static icon (does not react to click like a close button)

## Performance (3 items, v0.4.5 baseline comparison required)

Baseline procedure for QA-13/14/15:
1. `git worktree add ../noriba-v0.4.5-baseline v0.4.5`
2. `cd ../noriba-v0.4.5-baseline && cargo build --release -p noriba-gui`
3. In one terminal, run the baseline noriba (from `../noriba-v0.4.5-baseline`).
4. In another, run the v0.4.6 build (from the current worktree).
5. Compare visually / with Task Manager as the item requires.
6. `git worktree remove ../noriba-v0.4.5-baseline` when done.

- [ ] **QA-13**: **Large-output rendering** — In both v0.4.5 and v0.4.6 noriba, launch WSL bash and run `for i in $(seq 1 10000); do echo "line $i"; done`. Verify v0.4.6 rendering scrolls at least as smoothly as v0.4.5 (no perceptible stutter, no dropped frames during Running/Finished transitions, completion toast display does not block terminal rendering).

- [ ] **QA-14**: **DEBUG trap multiple-firing tolerance** — In WSL bash, run `for i in 1 2 3 4 5; do echo $i; sleep 0.1; done`. Verify:
  - No perceptible input lag or drawing delay
  - SessionStatus does not visibly chatter — the sidebar spinner stays on for the loop, then a single Finished residual appears
  - Only one completion toast fires (if the terminal was inactive and total time ≥ 5s)

- [ ] **QA-15**: **Idle CPU usage** — Open 3 terminals: 2 with `while true; do sleep 1; date; done` (constant Running state), 1 idle. Leave noriba window not minimized but not focused for 30 seconds. Open Task Manager and note `noriba.exe` CPU %. Repeat with v0.4.5 baseline. Verify the v0.4.6 value is within **+2 percentage points** of the v0.4.5 baseline (loose upper bound to absorb environmental noise).

## Sign-off

- [ ] All 15 items pass
- [ ] Screenshot of Task Manager for QA-15 attached (comment on the PR / issue)
- [ ] Any deviations noted with reproduction steps
