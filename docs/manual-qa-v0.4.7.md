# noriba v0.4.7 Manual QA Checklist

**Version target:** v0.4.7
**Reviewer:** ___________
**Date:** YYYY-MM-DD
**Build:** commit `_______`
**Baseline:** v0.4.6 tag build for comparison rows (M1-M3).

Prerequisites:
- Windows 10 22H2 or Windows 11.
- A running app (`cargo run --release -p noriba-gui`).
- At least one PowerShell 7 terminal open in a project (for foreground tests).
- Task Manager or Process Explorer open (for measurement rows).

## Functional (12 items)

- [ ] **QA-1 Blink at normal cadence.** Type a few characters. Cursor blinks at approximately 400 ms cadence. Expected: PASS.
- [ ] **QA-2 Focus loss → hollow + park.** Click a non-noriba window. Cursor immediately becomes a 1-DIP hollow rectangle. It does NOT blink. Expected: PASS.
- [ ] **QA-3 Focus regain → filled + blink.** Click back into noriba. Cursor immediately becomes filled and resumes blinking. Expected: PASS.
- [ ] **QA-4 Minimize keeps PTY output.** Start `ping -t 8.8.8.8` in noriba, minimize the window, wait 10 seconds, restore. The scrollback contains ~10 new ping response lines that arrived during minimize. Expected: PASS.
- [ ] **QA-5 Crash notification survives minimize.** In one terminal, run `Get-Process noriba | Stop-Process` (from within a nested PowerShell, or `kill` the shell PID from bash) → then minimize before it lands. Restore. The crash toast is visible in the bottom-right corner. Expected: PASS.
- [ ] **QA-6 OSC 133 completion toast survives minimize.** Run `sleep 3; exit 1` (or PS equivalent `Start-Sleep 3; exit 1`), immediately minimize. When 3 seconds elapse, taskbar entry flashes AND on restore the completion toast is stacked bottom-right. Expected: PASS.
- [ ] **QA-7 Modal open → blink park.** Open Terminal Settings (`Ctrl+,`). Cursor freezes in its off phase (not visible) while the modal is open. Close the modal. Cursor resumes blinking normally. Expected: PASS.
- [ ] **QA-8 cursor_blinking=false → thread park.** Terminal Settings → Cursor → Blinking OFF. Apply. Open Process Explorer, filter to noriba threads. The blink-tick thread (the one that repeatedly wakes at ~400 ms cadence) shows 0 CPU% and 0 context switches per second. Expected: PASS.
- [ ] **QA-9 cursor_blinking=true → thread wake.** Terminal Settings → Cursor → Blinking ON. Apply. Blink resumes; the same thread now shows periodic activity in Process Explorer. Expected: PASS.
- [ ] **QA-10 Empty state → blink park.** Close every terminal in every project (Ctrl+Shift+Delete for each, or delete each project). The MainTerminal area shows the Empty placeholder. Process Explorer: blink thread parked (0 CPU%). Expected: PASS.
- [ ] **QA-11 Empty → non-Empty → blink wake.** From Empty state, spawn a new terminal (Ctrl+Shift+T → PS7). Cursor appears and blinks. Process Explorer: blink thread active again. Expected: PASS.
- [ ] **QA-12 Opt-out defer disabled.** Edit `%APPDATA%\noriba\settings.toml` — set `[power] battery_defer_background_ticks = false`. Restart noriba. On a laptop, unplug AC and click another window. Task Manager shows the noriba spinner-tick behavior is at the same cadence as when plugged in (i.e., NOT throttled to 500 ms). Requires a laptop OR a workstation that can be forced to Battery via Windows power APIs. Expected: PASS.

## Measurement (3 items, v0.4.6 baseline comparison)

Instructions:
1. Build the v0.4.6 tag: `git worktree add ../noriba-v0.4.6 v0.4.6 && cd ../noriba-v0.4.6 && cargo build --release -p noriba-gui`
2. Build the current branch: `cargo build --release -p noriba-gui`
3. Run each build back-to-back on the same machine, in the same window state, with the same terminals open. Record CPU% as Task Manager 60-second averages.

- [ ] **QA-M1 Foreground idle CPU.** Foreground, one PS7 terminal at the prompt, cursor blinking, no Running command. v0.4.6 baseline: ____%. v0.4.7: ____%. Expected: same order of magnitude or lower. PASS/FAIL: ___.
- [ ] **QA-M2 Minimized CPU (no Running).** Minimized, one PS7 terminal at the prompt (no active command). v0.4.6 baseline: ____%. v0.4.7: ____%. Expected: **clearly lower** — this is the main win. PASS/FAIL: ___.
- [ ] **QA-M3 Minimized Present frequency.** Minimized, no Running command. Attach `dxdiag` or query `RenderSurface::present_count` via a `cargo test` runner over 60 seconds. v0.4.6 baseline: ~____ Present/sec. v0.4.7: **0 Present/sec**. PASS/FAIL: ___.

## Sign-off

- Total functional pass: ___/12
- Total measurement pass: ___/3
- Regressions observed: __________________________________
- Notes: ____________________________________________________

Reviewer signature: ___________________ Date: __________
