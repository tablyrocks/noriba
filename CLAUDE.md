# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

**noriba** — a Windows-native terminal focused on high-quality session and tab
management. Rust + `windows-rs`. Currently at **v0.0.1 skeleton PoC**: single
interactive PowerShell or WSL session inside a Direct2D-rendered Win32 window.
The multi-process daemon architecture (see design doc) is not yet implemented.

Authoritative documents (read these before touching architecture):
- Design: `docs/superpowers/specs/2026-09-05-noriba-design.md`
- v0.0.1 plan: `docs/superpowers/plans/2026-09-05-noriba-v0.0.1.md`
- Manual QA: `docs/manual-qa-v0.0.1.md`

## Environment constraints

- **Target OS**: Windows 10 22H2 / Windows 11 only. Non-Windows targets build
  the pure-Rust crates but the render/gui/pty Windows modules are `cfg`-gated
  out.
- **Rust toolchain is pinned to 1.98.1** via `rust-toolchain.toml` (upgraded
  from 1.80.0 per ADR 0002; MSRV declarations were dropped since noriba
  ships as a binary with no downstream consumers). Workspace edition is
  2024, `resolver = "3"`. Bump the pin along Rust's 6-week cadence — see
  `docs/superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md`
  §3-7 for the update policy. The hand-rolled CLI is kept for simplicity
  (3 flags, avoids clap's binary bloat), not because of MSRV constraints.
- **`windows` crate is pinned to `=0.62.2`** in workspace deps (bumped from
  0.58.0 per ADR 0002). Do not casually bump it; each minor version can
  churn API surface (0.58 → 0.62 relocated `Result`/`HSTRING`/`PCWSTR`,
  moved handle params to `Option<HWND>`, and split `Matrix3x2` into the
  separate `windows-numerics` crate). Verify IME handling (ATOK /
  MS-IME / Google IME) after any bump — IMM32 signatures are drift-prone.
- Requires MSVC build tools (VS 2022 or Build Tools with the "Desktop
  development with C++" workload).

## Common commands

```powershell
cargo run -p noriba-gui                       # launch the terminal
cargo run -p noriba-gui -- --shell wsl        # launch attached to WSL default distro
cargo run -p noriba-gui -- --shell wsl -d Ubuntu

cargo test --workspace                        # all tests
cargo test -p noriba-terminal                 # one crate
cargo test -p noriba-input encode             # one test by name substring
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Close the GUI window with ✕ to terminate the shell and exit.

## Workspace layout and dependency direction

Five crates. Dependency arrows point downward; a crate never depends on a
crate above it.

```
noriba-gui  (bin: `noriba`, Windows-only)
  ├── noriba-render   (Windows-only, Direct2D/DirectWrite/DirectComposition)
  │     └── noriba-terminal
  ├── noriba-pty      (ConPTY via portable-pty on Windows; FakePty for tests)
  ├── noriba-input    (pure Rust, OS-independent)
  └── noriba-terminal (pure Rust, OS-independent)
```

Deliberate split: **`noriba-terminal` and `noriba-input` carry NO
`windows-rs` dependency** and are fully OS-independent. All Windows-specific
code in the other crates is gated with `#[cfg(target_os = "windows")]` at
the module level. Preserve this — it protects test/CI velocity and keeps
future portability cheap.

## Runtime data flow (v0.0.1)

`App` in `crates/noriba-gui/src/app.rs` wires the whole thing together:

```
Win32 message loop (window.rs)
  ├─ WM_KEYDOWN / WM_CHAR ─→ input::vk_to_key_event / char_to_key_event
  │                            ─→ noriba_input::encode(&KeyEvent)  ── bytes ──┐
  │                                                                            ▼
  │                                                              WindowsPty::write
  │                                                                            │
  │                                                                    (ConPTY child)
  │                                                                            │
  │  ┌──── background reader thread ← WindowsPty::spawn_with_wake ─────────────┘
  │  │       reads chunks → mpsc::channel → calls WakeFn on every chunk
  │  │
  │  └── WakeFn = PostMessage(hwnd, WM_NORIBA_WAKE, …)   (thread-safe)
  │
  ├─ WM_NORIBA_WAKE (= WM_APP + 1) ─→ InvalidateRect ─→ WM_PAINT
  │
  └─ WM_PAINT ─→ App::render ─→ App::pump_pty ─→ Terminal::feed
                                                    │
                                                    └─ Parser → Grid (+ Scrollback)
                              ─→ Renderer::draw_grid(&Grid)
```

Key patterns that are easy to break:

- **The `WakeFn` pattern** is how background shell output triggers a repaint
  without user input. If you rework the PTY reader or the message loop,
  preserve the "reader thread posts `WM_NORIBA_WAKE`, wnd_proc invalidates,
  next `WM_PAINT` drains" chain. The `HWND` is squashed to `isize` for the
  cross-thread `Send` boundary and reconstituted inside the closure — do not
  try to move `HWND` directly.
- **The renderer sizes to the client area, not `CreateWindowExW`'s
  width/height.** Ask the window via `Window::client_size()` after creation.
  There is a fix commit specifically for this — see `52af214` / `95cb570`.
- **PowerShell is launched with `[Console]::InputEncoding = OutputEncoding =
  UTF8`** so bytes produced by `noriba_input::encode` (UTF-8) round-trip
  Japanese and other non-ASCII input without going through CP932. WSL
  distros default to UTF-8 locales so they get no extra initialisation.
- **Terminal grid resize discards existing cell content** in v0.0.1 (cursor,
  SGR state, and scrollback are preserved). This is a documented scope
  compromise, not a bug — see `Terminal::resize`.
- **`WindowHandler` is dispatched via a monomorphised `DispatchFn`**, not a
  `dyn` trait object, because `SetWindowLongPtrW` only stores a thin
  pointer. If you add handler methods, extend `DispatchOp` and the
  `dispatch<H>` shim in `window.rs` together.

## Testing conventions

- **`Pty` is a trait** with `WindowsPty` (real ConPTY) and `FakePty`
  (in-memory) implementations. Prefer `FakePty` for unit tests that need
  PTY semantics without spawning a shell.
- Windows-integration smoke tests live under `crates/*/tests/`
  (e.g. `noriba-pty/tests/conpty_smoke.rs`,
  `noriba-render/tests/device_smoke.rs`) and only compile/run on Windows.
- CI treats clippy warnings as errors (`-D warnings`) — keep the tree clean.

## When adding a shell backend

`ShellChoice` in `crates/noriba-gui/src/app.rs` is the extension point. A
new variant needs (a) a case in `to_pty_spec` producing a `PtySpec`,
(b) CLI plumbing in `crates/noriba-gui/src/cli.rs`, and (c) a note about
whatever console-encoding dance the shell needs so UTF-8 round-trips
(see the PowerShell case for the template).
