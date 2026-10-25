# CLAUDE.md

Guidance for Claude Code (claude.ai/code) when working with code in this repository.

## Project

**noriba** — a Windows-native & macOS terminal focused on high-quality session and tab
management. Rust + `windows-rs` / `objc2`. Currently at **v0.5.21** (OSC 7501 Program Status Protocol support, #112).

- **Release history lives in `docs/history.md`** (grep it for why): record a release's notes there, add only rules that still
  apply here, keep this file under ~40k characters.
- Bugs / features / perf work: GitHub Issues (`tablyrocks/noriba`); long-term ideas: `docs/vision.md`; frozen roadmap:
  `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md`.
- Read before touching architecture (under `docs/superpowers/`): `specs/2026-09-05-noriba-design.md`,
  `specs/2026-09-11-noriba-ui-reset-design.md`, `plans/2026-09-14-noriba-ui-reset-p3-composition.md`
  (current pipeline), `specs/2026-09-23-noriba-macos-support-design.md`,
  `specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md`.
- Per-release design / plan: `docs/superpowers/{specs,plans}/<date>-noriba-<version>-*.md`;
  spikes / decisions / Gate 2 reviews under `docs/superpowers/{spikes,decisions,reviews}/`; ADRs in
  `docs/adr/`; QA records `docs/qa/results/`.
- Keep source files under ~1,000 lines; split oversized ones behaviour-neutrally, paths unchanged (#77).
- `skills/` ships the agent skills (one folder per skill, never a per-agent copy); a `noriba-cli view` / `msg` change
  updates its `SKILL.md` in the same release.

## Environment constraints

- **Target OS**: Windows 10 22H2 / Windows 11 and macOS on Apple Silicon
  (`aarch64-apple-darwin`). `noriba-gui` builds only for Windows and macOS (`app` is gated to
  `any(windows, macos)`); other targets build the pure-Rust crates only.
- **`aarch64-apple-darwin` is a pinned toolchain target** so `cargo check-mac` can type-check the macOS side from Windows.
  Gate Windows-only items with `#[cfg(target_os = "windows")]` at the highest module that needs it, never
  silence cross-target warnings with `#[allow(dead_code)]`, never cfg-gate enum variants (decide availability at runtime,
  e.g. `ShellChoice::is_available()`).
- **`cargo check-win` is the mirror-image gate** (`.cargo/config.toml` alias = clippy for the
  pinned `x86_64-pc-windows-msvc` target, `-D warnings`). Type check only: Windows
  *runtime* behavior (input, IME, rendering) needs a Windows-host test pass before merge.
- **Rust toolchain is pinned to 1.98.1** via `rust-toolchain.toml` (ADR 0002; no MSRV). Edition 2024, `resolver = "3"`. Bump policy:
  `docs/superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md` §3-7.
- **`windows` crate is pinned to `=0.62.2`** (ADR 0002); after any bump verify IME (ATOK / MS-IME / Google IME).
- MSVC build tools required (README, Requirements).

## Common commands

```powershell
cargo run -p noriba-gui [-- --shell wsl [-d Ubuntu]]  # launch / WSL
cargo run -p noriba-gallery  # showcase

cargo test --workspace  # all tests (or -p <crate> [name substring])
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo check-mac  # type-check macOS from any host
cargo check-win  # type-check Windows from any host

cargo test -p noriba-gui --test viewer_exit_windows -- --include-ignored  # viewer exit + leak checks (Windows)
cargo xtask qa lint  # validate docs/qa/*.toml
cargo xtask qa run [--record <ver>]  # all QA gates on this OS (--record: clean tree)
cargo xtask qa run --gates lint,build,test,link  # quick check (not with --record); report in target/qa/
cargo xtask qa bless  # rewrite this OS's pixel baselines (out of repo)
cargo xtask qa merge <ver>  # verdict over both OS records; --with-manual writes <ver>-manual.md
cargo xtask qa status <ver>  # exit 0 when both OS records pass; --with-manual: every selected manual line ticked
cargo xtask bundle [--install] [--sign <identity>]  # macOS noriba.app (identity: --sign / NORIBA_CODESIGN_IDENTITY / ad-hoc)

cargo run -p noriba-gallery --release -- --compare target/pixel-baseline/gallery
# GUI pixels: header of tests/pixel_snapshots.rs
```

## Workspace layout and dependency direction

Nine product crates (plus the dev-only QA runner `xtask`, outside the product graph). Dependency arrows point downward;
a crate never depends on one above it.

```
noriba-gui       (bin: `noriba`, Windows + macOS; shared App + InputRouter, per-OS platform layer)
  ├── noriba-gallery (OS-neutral Canvas draw impls; pure data structs compile everywhere)
  │     └── noriba-render, noriba-terminal, noriba-config
  ├── noriba-render   (OS-neutral Canvas / FontLoader / RenderBackend traits + pure-Rust grid; Direct2D on Windows, Metal / CoreText on macOS)
  │     └── noriba-terminal
  ├── noriba-viewer   (pure Rust: viewer IPC protocol, Markdown resolve / quote; shared by `noriba` and `noriba-cli`)
  ├── noriba-messaging (pure Rust: Argon2id master key, HMAC handshake, AEAD frames, mDNS discovery)
  ├── noriba-pty      (portable-pty: ConPTY on Windows, openpty on macOS; bounded-backpressure reader; FakePty for tests)
  ├── noriba-input    (pure Rust)
  ├── noriba-terminal (pure Rust)
  └── noriba-config   (pure Rust: TOML schema + CLI overrides)
```

`noriba-gallery` owns the design tokens, primitives, composed widgets and the showcase binary.

Deliberate splits:
- **`noriba-terminal`, `noriba-input`, `noriba-config`, `noriba-viewer`, `noriba-messaging` carry NO
  `windows-rs` dependency** and are fully OS-independent.
- **`noriba-gallery`'s pure-data structs and tokens compile on any target**; every Direct2D-typed impl block is gated with
  `#[cfg(target_os = "windows")]`.

Preserve these; other crates gate Windows code at the module level.

## Runtime key patterns

`App` (`crates/noriba-gui/src/app/mod.rs`) wires everything around **one `AppState` + one
`HashMap<TerminalId, Session>` + a per-frame taffy widget tree** (diagram: `docs/architecture.md`). Easy to break:

- **The `WakeFn` pattern** (`Arc<dyn Fn + Send + Sync>`, cloned into the PTY reader, waiter,
  viewer and messaging threads) is how background work repaints: post `WM_NORIBA_WAKE`, wnd_proc
  invalidates, the next `WM_PAINT` drains. Keep that chain; the `HWND` crosses threads as `isize`.
- **Sessions are reaped by polling `alive`**: `App::render`'s first pass calls `terminal_exited(tid)` (the PreviewCard ✕
  `close_terminal` path) for a session whose `is_alive()` flipped.
- **The widget-tree layout is the single source of truth for geometry.** `App::viewport_rect_dip`
  (surface pixels / DPI, inset by `WINDOW_PADDING_DIP`) feeds `build_widget_tree`; hit test, click
  dispatch, `main_terminal_grid_origin_dip`, `pixel_to_cell`, `cursor_pixel_pos` all read
  `App::last_tree`. Never re-derive rects from `surface.size()` or configuration; add an `App` helper.
- **Grid painter draws into `main_terminal_grid_area_rect`** (body_rect shrunk by `MainTerminalContainer::BODY_PADDING_PX`),
  centred, the floor-rounding remainder split on all four sides. Click math and cursor placement use the same origin: change
  one, update `main_terminal_grid_origin_dip` (`app/render.rs`).
- **DPI change is Windows' job, not `App::rescale`'s.** `WM_DPICHANGED` applies the OS-supplied rect via `SetWindowPos`;
  `App::rescale(scale)` only updates `dpi_scale`, the surface DPI, the pixel-snapping basis and the shadows. Never
  compute a window size from the current grid (`cols/rows` derive from the container).
- **PowerShell is launched with `[Console]::InputEncoding = OutputEncoding = UTF8`** so UTF-8 from
  `noriba_input::encode` round-trips.
- **Terminal grid resize discards existing cell content** (cursor, SGR state and scrollback are
  kept; `Terminal::resize`). `resize_all_project_sessions_to_layout` debounces at 1-cell granularity.
- **`WindowHandler` is dispatched via a monomorphised `DispatchFn`**, not `dyn`: extend `DispatchOp` and the `dispatch<H>` shim in
  `platform/windows/wnd_proc.rs` together.
- **Input routing lives in `app/input/router.rs`** (`InputRouter` + `InputHost` trait). Platform layers only translate OS
  events (VK code + `MOD_*` bitflags + physical pixels) and never re-implement routing, modal focus-trap or shortcut
  logic. `NSMenu` key equivalents come from the same table via `shortcut::key_equivalent_for` (never hand-write a
  shortcut string); macOS IME queries read the `ImeSnapshot`, never the host live.

## Invariants to preserve (by area; reasons in `docs/history.md`)

### Terminal / VT (`noriba-terminal`)
- `Terminal::selection` stores absolute buffer rows: code that inserts / removes / replaces screen rows must shift or clear it. `Terminal::feed` never clears it (only `?1049l`, ED 2/3 touching the live screen, or evicting an endpoint
  row do); user input does (`Session::prepare_for_typing`, `clear_selection` in `send_as_paste` and on a mouse event
  forwarded to a mouse-tracking app).
- `cursor_col < cols` always holds (the last-column state is `Screen::pending_wrap`). Every row
  move inside the live screen goes through `scroll_up` / `scroll_down` / `insert_lines` /
  `delete_lines`, which keep `rotate_selection`, the `wrapped` chain and `last_leader`
  consistent. A whole-screen scroll region goes through `extend_buffer_by_one` / scrollback; a
  partial region never touches scrollback. Cells blanked by erase / insert / delete / scroll come from
  `Terminal::erase_cell()` / `erase_row()` (BCE: current background only); fresh grids, resize padding,
  `?1049h` and wide-glyph repair stay `Cell::default()`.
- Title readers (attention etc.) use `Terminal::title()` live, never `take_title_update`. `TerminalSpec::display_name` is the one "name > cwd
  basename > shell name" rule for all UI.
- Ambiguous enclosed alphanumerics (U+2460..U+24FF, U+2776..U+2793) take one cell; the shared `GridPainter` compresses their
  glyphs into it and restores the canvas transform after each draw.
- IME preedit: "converted" is decided by the mode (any attr-1 unit = converting), never the attr byte.
  Target-clause and selected-text colours come from the scheme in
  `grid/contrast.rs` (WCAG); selected text is recoloured only below 4.5 : 1.

### PTY, sessions and shell launch
- Never classify an exit from `is_alive()` alone — wait for `exit_status()`
  (`app/exit_reap.rs::exit_decision`, `EXIT_STATUS_GRACE` = 2 s).
- Windows `NativePty` sends non-ASCII BMP input as win32-input-mode Unicode events. Once a
  session has sent one (`win32_input_sent`), ConPTY drops an unfinished VT introducer, so a
  trailing ESC run / ESC + one of `[ ] O P X ^ _` / ESC DEL is sent as key events
  (`split_pending_tail`); sessions that never sent BMP text stay byte-unchanged.
- Every shell launch path (spawn, restore, first run, new terminal, Reconnect) goes through
  `apply_session_env` and passes `App.hook_dir` / `App.lang`; Reconnect uses the same
  `App::launch_spec` as spawn (restore / first run skip `hook_dir_if_complete`, roadmap §5.3).
  Environment additions come from `noriba_pty::child_base_env`, never noriba's own env.
- Embedded sh / bash / zsh scripts under `crates/noriba-gui/src/shell_integration/` are LF (`.gitattributes` covers `*.sh`,
  `*.zsh`, `.zshenv`, `bin/noriba-cli`); the bash / sh ones are bash 3.2 compatible. OSC 7 paths are percent-encoded byte-wise in both hooks. In WSL `noriba-cli` is a real command
  (`<hook>/bin/noriba-cli`), never a shell function.

### Rendering and frames
- `App::render` Phase A (pump / reap / syncs) always runs; Phase B (widget tree + GPU) is skipped
  while the window is hidden (`WindowState::is_hidden()`: minimized or occluded). On Windows a
  `WM_NORIBA_WAKE` for an iconic window dispatches Paint directly.
- macOS: every redraw is `RedrawScheduler::request` (full) unless provably limited to a rect (never
  `request_partial` for content PTY output can change). `FramePolicy` (`app/frame_policy.rs`) alone
  decides partial frames: only for a blink-only request that fed no PTY bytes, reaped no session and
  follows no time-driven visual or sticky failure; code that pumps a session or changes on-screen
  state by time alone must feed it. `get_update_rect` is called once per render.
- Windows: `wnd_proc` calls `ValidateRect` after Paint, wiping any `InvalidateRect` made inside
  `render`; follow-ups use `Window::request_frame_after_render` / `request_frame_at` (never the Running spinner). Main-window-only repaints use `window().invalidate()`; `App::invalidate` also repaints the modal windows. A D2D
  `PushAxisAlignedClip` is always popped, even on error paths. The blink-park predicate must be
  refreshed wherever modal / spawn / close / settings state changes.
- The toast overlay is redrawn only when its toast views change (`app/overlay.rs`): the layer stays a pure function of
  them; hover- or time-driven toast state belongs in `ToastNodeView`.
- Win32 calls never appear in `app/**`; they go through `Window` methods.
- Grid glyphs use `Canvas::draw_grid_glyph` (D2D: bitmaps; grayscale text); preview cards use
  `draw_cached_layer` + `PreviewCardCache` (<= 100 ms stale).
- `draw_cached_layer` content leaves the canvas transform unchanged and paints an opaque background under any `draw_text`.
- A key sent only to the shell asks for no frame (the echo's wake or `ECHO_FALLBACK` paints it; meanwhile a cursor show /
  hide alone draws nothing, `FedChange`); typing restarts the blink; a wheel `NoOp` paints nothing.

### Input and shortcuts
- Shortcuts are `Ctrl+Shift+X` on Windows and `Cmd+X` on macOS (1:1, `ShortcutScheme` in
  `shortcut.rs`); the only exceptions are `Ctrl+,` (Settings) and `Shift+PgUp/PgDn`.
  Alt / Option belongs to the shell. macOS Option-as-Meta is skipped while a modal is open or the reply field has focus,
  and the JIS ¥ key is never Meta.
- `WM_KEYDOWN` / `WM_CHAR` repeat counts apply only to PTY sends (`send_key_repeated`, max 64).
- Windows Alt keys: `WM_SYSCHAR` goes to `InputRouter::on_sys_char`; Alt+F4 is never sent, and
  no Alt key reaches the shell while a modal is open. `SC_KEYMENU` stays swallowed and there is
  no accelerator table (menu bar is mouse-only; Alt / F10 go to the shell).
- Mouse: a non-left button is handled only on `MainTerminalBody` while no left gesture
  (selection / splitter / scrollbar drag) is active; a non-left release is routed before the
  end-drag code; motion is reported to the PTY only for buttons whose `pressed_route` is `Pty`.
  Never clear drag state on a mouse move. `App::new_test_app()` has clipboard features OFF.
- Windows: a handled Ctrl+Shift+letter shortcut / chord arms the router to drop only its matching C0 `WM_CHAR`, never an
  arbitrary next char.
- Drag-and-drop never auto-sends Enter; a macOS Finder drop is re-gated on the actual drop.

### Modal windows and sheets
- Windows: modal HWNDs are created / destroyed only by `modal::flush_all` after the outermost
  handler call returns (`dispatch_depth() == 0`); `modal_wnd_proc` hands input to the main
  `wnd_proc`; closing re-enables the owner before `DestroyWindow`; activation moving between
  noriba's own windows (`modal::is_own_window`) is not a focus change.
- macOS: sheets are created and ended only by `Window::apply_sheets` on its own main-queue turn
  (except `end_all_sheets` on App drop), never while `App` is borrowed and with no sheet-host
  borrow across an AppKit call; `ModalView` interprets no input (it routes to
  `TerminalView`'s paths); sheets share the main `CoreTextFontLoader`; a retired sheet drops all
  input until `endSheet:`. Key moving between the main window and its sheets is not a focus
  change (`platform/macos/modal::focus_report`); sheet frames are skipped while the main window
  is hidden. `MacHost`'s IME callbacks repaint through `App::invalidate`; while composing no key reaches the router.
- While a native modal is declared (`App::modal_is_native`), `build_widget_tree` adds no scrim /
  modal node and `App::hit_test_at` reads the modal surface's hit map. A failed surface draws
  inline until the modal stack empties.

### macOS AppKit hosting
- Never hold the `RefCell<App>`, `ViewerHost` or sheet-host borrow across an AppKit / WebKit call; `NoribaPageView`'s first-responder callbacks use `try_borrow_mut` and drop the report when busy.
- `keyDown:` must forward to `-interpretKeyEvents:`.
- Key equivalents: `ContainerView::performKeyEquivalent:` asks the router; while a sheet is attached it skips the router and
  the sheet's `ModalView` asks instead; `TerminalView`'s forwards to super.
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
- Windows: the `ViewerHost` is a thread-local, taken out before any COM call; WebView2 callbacks
  only queue and post `WM_NORIBA_VIEWER`; the resource handler never reads the host (`with_host`). Pointer input reaches the page only through
  `InputRouter` (`InputHost::forward_viewer_mouse`); keys go to the page directly and noriba's
  chords are taken back in `AcceleratorKeyPressed` (`viewer::keys::accelerator_goes_to_noriba`
  -> `route_key_from_page`). macOS: `viewer::keys::page_owns_key` stays side-effect free.
- WebViews are created, moved and closed only outside any `App` borrow; their callbacks only
  queue / post. Windows: `shutdown_viewers()` runs after `run_event_loop` and before the App is
  dropped; COM is initialised only by the viewer host. macOS: the WKWebView is created once, then hidden and reused (never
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
  env / stdin and reads stdin only when `msg send` has no message argument; file arguments resolve only via `resolve::absolutize` (WSL: translate once).
- A render-process (Windows) / WebContent (macOS) failure reloads the page once; another within
  `CRASH_STABLE` (30 s) gives up (`viewer::crash`). A WebView2 browser-process exit is reported
  at once with no reload. Never re-arm the reload on the shell's `ready`. macOS: `allowsLinkPreview` stays off, only
  `noriba-viewer://app/` is navigable, and a stopped scheme task is never answered.
- Source code: `document_kind` is Markdown / PDF, an image extension (not `.svg`) -> `None`, everything else `Code`. The binary sniff
  (NUL in the first 8 KiB) lives in the loader (`LoadEvent::Binary`); the page gets language ids only from
  `noriba_viewer::code::language_for` and ignores `setMode` while `#code` exists. The header shows the language where the
  PDF page indicator sits.

### Viewer navigation (v0.5.14)
- A jump lives in `ViewerState.jump` and `PageSync` pushes it once per `seq` after the document: never again on a reload
  or a switch back, again after `reset`. A PDF `find` / `outline` rides `ViewerState.page_request` the same way; its IPC
  request is parked until `find-result` / `outline-result` with the same `req` + `version`, or the 30 s deadline.
- `goto` answers from host-side text and never waits for the page; Markdown / code `find` and `outline` run in
  Rust over the source text, only a PDF's find / outline run in the page; `status` reads the last scroll report.
- The page never takes focus and never sets `location.hash`; heading ids carry the `h-` prefix and `#` links are resolved
  by the page. `pdf_view.page` / `status` stay the page at the viewport's top edge.

### PDF (v0.5.8)
- A document's kind comes from `document_kind` (extension, case-insensitive); never branch on `is_markdown` elsewhere.
- `DocContent::Pdf` equality is digest + length, not the bytes.
- `pdf/<version>` is served only from the declared `PdfBytes` (never disk); another / no version is 404, a stale one refused.
- pdf.js files reach the page only through the generated table: add one under `assets/pdfjs/`, never hand-edit the table.
- The CSP is exactly `shell::csp` (script / worker / connect = shell origin + `'wasm-unsafe-eval'`; no `blob:`).
- `pdf-view.js` is ES2020 only; every non-PDF `setDocument` tears it down first.
- Only canvases are virtualized; text and annotation layers persist until the zoom or fit changes.
- A PDF push with a `position` is another document (switch / restore; `PageSync` never sends `null`
  there): `pdf-view.js` drops the shown one at once. `null` = a reload, swapped only once it opens.
- `PdfPosition` / `PdfInfo` are accepted only for the version the page shows.
- `testPolyfillRaf` (the macOS harness's rAF seam) is inert in production.

### Sidebar (v0.5.16)
- Tiles reuse `SidebarProject(pid)`, rows `TerminalListItem(tid)` (never a rail-only id); only `+` / ⚙ / `«` / `»`
  have their own ids. Collapsed builds no panel rows and no `WidgetNode::Splitter`; `App::toggle_sidebar` ends a drag.
- The display order (`AppState::projects`, saved) changes only on create / delete; Ctrl+Shift+Up/Down and Previous / Next
  Project step through it (`App::project_cycle_order`), never the MRU. Activation updates `project_mru` (what deleting the
  active project activates) and `last_active_terminal` (what a tile activates); neither is saved.
- `sidebar_reveal_pending` is set by `set_active_*` / `cycle_step` / `toggle_sidebar` / restore and consumed by the build, which
  also clamps `rail_scroll_y` / `panel_scroll_y`.
- Widths 256..=500 (`AppState::SIDEBAR_{MIN,MAX}_PX`; a restored width is clamped, non-finite -> default); collapsing never
  changes `sidebar_width`.
- OS badges are drawn only through `status_badges::draw_badge`.
- ELSEWHERE classifies ✋ → 🔺 → 👻 → 🔊 → 🔌 (`notable_kind`), not in `stack()` order. `DeadlineKind::SidebarAge`
  is armed only while ELSEWHERE shows an age; its frame is full.

### Notifications and attention
- `run_notification_syncs` is the single Phase A entry for attention / notification / focus
  reports; OSC 133 D is applied last. BELs are drained exactly once per frame by
  `take_session_bells` (a waiting terminal's bell sounds, no unread badge). Each focus
  report is one `send`. Dead sessions are skipped; Reconnect reseeds the tracker and resets 1004.
- `AppState::forget_terminal_notifications` drops a terminal's toasts, badges and viewer state on close / project delete.

### OS notifications (v0.5.2)
- What to show and when is decided only by `os_notify::OsNotifyPlanner`, run last in `run_notification_syncs`; it
  diffs `AppState::attention`, so never add per-exit-path removal code. Platforms only show / remove / report clicks
  through `Window::apply_os_notifications` / `on_os_notification_clicked`.
- Test windows (`create_test*`, `headless`) never touch the registry, `%LOCALAPPDATA%` or OS notifications.
- Windows: the HKCU AUMID `rocks.tably.noriba` is written on every boot; never set a process AUMID; never initialise
  COM for notifications; remove only this instance's group (`noriba-<instance key>`). Toast commands are queued and
  applied at dispatch depth 0, never inside an `App` handler.
- macOS: never touch `UNUserNotificationCenter` without a bundle id; UN / AppKit calls (and `bring_app_forward`) run on
  their own main-queue turn, never while `App` is borrowed; remove only identifiers / `userInfo.instance` of this instance.
  UN calls skip `platform/macos/side_effects` (manual OSNOTIFY-010) and the UN delegate selectors have no MEV rows.
- An open Terminal Settings hint is refreshed in Phase A (`App::sync_os_notify_hint`), so a platform whose availability changes
  on its own must wake a frame (Windows `os_notify::flush` posts `WM_NORIBA_WAKE`, macOS dispatches `OsNotifyStatusChanged`).

### App themes (v0.5.3, retro themes #110)
- Colors come only from `Palette`; no `Rgb::new` outside `tokens/palette.rs`, `tokens/themes/` and tests.
- 12 concepts × Light / Dark = 24 GUI themes (`ThemeConcept::ALL`, 4×3 grid in Appearance tab) and 15 built-in terminal color schemes (`BUILTIN_SCHEMES`). Every GUI theme passes the 22 WCAG contrast checks (`every_theme_meets_the_contrast_rules`, including active sidebar states); `EightBit` (`eightbit-light` / `eightbit-dark`) uses strictly pure 3-bit digital RGB (`0x00` or `0xFF` per channel) across all 24 core tokens and `on_danger`.
- A theme change goes only through `App::apply_theme` (swap palette, rebake shadows, `Window::set_dark_chrome`, invalidate).
- `[appearance]` enums are lenient: an unknown value falls back to the default with a warning (never fails or quarantines `settings.toml`).
- Windows: the dark title bar DWM call is applied by `appearance::flush` at dispatch depth 0 (before `modal::flush_all`) or before the loop.
- macOS: window appearance runs on its own main-queue turn through `side_effects` (`SideEffect::Appearance`).
- Settings tabs: internal names stay `TerminalSettings*`, modal size is 540 × 600 DIP, focus order comes from `focus_order()`.

### Terminal messaging (v0.5.4)
- Secret = `MasterKey` (Argon2id over the passcode, salt = project name), built only by
  `MasterKey::derive(project_name, passcode)`; the mDNS TXT `project` is the one-way `project_hash()`.
  Nothing derived from the passcode both ways goes on the wire unauthenticated.
- One `MessagingHost` per project (`App.messaging`), picked by the requesting terminal's project,
  never the active one; built at boot off the UI thread for every project with a passcode (a request
  meanwhile is answered "starting" and the CLI retries), reconciled in Phase A by
  `sync_messaging_hosts` (dropped without passcode / project, rebuilt with its joins on rename).
  Test apps keep `messaging_mdns` off and build hosts synchronously.
- Never block the UI thread: `MessagingHost::submit` answers from the worker (`IpcStep::Network`), `--wait` is clamped by
  `discovery_wait` under the IPC `REPLY_TIMEOUT`, the blocking `handle_ipc_request` is for tests. `MessagingHost::drop`
  never joins the worker (a shutdown flag ends the browse; the daemon shutdown wait runs on its own thread). Each peer
  gets a short-lived thread (at most `MAX_INFLIGHT_PEERS`, more closed at accept) behind a `DeadlineStream`
  (absolute `PEER_DEADLINE`), then `WakeFn`; `send_message` is bounded the same way (connect + handshake + frame under one deadline).
- Routing: the sender resolves roles / id prefixes (`select_targets`), addresses each payload to one
  exact peer id, names the requested role on a role-addressed send, and `deliver_plan` stops at the
  first peer that takes the frame unless `--all`; the receiver matches only an exact id of its own
  joined, alive terminals and, when the payload names a role, the role it joined with (roles are
  unauthenticated), runs `sanitize_content` (no ESC / C0 / C1) and injects via `paste_into`
  (one bracketed paste that strips `ESC[201~`, CR after the bracket only when `auto_enter && !no_enter`; without bracketed paste a delivery that may not execute has its CR / LF flattened).
- Sender header: `MessagePayload.sender_role` is `#[serde(default)]` and `WIRE_VERSION` stays 1;
  the role is resolved on the UI thread (`dispatch_ipc_request`, from the host's join table), never by the
  worker. The receiver pastes `format_sender_header` (`[noriba msg from <role|->@<host> <id|->]`, every
  value through `txt_value`) + LF + text as one paste unless `TerminalMessagingInfo.raw` (`msg join --raw`);
  a `-` role also means a pre-v0.5.7 sender; the header is the sender's claim, never trusted; `raw` survives a rename's rebuild.
- Discovery: a terminal registers under `subtype_domain(project_hash)` (first 32 hex) but browsing
  queries the base `SERVICE_TYPE` and filters on TXT `project`; every other TXT value goes through
  `txt_value` (no control chars, capped) and `msg list` prints nothing else. `unregister` returns only after the daemon
  acknowledged the Goodbye and `Drop` / `shutdown` stops the daemon thread (both bounded by `DAEMON_REPLY_WAIT`), so
  never keep a `DiscoveryService` alive past its host.
- Delivery tries `candidate_addrs` in order (IPv4 only: loopback for a same-host peer, then private, other, link-local last) through
  `deliver_first_reachable`, bounded by the job budget. A send without `--all` stops waiting for the
  `PeerTable` only on `send_can_stop` (a selected peer with a non-empty `candidate_addrs`), never on an
  id match alone. `ensure_messaging_host` says why a host is missing and the CLI shows it.

### Remote terminal view (#87)
- Mirror connections are their own kind on the messaging port: `MIRROR-CLIENT` / `MIRROR-SERVER` labels,
  their own cap `MAX_MIRROR_PEERS` (the `msg send` path is untouched), per-direction keys + counter nonces
  (a failed stream is poisoned), `MAX_MIRROR_FRAME`; `apply_screen` refuses grids over `MAX_MIRROR_COLS` / `LINES`.
- `RemoteHub` (`AppState.remote`) holds no `Session`; ids are minted locally per (peer instance, remote UUID)
  and never persisted. Input to an active remote terminal goes nowhere and asks no frame (`active_is_remote`), unless the
  remote-input field has focus (`remote_input_has_focus`).
- Remote attention is injected by `sync_remote_terminals` (one `since` per wait epoch); the local tracker is
  never touched. Each host's continuous browse never calls `stop_browse`; `msg list` / `send` answer from
  the `PeerTable`. `publish_*` are called only from the UI thread (Phase A `sync_mirror_publish`).
- Publisher `sharing` gate: join / leave / rebuild keep it; `Wants` are intersected with it, `publish_screen` and the replay filter on it.
- Remote input (v0.5.17, ADR 0004): a reply is sent only from the GUI panel, never through `noriba-cli` / IPC (an agent must not approve another's push). `Input` goes only to a peer whose Hello `app_version` passes `supports_input`
  (>= 0.5.17); `MIRROR_VERSION` stays 1, `Hello` is unchanged, new `MirrorFrame` variants go last. The wire carries logical
  keys: the publisher encodes them from the terminal's own modes (`key_event_for`), cleans text (`clean_reply_text`: one
  line, `MAX_INPUT_TEXT`) and injects in Phase A (`sync_remote_input`) only into a joined, sharing (not `--no-screen`),
  alive terminal in that subscriber's `Wants`; one `InputResult` per input, a delivered reply acknowledges the wait, logs
  never hold the text. The field takes keys / chars / paste / IME only while focused; the viewer's outbox is dropped on
  disconnect, nothing is replayed (the publisher still applies inputs already received).
- Forget rules: `PeerLost` -> Stale, forgotten after 150 s; `PeerGone` / `Gone` / an empty list -> removed at once; a new
  instance on the same host replaces a Stale peer; every forget calls `MessagingHost::forget_peer`.

### Terminal links (#3)
- Anything leaving noriba (URL, folder, image, allowlisted file) opens only after the `OpenExternal` confirmation (focus on
  Cancel) via `open_path` / `open_url`; other files off `OPEN_ALLOWLIST` get a notice.
- Every fs read runs on a probe thread; classify, confirmation, viewer and `open_path` use `Probed.path` (canonical),
  never the link. `link_path_shape_ok` refuses UNC / device / `\??\` paths except `\\wsl.localhost\` / `\\wsl$\` (SMB
  leaks NTLM) and `/net`, `/Network`; `resolve_link_path` also control / bidi chars and (Windows) drive-less results.
  Clicked URLs pass `validate_link_url` (no userinfo).
- Ctrl (Cmd) + click on a link never reaches the app; an unresolvable path / refused URL is no link; under mouse tracking
  only a probe-confirmed path (3 s cache) or a URL counts; hover ends on leave / focus loss / modifier release.
  Remote terminals have no links; OSC 8 stays out of `WireCell`.

### Crash diagnostics, single instance, bundle
- 1 crash -> 1 report: the panic hook claims `CRASH_IN_PROGRESS` before entering `CRASH_ONCE`; the
  unix signal handler is async-signal-safe (pre-serialized `PreparedCrashContext`, no
  allocation; call `crash::refresh_prepared_context` when the state it captures changes; it chains
  to the previous handler, then `SIG_DFL` + re-raise). Action history / PTY output in reports are
  opt-in (default off) and `ActionKind::KeyDown` carries only the VK, never a Unicode scalar.
  DbgHelp calls are serialized by `DBGHELP_LOCK`.
- The GUI `noriba` is a Windows GUI-subsystem binary: its CLI modes write with
  `writeln!(std::io::stdout(), ..).ok()`, never `println!`.
- Single instance: the key is a fixed FNV-1a of the canonical exe path (never `DefaultHasher`);
  it is taken after the CLI-only modes and before config / settings / workspace load, and a lock
  failure falls back to a normal launch; the lock fd stays `O_CLOEXEC`; the macOS lock file
  (in `confstr(_CS_DARWIN_USER_TEMP_DIR)`, not `$TMPDIR`) is never unlinked.
- App bundle: never attach entitlements (`verify` rejects them); `--install` never deletes or
  replaces an app it cannot identify as noriba or that is running.
- Windows menu bar: item ids are `MenuCommand::tag()`, `WM_INITMENUPOPUP` greys items via
  `App::menu_item_enabled`, test windows get a menu only through `Window::test_install_menu`.
- About: `build.rs` watches `HEAD`, `packed-refs`, the branch ref and `logs/HEAD`. The pixel
  harness panics at the first scene missing from the baseline: before a `qa bless` compare against a copy of the baseline plus the new scenes.

## Testing conventions

- **A release is complete when Gate 1 and Gate 2 pass**: Gate 1 = `qa run --record <ver>` exits 0 on both OSes and
  `qa merge <ver>` / `qa status <ver>` exit 0; Gate 2 = the whole-branch review. Manual QA is
  not a gate: `manual` rows list what automation does not cover and are checked only when wanted
  (`--with-manual`); paths daily use rarely reaches (crash dialogs, hidden states, other monitors /
  IMEs) get automated tests.
- **QA items live in manifests** (`docs/qa/<area>.toml`): `auto` first, linked to real
  tests; a `manual` item needs `reason`, `expect` and a recheck policy. Run `cargo xtask qa lint` before committing.
- **An `auto` row must prove every property its title claims, on every OS it lists** - a
  predicate/flag check, a default-valued round trip or a string `contains` on a script is not
  proof; narrow the title or split the unproven half into a `manual` row.
- `tests` / `tests_macos` references must not point into a test file gated
  `#![cfg(target_os = "windows")]` as a whole - check its top-level cfg. Such files: the smoke tests
  (`conpty_smoke.rs`, `device_smoke.rs`), the **widget-tree tests** (`layout_tree.rs`, `hit_test.rs`,
  `dispatch_matrix.rs`, `state_semantics.rs`), `sidebar_hits.rs`, `terminal_settings_commit.rs`.
- **Hermetic tests**: a real shell runs with PowerShell `-NoProfile` + `HistorySaveStyle
  SaveNothing` or a temp `HOME` / `ZDOTDIR`, never touching the real `%APPDATA%` / `~/Library`.
  Never run the real `noriba` binary from a test on Windows - test in-process; several real
  processes = the test binary re-executed with a role in the environment (`tests/single_instance.rs`,
  `tests/crash_signal_unix.rs`). Read a test written by another agent before running it.
- Windows test windows (`Window::create_test`, used by `App::new_test_app`) have an in-memory
  clipboard and invalidation / `post_quit` counters; real windows never use these seams.
- On Windows `push_modal` opens a native modal window: a modal hit-test calls
  `App::test_render_modal_surfaces()` first (hit map in the modal's client coordinates), an inline
  modal / scrim test calls `App::test_force_inline_modals()`, and the modal's messages go to its HWND
  (`modal_surface_hwnd(i)`, `HandlerHarness::send_to`). macOS headless windows keep modals inline; a
  headless native-path test calls `App::test_headless_native_modals()` (then
  `test_render_modal_surfaces()` before hit-testing); a `macos_events` test reaches a real sheet via
  `MacHarness::sheet(i)` / `wait_for_sheets(n)` (events go to its `ModalView`).
- Test seams are `#[doc(hidden)]` and inert unless a test enables them. IMM32 is read via `ImeReader`. Close tests send
  `WM_SYSCOMMAND(SC_CLOSE)`.
- WebView2 tests use `Window::create_test_with_real_proc_shown`, a per-test temp data
  folder, one WebView at a time (`WEBVIEW_LOCK`), `HandlerHarness::pump_all`, and check
  the page through its DOM (`test_viewer_eval_*`).
- Windows OS-message tests go through `Window::create_test_with_real_proc` +
  `test_synth::install_handler_for_test` (one harness per thread; shown windows are no-activate
  tool windows that must not take the foreground; call `pump()` for messages DefWindowProc posts).
- **macOS AppKit tests** live in `crates/noriba-gui/tests/macos_events/` (`harness = false`, main thread, `MacHarness`); register each in `main.rs`'s table; one harness at a time; never send AppKit-performed chords (Cmd+H/M/Q, Ctrl+Cmd+F) as events; a new AppKit selector gets a MEV-* row and a `macos_events` test.
- **macOS viewer tests** boot with `MacHarness::boot_with_viewer`, query the page through `page_eval` and the `test_viewer_*` seams, settle WebKit with `settle_webkit` (`tests/macos_events/viewer.rs`), use one WKWebView per harness (its `Drop` calls `viewer::shutdown`). Harness limits (manual rows): no window becomes key (use `os_state`), never-ordered windows get no mouse / scroll, synthesized keys bypass the input method, no animation frames. A test changing a watched file waits for `wait_registered`.
- **A discovery round trip is proven only from a stranger daemon**: "peer X is found" waits past the
  peer's announcements (MSG-019: 4 s), then browses from a newer daemon.
- **`Pty` is a trait**: `NativePty` (portable-pty) and in-memory `FakePty` (prefer it for unit tests).
- **Metal-device tests** (macOS) use `noriba_render::metal::test_support`; they fail loudly (no skip) under `NORIBA_REQUIRE_METAL=1`; set it on a real Mac.
- **Every in-process self-dump test lives in `tests/minidump_concurrency.rs`**, never in the lib
  test binary.

## When adding a shell backend

`ShellChoice` (`crates/noriba-gui/src/state/shell_choice/mod.rs`) is the extension point; the picker's
enum is `NewTerminalShell` (`widget_id.rs`; `+` / `Ctrl+Shift+T` dispatch `OpenShellPicker`, entries
dispatch `WidgetAction::ShellPickerConfirm(shell)`; macOS has one entry and spawns at once). A new variant needs:
1. A `ShellChoice::to_pty_spec` case producing a `PtySpec` (encoding / argv / env / cwd) from
   `hook_dir: Option<&Path>` (never call `hook_dir()` inside; plain launch on `None`) and `lang`;
   availability in `ShellChoice::is_available()` (never cfg-gate the variant); a `shell_display_name`.
2. A `NewTerminalShell` variant if the picker offers it (`PickerShellEntry` in
   `available_picker_shells()`, `state/shell_choice/picker.rs`, per OS).
3. The `ShellChoice::from_new_shell` mapping (used by `App::spawn_terminal(shell)`).
4. Optional CLI plumbing (`cli.rs`, `--shell <kind>`): mirror `ShellKind` in `noriba-config` and map
   `PersistedShellChoice` (`noriba-config/src/workspace.rs`, `state/persist.rs`) for restore.
5. UTF-8 console-encoding setup (template: PowerShell in `state/shell_choice/windows_args.rs`).
