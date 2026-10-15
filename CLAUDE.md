# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

**noriba** — a Windows-native & macOS terminal focused on high-quality session and tab
management. Rust + `windows-rs` / `objc2`. Currently at **v0.5.8** (the file viewer shows PDFs with pdf.js: page-numbered `p.N` quotes, an annotation panel, `pdf_page` / `pdf_zoom` restore; v0.5.7: the message sender header: a delivered message is pasted after
`[noriba msg from <role>@<host> <id>]` unless the terminal joined with `--raw`; v0.5.6 / v0.5.5: `msg send` /
`msg list` discovery hotfixes; v0.5.4: terminal messaging over the LAN through `noriba-cli msg`,
authenticated by a per-project passcode; v0.5.3: themes; v0.5.2: OS notifications; v0.5.1: the
sidebar rail; v0.5.0: the Markdown file viewer, first public release on both OSes).
Multi-project composition (Sidebar + PreviewCarousel + MainTerminalContainer + viewer) laid
out by a taffy widget tree, N PTY sessions in parallel with 3-way active sync, workspace /
settings persistence, OSC 7 cwd tracking, OSC 133 shell integration, an attention state for
AI agents, crash diagnostics, native modal windows (Windows) / sheets (macOS), single
instance, and a macOS `.app` bundle (ad-hoc signed by default).

- **Release history lives in `docs/history.md`** (not auto-loaded; grep it by version or
  keyword for the background of a decision). Record a new release's notes there and add
  only rules that still apply to this file — keep this file under ~40k characters.
- Roadmap: `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` (§5.3 = known issues
  and backlog).
- Read before touching architecture: `docs/superpowers/specs/2026-09-05-noriba-design.md`,
  `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`,
  `docs/superpowers/plans/2026-09-14-noriba-ui-reset-p3-composition.md` (current pipeline),
  `docs/superpowers/specs/2026-09-23-noriba-macos-support-design.md`,
  `docs/superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md`.
- Per-release design / plan: `docs/superpowers/{specs,plans}/<date>-noriba-<version>-*.md`;
  spikes and decisions under `docs/superpowers/{spikes,decisions}/`; Gate 2 branch
  review records under `docs/superpowers/reviews/`; ADRs in `docs/adr/`;
  QA manifests `docs/qa/<area>.toml`, records `docs/qa/results/`.
- Keep source files under ~1,000 lines; split oversized files behaviour-neutrally with
  public paths unchanged (files over the guideline are tracked in roadmap §5.3).

## Environment constraints

- **Target OS**: Windows 10 22H2 / Windows 11 and macOS on Apple Silicon
  (`aarch64-apple-darwin`); v0.5.0 is the first release on both. `noriba-gui` builds only for Windows and macOS
  (`app` is gated to `any(windows, macos)`); other targets build the
  pure-Rust crates only.
- **`aarch64-apple-darwin` is a pinned toolchain target** (v0.5.0-mac.1a) so
  `cargo check-mac` can type-check the macOS side from Windows. Keep it clean:
  gate Windows-only items with `#[cfg(target_os = "windows")]` at the highest
  module that needs it, never silence cross-target warnings with
  `#[allow(dead_code)]`, and never cfg-gate enum variants (decide availability
  at runtime, e.g. `ShellChoice::is_available()`).
- **`cargo check-win` is the mirror-image gate** (v0.5.0-mac.3), added once
  development moved to a Mac host: `.cargo/config.toml` alias = `clippy
  --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings`.
  The Windows target is pinned alongside `aarch64-apple-darwin`. It catches
  Windows-side compile breakage from a Mac, but it is still only a type
  check — Windows *runtime* behavior (input, IME, rendering) requires an
  actual Windows-host test pass before merge (see the mac.3 `InputRouter`
  Windows checkpoint precedent).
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

cargo run -p noriba-gallery                   # widget showcase (P1/P2 QA + audit)

cargo test --workspace                        # all tests
cargo test -p noriba-terminal                 # one crate
cargo test -p noriba-input encode             # one test by name substring
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo check-mac                               # type-check the workspace for aarch64-apple-darwin (no macOS host needed)
cargo check-win                               # type-check the workspace for x86_64-pc-windows-msvc (no Windows host needed)

cargo test -p noriba-gui --test viewer_exit_windows -- --include-ignored  # viewer exit test + its leak self-checks (Windows)
cargo xtask qa lint                           # validate docs/qa/*.toml
cargo xtask qa run [--record <ver>]           # all QA gates on this OS (--record needs a clean tree)
cargo xtask qa run --gates lint,build,test,link  # quick link/test check while editing manifests (not allowed with --record); report: target/qa/<UTC stamp>-<os>/report.md
cargo xtask qa bless                          # rewrite this OS's pixel baselines (out of repo)
cargo xtask qa merge <ver>                    # automated verdict over both OS records (same code, all gates pass); --with-manual also writes <ver>-manual.md
cargo xtask qa status <ver>                   # exit 0 when both OS records pass; --with-manual also needs every selected manual line ticked
cargo xtask bundle [--install] [--sign <identity>]  # macOS: build (and install) the signed noriba.app; identity falls back to NORIBA_CODESIGN_IDENTITY, then ad-hoc

