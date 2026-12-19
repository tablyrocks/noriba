# noriba v0.4.6 Manual QA Checklist

**Target build:** `feature/v0.4.6-shell-integration` branch, `cargo build --release -p noriba-gui`
**Baseline for perf comparison:** git tag `v0.4.5` (`git checkout v0.4.5 && cargo build --release -p noriba-gui`)
**Test environment:** Windows 11 or Windows 10 22H2, WSL2 with Ubuntu (or user's default distro)

## Functional (12 items)

- [ ] **QA-1**: Launch noriba with a PowerShell 5 session. Execute `sleep 6; echo done`. Switch to another terminal (or another window) while it runs. When it finishes, verify:
  - Toast appears bottom-right: `✓ <terminal-name> — sleep 6; echo done (exit 0 in 6s)` (or similar)
  - Taskbar button flashes (`FlashWindowEx`) if noriba is not the foreground window
  - Sidebar spinner clears
  - Clicking the toast card selects the terminal **and dismisses that toast** (2026-09-23 revision)
  - Clicking `[✕]` dismisses only that toast (terminal remains inactive)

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

## WSL rcfile flow (12 items) — 2026-09-23 补正

Added per `docs/superpowers/specs/2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md`
to verify that WSL shell integration no longer leaves installer entries in
shell history and no longer echoes at the prompt.

Preflight: after `cargo build --release -p noriba-gui`, verify
`%LOCALAPPDATA%\noriba\wsl-hook\bash-rcfile.sh` and `...\wsl-hook\zdotdir\.zshrc`
exist and contain the expected `_noriba_bash_precmd` / `_noriba_zsh_precmd`
functions.

- [ ] **QA-16**: Launch a WSL bash terminal via `Ctrl+Shift+T` → WSL. Observe the
  first frame carefully: **no installer text is visible at the prompt** at any point
  (previously the installer was echoed and then hidden by `clear`).

- [ ] **QA-17**: In that WSL bash terminal, run `history 5`. Verify the installer
  script is **not** in the shown entries. `~/.bash_history` (viewed via `cat`)
  also must not contain any line beginning with `_noriba_bash_preexec` or the
  wrapper's shell dispatch text.

- [ ] **QA-18**: Verify user `~/.bashrc` customisations still apply: prompt (`PS1`)
  is the user's own with the OSC 133 A/B wrap around it; aliases defined in
  `~/.bashrc` (e.g. `alias ll='ls -la'`) work; PATH additions from `~/.bashrc`
  are effective (`which <user-installed-cmd>` succeeds).

- [ ] **QA-19**: Launch a WSL zsh terminal (requires zsh installed and
  `/etc/passwd` login shell = `/usr/bin/zsh` or similar). Observe: **no installer
  text is visible at the prompt** at any point.

- [ ] **QA-20**: In that WSL zsh terminal, run `fc -l -20`. Verify the installer
  is not in the shown entries. `cat ~/.zsh_history` also must not contain any
  `_noriba_zsh_` function definition or the wrapper's `case "$SHELL_PATH"`
  text.

- [ ] **QA-21**: Verify `$ZDOTDIR` inside the running zsh is `$HOME`, NOT the
  noriba hook dir: `echo $ZDOTDIR` prints something like `/home/yoichiro`. This
  is the critical guarantee that oh-my-zsh's `$ZSH=$ZDOTDIR/.oh-my-zsh` resolves
  correctly.

- [ ] **QA-22**: Verify oh-my-zsh / user `~/.zshrc` customisations still apply:
  configured theme is used, plugins load, aliases work.

- [ ] **QA-23**: **Unknown login shell** — temporarily change your WSL login
  shell to fish (`chsh -s $(which fish)`), or point at any non-bash/non-zsh
  binary. Launch a WSL terminal from noriba. Verify:
  - A **one-line warning** appears at the very top: `noriba: shell integration not supported for fish; running plain shell`
  - fish (or the other shell) starts normally after the banner
  - No installer text is echoed, no history entry is added
  - Restore login shell to bash/zsh after the test.

- [ ] **QA-24**: **Restore cwd through the rcfile flow** — with `settings.toml`
  workspace persistence enabled, open a WSL terminal, `cd /tmp/some-dir`, close
  noriba. Reopen noriba. Verify the WSL terminal restores at `/tmp/some-dir`
  (this proves `--cd <path>` propagates through the new argv layout that adds
  `--exec sh -c ...` at the tail).

- [ ] **QA-25**: **Integration disabled** — set `%APPDATA%\noriba\settings.toml`
  `[shell_integration] enabled = false`. Restart noriba. Launch WSL. Verify:
  - Terminal comes up on the plain login shell (no `--exec sh -c` in argv,
    check via `ps -ef` from inside WSL)
  - No `bash-rcfile.sh` or `zdotdir/.zshrc` is re-created if you deleted them
    before starting (the app skips the writer when integration is off)
  - Reset `enabled = true` before continuing.

- [ ] **QA-26**: **CLI `--no-shell-integration`** — with `enabled = true`, launch
  noriba as `cargo run -p noriba-gui -- --no-shell-integration`. Verify the same
  behavior as QA-25 for a fresh WSL spawn (login shell direct, no rcfile
  wrapper).

- [ ] **QA-27**: **Idempotent hook write** — note the mtime of
  `%LOCALAPPDATA%\noriba\wsl-hook\bash-rcfile.sh` (right-click → Properties).
  Restart noriba twice. Verify the mtime does **not** change between restarts
  (the `write_if_changed` guard is working). Now manually edit the file
  (`echo tampered > ...`), restart noriba, and verify the file's content is
  restored to the canonical form (starts with `# noriba WSL hook (bash)`).

## Toast dismiss UX (1 item) — 2026-09-23 revision

- [ ] **QA-28**: **Toast card click activates AND dismisses** — trigger a
  completion toast (e.g. `sleep 6; echo done` in an inactive PowerShell
  terminal). Once the toast appears, click the toast card body (not the `[✕]`
  button). Verify:
  - The referenced terminal becomes the active terminal
  - **That specific toast disappears** from the bottom-right stack
  - Any other unrelated toasts remain visible
  - Also confirm the negative case: activating the same terminal via the
    Sidebar row click, PreviewCard click, or `Alt+N` shortcut does **not**
    dismiss the toast (crash cards' Reconnect/Delete affordances must
    remain reachable after peeking).

## Sign-off

- [ ] All 28 items pass (15 baseline + 12 rcfile + 1 toast dismiss)
- [ ] Screenshot of Task Manager for QA-15 attached (comment on the PR / issue)
- [ ] Any deviations noted with reproduction steps
