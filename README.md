# noriba

A Windows-native terminal application focused on high-quality session and project management, with macOS (Apple Silicon) support in development. Built with Rust — `windows-rs` / Direct2D on Windows, `objc2` / Metal / CoreText on macOS.

## Status

Currently at **v0.4.18** on Windows and **v0.5.0-mac.5b** on macOS (in development — the full multi-terminal GUI core, Cocoa UX, OS-level feature parity and rendering polish now run on Apple Silicon: Cmd shortcuts, the native menu bar, safe Cmd+Q, Finder drag-and-drop, persistence, zsh/bash shell integration, power-aware ticks, bell/Dock, crash reports, Metal partial redraw and occlusion-aware rendering; `.app` distribution arrives in v0.5.0-mac.6).

noriba is an active personal project being developed towards an open-source release. It has evolved beyond a single-session proof-of-concept into a multi-project, multi-terminal workspace with hardware-accelerated rendering, rich modal interactions, layout persistence, and desktop integration.

Authoritative roadmap & design docs:
- Roadmap: [`docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md`](docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md)
- Core Design: [`docs/superpowers/specs/2026-09-05-noriba-design.md`](docs/superpowers/specs/2026-09-05-noriba-design.md)
- UI Architecture (P0–P5): [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md)
- Developer Guide: [`CLAUDE.md`](CLAUDE.md)
- QA manifests (since v0.4.16): [`docs/qa/`](docs/qa/) — per-area `*.toml` items run by `cargo xtask qa`, with recorded results in [`docs/qa/results/`](docs/qa/results/)
- Manual QA Logs (through v0.5.0-mac.5b; kept as history): [`docs/manual-qa-v0.3.0.md`](docs/manual-qa-v0.3.0.md), [`docs/manual-qa-v0.3.3.md`](docs/manual-qa-v0.3.3.md), [`docs/manual-qa-v0.3.4.md`](docs/manual-qa-v0.3.4.md), [`docs/manual-qa-v0.3.5.md`](docs/manual-qa-v0.3.5.md), [`docs/manual-qa-v0.3.6.md`](docs/manual-qa-v0.3.6.md), [`docs/manual-qa-v0.3.7.md`](docs/manual-qa-v0.3.7.md), [`docs/manual-qa-v0.4.0.md`](docs/manual-qa-v0.4.0.md), [`docs/manual-qa-v0.4.1.md`](docs/manual-qa-v0.4.1.md), [`docs/manual-qa-v0.4.2.md`](docs/manual-qa-v0.4.2.md), [`docs/manual-qa-v0.4.3.md`](docs/manual-qa-v0.4.3.md), [`docs/manual-qa-v0.4.4.md`](docs/manual-qa-v0.4.4.md), [`docs/manual-qa-v0.4.5.md`](docs/manual-qa-v0.4.5.md), [`docs/manual-qa-v0.4.6.md`](docs/manual-qa-v0.4.6.md), [`docs/manual-qa-v0.4.7.md`](docs/manual-qa-v0.4.7.md), [`docs/manual-qa-v0.4.8.md`](docs/manual-qa-v0.4.8.md), [`docs/manual-qa-v0.4.9.md`](docs/manual-qa-v0.4.9.md), [`docs/manual-qa-v0.4.10.md`](docs/manual-qa-v0.4.10.md), [`docs/manual-qa-v0.4.11.md`](docs/manual-qa-v0.4.11.md), [`docs/manual-qa-v0.4.13.md`](docs/manual-qa-v0.4.13.md), [`docs/manual-qa-v0.4.14.md`](docs/manual-qa-v0.4.14.md), [`docs/manual-qa-v0.4.15.md`](docs/manual-qa-v0.4.15.md), [`docs/manual-qa-v0.5.0-mac.1a.md`](docs/manual-qa-v0.5.0-mac.1a.md), [`docs/manual-qa-v0.5.0-mac.1b.md`](docs/manual-qa-v0.5.0-mac.1b.md), [`docs/manual-qa-v0.5.0-mac.2.md`](docs/manual-qa-v0.5.0-mac.2.md), [`docs/manual-qa-v0.5.0-mac.3.md`](docs/manual-qa-v0.5.0-mac.3.md), [`docs/manual-qa-v0.5.0-mac.4.md`](docs/manual-qa-v0.5.0-mac.4.md), [`docs/manual-qa-v0.5.0-mac.5a.md`](docs/manual-qa-v0.5.0-mac.5a.md), [`docs/manual-qa-v0.5.0-mac.5b.md`](docs/manual-qa-v0.5.0-mac.5b.md)