cargo run -p noriba-gallery --release -- --compare target/pixel-baseline/gallery
$env:NORIBA_SNAPSHOT_BASELINE = "target/pixel-baseline/gui"; cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture; Remove-Item Env:NORIBA_SNAPSHOT_BASELINE
```

Close the GUI window with ✕ to terminate the shell and exit.

## Workspace layout and dependency direction

Nine product crates (plus the dev-only `xtask` workspace member, the QA runner,
which sits outside the product dependency graph and is never depended on).
Dependency arrows point downward; a crate never depends on a
crate above it.

```
noriba-gui       (bin: `noriba`, Windows + macOS; shared App + InputRouter, per-OS platform layer)
  ├── noriba-gallery (OS-neutral Canvas draw impls; pure data structs compile everywhere)
  │     ├── noriba-render
  │     ├── noriba-terminal
  │     └── noriba-config
  ├── noriba-render   (OS-neutral Canvas/FontLoader/RenderBackend trait and pure-Rust grid; Direct2D backend on Windows, Metal/CoreText backend on macOS)
  │     └── noriba-terminal
  ├── noriba-viewer   (pure Rust: viewer IPC protocol, Markdown resolve / quote; shared by `noriba` and `noriba-cli`)
  ├── noriba-messaging (pure Rust: Argon2id master key, HMAC handshake, AEAD frames, mDNS discovery)
  ├── noriba-pty      (portable-pty: ConPTY on Windows, openpty on macOS; bounded-backpressure reader; FakePty for tests)
  ├── noriba-input    (pure Rust, OS-independent)
  ├── noriba-terminal (pure Rust, OS-independent)
  └── noriba-config   (pure Rust, OS-independent — TOML schema + CLI overrides)
```

`noriba-gallery` owns the design tokens (Palette, Typography, Radius,
Elevation), the 7 primitives (RoundedRect, Text, Icon, IconButton, …), and
the 13 composed widgets (Sidebar, PreviewCard, MainTerminalContainer, …).
It also ships its own `noriba-gallery` binary — a widget showcase used to
audit each widget in isolation without the full app around it.

Deliberate splits:
- **`noriba-terminal`, `noriba-input`, `noriba-config`, `noriba-viewer`, `noriba-messaging` carry NO
  `windows-rs` dependency** and are fully OS-independent.
- **`noriba-gallery`'s pure-data structs and tokens compile on any target**;
  every Direct2D-typed impl block is gated with `#[cfg(target_os = "windows")]`.
- All Windows-specific code in the remaining crates is gated with
  `#[cfg(target_os = "windows")]` at the module level.

Preserve these — they protect test/CI velocity and keep future portability
cheap.

## Runtime key patterns

`App` (`crates/noriba-gui/src/app/mod.rs`) wires everything around **one `AppState` + one
`HashMap<TerminalId, Session>` + a per-frame taffy widget tree**. The full message-loop /
render pipeline diagram is in `docs/architecture.md`.

Key patterns that are easy to break:

- **The `WakeFn` pattern** (`Arc<dyn Fn + Send + Sync>`, cloned into the PTY reader, the
  child-waiter, the viewer and messaging threads) is how background work triggers a repaint:
  the thread posts `WM_NORIBA_WAKE`, wnd_proc invalidates, the next `WM_PAINT` drains. Preserve
  that chain; the `HWND` crosses threads squashed to `isize`, never as an `HWND`.
