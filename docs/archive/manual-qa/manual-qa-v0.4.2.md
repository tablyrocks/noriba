# noriba v0.4.2 Manual QA Checklist

**Test Environment:**
- OS: Windows 11 / Windows 10
- Shells: PowerShell 7 (`pwsh`), Windows PowerShell 5.1 (`powershell`), WSL bash

**Feature:** Session crash recovery & notification UX (abnormal process exit handling, `DEAD` badge on PreviewCard, persistent Toast notification with Reconnect / Delete / Dismiss CTAs, scrollback preservation with reconnection banner, background crash alerts, multi-toast stacking).

**Design:** [`docs/superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md`](../../superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md)

---

## Preconditions & General Setup

1. Build and run the latest GUI binary:
   ```powershell
   cargo run -p noriba-gui
   ```
2. Ensure at least one terminal is running in a default project.
3. Test with both PowerShell 7 (`pwsh`) and Windows PowerShell 5.1 (`powershell`), or WSL where applicable.

---

## Test Scenarios

### QA-1: Clean Exit Immediate Close (正常終了・即座クローズ)

**Preconditions:**
- noriba is running with an active terminal session.

**Procedure:**
1. Focus the active terminal.
2. Enter command `exit 0` (or simply `exit`) and press `Enter`.

**Expected Behavior:**
- [ ] Process exits cleanly with return code 0.
- [ ] Active terminal closes immediately.
- [ ] Corresponding PreviewCard in the carousel is removed without delay.
- [ ] No crash toast notification appears at the bottom-right corner.
- [ ] If another terminal exists, focus transfers cleanly; if it was the last terminal in the project, the default empty state or fallback handling applies.

---

### QA-2: Abnormal Exit in Active Terminal (異常終了・アクティブターミナル)

**Preconditions:**
- noriba is running with an active terminal session.
- Terminal output contains visible commands and logs (e.g. run `dir` or `Get-Process`).

**Procedure:**
1. In `pwsh` or `powershell`, enter `exit 1` and press `Enter`.

**Expected Behavior:**
- [ ] Terminal buffer output remains completely intact and scrollable (no blank screen, no cleared history).
- [ ] A red "DEAD" badge appears on the corresponding `PreviewCard` to the left of the close (`✕`) button.
- [ ] A persistent toast notification card appears at the bottom-right corner of the window.
- [ ] Toast notification content:
  - [ ] Warning icon and terminal title.
  - [ ] Subtitle: `Process exited with code 1`.
  - [ ] Action buttons: `[ Reconnect ]`, `[ Delete ]`, and `[ ✕ ]` (dismiss) button.
- [ ] Toast persists indefinitely (does not auto-dismiss after a timer).
- [ ] Key inputs typed into the dead terminal are safely ignored (no characters sent to nonexistent process, no crashes).
- [ ] Standard window shortcuts (e.g., `Ctrl+,`, `Ctrl+Shift+T`, `Alt+1..9`) continue to function.

---

### QA-3: Reconnect from Toast Notification (トーストからの再接続)

**Preconditions:**
- A terminal is in the `DEAD` state following QA-2, with its toast notification visible.
- Previous output and scrollback history are visible in the terminal buffer.

**Procedure:**
1. Click the `[ Reconnect ]` button on the toast notification.

**Expected Behavior:**
- [ ] The toast notification card immediately disappears.
- [ ] The terminal buffer preserves the existing scrollback history and appends a separator banner:
  ```
  --- [Session Reconnected] ---
  ```
- [ ] A fresh shell process is spawned with the same shell specification and working directory (`cwd`).
- [ ] A new interactive shell prompt appears beneath the separator banner.
- [ ] The "DEAD" badge disappears from the `PreviewCard`.
- [ ] Keyboard input functions normally (e.g., typing commands like `dir` executes as expected).

---

### QA-4: Immediate Delete from Toast Notification (トーストからの即座削除)

**Preconditions:**
- noriba is running with a terminal session.
- Cause the terminal to exit abnormally (run `exit 1`).
- The crash toast notification is displayed with `[ Reconnect ]`, `[ Delete ]`, and `[ ✕ ]` buttons.

