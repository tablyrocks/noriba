# Architecture & Crate Boundaries

## Workspace Layout & Dependency Direction

Noriba consists of ten product crates (plus the dev-only QA runner `xtask`, which sits outside the product graph). Dependency arrows point strictly downward; a crate never depends on one above it.

```text
noriba-gui       (bins: `noriba` + `noriba-cli`, Windows + macOS; shared App + InputRouter, per-OS platform layer)
  ├── noriba-gallery (OS-neutral Canvas draw impls; pure data structs compile everywhere)
  │     └── noriba-render, noriba-terminal, noriba-config
  ├── noriba-render   (OS-neutral Canvas / FontLoader / RenderBackend traits + pure-Rust grid; Direct2D on Windows, Metal / CoreText on macOS)
  │     └── noriba-terminal, noriba-config
  ├── noriba-viewer   (pure Rust: viewer IPC protocol, Markdown resolve / quote, the `web` module (`WebUrl` parser and display on the `url` / `psl` crates, the link URL gate, download file-name rules), the sidebar list rows (`list`); shared by `noriba` and `noriba-cli`)
  ├── noriba-messaging (pure Rust: Argon2id master key, CPace handshake, AEAD frames, mDNS discovery, mirror wire)
  │     └── noriba-terminal
  ├── noriba-pty      (portable-pty: ConPTY on Windows, openpty on macOS; bounded-backpressure reader; FakePty for tests)
  │     └── noriba-terminal
  ├── noriba-input    (pure Rust)
  ├── noriba-terminal (pure Rust; depends on no other noriba crate)
  ├── noriba-config   (pure Rust: TOML schema + CLI overrides)
  │     └── noriba-terminal, noriba-dirs
  └── noriba-dirs     (per-user folders asked of the OS; depends on no other noriba crate)
```

The tree lists every `noriba-*` path dependency in the crates' `Cargo.toml` (`noriba-gui` depends on all nine others; `noriba-dirs`, `noriba-input` and `noriba-viewer` depend on none). `docs/crate-structure.md` draws the same graph.

### Crate Roles and Responsibilities

- **`noriba-gui`**: Application entry point (`noriba` binary) and the companion console CLI (`noriba-cli` binary, `src/bin/noriba-cli/` (`main.rs`, `args.rs`, `usage/`, `stdin_message.rs`, `web.rs`): `view` / `msg` / `terminal` subcommands over the local IPC endpoint). Wires the reactive UI, state management, windowing, and input dispatch across Windows and macOS platform backends.
- **`noriba-gallery`**: Owns the design tokens, primitives, composed widgets, and showcase binary (`cargo run -p noriba-gallery`).
- **`noriba-render`**: Defines OS-neutral rendering abstractions (`Canvas`, `FontLoader`, `RenderBackend` traits) and the pure-Rust cell grid. Direct2D implementation for Windows; Metal and CoreText implementation for macOS.
- **`noriba-viewer`**: Pure-Rust IPC protocol, Markdown resolution, and quote handling, plus `noriba_viewer::web` for the in-app browser: the one `WebUrl` parser (`url` and `psl` crates), the URL display split, page-title and download file-name cleaning, the executable-type list, and the link URL gate (`web/link_gate.rs`: `validate_web_url`, `validate_link_url`, `validate_link_web`, `FORBIDDEN`, `LINK_ORIGIN_MAX_CELLS`; width from `unicode-width`). `noriba_viewer::list` holds the sidebar list's row types and checks (#298). Shared between `noriba` and `noriba-cli`: the CLI must not use the `noriba_gui` library, so anything both binaries need goes here.
- **`noriba-messaging`**: Pure-Rust terminal messaging bus: Argon2id master key derivation, CPace handshake, AEAD encrypted frames, mDNS discovery, and the remote terminal view's mirror wire format (`mirror::MirrorFrame`, `WireStatus`, `InputKey`).
- **`noriba-pty`**: PTY abstraction wrapping `portable-pty` (ConPTY on Windows, openpty on macOS) with bounded backpressure reader and in-memory `FakePty` for unit tests.
- **`noriba-input`**: Pure-Rust keyboard, mouse, and terminal escape sequence encoding.
- **`noriba-terminal`**: Pure-Rust VT parser, screen buffer, selection state, and ANSI/VT emulation engine.
- **`noriba-config`**: Pure-Rust configuration TOML schema, parsing, and CLI overrides.
- **`noriba-dirs`**: The config, local data, home and downloads folders, without the `dirs` crate (Windows Known Folders through `windows`; macOS built from the home directory). Also used by `xtask`. An empty or relative path is `None` (ADR 0046).

### Deliberate Architectural Splits

- **OS-independent crates**: `noriba-terminal`, `noriba-input`, `noriba-config`, `noriba-viewer`, and `noriba-messaging` carry **NO** direct `windows-rs` or `objc2` dependencies and compile everywhere. The OS calls that find the per-user folders live only in `noriba-dirs`, which `noriba-config` uses (ADR 0046).
- **`noriba-gallery` target independence**: Pure-data structs and tokens compile on any target. Every Direct2D-typed implementation block is explicitly gated with `#[cfg(target_os = "windows")]`.
- Preserve these boundaries; other crates must gate platform-specific code at the module level.

