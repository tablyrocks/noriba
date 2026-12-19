# noriba v0.4.4 Manual QA Checklist

Reference: [`docs/superpowers/specs/2026-09-20-noriba-v0.4.4-bell-notification-design.md`](../../superpowers/specs/2026-09-20-noriba-v0.4.4-bell-notification-design.md) §6.3

Run against a `cargo run -p noriba-gui` and `cargo run -p noriba-gallery` build on Windows 11 / Windows 10 with PowerShell 5, PowerShell 7, and WSL installed.

---

## Test Environment & Preconditions

- **OS**: Windows 11 / Windows 10 (22H2+)
- **Shells**: PowerShell 7 (`pwsh`), Windows PowerShell 5.1 (`powershell`), WSL (`bash` / `zsh`)
- **Setup**:
  - Launch noriba: `cargo run -p noriba-gui`
  - Ensure audio output device is enabled (for audible bell tests)
  - Default settings start with `bell = "all"` in `%APPDATA%\noriba\settings.toml` (or fallback default)

---

## Manual QA Test Cases

### QA-1: Active Terminal Bell under `All` (アクティブターミナルでのベル - All)
- **Settings**: Terminal Settings modal → `Bell: All (Sound+Flash)` (Default).
- **Procedure**:
  1. In the active/focused terminal, trigger the bell character:
     - PowerShell: `[char]7` or `Write-Host ([char]7)`
     - WSL: `echo -e "\a"` or `printf '\a'`
- **Expected Behavior**:
  - [x] System beep sound (`MessageBeep(MB_OK)`) plays immediately.
  - [x] Active terminal grid area flashes with a 120ms semi-transparent white overlay (`#FFFFFF` with 0.20 alpha fading to 0.0).
  - [x] Flash overlay smoothly animates and disappears without residual artifacts or screen corruption.
  - [x] No unread bell icon appears on the Sidebar row or PreviewCard for this active terminal.

---

### QA-2: Active Terminal Bell under `Audible` (アクティブターミナルでのベル - Audible)
- **Settings**: Terminal Settings modal (`Ctrl+,`) → Switch Bell Notification to `Bell: Audible (Sound)` → Click Save.
- **Procedure**:
  1. In the active terminal, execute `[char]7` (PowerShell) or `echo -e "\a"` (WSL).
- **Expected Behavior**:
  - [x] System beep sound plays cleanly.
  - [x] **NO visual flash** occurs in the terminal grid area.
  - [x] No unread bell icon appears on Sidebar or PreviewCard.

---

### QA-3: Active Terminal Bell under `Visual` (アクティブターミナルでのベル - Visual)
- **Settings**: Terminal Settings modal (`Ctrl+,`) → Switch Bell Notification to `Bell: Visual (Flash)` → Click Save.
- **Procedure**:
  1. In the active terminal, execute `[char]7` (PowerShell) or `echo -e "\a"` (WSL).
- **Expected Behavior**:
  - [x] Active terminal grid area flashes with the 120ms white overlay fade.
  - [x] **NO system beep sound** plays (silent visual alert).
  - [x] No unread bell icon appears on Sidebar or PreviewCard.

---

### QA-4: Active Terminal Bell under `Off` (アクティブターミナルでのベル - Off)
- **Settings**: Terminal Settings modal (`Ctrl+,`) → Switch Bell Notification to `Bell: Off` → Click Save.
- **Procedure**:
  1. In the active terminal, execute `[char]7` (PowerShell) or `echo -e "\a"` (WSL).
- **Expected Behavior**:
  - [x] **NO system beep sound** plays.
  - [x] **NO visual flash** occurs in the terminal grid area.
  - [x] Terminal operates completely silently without disruption.

---

### QA-5: Inactive Terminal Bell under `All` / `Visual` (非アクティブターミナルでのベル)
- **Settings**: Terminal Settings modal → `Bell: All (Sound+Flash)` or `Bell: Visual (Flash)`.
- **Preconditions**: At least 2 terminals (Terminal A and Terminal B) in noriba. Terminal B is currently focused.
- **Procedure**:
  1. In Terminal B, run a delayed bell command:
     - PowerShell: `powershell -Command "Start-Sleep -Seconds 2; [char]7"`
     - WSL: `sleep 2; echo -e "\a"`
  2. Immediately switch focus to Terminal A (via mouse click or `Alt+1`).
  3. Wait 2 seconds for Terminal B's command to trigger BEL.