## Key Features

- **macOS Support — in development (v0.5.0-mac.0 → mac.5b)**:
  - Apple Silicon build with AppKit (`NSWindow` / layer-hosted `CAMetalLayer`), a Metal renderer and CoreText text shaping behind the same OS-neutral `Canvas` / `FontLoader` / `RenderBackend` traits used by Direct2D.
  - The full multi-terminal, multi-project UI (Sidebar, PreviewCarousel, MainTerminal, ProjectHeaderBar, modals) with mouse, splitter drag, hover, wheel, Retina / multi-display scaling and Japanese IME (`NSTextInputClient`, now with clause-segmented composition display), driven through the same shared `InputRouter` as Windows.
  - Login-shell sessions via `openpty`, with bounded output backpressure so floods like `yes` stay responsive to Ctrl+C.
  - Cocoa UX (v0.5.0-mac.4): Cmd-based shortcuts (⌘1..9, ⌘←/→/↑/↓, ⌘T/W/N/R/D, ⌘,, ⌘C/⌘V) mirroring Windows' `Ctrl+Shift+X` 1:1 through a shared `ShortcutScheme`, Left-Option-as-Meta for shell readline bindings, a native `NSMenu` menu bar, safe `Cmd+Q` (`applicationShouldTerminate:` answers `NSTerminateCancel` and re-asks `App::on_close_request` → the ExitApp modal), Finder drag-and-drop with POSIX quoting, single-shell instant spawn (no ShellPicker needed on macOS), and settings/workspace/window-geometry persistence under `~/Library/Application Support/noriba/`.
  - Feature parity (v0.5.0-mac.5a): OSC 133 / OSC 7 shell integration for the zsh and bash login shells without disturbing your dotfiles' startup order (a `.zshenv` shim for zsh, login emulation for bash; WSL zsh now reads `~/.zshenv` too), AC / battery and Low Power Mode aware background ticks, `NSBeep` + a single Dock bounce, following display changes, and crash reports for panics and fatal signals (with the OS `.ips` kept) plus signal names on the DEAD session toast.
  - Full-screen apps (vim / less / htop / tmux) scroll correctly with the v0.4.14 VT scroll region support.
  - Render polish (v0.5.0-mac.5b): Metal partial redraw (a cursor blink redraws only the cursor cell; anything else falls back to a full frame), rendering skipped while the window is minimized or fully covered (notifications and session reaping keep running), and Metal elevation shadows. A clean `exit` is no longer mistaken for a crash.
  - Not yet: ad-hoc signed `.app` distribution (mac.6; Developer ID signing + notarization in v1.0.0).
- **QA Automation (v0.4.16 – v0.4.18)** (developer-facing):
  - QA items live in per-area manifests (`docs/qa/*.toml`) linked to real tests, and `cargo xtask qa run` runs every gate (lint, build, test, doctest, link, clippy, fmt, cross-target check, pixel snapshots) on the host OS and records the results; `qa merge` / `qa status` track the remaining manual checklist.
  - OS events are synthesized in-process against the real window procedure on Windows (`wnd_proc` driven with `SendMessageW`) and the real `NSApplication` / `NSWindow` / `TerminalView` on macOS, and pixel snapshots run on both Direct2D and Metal. The 242 manual items of v0.4.13 – mac.5b became 178 manifest items, and the v0.4.18 release needed 31 manual checklist lines (Windows 10, macOS 21).
- **Mouse-Only Copy / Paste (v0.4.15)**:
  - Copy on select: releasing the left button after a drag, double-click (word) or triple-click (line) selection copies it to the clipboard.
  - Right-click paste on the terminal body; inside mouse-tracking apps (vim `mouse=a`, tmux `mouse on`) the right click is forwarded to the app, and `Shift`+right-click pastes locally.
  - Both are on by default and can be toggled in the Terminal Settings modal (`[clipboard]` in `settings.toml`).