---

## Runtime Key Patterns

The application core (`App` in `crates/noriba-gui/src/app/mod.rs`) wires all subsystems around **one `AppState` + one `HashMap<TerminalId, Session>` + a per-frame taffy widget tree** (see `docs/architecture.md`).

### 1. The `WakeFn` Threading Model
- Background worker threads (PTY reader, process waiter, viewer IPC, messaging bus) trigger repaints via `WakeFn` (`Arc<dyn Fn() + Send + Sync>`).
- On Windows, `WakeFn` posts `WM_NORIBA_WAKE`. The window procedure (`wnd_proc`) invalidates the client area, and the subsequent `WM_PAINT` message drains pending state and renders.
- `HWND` crosses thread boundaries safely represented as `isize`.
- **Never block the UI thread** with synchronous I/O or inter-thread locks.

### 2. Session Polling & Reaping
- Terminal sessions are reaped by polling their `alive` flag.
- The first pass of `App::render` checks `session.is_alive()`. When it flips to `false`, `App::render` invokes `terminal_exited(tid)` (the PreviewCard close path / `close_terminal`).

### 3. Geometry Single Source of Truth
- The taffy widget tree layout is the sole authoritative source of truth for UI geometry.
- `App::viewport_rect_dip` (surface pixels / DPI, inset by `WINDOW_PADDING_DIP`) feeds `build_widget_tree`.
- Hit testing, click dispatch, `main_terminal_grid_origin_dip`, `pixel_to_cell`, and `cursor_pixel_pos` **all** read `App::last_tree`.
- **Never re-derive rects** from `surface.size()` or raw configuration. When custom geometry is needed, add a helper method on `App`.

### 4. Grid Painter Origin & Centering
- The grid painter renders into `main_terminal_grid_area_rect` (`body_rect` shrunken by `MainTerminalContainer::BODY_PADDING_PX`).
- The grid is centred inside this area, with the floor-rounding remainder split evenly across all four sides.
- Click hit-testing math and cursor placement rely on the exact same origin (`main_terminal_grid_origin_dip` in `app/render.rs`). Modifying one requires updating the other in lockstep.

### 5. Windows DPI Handling
- Handling DPI changes is the operating system's responsibility via `WM_DPICHANGED` / `SetWindowPos`.
- `App::rescale(scale)` only updates `dpi_scale`, surface DPI, pixel-snapping basis, and drop shadows.
- **Never compute window dimensions** from the current terminal grid; columns and rows derive dynamically from the container dimensions, not vice versa.

### 6. Terminal Grid Resize
- `Terminal::resize(cols, viewport_rows)` (`noriba-terminal/src/terminal/ops.rs`; the column reflow itself is in `terminal/reflow.rs`) treats the two axes independently:
  - A **column** change reflows the whole buffer (scrollback included): every logical line is reassembled from its `wrapped` chain, trimmed of trailing blanks (coloured blanks count as content), and re-chunked at the new width. The cursor rides along in `(logical_line, char_offset, cell_in_char)` space.
  - A **row** (viewport height) change never touches the buffer (Windows Terminal parity): the cursor stays on its absolute buffer row, so shrinking first drops blank rows below the cursor, then hides top rows, and growing reveals scrollback above without moving the cursor.
  - Any size change resets both screens' scroll regions to the whole screen (xterm).
- `resize_all_project_sessions_to_layout` debounces layout resizing at 1-cell granularity to prevent layout thrashing.

### 7. WindowHandler Monomorphisation
- `WindowHandler` is dispatched through a monomorphised `DispatchFn`, avoiding `dyn` runtime dispatch overhead.
- When adding window events, extend `DispatchOp` (in `platform/windows/dispatcher.rs`) and the `dispatch<H>` shim in `platform/windows/wnd_proc.rs` together.

### 8. Centralized Input Routing
- Input routing resides exclusively in `app/input/router.rs` (`InputRouter` + `InputHost` trait) and its sibling `app/input/router_wheel.rs` (the vertical and horizontal wheel).
- Platform backends only translate raw OS events (virtual key code + `MOD_*` bitflags + physical pixel coordinates) into semantic events.
- Platform layers must **never** re-implement routing logic, modal focus traps, or shortcut tables.
- `NSMenu` key equivalents derive from the same central table via `shortcut::key_equivalent_for` (never hand-write shortcut strings).
- macOS IME queries must read `ImeSnapshot` rather than querying the host state directly.

### 9. PowerShell Launch Encoding
- PowerShell instances must be launched with `[Console]::InputEncoding = OutputEncoding = UTF8` to ensure UTF-8 sequences from `noriba_input::encode` round-trip without corruption.

---

## Source File Size Guideline

- Maintain source files under **~1,000 lines** (#77).
- When a file exceeds this limit, decompose it behaviour-neutrally into coherent child modules while preserving existing public API paths and imports.