- **Expected Behavior**:
  - [x] If set to `All`, system beep sound plays; if set to `Visual`, no sound plays.
  - [x] Active Terminal A does **NOT** flash (visual flash is scoped to the bell's source terminal).
  - [x] Amber bell icon (`IconName::Bell`, `#F59E0B`) appears on Terminal B's row in the Sidebar at the right edge.
  - [x] Sidebar row text layout reserves 20px for the bell icon so terminal name middle-elision does not overlap with the icon.
  - [x] Amber bell icon appears in Terminal B's `PreviewCard` header in the carousel (between the title and close `✕` button).
  - [x] If Terminal B is also in DEAD state, the unread bell icon and DEAD badge coexist cleanly without layout breaking.

---

### QA-6: Unread Bell Clear upon Focusing Inactive Terminal (未読ベルのクリア)
- **Preconditions**: Terminal B has an active unread bell indicator (amber bell icon visible on Sidebar and PreviewCard).
- **Procedure & Sub-cases**:
  1. **Sub-case A (Sidebar click)**: Click Terminal B's row in the Sidebar to activate it.
  2. Re-trigger background bell on Terminal B.
  3. **Sub-case B (PreviewCard click)**: Click Terminal B's `PreviewCard` in the carousel to activate it.
  4. Re-trigger background bell on Terminal B.
  5. **Sub-case C (Keyboard navigation)**: Press `Alt+1..9` or `Alt+←/→` to navigate to and focus Terminal B.
  6. Re-trigger background bell on Terminal B.
  7. **Sub-case D (Close terminal)**: Click the close (`✕`) button on Terminal B's PreviewCard to close it.
- **Expected Behavior**:
  - [x] In Sub-cases A, B, and C: The moment Terminal B becomes active, the amber bell icon immediately disappears from both the Sidebar row and the PreviewCard header.
  - [x] In Sub-case D: Closing Terminal B removes it cleanly from `unread_bells` without stale indicator or state leak.

---

### QA-7: Taskbar Flash when Window is Inactive / Minimized (ウィンドウ非アクティブ時のタスクバー点滅)
- **Settings**: Terminal Settings modal → `Bell: All` or `Bell: Visual`.
- **Procedure**:
  1. In any terminal, execute a delayed bell command:
     - PowerShell: `powershell -Command "Start-Sleep -Seconds 3; [char]7"`
     - WSL: `sleep 3; echo -e "\a"`
  2. Immediately switch to another application (e.g. browser, Explorer) or minimize the noriba window.
  3. Wait 3 seconds for the bell to fire in the background.
- **Expected Behavior**:
  - [x] Windows Taskbar button for noriba begins flashing (`FlashWindowEx` with `FLASHW_ALL | FLASHW_TIMERNOFG`).
  - [x] Clicking the taskbar button or activating the noriba window brings it to foreground and **immediately stops** the taskbar flashing.
  - [x] If the bell occurred in an inactive terminal, the unread bell icon is visible on Sidebar & PreviewCard upon restoration.

---

### QA-8: Terminal Settings Modal Layout & Controls (Settings Modal の 2 カラム配置・操作)
- **Procedure**:
  1. Press `Ctrl+,` or click the ⚙ (gear) icon in the sidebar header to open Terminal Settings.
  2. Inspect modal dimensions and layout:
     - [x] Modal dimensions remain strictly **540 × 520 DIP** (no vertical height increase or clipping).
     - [x] Bottom section (y: 386–440) displays a balanced 2-column layout:
       - Left column (width 230px): Drag & Drop (`WSL Path Translation: Enabled / Disabled`)
       - Right column (width 230px): Bell Notification (`Bell: All (Sound+Flash)`)
  3. **Mouse Interaction**:
     - [x] Click the Bell Notification button repeatedly.
     - [x] Verify mode cycles through all 4 states in order:
       `All (Sound+Flash)` → `Audible (Sound)` → `Visual (Flash)` → `Off` → `All (Sound+Flash)`.
  4. **Keyboard Interaction**:
     - [x] Press `Tab` until the Bell Notification button is focused (blue focus ring / border visible).
     - [x] Press `←` and `→` arrow keys: cycles backward and forward through the 4 modes.
     - [x] Press numeric keys:
       - `1`: Directly sets `All (Sound+Flash)`.
       - `2`: Directly sets `Audible (Sound)`.
       - `3`: Directly sets `Visual (Flash)`.
       - `4`: Directly sets `Off`.
  5. **Persistence**:
     - [x] Select `Bell: Visual (Flash)`, click `Save`.
     - [x] Modal closes cleanly.
     - [x] Inspect `%APPDATA%\noriba\settings.toml` and confirm `bell = "visual"` is persisted under `[terminal]`.
     - [x] Reopen Terminal Settings modal (`Ctrl+,`) and confirm `Bell: Visual (Flash)` is displayed.
     - [x] Restart noriba and confirm `bell = "visual"` setting is retained.

---

### QA-9: `noriba-gallery` Visual Inspection (ギャラリー表示検証)
- **Procedure**:
  1. Run `cargo run -p noriba-gallery`.
  2. Inspect each section:
  - **Primitives / Icons**:
    - [x] Locate `IconName::Bell` in the icon showcase grid.
    - [x] Renders Material Symbols notification bell glyph (`\u{e7f4}`) crisply.
  - **Widgets**:
    - [x] Inspect `TerminalListItem` with unread bell: amber `#F59E0B` bell icon positioned at the right edge, text middle-elision respects the 20px margin.
    - [x] Inspect `PreviewCard` with unread bell: amber bell icon positioned in the header to the left of the close button.
    - [x] Verify coexistence with `DEAD` badge without overlap.
  - **Modals (Terminal Settings Mockup)**:
    - [x] Inspect Terminal Settings modal preview: 540 × 520 DIP frame.
    - [x] 2-column bottom layout displays Drag & Drop on the left and Bell Notification on the right.
    - [x] Clicking or cycling the Bell Notification widget updates its label accurately.

---

## Sign-off

- **QA date**: `2026-09-21`
- **Tester**: `yoichiro`
- **Build tag**: `HEAD (feature/v0.4.4-bell-notification)`
- **Failures**: `None`
- **Result**: **Passed (All 9 items LGTM by yoichiro)**