- **VT Scroll Regions (v0.4.14)**:
  - The terminal core now implements scroll regions (DECSTBM), IND / NEL / RI, SU / SD, IL / DL, ICH / DCH, REP, DECOM, DECAWM and DECSC / DECRC, so vim / less / htop / tmux scroll and split correctly on macOS's raw PTY. Erased areas are not yet painted with the current background colour (BCE is on the backlog).
- **Selection Persistence (v0.4.13)**:
  - A mouse selection now survives shell output (e.g. while a command is running), so it can still be copied; it follows scrollback eviction and is dismissed on keyboard / IME input to the PTY, paste / drop, leaving the alternate screen, and full-screen erase.
- **Crash Diagnostics Reliability Fix (v0.4.12)**:
  - Serialized `MiniDumpWriteDump` calls behind a process-wide lock (DbgHelp is single-threaded), fixing an intermittent self-dump deadlock that hung the crash-writer tests.
  - Added a dedicated concurrency regression test (`tests/minidump_concurrency.rs`).
- **Unified Shell Launch UX & Single New Terminal Button (v0.4.11)**:
  - Unified launch affordance: replaced the 3 shell pills in the ProjectHeaderBar with a single prominent 36×36 `+` button rendered in the signature Mint & Sky soft teal `Filled` chip style with a teal Material Symbols `add` icon (`\u{e145}`) and tooltip label `New Terminal (Ctrl+Shift+T)`.
  - Streamlined spawn flow: clicking the `+` button or pressing `Ctrl+Shift+T` both launch the unified `ShellPickerModal`, preserving the last spawned shell focus, numeric instant shortcuts (`1` for PS5, `2` for PS7, `3` for WSL), and keyboard navigation.
  - Reclaimed header space: reduces the header button footprint from ~176px to 52px, expanding the readable space for long project names.
  - Cross-platform provider abstraction: centralizes shell picker definitions into `available_picker_shells()` to serve as the unified extension hook for upcoming platforms.
- **Keyboard Shortcut System Redesign & Mnemonic Unification (v0.4.10)**:
  - Unified modifier convention: standardized all shortcuts under `Ctrl+Shift+X`, freeing the `Alt` key entirely for shell readline bindings (`Alt+B/F/D/.`).
  - Spatial mnemonics: `Ctrl+Shift+←/→` navigates terminals horizontally, while `Ctrl+Shift+↑/↓` cycles projects vertically.
  - Normalized project deletion: `Ctrl+Shift+D` unifies project CRUD letters (N/R/D).
- **Windows GUI Subsystem (v0.4.9)**:
  - Suppressed auxiliary console windows via `#![windows_subsystem = "windows"]` and attached to parent consoles dynamically via `AttachConsole(ATTACH_PARENT_PROCESS)` for CLI modes (`--help`, `--version`, `--crash-reports`).
- **Crash Diagnostics (v0.4.8)**:
  - Automated structured JSON crash reports and minidumps under `%APPDATA%\noriba\crash-reports\` with privacy-first defaults.
- **Power & Battery Optimization (v0.4.7)**:
  - Window state caching, conditional cursor blink parking via condvar, Phase A/B render pipeline splitting, and battery-aware background throttling.
- **Shell Integration: OSC 133 FTCS (v0.4.6)**:
  - FinalTerm shell integration for PowerShell and WSL (via non-interactive rcfile wrappers) emitting session status, background command completion toasts, and taskbar flashing.

- **Bell Notification: Visual & Audio Bell (v0.4.4)**:
  - Multi-mode bell configuration (`BellStyle`): `All` (Sound + Flash), `Audible` (Sound only), `Visual` (Flash only), and `Off` (Silent), persisted in `%APPDATA%\noriba\settings.toml`.
  - Windows API audio alert: invokes `MessageBeep(MB_OK)` on terminal bell character (BEL `0x07` or `\a`).
  - Smooth visual bell overlay: renders a 120ms semi-transparent white flash overlay (`#FFFFFF` with 0.20 alpha fading smoothly to 0.0) over the active terminal container without screen tearing.
  - Windows taskbar flashing (`FlashWindowEx`): flashes the application taskbar button (`FLASHW_ALL | FLASHW_TIMERNOFG`) when a bell occurs while the noriba window is unfocused or minimized, automatically canceling as soon as the window is activated.
  - Background session unread indicators: when a background terminal fires a bell, an amber `#F59E0B` notification bell icon (`IconName::Bell`, Material Symbols `\u{e7f4}`) appears on its Sidebar list item and PreviewCard header. Sidebar item automatically reserves 20px in its middle-elision text layout to prevent overlapping the bell icon.
  - Automatic unread state clearing: activating the terminal (via mouse click on Sidebar / PreviewCard or keyboard shortcuts `Ctrl+Shift+1..9` / `Ctrl+Shift+←/→`) or closing the session immediately clears the unread bell icon.
  - Terminal Settings modal integration: preserved compact 540×520 DIP layout featuring a 2-column bottom section (Drag & Drop on the left, Bell Notification selector on the right) with cyclic mouse click toggling and keyboard arrow (`←`/`→`) / numeric (`1..4`) shortcuts.