**Procedure:**
1. Click the `[ Delete ]` button directly on the toast notification.

**Expected Behavior:**
- [ ] The toast notification immediately disappears.
- [ ] The terminal and its `PreviewCard` are immediately closed and removed.
- [ ] No confirmation modal dialog is displayed (bypass confirmation for dead sessions via Delete CTA).
- [ ] Remaining terminals and layout re-flow smoothly.

---

### QA-5: Dismiss Toast Notification (トーストのDismiss / ✕ ボタン)

**Preconditions:**
- Cause an active terminal to exit abnormally (run `exit 1`).
- The crash toast notification is displayed.

**Procedure:**
1. Click the `[ ✕ ]` (dismiss) button on the top-right of the toast card.
2. Verify the terminal state and `PreviewCard`.
3. Click the `✕` close button on the `PreviewCard` of the dead terminal.

**Expected Behavior:**
- [ ] Clicking `[ ✕ ]` on the toast closes and dismisses the toast notification.
- [ ] The terminal remains in the `DEAD` state with screen buffer and logs preserved.
- [ ] The red "DEAD" badge remains visible on the `PreviewCard`.
- [ ] Clicking the `PreviewCard`'s `✕` button properly opens the standard Close Terminal confirmation modal dialog.
- [ ] Confirming the modal closes and removes the terminal; canceling keeps the dead terminal intact.

---

### QA-6: Background Terminal Crash Notification (バックグラウンドターミナルのクラッシュ通知)

**Preconditions:**
- Open at least two terminals (Terminal A and Terminal B) in noriba.
- Terminal B is currently focused.

**Procedure:**
1. In Terminal B, enter:
   ```powershell
   powershell -Command "Start-Sleep -Seconds 2; exit 2"
   ```
2. Immediately switch to Terminal A (via mouse click or `Alt+1` / `Alt+2`).
3. Actively interact with Terminal A (e.g. type commands, scroll).
4. Wait for 2 seconds for Terminal B's sleep command to finish.

**Expected Behavior:**
- [ ] While continuing to work in Terminal A, a crash notification toast for Terminal B pops up at the bottom-right corner.
- [ ] Toast subtitle indicates `Process exited with code 2` and displays Terminal B's title.
- [ ] Terminal B's `PreviewCard` in the carousel updates with the red "DEAD" badge while remaining in the background.
- [ ] Terminal A's active focus and keyboard input are not interrupted or stolen.
- [ ] Clicking the body of the toast notification switches focus to Terminal B.

---

### QA-7: Multiple Crash Notifications Stack Display (複数クラッシュ通知のスタック表示)

**Preconditions:**
- Open at least 3 separate terminal sessions (Terminal 1, Terminal 2, Terminal 3).

**Procedure:**
1. In Terminal 1, run `powershell -Command "Start-Sleep -Seconds 1; exit 10"`.
2. In Terminal 2, run `powershell -Command "Start-Sleep -Seconds 2; exit 20"`.
3. In Terminal 3, run `powershell -Command "Start-Sleep -Seconds 3; exit 30"`.
4. Observe the bottom-right notification overlay area over the next 4 seconds.

**Expected Behavior:**
- [ ] As each terminal exits abnormally, a toast notification is added to the stack at the bottom-right corner.
- [ ] Toasts stack cleanly upward (bottom to top) with consistent spacing (`8px` gap, `16px` window margins).
- [ ] Up to 3 toast cards are displayed concurrently without visual clipping or overlap.
- [ ] Each toast card shows its respective terminal title, exit code (`10`, `20`, `30`), and independent action buttons (`[ Reconnect ]`, `[ Delete ]`, `[ ✕ ]`).
- [ ] Action buttons on each individual toast card operate exclusively on that specific terminal (e.g. clicking Reconnect on Toast 2 reconnects Terminal 2 without affecting Toast 1 or Toast 3).
- [ ] Dismissing or acting upon any toast cleanly reflows remaining toasts.