- **Sessions are reaped by polling `alive`, not by a dedicated
  `WM_NORIBA_TERMINAL_EXITED`.** `App::render`'s first pass detects any
  session whose `is_alive()` flipped false and calls `terminal_exited(tid)`
  (which routes through the same `close_terminal` path as clicking a
  PreviewCard's ✕). The waiter thread is what guarantees `alive` flips
  quickly enough on Windows ConPTY, whose master pipe does not always
  push EOF on child exit.
- **The widget-tree layout is the single source of truth for geometry.**
  `App::viewport_rect_dip` (surface pixels / DPI, inset by
  `WINDOW_PADDING_DIP`) feeds `build_widget_tree`; every downstream
  consumer — hit test, click dispatch, `main_terminal_grid_origin_dip`,
  `pixel_to_cell`, `cursor_pixel_pos` — reads from
  `App::last_tree`. Do not re-derive rects from `surface.size()` or from
  configuration in parallel; add a helper on `App` and route through it.
- **Grid painter draws into `main_terminal_grid_area_rect` (body_rect
  shrunk by `MainTerminalContainer::BODY_PADDING_PX`)**, centred with
  the floor-rounding remainder split evenly on all four sides so the
  grid clears the card's rounded bottom corners on every side. Click
  math and cursor placement go through the same origin — a change to
  one MUST update `main_terminal_grid_origin_dip` (in `app/render.rs`) so the
  other stays in sync.
- **DPI change is Windows' job, not `App::rescale`'s.** `WM_DPICHANGED` applies the OS-supplied
  rect via `SetWindowPos`; `App::rescale(scale)` only updates `dpi_scale`, the surface DPI, the
  pixel-snapping basis and the shadows. Never compute a window size from the current grid
  (`cols/rows` derive from the container; the old fixed-grid contract collapsed the window).
- **PowerShell is launched with `[Console]::InputEncoding =
  OutputEncoding = UTF8`** so bytes produced by `noriba_input::encode`
  (UTF-8) round-trip Japanese and other non-ASCII input without going
  through CP932. WSL distros default to UTF-8 locales so they get no
  extra initialisation.
- **Terminal grid resize discards existing cell content** (cursor, SGR
  state, and scrollback are preserved). This is a documented scope
  compromise, not a bug — see `Terminal::resize`. `resize_all_project_sessions_to_layout`
  debounces at 1-cell granularity, so splitter drag does not thrash.
- **`WindowHandler` is dispatched via a monomorphised `DispatchFn`**,
  not a `dyn` trait object, because `SetWindowLongPtrW` only stores a
  thin pointer. If you add handler methods, extend `DispatchOp` and the
  `dispatch<H>` shim in `platform/windows/wnd_proc.rs` together.
- **Input routing lives in `app/input/router.rs`** (`InputRouter` +
  `InputHost` trait, v0.5.0-mac.3). Platform layers (`platform/windows/`,
  `platform/macos/`) only translate OS events into the router's lingua
  franca — VK code + `MOD_*` bitflags + physical pixel coordinates — and
  must never re-implement routing, modal focus-trap, or shortcut logic
  themselves; that logic lives once in the router and is shared by both
  OSes. The same holds for a Windows native modal window (v0.4.19): its
  input messages are handed to the main `wnd_proc`, never interpreted in
  `modal_wnd_proc`, and native windows are only created / destroyed by
  `modal::flush_all` outside any handler borrow - never call Win32 window
  creation / destruction from inside `App`. On macOS, `performKeyEquivalent:` asks the router before AppKit
  (v0.5.0-mac.4; since v0.5.0 plan 3 only the `ContainerView`'s does, the `TerminalView`'s
  forwards to super), and `NSMenu` key equivalents are rendered from the same
  table via `shortcut::key_equivalent_for` — never hand-write a menu
  shortcut string. On macOS every redraw request goes through the coalesced
  `RedrawScheduler` (never call AppKit's redraw directly), and
  `TerminalView` follows strict borrow rules hosting `App`: never hold the
  `RefCell<App>` borrow across an AppKit call (delegate callbacks can
  re-enter), and IME-related queries read from the snapshot type
  (`ImeSnapshot`) rather than borrowing the host live.


## Invariants to preserve (by area)

Collected from the release notes in `docs/history.md`, which hold the reasoning behind each.

### Terminal / VT (`noriba-terminal`)
- `Terminal::selection` stores absolute buffer rows: code that inserts / removes / replaces
  screen rows must shift or clear it. `Terminal::feed` itself never clears it (only `?1049l`,
  ED 2/3 touching the live screen, or evicting an endpoint row do); user input does
  (`Session::prepare_for_typing`, `clear_selection` in `send_as_paste` and when a mouse event
  is forwarded to a mouse-tracking app).
- `cursor_col < cols` always holds (the last-column state is `Screen::pending_wrap`). Every row
  move inside the live screen goes through `scroll_up` / `scroll_down` / `insert_lines` /
  `delete_lines`, which keep `rotate_selection`, the `wrapped` chain and `last_leader`
  consistent. A whole-screen scroll region goes through `extend_buffer_by_one` / scrollback; a
  partial region never touches scrollback. New blank cells are `Cell::default()` (no BCE yet).
- Title readers (attention etc.) use `Terminal::title()` live, never `take_title_update`
  (the naming code consumes that one). `TerminalSpec::display_name` is the single "name > cwd
  basename > shell name" rule for every UI surface.
- Ambiguous enclosed alphanumerics (U+2460..U+24FF, U+2776..U+2793) take one cell; the shared
  `GridPainter` compresses their glyphs into it and restores the canvas transform after each draw.

### PTY, sessions and shell launch
- Never classify an exit from `is_alive()` alone — wait for `exit_status()`
  (`app/exit_reap.rs::exit_decision`, `EXIT_STATUS_GRACE` = 2 s).
- Windows `NativePty` sends non-ASCII BMP input as win32-input-mode Unicode events. Once a
  session has sent one (`win32_input_sent`), ConPTY drops an unfinished VT introducer, so a
  trailing ESC run / ESC + one of `[ ] O P X ^ _` / ESC DEL is sent as key events
  (`split_pending_tail`); sessions that never sent BMP text stay byte-unchanged. (Known
  limitation: every event noriba writes is key-down only.)
- Every shell launch path (spawn, restore, first run, new terminal, Reconnect) goes through
  `apply_session_env` and passes `App.hook_dir` / `App.lang`; Reconnect rebuilds its launch
  through the same `App::launch_spec` as spawn (restore / first run do not use
  `hook_dir_if_complete` yet, roadmap §5.3).
  Decide what to add to the environment from `noriba_pty::child_base_env` (what the child
  actually starts from), never from noriba's own environment.
- Embedded sh / bash / zsh scripts under `crates/noriba-gui/src/shell_integration/` are LF
  (`.gitattributes` covers `*.sh`, `*.zsh`, `.zshenv`, `bin/noriba-cli`); the bash / sh ones are
  bash 3.2 compatible. OSC 7 paths are percent-encoded byte-wise in both hooks. In WSL `noriba-cli` is a real command
  (`<hook>/bin/noriba-cli`), never a shell function: agents run non-interactive shells.

### Rendering and frames
- `App::render` Phase A (pump / reap / syncs) always runs; Phase B (widget tree + GPU) is skipped
  while the window is hidden (`WindowState::is_hidden()`: minimized or occluded). On Windows a
  `WM_NORIBA_WAKE` for an iconic window dispatches Paint directly (an empty update region never
  produces `WM_PAINT`).
- macOS: every redraw goes through `RedrawScheduler::request` (full) unless it is provably
  limited to a rect — never `request_partial` for content PTY output can change.
  `app/frame_policy.rs` (`FramePolicy`) is the single decision point for partial frames: a frame
  is partial only if the blink alone requested it AND it fed no PTY bytes, reaped no session,
  follows no time-driven visual and no sticky failure; new code that pumps a session or changes
  on-screen state by time alone must feed it. `get_update_rect` is called exactly once per render.
- Windows: `wnd_proc` calls `ValidateRect` after Paint, which wipes any `InvalidateRect` made
  inside `render`. Main-window-only repaints use `window().invalidate()`; `App::invalidate`
  also repaints the modal windows. A D2D `PushAxisAlignedClip` is always popped, even on error
  paths. The blink-park predicate must be refreshed wherever modal / spawn / close / settings
  state changes.
- The toast overlay is redrawn only when its toast views change (`app/overlay.rs`), so the toast
  layer must stay a pure function of the toast views; hover- or time-driven toast state belongs
  in `ToastNodeView`.
- Win32 calls never appear in `app/**`; they go through `Window` methods.

### Input and shortcuts
- Shortcuts are `Ctrl+Shift+X` on Windows and `Cmd+X` on macOS (1:1, `ShortcutScheme` in
  `shortcut.rs`); the only exceptions are `Ctrl+,` (Settings) and `Shift+PgUp/PgDn` (scroll).
  Alt / Option belongs to the shell. macOS Option-as-Meta is skipped while a modal is open,
  and the JIS ¥ key is never Meta.
- Windows Alt keys: `WM_SYSCHAR` goes to `InputRouter::on_sys_char`; Alt+F4 is never sent, and
  no Alt key reaches the shell while a modal is open. `SC_KEYMENU` stays swallowed and there is
  no accelerator table (the menu bar is mouse-only; Alt / F10 go to the shell).
- Mouse: a non-left button is handled only on `MainTerminalBody` and only while no left gesture
  (selection / splitter / scrollbar drag) is active; a non-left release is routed before the
  end-drag code; motion is reported to the PTY only for buttons whose `pressed_route` is `Pty`.
  Never clear drag state on a mouse move (macOS reads live `pressedMouseButtons`, not event-time
  state). `App::new_test_app()` has the clipboard features OFF.
- Windows: a handled Ctrl+Shift+letter shortcut / chord arms the router to drop only its matching
  C0 `WM_CHAR` (from `TranslateMessage`); never drop an arbitrary next char.
- Drag-and-drop never auto-sends Enter; a macOS Finder drop is re-gated on the actual drop (the
  optimistic Copy answer while busy is not trusted).

### Modal windows and sheets
- Windows: modal HWNDs are created / destroyed only by `modal::flush_all` after the outermost
  handler call returns (`dispatch_depth() == 0`); `modal_wnd_proc` hands input to the main
  `wnd_proc`; closing re-enables the owner before `DestroyWindow`; activation moving between
  noriba's own windows (`modal::is_own_window`) is not a focus change.
- macOS: sheets are created and ended only by `Window::apply_sheets` on its own main-queue turn
  (except `end_all_sheets` on App drop), never while `App` is borrowed and with no sheet-host
  borrow across an AppKit call; `ModalView` interprets no input (it routes to the main
  `TerminalView`'s paths); sheets share the main `CoreTextFontLoader`; a retired sheet drops all
  input until `endSheet:`. Key moving between the main window and its sheets is not a focus
  change (`platform/macos/modal::focus_report`); sheet frames are skipped while the main window
  is hidden (macOS only).
- While a native modal is declared (`App::modal_is_native`), `build_widget_tree` adds no scrim /
  modal node and `App::hit_test_at` reads the modal surface's hit map. A failed surface draws
  inline until the modal stack empties.

### macOS AppKit hosting
- Never hold the `RefCell<App>`, `ViewerHost` or sheet-host borrow across an AppKit / WebKit call
  (callbacks re-enter); `NoribaPageView`'s first-responder callbacks use `try_borrow_mut` and
  drop the report when busy.
- `keyDown:` must forward to `-interpretKeyEvents:` (IME breaks otherwise).
- Key equivalents: `ContainerView::performKeyEquivalent:` asks the router; while a sheet is
  attached it skips the router and the sheet's `ModalView` asks instead; `TerminalView`'s
  forwards to super.
- New `PendingInput` variants go in `event_loop/pending.rs` and are applied in `MacHost::apply`
  (`event_loop/host.rs`); `define_class!` selectors stay thin delegates in `event_loop/view.rs`
  with bodies in `event_loop/view_callbacks.rs`.
- Quit: every path (Cmd+Q, Dock, menu, logout) funnels into `applicationShouldTerminate:`, which
  answers `NSTerminateCancel` unless `QUIT_CONFIRMED` is set and re-asks
  `App::on_close_request`; `post_quit` sets `QUIT_CONFIRMED` before `terminate:`. A new live OS read goes through
  `platform/macos/os_state`, a new OS side effect through `platform/macos/side_effects`.

### File viewer (v0.5.0)
- Viewer state lives in `AppState.viewer` (`ViewerHub`), one entry per terminal, never in
  `TerminalSpec`. Background threads (watch / load, IPC) talk to the UI through channels plus
  `WakeFn`; Phase A applies `sync_viewer_requests` -> `sync_viewer_activation` ->
  `sync_viewer_documents` and drops stale load generations.
- Windows: the `ViewerHost` is a thread-local, taken out before any COM call (completions can
  run synchronously); WebView2 callbacks only queue and post `WM_NORIBA_VIEWER`; the resource
  handler never reads the host (`with_host`). Pointer input reaches the page only through
  `InputRouter` (`InputHost::forward_viewer_mouse`); keys go to the page directly and noriba's
  chords are taken back in `AcceleratorKeyPressed` (`viewer::keys::accelerator_goes_to_noriba`
  -> `route_key_from_page`). macOS: `viewer::keys::page_owns_key` stays side-effect free (WebKit
  re-sends unused keys).
- WebViews are created, moved and closed only outside any `App` borrow; their callbacks only
  queue / post. Windows: `shutdown_viewers()` runs after `run_event_loop` and before the App is
  dropped (WebView2 objects alive at `main` return leave a crash report); COM is initialised only
  by the viewer host. macOS: the WKWebView is created once, then hidden and reused (never
  destroyed); `applicationWillTerminate:` releases the page and removes the IPC socket.
- What to push to the page is decided by the OS-neutral `viewer::page_sync::PageSync`; page
  resources are shell files and images under the document folder only; `Window::open_url`
  accepts only http / https; scroll messages apply only when their version equals the active
  viewer's; viewer focus is given only while `App::viewer_focusable()`, `render` drops it before
  drawing a frame that cannot show the page, and while the page has focus the terminal cursor
  is hollow and no `ESC[O` is sent.
- The IPC endpoint is current-user only (pipe DACL = user SID + SYSTEM,
  `PIPE_REJECT_REMOTE_CLIENTS`, unix socket 0600); one round trip per connection, requests up to
  64 KB, 5 s reply timeout, and a stalled client never pins a thread. `noriba-cli` is a separate
  console bin that must not panic on a closed stdout; it parses with `parse_args` before touching
  env / stdin and reads stdin only when `msg send` has no message argument (agents have no TTY).
- A render-process (Windows) / WebContent (macOS) failure reloads the page once; another within
  `CRASH_STABLE` (30 s) gives up (`viewer::crash`). A WebView2 browser-process exit is reported
  at once with no reload. Never re-arm the reload on the shell's `ready`. macOS: `allowsLinkPreview` stays off, only
  `noriba-viewer://app/` is navigable, and a stopped scheme task is never answered.

### PDF (v0.5.8)
- A document's kind comes from `document_kind` (extension, case-insensitive); never branch on `is_markdown` elsewhere.
- `DocContent::Pdf` equality is digest + length, not the bytes (the macOS host compares the declaration every frame).
- `pdf/<version>` is served only from the declared `PdfBytes` (never from disk); another or no version is 404 and a stale version is refused.
- pdf.js files reach the page only through the generated table (`build.rs` watches each file): add a file = put it in `assets/pdfjs/`, never hand-edit the table.
- The CSP is exactly `shell::csp` (script / worker / connect = the shell origin plus `'wasm-unsafe-eval'`; no `blob:`).
- `pdf-view.js` is ES2020 only, and every non-PDF `setDocument` tears it down first.
- Only canvases are virtualized; text and annotation layers persist once built.
- `setAnnotationsPanel` is sent only after a PDF push; `PdfPosition` is accepted only for the version the page shows.
- `testPolyfillRaf` (the macOS harness's rAF seam) is inert in production.

### Sidebar (v0.5.1)
- The collapsed rail reuses the expanded rows' `WidgetId`s (`SidebarProject` / `TerminalListItem`)
  on `SidebarRail` cells placed by `build_rail_rows`; only `«` / `»` have their own ids. Never add
  a rail-only id for a cell.
- While `sidebar_collapsed` no `WidgetNode::Splitter` is emitted (no hit, no cursor, no drag) and
  `App::toggle_sidebar` ends a drag in progress.
- Collapsing never changes `sidebar_width`; `AppState::SIDEBAR_MIN_PX` / `MAX_PX` alias
  `Sidebar::MIN_WIDTH_PX` / `MAX_WIDTH_PX`, and a restored width is clamped (non-finite -> default).

### Notifications and attention
- `run_notification_syncs` is the single Phase A entry for attention / notification / focus
  reports; OSC 133 D is applied last. BELs are drained exactly once per frame by
  `take_session_bells` (a waiting terminal's bell sounds but gets no unread badge). Each focus
  report is one `send`. Dead sessions are skipped; Reconnect reseeds the tracker and resets 1004.
- `AppState::forget_terminal_notifications` drops a terminal's toasts, badges and viewer state
  when it closes or its project is deleted.

### OS notifications (v0.5.2)
- What to show and when is decided only by `os_notify::OsNotifyPlanner`, run last in `run_notification_syncs`; it
  diffs `AppState::attention`, so never add per-exit-path removal code. Platforms only show / remove / report clicks
  through `Window::apply_os_notifications` / `on_os_notification_clicked`.
- Test windows (`create_test*`, `headless`) never touch the registry, `%LOCALAPPDATA%` or the OS notification center.
- Windows: the HKCU AUMID `rocks.tably.noriba` is written on every boot; never set a process AUMID; never initialise
  COM for notifications; remove only this instance's group (`noriba-<instance key>`). Toast commands are queued and
  applied at dispatch depth 0 (WinRT `Show` pumps messages), never inside an `App` handler.
- macOS: never touch `UNUserNotificationCenter` without a bundle id; UN / AppKit calls (and `bring_app_forward`) run on
  their own main-queue turn, never while `App` is borrowed; remove only identifiers / `userInfo.instance` of this instance.
  UN calls skip `platform/macos/side_effects` (the center is unreachable in every test process, unbundled); manual OSNOTIFY-010 covers them.
  For the same reason the UN delegate selectors (`willPresentNotification:`, `didReceiveNotificationResponse:`) have no MEV rows.
- An open Terminal Settings hint is refreshed in Phase A (`App::sync_os_notify_hint`), so a platform whose availability changes
  on its own must wake a frame (Windows `os_notify::flush` posts `WM_NORIBA_WAKE`, macOS dispatches `OsNotifyStatusChanged`).

### App themes (v0.5.3)
- Colors come only from `Palette`; no `Rgb::new` outside `tokens/palette.rs`, `tokens/themes/` and tests.
- A theme change goes only through `App::apply_theme` (swap palette, rebake shadows, `Window::set_dark_chrome`, invalidate).
- `[appearance]` enums are lenient: an unknown string value falls back to the default with a warning, never failing or quarantining `settings.toml`.
- Windows: dark title bar DWM call is applied by `appearance::flush` at dispatch depth 0 (before `modal::flush_all`) or before the message loop.
- macOS: window appearance runs on its own main-queue turn through `side_effects` (`SideEffect::Appearance`).
- Settings tabs: internal names stay `TerminalSettings*`, modal size is 540 × 600 DIP, focus order comes from `focus_order()`.

### Terminal messaging (v0.5.4)
- Secret = `MasterKey` (Argon2id over the passcode, salt = project name), built only by
  `MasterKey::derive(project_name, passcode)`; the mDNS TXT `project` is the one-way `project_hash()`.
  Nothing derived from the passcode both ways goes on the wire unauthenticated.
- One `MessagingHost` per project (`App.messaging`), picked by the requesting terminal's project,
  never the active one; lazily created, reconciled in Phase A by `sync_messaging_hosts` (dropped
  without passcode / project, rebuilt with its joins after a rename). Test apps keep `messaging_mdns` off.
- Never block the UI thread: `MessagingHost::submit` answers from the worker (`IpcStep::Network`),
  `--wait` is clamped by `discovery_wait` under the IPC `REPLY_TIMEOUT`, the blocking
  `handle_ipc_request` is for tests. `MessagingHost::drop` (UI thread) never joins the worker: the
  shutdown flag ends a browse at its next poll, the job still answers, the daemon shutdown wait runs
  on its own thread. Each peer gets a short-lived thread (at most `MAX_INFLIGHT_PEERS`, more are closed
  at accept) behind a `DeadlineStream` (absolute `PEER_DEADLINE`), then `WakeFn`; `send_message` is
  bounded the same way (connect + handshake + frame under one deadline).
- Routing: the sender resolves roles / id prefixes (`select_targets`), addresses each payload to one
  exact peer id, names the requested role on a role-addressed send, and `deliver_plan` stops at the
  first peer that takes the frame unless `--all`; the receiver matches only an exact id of its own
  joined, alive terminals and, when the payload names a role, the role it joined with (advertised
  roles are unauthenticated), runs `sanitize_content` (no ESC / C0 / C1) and injects via `paste_into`
  (one bracketed paste that strips `ESC[201~`, CR after the bracket only when `auto_enter && !no_enter`
  on both OSes; without bracketed paste a delivery that may not execute has its CR / LF flattened).
- Sender header (v0.5.7): `MessagePayload.sender_role` is `#[serde(default)]` and `WIRE_VERSION` stays 1;
  the role is resolved on the UI thread (`dispatch_ipc_request`, from the host's join table), never by the
  worker. The receiver pastes `format_sender_header` (`[noriba msg from <role|->@<host> <id|->]`, every
  value through `txt_value`) + LF + text as one paste unless `TerminalMessagingInfo.raw` (`msg join --raw`);
  a `-` role also means a pre-v0.5.7 sender; the header is the sender's claim, shown but never trusted, and `raw` survives a rename's host rebuild.
- Discovery: a terminal registers under `subtype_domain(project_hash)` (first 32 hex; a DNS label is
  63 bytes) but browsing queries the base `SERVICE_TYPE` and filters on TXT `project` (a subtype browse
  never sees another daemon's replies, v0.5.5); every other TXT value goes through `txt_value` (no
  control chars, capped) and `msg list` prints nothing else. `unregister` returns only after the daemon
  acknowledged the Goodbye and `Drop` / `shutdown` stops the daemon thread (both bounded by
  `DAEMON_REPLY_WAIT`), so never keep a `DiscoveryService` alive past its host.
- Delivery tries `candidate_addrs` in order (loopback for a same-host peer, then 192.168 / 10 / 172.16
  private IPv4, other IPv4, link-local last; IPv6 never, the listener binds IPv4 only) through
  `deliver_first_reachable`, bounded by the job budget. A send
  without `--all` stops browsing only on `send_can_stop` (a selected peer with a non-empty
  `candidate_addrs`), never on an id match alone: mdns-sd answers per interface and IP family and
  `stop_browse` empties the cache, so the first `ServiceResolved` may carry one unusable address
  (v0.5.6). `ensure_messaging_host` answers why a host is missing ("no passcode configured" vs
  "messaging could not start: …") and the CLI shows that reason.

### Crash diagnostics, single instance, bundle
- 1 crash -> 1 report: the panic hook claims `CRASH_IN_PROGRESS` before entering `CRASH_ONCE`; the
  unix signal handler is async-signal-safe (pre-serialized `PreparedCrashContext`, no
  allocation; call `crash::refresh_prepared_context` when the state it captures changes; it chains
  to the previous handler, then `SIG_DFL` + re-raise). Action history / PTY output in reports are
  opt-in (default off) and `ActionKind::KeyDown` carries only the VK, never a Unicode scalar.
  DbgHelp calls are serialized by `DBGHELP_LOCK`.
- The GUI `noriba` is a Windows GUI-subsystem binary: its CLI modes write with
  `writeln!(std::io::stdout(), ..).ok()`, never `println!` (a failed `AttachConsole` leaves NULL
  stdio, and `println!` panics).
- Single instance: the key is a fixed FNV-1a of the canonical exe path (never `DefaultHasher`);
  it is taken after the CLI-only modes and before config / settings / workspace load, and a lock
  failure falls back to a normal launch; the lock fd stays `O_CLOEXEC`; the macOS lock file
  (in `confstr(_CS_DARWIN_USER_TEMP_DIR)`, not `$TMPDIR`) is never unlinked.
- App bundle: never attach entitlements (`verify` rejects them); `--install` never deletes or
  replaces an app it cannot identify as noriba or that is running.
- Windows menu bar: item ids are `MenuCommand::tag()`, `WM_INITMENUPOPUP` greys items via
  `App::menu_item_enabled`, test windows get a menu only through `Window::test_install_menu`.
- About: `build.rs` watches `HEAD`, `packed-refs`, the branch ref and `logs/HEAD`. The pixel
  harness panics at the first scene missing from the baseline, so before a `qa bless` compare
  against a copy of the baseline plus the new scenes.

## Testing conventions

- **A release is complete when Gate 1 and Gate 2 pass** (2026-10-05, 洋一郎さん's decision;
  reasoning in `docs/history.md`): Gate 1 = `qa run --record <ver>` exits 0 on both OSes and
  `qa merge <ver>` / `qa status <ver>` exit 0; Gate 2 = the whole-branch review. Manual QA is
  not a gate: `manual` manifest rows list what automation does not cover and are checked only
  when wanted (`--with-manual`); paths daily use rarely reaches (crash dialogs, hidden states,
  other monitors / IMEs) get automated tests instead. Revisit once noriba has other users.
- **QA items live in manifests** (`docs/qa/<area>.toml`, v0.4.16): `auto` first, linked to real
  tests; a `manual` item needs a `reason` and a recheck policy. Run `cargo xtask qa lint` before
  committing manifest changes.
- **An `auto` row must prove every property its title claims, on every OS it
  lists** - a predicate/flag check, a default-valued round trip or a string
  `contains` on a script is not proof; narrow the title or split the unproven
  half into a `manual` row.
- `tests` / `tests_macos` references must not point into a test file gated
  `#![cfg(target_os = "windows")]` as a whole (e.g. `state_semantics.rs`,
  `layout_tree.rs`, `terminal_settings_commit.rs`) - check the file's top-level cfg.
- **Hermetic tests**: a test that starts a real shell uses PowerShell
  `-NoProfile` + `HistorySaveStyle SaveNothing` or a temp `HOME` / `ZDOTDIR`
  and never touches the real `%APPDATA%` / `~/Library` paths.
  Never run the real `noriba` binary from a test on Windows (`dirs` ignores env
  overrides there, so it reads/renames the real workspace.toml) - test the logic in-process.
  A test that needs several real processes re-executes the test binary itself with a
  role in the environment (`tests/single_instance.rs`, `tests/crash_signal_unix.rs`).
  Read a test written by another agent before running it.
- Windows test windows (`Window::create_test`, used by `App::new_test_app`) have an
  in-memory clipboard plus `#[doc(hidden)]` invalidation / `post_quit` counters,
  so clipboard-content tests run on both OSes; real windows never use these seams.
- On Windows `push_modal` asks for a native modal window: an App-level test that
  hit-tests a modal calls `App::test_render_modal_surfaces()` first (the hit map comes
  from the modal window's paint, in its client coordinates), a test of the inline
  modal / scrim calls `App::test_force_inline_modals()`, and messages for the modal go
  to its HWND (`app.window().modal_surface_hwnd(i)`, `HandlerHarness::send_to`).
  On macOS (v0.4.20) a headless window keeps modals inline by default, so OS-neutral
  tests are unchanged; a headless test of the native path calls
  `App::test_headless_native_modals()` first (then `test_render_modal_surfaces()` before
  hit-testing), and a `macos_events` test reaches a real sheet through
  `MacHarness::sheet(i)` / `wait_for_sheets(n)` and sends its events to the sheet window
  / its `ModalView`.
- Test seams are `#[doc(hidden)]` and inert unless a test turns them on. IMM32 is read
  through the `ImeReader` trait. A synthesized `WM_SYSKEYDOWN(VK_F4)` never reaches
  `WM_CLOSE` in-process, so close tests send `WM_SYSCOMMAND(SC_CLOSE)`.
- WebView2 tests use `Window::create_test_with_real_proc_shown`, a per-test temp data
  folder, one WebView at a time (`WEBVIEW_LOCK`), `HandlerHarness::pump_all`, and check
  the page through its DOM (`test_viewer_eval_*`).
- Windows OS-message tests go through `Window::create_test_with_real_proc` +
  `test_synth::install_handler_for_test` (one harness per thread; shown windows are
  no-activate tool windows that must not take the foreground; call `pump()` for
  messages DefWindowProc posts).
- **macOS AppKit tests** live in `crates/noriba-gui/tests/macos_events/` (`harness = false`, main thread, `MacHarness`); register each in `main.rs`'s table; one harness at a time; never send AppKit-performed chords (Cmd+H/M/Q, Ctrl+Cmd+F) as events; a new live OS read on macOS goes through `platform/macos/os_state`, a new OS side effect through `platform/macos/side_effects`; a new AppKit selector gets a MEV-* row and a `macos_events` test.
- **macOS viewer tests** boot with `MacHarness::boot_with_viewer`, query the page through `page_eval` (an `evaluateJavaScript` result JSON cannot hold comes back as an `error: ...` string) and the `test_viewer_*` seams, let WebKit settle with `settle_webkit` (`tests/macos_events/viewer.rs`), use one WKWebView per harness, and rely on the harness `Drop` calling `viewer::shutdown`. In the harness no window becomes key (use the `os_state` override), never-ordered windows get no mouse / scroll, synthesized keys bypass the input method, offscreen windows use `NSWindowAnimationBehavior::None`, and WebKit runs no animation frames (such checks are manual rows). Tests that change a watched file wait for `wait_registered` (`fseventsd` registration is off the loader thread).
- **A discovery round trip is proven only from a stranger daemon** (v0.5.5): mdns-sd resolves its
  own registrations locally and a browse started right after a join catches the peer's announcements,
  so "peer X is found" waits past them (MSG-019: 4 s) and browses from a daemon created after that.
- **`Pty` is a trait**: `NativePty` (portable-pty) and the in-memory `FakePty`; prefer `FakePty`
  for unit tests that need PTY semantics without a shell.
- Windows-integration smoke tests live under `crates/*/tests/` (`conpty_smoke.rs`,
  `device_smoke.rs`) and run on Windows only. **Widget-tree tests** (`layout_tree.rs`,
  `hit_test.rs`, `dispatch_matrix.rs`, `state_semantics.rs`) drive the composition pipeline without
  a Direct2D device but are `#![cfg(target_os = "windows")]`. **Gallery widget tests** live inline
  in each widget module; geometry helpers are pure and tested on any target.
- CI treats clippy warnings as errors (`-D warnings`).
- **Metal-device tests** (macOS) use `noriba_render::metal::test_support` and fail loudly under
  `NORIBA_REQUIRE_METAL=1` instead of skipping; set it on a real Mac.
- **Every in-process self-dump test lives in `tests/minidump_concurrency.rs`**, never in the lib
  test binary: a self-dump suspends every other thread and can deadlock against loader / heap locks.

## When adding a shell backend

`ShellChoice` in `crates/noriba-gui/src/state/shell_choice/mod.rs` is the
extension point. `NewTerminalShell` in `crates/noriba-gui/src/widget_id.rs`
is the shell picker's enum (the `+` button / `Ctrl+Shift+T` dispatch
`OpenShellPicker`; the ShellPickerModal entries dispatch
`WidgetAction::ShellPickerConfirm(shell)`; macOS has one entry and spawns at once).

A new variant needs:
1. A case in `ShellChoice::to_pty_spec` producing a `PtySpec` (encoding /
   argv / env / cwd fed to `noriba-pty`). Hook scripts live in the OS-common
   `shell_integration::hook_dir()`; `to_pty_spec` receives it as its
   `hook_dir: Option<&Path>` argument (never call `hook_dir()` inside it) and
   must fall back to a plain launch when it is `None`; it also receives `lang`.
   Answer availability in `ShellChoice::is_available()` (never cfg-gate the
   variant) and add its `shell_display_name`.
2. A `NewTerminalShell` variant if it should be launchable from the
   ShellPickerModal (add a `PickerShellEntry` to `available_picker_shells()`
   in `state/shell_choice/picker.rs` for each OS that offers it).
3. `ShellChoice::from_new_shell` mapping in `state/shell_choice/mod.rs` so
   `App::spawn_terminal(shell)` finds the right variant.
4. CLI plumbing in `crates/noriba-gui/src/cli.rs` if you want a startup
   flag (`--shell <kind>`); mirror `ShellKind` in `crates/noriba-config`, and
   map `PersistedShellChoice` (`noriba-config/src/workspace.rs`,
   `state/persist.rs`) so workspaces restore it.
5. A note about whatever console-encoding dance the shell needs so
   UTF-8 round-trips (see the PowerShell case in
   `state/shell_choice/windows_args.rs` for the template).