- **Terminal Auto-Naming & Directory Synchronization (v0.4.3)**:
  - Dynamic folder-to-name synchronization (`display_dir_name`): navigating directories (`cd`) in PowerShell or WSL automatically syncs the terminal's display name to the directory basename across all UI surfaces (Sidebar, PreviewCard, main terminal header pill, ToastNotification, and CloseTerminal modal). Handles Windows drive roots (`C:\`), POSIX roots (`/`), UNC shares (`\\server\share` → `share`), and multibyte UTF-8 directory names.
  - Event-driven Last-Change-Wins arbitration: dynamic titles set via OSC 0 / OSC 2 (`$Host.UI.RawUI.WindowTitle` in PowerShell, `printf '\e]0;...\a'` in WSL) seamlessly take precedence until the next directory change, and vice versa.
  - Consuming event title model (`take_title_update`): terminal titles are delivered as single-shot events, allowing identical custom titles to be cleanly re-applied after navigating directories.
  - ConPTY title de-duplication alignment: shell prompt hooks automatically synchronize ConPTY's internal title cache on directory changes, preventing Windows PseudoConsole from suppressing subsequent title changes.
  - Path-like title suppression and legacy repair: automatically suppresses raw shell executable paths (e.g. `pwsh.exe`, `C:\...\pwsh.exe`) from being displayed or persisted as terminal names, automatically repairing them to directory or shell names on restore and cwd sync.
  - Guaranteed non-empty UI presentation: `TerminalSpec::display_name` centralizes fallback resolution (`name > cwd basename > shell_display_name`), ensuring UI elements never render blank strings.
- **Session Crash Recovery & Notification UX (v0.4.2)**:
  - Abnormal shell process exit detection (exit code != 0 or unexpected disconnect) keeps terminal buffer output and scrollback history completely intact.
  - Prominent red `DEAD` badge appears on `PreviewCard` in the carousel for crashed sessions.
  - Persistent bottom-right `ToastNotification` overlay with 3 distinct action pathways:
    - **Reconnect**: Spawns a fresh shell using original `PtySpec` (cwd and shell), appends a `--- [Session Reconnected] ---` separator banner, and preserves all scrollback logs.
    - **Delete**: Immediately closes and removes the terminal without requiring confirmation modal.
    - **Dismiss (`✕`)**: Closes the notification while keeping the dead session and output logs accessible.
  - Background crash notifications alert users when background terminals terminate abnormally.
  - Clean bottom-to-top stacking for multiple crash toasts (up to 3 cards).
  - Dead terminal keyboard input protection prevents errant typing into exited shells while preserving global shortcut navigation.
- **Sidebar Auto-Expansion & Chevron Target Separation (v0.4.1)**:
  - Switching active projects (via Sidebar click or `Ctrl+Shift+↑/↓` cycling) automatically moves the project to the top of the tree and expands its terminals (`expanded_projects`).
  - Preserves manual collapse state for the currently active project and preserves other expanded projects across switches.
  - Distinct hit targets for project rows (select & auto-expand) vs. Chevron buttons (toggle expansion without activating).
- **Terminal Settings Modal (v0.4.0)**:

  - Runtime configuration for terminal font family, font size, cursor style, cursor blinking, color scheme, and WSL path translation.
  - Incremental font search filter with full mouse wheel scrolling and scrollbar dragging support.
  - 11 built-in color scheme presets (including Campbell, Campbell PowerShell, One Half Dark, One Half Light, Nord, Dracula, Solarized, Monokai) in a scrollable list.
  - Live 16-color ANSI palette and mini-terminal card preview.
  - Live appearance updates across all sessions without flickering, with persistent storage in `%APPDATA%\noriba\settings.toml`.
  - Opened via `Ctrl+,` global shortcut or the sidebar header ⚙ (gear) icon button.
