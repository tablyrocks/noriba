# noriba v0.4.5 Manual QA Checklist

Reference: `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §3.11 (v0.4.5 codebase refactoring)

Run against a `cargo run -p noriba-gui` build on Windows 11 / Windows 10 with PowerShell 5, PowerShell 7, and WSL installed.

**Purpose:** Verify the v0.4.5 codebase refactoring introduced ZERO behavioral changes. Every item must behave identically to v0.4.4.

---

## Test Environment & Preconditions

- **OS**: Windows 11 / Windows 10 (22H2+)
- **Shells**: PowerShell 7 (`pwsh`), Windows PowerShell 5.1 (`powershell`), WSL (`bash` / `zsh`)
- **Setup**:
  - Build: `cargo build --release -p noriba-gui`
  - Launch: `cargo run --release -p noriba-gui`

---

## Manual QA Checklist

- [x] **1. Window launch:** window appears at last-saved geometry with correct title bar; no visual glitch on first frame.
- [x] **2. Shell spawn:** `Ctrl+Shift+T` → ShellPicker → PowerShell 7 launches; type `echo hello`, Enter → prints `hello`; repeat for WSL (Ubuntu) if installed.
- [x] **3. Project CRUD:** sidebar ⋯ → New Project → enter name → OK → project appears at top, auto-expanded. Rename via ProjectHeaderBar pencil icon; Delete confirms and cascades child terminals.
- [x] **4. Terminal Settings modal:** `Ctrl+,` → change font size, theme (Dracula → Nord), cursor to Underscore, blink off, Bell to Visual-only → apply reflects in every open terminal; close, reopen settings → values persisted.
- [x] **5. Preview carousel:** with 3+ terminals open, click PreviewCard → main terminal switches; arrow key navigation cycles through.
- [x] **6. External file D&D:** drag a file from Explorer onto the main terminal body → absolute path pasted (quoted if it contains spaces). WSL D&D translation toggle honored.
- [x] **7. Bell notification:** in an inactive terminal run `printf '\a'` (or PowerShell `[char]7`) → tab bell badge appears, taskbar flashes if minimized, MessageBeep audible per BellStyle. Activate terminal → badge clears.
- [x] **8. Exit confirmation:** click window ✕ with 2+ terminals open → ExitApp confirm modal appears; Cancel keeps window; Confirm exits cleanly (no panic, no hang).

All 8 items PASS ⇒ v0.4.5 refactoring is behaviorally identical to v0.4.4.

---

## Sign-off

- **QA date**: `2026-09-21`
- **Tester**: `yoichiro`
- **Build tag**: `HEAD (feature/v0.4.5-refactoring)`
- **Failures**: `None`
- **Result**: **Passed (All 8 items LGTM by yoichiro)**