- **Multi-Project & Multi-Session Management**:
  - Organize multiple terminal sessions grouped into projects.
  - Collapsible **Sidebar** for fast project switching and shell launching (PowerShell, WSL).
  - **PreviewCarousel** offering real-time card previews of inactive sessions with 3-way synchronization (Sidebar row, preview card, and main terminal).
  - Resizable layout using draggable splitters, managed by a Taffy flexbox layout tree.
- **Modern Windows-Native Rendering Engine**:
  - Direct2D, DirectWrite, and DirectComposition GPU-accelerated rendering for low latency and crisp text.
  - Run-length encoded background span coalescing and optimized UTF-16 stack conversions for high throughput.
  - Windows ConPTY integration with dedicated background reader and waiter threads.
- **Caret Display Improvements (v0.3.7)**:
  - Dynamic cell width tracking for wide/multibyte characters (CJK, wide emoji, grapheme clusters) via `Row::cursor_span_at`.
  - Block and Underscore carets dynamically span across 2 cells (`span * cell_width`) and invert/re-render full wide glyphs.
  - Bar caret remains positioned cleanly at the character's left boundary.
- **Modal Dialogs & Project Lifecycle (v0.3.3)**:
  - Custom non-blocking modal overlay system (scrim backdrop, focus trapping, smooth entry/exit animations, IME support).
  - Full Project CRUD: New project modal, rename modal, and delete-cascade confirmation.
  - Safe exit confirmations for terminal closures and application exit.
- **State & Geometry Persistence (v0.3.1, v0.3.4)**:
  - Project structures, terminal lists, and layouts auto-persisted to `workspace.toml` with debounced asynchronous writing.
  - Window position, dimensions, and maximized state stored in `%APPDATA%\noriba\settings.toml` via Win32 `WINDOWPLACEMENT`.
  - Multi-monitor aware restoration with automatic fallback to primary display when moved off-screen.
- **External File Drag & Drop (v0.3.5)**:
  - Drag files or folders from Windows Explorer directly onto the terminal grid.
  - Automatic whitespace quotation and optional WSL path translation (`wsl_translate_paths` in `settings.toml`).
- **Keyboard Shortcut Inventory & ShellPickerModal (v0.3.6)** (bindings superseded by v0.4.10; see [Keyboard shortcuts](#keyboard-shortcuts) for the current set):
  - `Alt+1..9` / `Alt+←/→` for terminal navigation; `Ctrl+Shift+←/→` for Alt+Tab-style MRU project cycling.
  - `Ctrl+Shift+T` opens a shell picker modal (PS5 / PS7 / WSL), with `last_spawned_shell` persisted via `settings.toml`.
  - `Ctrl+Shift+W/N/R/Delete` for terminal close and project CRUD; `SC_KEYMENU` beep suppression on bare Alt press.
  - Shell-side keys (`Ctrl+T`, `Ctrl+W`, `Ctrl+←/→`, `Ctrl+R`) intentionally reach the running shell (PSReadLine / bash / zsh) — modifier arrows encoded as xterm `CSI 1;<mod><letter>` so word-navigation works end-to-end.
- **Input & Japanese / CJK Support**:
  - Native IMM32 inline composition support (MS-IME, ATOK, Google Japanese Input).
  - UTF-8 console streams for PowerShell and WSL environments.
  - Terminal bracketed paste mode support.
- **Component Showcase (`noriba-gallery`)**:
  - Standalone gallery executable to preview design tokens (palette, typography, elevation) and UI primitives in isolation.

## Architecture

The project is structured as a modular Cargo workspace consisting of 7 crates:

```
noriba-gui       (main executable: `noriba`, Win32 / AppKit window & event loop, shared InputRouter, taffy layout, App state)
  ├── noriba-gallery (design system tokens, primitives, composite widgets, gallery preview app)
  │     ├── noriba-render
  │     ├── noriba-terminal
  │     └── noriba-config
  ├── noriba-render   (OS-neutral Canvas traits + GridPainter; Direct2D / DirectWrite / DirectComposition on Windows, Metal / CoreText on macOS)
  │     └── noriba-terminal
  ├── noriba-pty      (portable-pty: ConPTY on Windows, openpty on macOS; FakePty for tests)
  ├── noriba-input    (pure Rust, OS-independent: keyboard/mouse encoding, escape sequences)
  ├── noriba-terminal (pure Rust, OS-independent: terminal grid, VT parser, scrollback)
  └── noriba-config   (pure Rust, OS-independent: TOML schema & CLI arguments)
```

A dev-only `xtask` workspace member (the QA runner behind `cargo xtask qa`) sits outside this graph; no product crate depends on it.

## Prerequisites

- **OS**: Windows 10 (version 22H2 or later) or Windows 11 (MSVC x64). macOS on Apple Silicon (`aarch64-apple-darwin`) is supported for development builds (`cargo run -p noriba-gui`); an ad-hoc signed `.app` is planned for v0.5.0-mac.6.
- **Rust**: Version **1.98.1** (pinned via [`rust-toolchain.toml`](rust-toolchain.toml); Rust edition 2024 with `resolver = "3"`).
- **C++ Build Tools** (Windows): Visual Studio 2022 or Build Tools for Visual Studio with the "Desktop development with C++" workload.
- **Xcode Command Line Tools** (macOS): required for linking against the Apple frameworks.

## Usage

### Launching noriba

```powershell
# Launch default shell (PowerShell in UTF-8 mode)
cargo run -p noriba-gui

# Launch attached to WSL default distribution
cargo run -p noriba-gui -- --shell wsl

# Launch attached to a specific WSL distribution (e.g. Ubuntu)
cargo run -p noriba-gui -- --shell wsl -d Ubuntu
```

### macOS app bundle

```sh
cargo xtask bundle             # build target/bundle/noriba.app (release, signed)
cargo xtask bundle --install   # ...and replace /Applications/noriba.app
```

- Signing: ad-hoc by default. macOS identifies an ad-hoc signed app by its hash, so every
  rebuild loses the privacy permissions you granted (Desktop / Documents access, Full Disk
  Access). To keep them, sign with a self-signed certificate:
  1. Keychain Access ▸ Certificate Assistant ▸ Create a Certificate…
  2. Name it (e.g. `noriba Local Signing`), Identity Type "Self Signed Root",
     Certificate Type "Code Signing".
  3. `export NORIBA_CODESIGN_IDENTITY="noriba Local Signing"` (or pass `--sign <name>`).
- `--install` refuses to replace a running `/Applications/noriba.app` or an app with a
  different or unreadable bundle id. Quit noriba first.
- The app is not notarized. A copy moved to another Mac is blocked by Gatekeeper; allow it in
  System Settings ▸ Privacy & Security ▸ Open Anyway, or run
  `xattr -dr com.apple.quarantine /Applications/noriba.app`.
- Launched from Finder or the Dock, when none of `LANG` / `LC_ALL` / `LC_CTYPE` is set
  (launchd sets none), login shells get `LANG=<your region>.UTF-8`, falling back to
  `en_US.UTF-8` when that locale is not installed.

### Launching the Widget Gallery

```powershell
cargo run -p noriba-gallery
```

## Keyboard shortcuts

Since v0.4.10 every app shortcut uses `Ctrl+Shift` on Windows; macOS (v0.5.0-mac.4) maps each one 1:1 to `Cmd`. Arrows follow a spatial mnemonic: left / right moves between terminals, up / down moves between projects.

### Terminal
| Windows | macOS | Action |
|---|---|---|
| `Ctrl+Shift+1` … `Ctrl+Shift+9` | `⌘1` … `⌘9` | Activate the N-th terminal in the current project (no-op if N > terminal count) |
| `Ctrl+Shift+←` / `Ctrl+Shift+→` | `⌘←` / `⌘→` | Previous / next terminal (wraps around) |
| `Ctrl+Shift+T` | `⌘T` | New terminal (Windows: shell picker PS5 / PS7 / WSL; macOS: spawns the login shell directly) |
| `Ctrl+Shift+W` | `⌘W` | Close the active terminal (with confirmation) |

### Project
| Windows | macOS | Action |
|---|---|---|
| `Ctrl+Shift+↑` / `Ctrl+Shift+↓` | `⌘↑` / `⌘↓` | Cycle to previous / next project (Alt+Tab style MRU; the order is committed when the modifier is released) |
| `Ctrl+Shift+N` | `⌘N` | New project modal |
| `Ctrl+Shift+R` | `⌘R` | Rename active project |
| `Ctrl+Shift+D` | `⌘D` | Delete active project (with confirmation) |

### Settings / Clipboard / Scrollback
| Windows | macOS | Action |
|---|---|---|
| `Ctrl+,` | `⌘,` | Open Terminal Settings |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | `⌘C` / `⌘V` | Copy selection / paste |
| `Shift+PageUp` / `Shift+PageDown` | `Shift+PageUp` / `Shift+PageDown` | Scroll one screen through scrollback |

With the mouse (v0.4.15): selecting text copies it, and a right click on the terminal pastes.

Notes:
- `Alt` (Windows) is never used by noriba, so shell readline bindings such as `Alt+B` / `Alt+F` / `Alt+D` / `Alt+.` reach the shell. On macOS the left `Option` key acts as Meta for the same bindings (configurable: Left / Both / Off).
- Bare `Ctrl+T`, `Ctrl+W`, `Ctrl+R`, `Ctrl+←/→` are intentionally NOT bound at the app level — those keys reach the running shell (PSReadLine / bash / zsh) so `transpose-chars`, `kill-word`, `history-search-backward`, and word navigation keep working.

## Development & Testing

```powershell
# Run the test suite across all workspace crates
cargo test --workspace

# Check formatting
cargo fmt --all --check

# Run Clippy lints
cargo clippy --workspace --all-targets -- -D warnings

# Cross-target type checks (no second host needed)
cargo check-mac   # aarch64-apple-darwin, from Windows
cargo check-win   # x86_64-pc-windows-msvc, from macOS

# QA runner (v0.4.16+)
cargo xtask qa lint                  # validate the docs/qa/*.toml manifests
cargo xtask qa run                   # run every QA gate on this OS; report in target/qa/<run>/report.md
cargo xtask qa run --record <ver>    # same, and store docs/qa/results/<ver>-<os>.json (needs a clean tree)
cargo xtask qa merge <ver>           # merge the Windows + macOS records into the manual checklist
cargo xtask qa status <ver>          # exit 0 once every manual checklist line is ticked
cargo xtask qa bless                 # rewrite this OS's pixel baselines (stored outside the repo)
```

A release is complete when `qa run --record` passes on both OSes, the code review is done, and `qa status` exits 0.

## Roadmap Highlights

Development follows the [noriba roadmap v2](docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md):
- **v0.3.x – v0.4.13** ✅: session/project CRUD, persistence, shortcuts, terminal settings, crash recovery, shell integration (OSC 133), bell, power optimization, crash diagnostics, selection that survives shell output.
- **v0.5.0-mac.0 – mac.3** ✅: macOS technology PoC, foundation, render abstraction, initial integration and full GUI core on Apple Silicon.
- **v0.5.0-mac.4** ✅: Cocoa UX — Cmd shortcuts, Option as Meta, `NSMenu`, safe Cmd+Q, Finder drag-and-drop, settings/workspace persistence, and IME clause segmentation on both OSes.
- **v0.5.0-mac.5a** ✅: macOS feature parity — shell integration, power / Low Power Mode, bell / Dock, display changes, signal crash reports, DEAD-toast signal names.
- **v0.4.14** ✅: VT scroll region / line insert-delete (fixes full-screen apps such as vim / less / htop / tmux not scrolling on macOS).
- **v0.4.15** ✅: mouse-only copy / paste (copy on select, right-click paste).
- **v0.5.0-mac.5b** ✅: macOS rendering polish — Metal partial redraw, occlusion-aware rendering, Metal shadows.
- **v0.4.16 – v0.4.18** ✅: QA automation — manifests + `cargo xtask qa`, OS event synthesis on Windows and macOS, Metal pixel snapshots.
- **v0.5.0-mac.6** (next): `.app` bundle, `Info.plist`, app icon, ad-hoc signing and macOS CI build. Windows fixes and improvements continue as v0.4.19+ patch releases in parallel.
- **v0.5.0**: first cross-platform (Windows + macOS) release.
- **v1.0.0**: cross-platform stable release, including Developer ID signing and Apple notarization for macOS.

## License

MIT OR Apache-2.0
