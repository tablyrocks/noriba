# Subsystem Invariants

> **Historical Context**: Design rationale, trade-offs, and historical bug investigations for these invariants are recorded in `docs/history.md`.

---

## 1. Terminal / VT (`noriba-terminal`)

- **Selection Buffer Rows**: `Terminal::selection` stores absolute buffer rows. Any code that inserts, removes, or replaces screen rows must shift or clear it.
- **Selection Clearing Rules**: `Terminal::feed` never clears selection (only `?1049l`, ED 2/3 touching the live screen, or evicting an endpoint row do); user input does (`Session::prepare_for_typing`, `clear_selection` in `send_as_paste`, and on a mouse event forwarded to a mouse-tracking application).
- **Cursor and Screen Wraparound**: `cursor_col < cols` always holds; the last-column state is represented by `Screen::pending_wrap`.
- **Row Moves and Screen Consistency**: Every row move inside the live screen goes through `scroll_up`, `scroll_down`, `insert_lines`, or `delete_lines`, which keep `rotate_selection`, the `wrapped` chain, and `last_leader` consistent.
- **Scroll Regions and Scrollback**: A whole-screen scroll region goes through `extend_buffer_by_one` / scrollback. A partial region never touches scrollback.
- **Cell Blanking & Background Color Erase (BCE)**: Cells blanked by erase, insert, delete, or scroll come from `Terminal::erase_cell()` / `erase_row()` (BCE: current background color only). Fresh grids, `?1049h`, and wide-glyph repair stay `Cell::default()`. Reflow padding uses the logical line's trailing fill color for the last chunk and empty fill lines; non-last chunk spill gaps stay `Cell::default()`. `Row::fill_bg` caches the line-fill color across exact-fit reflows and is cleared on every in-place cell mutation outside reflow.
- **Wrap Links on Erase Operations**: A soft-wrap link between adjacent rows (`Row.wrapped`) is maintained only while edge cells hold content. When an erase operation (EL, ED, ECH) or character deletion (DCH) clears the rightmost cell (`cols - 1`), the wrap link to the row below is broken (`unlink_right`). When it clears the leftmost cell (`0`), the wrap link from the row above is broken (`unlink_left`). When both edges are erased (or a full display range is cleared), both links are severed (`unlink_row`, `unlink_range`).
- **Terminal Title Readers**: Title readers (attention, notifications, etc.) use `Terminal::title()` live, never `take_title_update`.
- **Display Name Rule**: `TerminalSpec::display_name` is the single "name > cwd basename > shell name" rule across all UI.
- **Ambiguous Enclosed Alphanumerics**: Ambiguous enclosed alphanumerics (U+2460..U+24FF, U+2776..U+2793) take exactly one cell. The shared `GridPainter` compresses their glyphs into one cell and restores the canvas transform after each draw.
- **IME Preedit State**: "Converted" mode is decided strictly by the mode (any attr-1 unit = converting), never by the attribute byte directly.
- **WCAG Contrast & Selection Colors**: Target-clause and selected-text colors come from the scheme in `grid/contrast.rs` (WCAG); selected text is recoloured only below 4.5:1.

---

## 2. PTY, Sessions and Shell Launch

- **Exit Classification**: Never classify a process exit from `is_alive()` alone — always wait for `exit_status()` (`app/exit_reap.rs::exit_decision`, `EXIT_STATUS_GRACE` = 2 s).
- **Windows `NativePty` Win32-Input Mode**: Windows `NativePty` sends non-ASCII BMP input as win32-input-mode Unicode events. Once a session has sent one (`win32_input_sent`), ConPTY drops an unfinished VT introducer, so a trailing ESC run / ESC + one of `[ ] O P X ^ _` / ESC DEL is sent as key events (`split_pending_tail`); sessions that never sent BMP text stay byte-unchanged.
- **Shell Launch Plumbing**: Every shell launch path (spawn, restore, first run, new terminal, Reconnect) goes through `apply_session_env` and passes `App.hook_dir` / `App.lang`. Reconnect uses the same `App::launch_spec` as spawn (restore / first run skip `hook_dir_if_complete`, roadmap §5.3).
- **Child Environment Isolation**: Environment additions come from `noriba_pty::child_base_env`, never noriba's own process environment.
- **Antigravity OSC 7501 Opt-In (v0.5.35, #114)**: `apply_session_env` (`viewer/session_env.rs`) adds `AGY_CLI_OSC7501=on` to `PtySpec.env` on every launch path only when the spec does not already set it (a user value wins), and lists it in `WSLENV` next to `NORIBA_TERMINAL_ID` / `NORIBA_IPC` so WSL sessions see it.
- **Bundled Console Host (v0.5.23, #124)**: Windows sessions run on the bundled Windows Terminal console host (`noriba_pty::conpty`: `conpty.dll` + `OpenConsole.exe` embedded, written to `%LOCALAPPDATA%\noriba\conpty\<HOST_VERSION>\`, `conpty.dll` pre-loaded by full path). The host is loaded **once per process and before the first `NativePty` spawn** (`App::new` installs it before `from_parts`; a later `load` is `AlreadyLoaded`); `OpenConsole.exe` must stay next to the DLL or `conpty.dll` silently starts the inbox conhost (`active_host()` reports `HostMissing`). Any failure, and `NORIBA_INBOX_CONPTY=1`, keep the inbox conhost and log; never make startup depend on the bundled host.
- **Embedded Shell Scripts**: Embedded sh / bash / zsh scripts under `crates/noriba-gui/src/shell_integration/` must use LF line endings (`.gitattributes` covers `*.sh`, `*.zsh`, `.zshenv`, `bin/noriba-cli`). The bash / sh scripts must remain Bash 3.2 compatible.
- **OSC 7 Percent-Encoding**: OSC 7 paths are percent-encoded byte-wise in both hooks.
- **OSC 133 P Property (#93)**: Both bash and zsh hooks emit `OSC 133 ; P ; home=<encoded-path>` once on initial precmd. `noriba-terminal` validates length (<= 1,024 bytes) and control characters before percent-decoding into `Terminal.home`. `noriba-gui` mirrors it to `TerminalSpec.home`, which `display_cwd_path` prioritizes over host home for separator-agnostic tilde abbreviation.
- **WSL Binary Command**: In WSL, `noriba-cli` is a real command binary (`<hook>/bin/noriba-cli`), never a shell function.

---

## 3. Rendering and Frames

- **Two-Phase Render Model**: `App::render` Phase A (pump / reap / syncs) always runs; Phase B (widget tree + GPU) is skipped while the window is hidden (`WindowState::is_hidden()`: minimized or occluded). On Windows, a `WM_NORIBA_WAKE` for an iconic window dispatches Paint directly.
- **macOS Redraw & FramePolicy**: Every redraw is `RedrawScheduler::request` (full) unless provably limited to a rect (never use `request_partial` for content PTY output can change). `FramePolicy` (`app/frame_policy.rs`) alone decides partial frames: only for a blink-only request that fed no PTY bytes, reaped no session, and follows no time-driven visual or sticky failure; code that pumps a session or changes on-screen state by time alone must feed it. `get_update_rect` is called once per render.
- **Windows Painting & Follow-up Frames**: `wnd_proc` calls `ValidateRect` after Paint, wiping any `InvalidateRect` made inside `render`; follow-ups use `Window::request_frame_after_render` / `request_frame_at`. Main-window-only repaints use `window().invalidate()`; `App::invalidate` also repaints modal windows.
- **Direct2D Clip Pop**: A Direct2D `PushAxisAlignedClip` is always popped, even on error paths.
- **Blink-Park Refresh**: The blink-park predicate must be refreshed wherever modal / spawn / close / settings state changes.
- **Native Notifications & Inline Notices (#213)**: In-app floating toast overlays are decommissioned; command completion and startup crash reports route through native OS notifications (`os_notify`), dead sessions offer inline header action buttons (`Reconnect`, `Close`), and link errors use a temporary header status notice.
- **Win32 Platform Boundary**: Win32 calls never appear in `app/**`; they go through `Window` methods.
- **Grid Glyphs & Preview Cards**: Grid glyphs use `Canvas::draw_grid_glyph` (Direct2D: bitmaps; grayscale text); preview cards use `draw_cached_layer` + `PreviewCardCache` (<= 100 ms stale).
- **Cached Layer Invariant**: `draw_cached_layer` content leaves the canvas transform unchanged and paints an opaque background under any `draw_text`.
- **Key Sends, Cursors & Blink**: A key sent only to the shell asks for no frame (the echo's wake or `ECHO_FALLBACK` paints it; meanwhile a cursor show / hide alone draws nothing, `FedChange`); typing restarts the blink; a wheel `NoOp` paints nothing.
- **Carousel Height (#139)**: The carousel height is injected into `LayoutEngine::compute` every frame; a hidden carousel has no node, so no card is drawn or hit.
- **MetalBackend Size Tracking (#156)**: On macOS, `MetalBackend::size` answers its Rust-side `size_px: (u32, u32)` rather than querying CoreAnimation's `drawableSize()` across thread boundaries; `resize` disables CoreAnimation actions via `CATransaction` around `setDrawableSize`. Headless viewer unit tests suppress background FSEvents watcher threads via `test_disable_viewer_watch` and serialize headless surface passes under `VIEWER_TEST_LOCK`.
- **Ambient Tick (#148)**: A frame asked for only by a wake (`FrameCause`: `wake` without `explicit`), with nothing in the active terminal (`FedSummary`) and no deadline due, is deferred to the ambient tick and always arms `DeadlineKind::AmbientOutput` (`app/ambient.rs`); every explicit request draws at once; ambient deadlines (`AmbientOutput`, `PreviewRefresh`, `SidebarMotion`) share one grid (`FrameDeadlines::snap_ambient`); `AmbientOutput` armed for output taken in now lands on the first grid point strictly after now (`snap_ambient_after`, no backward slack). A background session that hits its pump budget asks for a wake-only frame (`Window::request_wake_frame`: Windows posts `WM_NORIBA_WAKE` with `WAKE_WPARAM_DEFERRED_WAKE`, macOS queues a main-queue block; the wake is marked when dispatched, never inside the render that asked), so its backlog keeps draining after a presented frame and while minimized (the iconic `WM_NORIBA_WAKE` paint path).

---

## 4. Input and Shortcuts

- **Shortcut Scheme**: Shortcuts are `Ctrl+Shift+X` on Windows and `Cmd+X` on macOS (1:1 mapping, `ShortcutScheme` in `shortcut.rs`). The only exceptions are `Ctrl+,` (Settings) and `Shift+PgUp/PgDn`.
- **Alt / Option Handling**: Alt / Option belongs to the shell. macOS Option-as-Meta is skipped while a modal is open or the reply field has focus, and the JIS ¥ key is never Meta.
- **Key Repeat Counts**: `WM_KEYDOWN` / `WM_CHAR` repeat counts apply only to PTY sends (`send_key_repeated`, max 64).
- **Windows Alt Keys & Menu Bar**: `WM_SYSCHAR` goes to `InputRouter::on_sys_char`; Alt+F4 is never sent, and no Alt key reaches the shell while a modal is open. `SC_KEYMENU` stays swallowed and there is no accelerator table (the menu bar is mouse-only; Alt / F10 go to the shell).
- **Mouse Routing Rules**: A non-left button is handled only on `MainTerminalBody` while no left gesture (selection / splitter / scrollbar drag) is active; a non-left release is routed before the end-drag code; motion is reported to the PTY only for buttons whose `pressed_route` is `Pty`. Never clear drag state on a mouse move. `App::new_test_app()` has clipboard features OFF.
- **Windows Ctrl+Shift Chords**: A handled Ctrl+Shift+letter shortcut / chord arms the router to drop only its matching C0 `WM_CHAR`, never an arbitrary next char (`P` = TogglePreviews drops 0x10).
- **Drag-and-Drop**: Drag-and-drop never auto-sends Enter; a macOS Finder drop is re-gated on the actual drop.

---

## 5. Modal Windows and Sheets

- **Windows Modal Lifecycle**: Modal HWNDs are created / destroyed only by `modal::flush_all` after the outermost handler call returns (`dispatch_depth() == 0`); `modal_wnd_proc` hands input to the main `wnd_proc`; closing re-enables the owner before `DestroyWindow`; activation moving between noriba's own windows (`modal::is_own_window`) is not a focus change.
- **macOS Sheet Lifecycle**: Sheets are created and ended only by `Window::apply_sheets` on its own main-queue turn (except `end_all_sheets` on App drop), never while `App` is borrowed and with no sheet-host borrow across an AppKit call; `ModalView` interprets no input (it routes to `TerminalView`'s paths); sheets share the main `CoreTextFontLoader`; a retired sheet drops all input until `endSheet:`. Key moving between the main window and its sheets is not a focus change (`platform/macos/modal::focus_report`); sheet frames are skipped while the main window is hidden. `MacHost`'s IME callbacks repaint through `App::invalidate`; while composing no key reaches the router.
- **Native Modal Declaration**: While a native modal is declared (`App::modal_is_native`), `build_widget_tree` adds no scrim / modal node and `App::hit_test_at` reads the modal surface's hit map. A failed surface draws inline until the modal stack empties.

---

## 6. macOS AppKit Hosting

- **Borrow Invariants**: Never hold the `RefCell<App>`, `ViewerHost`, or sheet-host borrow across an AppKit / WebKit call; `NoribaPageView`'s first-responder callbacks use `try_borrow_mut` and drop the report when busy.
- **Key Down Forwarding**: `keyDown:` must forward to `-interpretKeyEvents:`.
- **Key Equivalents Routing**: `ContainerView::performKeyEquivalent:` asks the router; while a sheet is attached it skips the router and the sheet's `ModalView` asks instead; `TerminalView`'s forwards to super.
- **Event Loop & View Architecture**: New `PendingInput` variants go in `event_loop/pending.rs` and are applied in `MacHost::apply` (`event_loop/host.rs`); `define_class!` selectors stay thin delegates in `event_loop/view.rs` with bodies in `event_loop/view_callbacks.rs`.
- **Quit Lifecycle**: Every path (Cmd+Q, Dock, menu, logout) funnels into `applicationShouldTerminate:`, which answers `NSTerminateCancel` unless `QUIT_CONFIRMED` is set and re-asks `App::on_close_request`; `post_quit` sets `QUIT_CONFIRMED` before `terminate:`. A new live OS read goes through `platform/macos/os_state`, a new OS side effect through `platform/macos/side_effects`.

---

## 7. File Viewer (v0.5.0)

- **Viewer State Location**: Viewer state lives in `AppState.viewer` (`ViewerHub`), one entry per terminal, never in `TerminalSpec`. Background threads (watch / load, IPC) talk to the UI through channels plus `WakeFn`; Phase A applies `sync_viewer_requests` -> `sync_viewer_activation` -> `sync_viewer_documents` and drops stale load generations.
- **Windows WebView2 Hosting**: The `ViewerHost` is a thread-local, taken out before any COM call; WebView2 callbacks only queue and post `WM_NORIBA_VIEWER`; the resource handler never reads the host (`with_host`). Pointer input reaches the page only through `InputRouter` (`InputHost::forward_viewer_mouse`); keys go to the page directly and noriba's chords are taken back in `AcceleratorKeyPressed` (`viewer::keys::accelerator_goes_to_noriba` -> `route_key_from_page`).
- **macOS Key Handling**: On macOS, `viewer::keys::page_owns_key` stays side-effect free.
- **WebView Creation & Lifetime**: WebViews are created, moved, and closed only outside any `App` borrow; their callbacks only queue / post. On Windows, `shutdown_viewers()` runs after `run_event_loop` and before the App is dropped; COM is initialised only by the viewer host. On macOS, the WKWebView is created once, then hidden and reused (never destroyed); `applicationWillTerminate:` releases the page and removes the IPC socket.
- **Page Synchronization & Resources**: What to push to the page is decided by the OS-neutral `viewer::page_sync::PageSync`; page resources are shell files and images under the document folder only; `Window::open_url` accepts only http / https; scroll messages apply only when their version equals the active viewer's.
- **Viewer Focus Policy**: Viewer focus is given only while `App::viewer_focusable()`; `render` drops it before drawing a frame that cannot show the page; and while the page has focus the terminal cursor is hollow and no `ESC[O` is sent.
- **IPC Endpoint & Security**: The IPC endpoint is current-user only (pipe DACL = user SID + SYSTEM, `PIPE_REJECT_REMOTE_CLIENTS`, unix socket 0600); one round trip per connection, requests up to 64 KB, 5 s reply timeout, and a stalled client never pins a thread.
- **`noriba-cli` Tool Invariants**: `noriba-cli` is a separate console binary that must not panic on a closed stdout; it parses with `parse_args` before touching env / stdin and reads stdin only when `msg send` has no message argument; file arguments resolve only via `resolve::absolutize` (WSL: translate once). The `terminal` subcommands have their own section (§17).
- **Process Crash & Failure Recovery**: A render-process (Windows) / WebContent (macOS) failure reloads the page once; another within `CRASH_STABLE` (30 s) gives up (`viewer::crash`). A WebView2 browser-process exit is reported at once with no reload. Never re-arm the reload on the shell's `ready`.
- **macOS Navigation Limits**: On macOS, `allowsLinkPreview` stays off, only `noriba-viewer://app/` is navigable, and a stopped scheme task is never answered.
- **Mermaid Diagrams (v0.5.34, #138)**: `.mmd` / `.mermaid` (any case) are `DocumentKind::Mermaid` (10 MB cap, no lines or pages: `goto` / `find` answer `IMAGE_NO_PLACE`, `outline` answers `no outline (Mermaid diagram)`, `status` uses the image form); the page renders them, and ```` ```mermaid ```` fences in Markdown, with the bundled `mermaid.min.js`, served only by `noriba_viewer::shell` from the embedded asset and injected on demand (never a network fetch, CSP unchanged). A syntax error shows an error banner with the source, never a blank document.
- **Document Classification & Code Mode**: For source code, `document_kind` is Markdown / PDF, an image extension (not `.svg`) -> `None`, everything else `Code`. The binary sniff (NUL in the first 8 KiB) lives in the loader (`LoadEvent::Binary`); the page gets language ids only from `noriba_viewer::code::language_for` and ignores `setMode` while `#code` exists. The header shows the language where the PDF page indicator sits.

---

## 8. Viewer Navigation (v0.5.14)

- **Jump State & PageSync**: A jump lives in `ViewerState.jump` and `PageSync` pushes it once per `seq` after the document: never again on a reload or a switch back, again after `reset`.
- **PDF Request Parking**: A PDF `find` / `outline` rides `ViewerState.page_request` the same way; its IPC request is parked until `find-result` / `outline-result` with the same `req` + `version`, or the 30 s deadline.
- **Host-Side Search Execution**: `goto` answers from host-side text and never waits for the page; Markdown / code `find` and `outline` run in Rust over the source text, only a PDF's find / outline run in the page; `status` reads the last scroll report.
- **Page Focus & DOM Anchors**: The page never takes focus and never sets `location.hash`; heading ids carry the `h-` prefix and `#` links are resolved by the page. `pdf_view.page` / `status` stay the page at the viewport's top edge.

---

## 9. PDF (v0.5.8)

- **Document Kind Detection**: A document's kind comes from `document_kind` (extension, case-insensitive); never branch on `is_markdown` elsewhere.
- **Equality Invariant**: `DocContent::Pdf` equality is digest + length, not the raw bytes.
- **Serving PDF Content**: `pdf/<version>` is served only from the declared `PdfBytes` (never from disk); another / no version is 404, and a stale one is refused.
- **pdf.js Assets**: pdf.js files reach the page only through the generated table: add files under `assets/pdfjs/`, never hand-edit the table.
- **Content Security Policy (CSP)**: The CSP is exactly `shell::csp` (script / worker / connect = shell origin + `'wasm-unsafe-eval'`; no `blob:`).
- **Execution Environment & Teardown**: `pdf-view.js` is ES2020 only; every non-PDF `setDocument` tears it down first.
- **Layer Virtualization**: Only canvases are virtualized; text and annotation layers persist until the zoom or fit changes.
- **Document Switching & Reloading**: A PDF push with a `position` is another document (switch / restore; `PageSync` never sends `null` there): `pdf-view.js` drops the shown one at once. `null` = a reload, swapped only once it opens.
- **Version Gating**: `PdfPosition` / `PdfInfo` are accepted only for the version the page shows.
- **Test Harness Seam**: `testPolyfillRaf` (the macOS harness's rAF seam) is inert in production.

---

## 10. Sidebar (v0.5.16)

- **Tile & Row Identification**: Tiles reuse `SidebarProject(pid)`, rows `TerminalListItem(tid)` (never a rail-only id); only `+` / ⚙ / `«` / `»` have their own ids. Collapsed builds no panel rows and no `WidgetNode::Splitter`; `App::toggle_sidebar` ends a drag.
- **Display Order vs MRU**: The display order (`AppState::projects`, saved) changes only on create / delete; Ctrl+Shift+Up/Down and Previous / Next Project step through it (`App::project_cycle_order`), never the MRU. Activation updates `project_mru` (what deleting the active project activates) and `last_active_terminal` (what a tile activates); neither is saved.
- **Sidebar Reveal & Scroll Clamping**: `sidebar_reveal_pending` is set by `set_active_*` / `cycle_step` / `toggle_sidebar` / restore and consumed by the build, which also clamps `rail_scroll_y` / `panel_scroll_y`.
- **Width Limits**: Widths are constrained to 256..=500 DIP (`AppState::SIDEBAR_{MIN,MAX}_PX`; a restored width is clamped, non-finite -> default); collapsing never changes `sidebar_width`.
- **Status Marks (#158)**: no colour emoji in any status draw path; glyph marks (remote OS, stale, msg, dead, bell, viewer) are drawn only through `status_badges::draw_mark`; the status dot of rows, cards, labels and the popup only through `status_badges::draw_status_dot` (`StatusDot`); the rail's tile discs (the 14 px wait count disc and the 8 px dot) are drawn by `project_rail` itself but take their color from `RailStatusIndicator::dot()` -> `StatusDot::color(Panel)` and the 8 px dot's geometry from `status_badges::bounced_dot_bounds`, the same as `draw_status_dot`.
- **ELSEWHERE Priority**: ELSEWHERE classifies waiting → failed → dead → bell → stale (`notable_kind`), not in `stack()` order. `DeadlineKind::SidebarAge` is armed only while ELSEWHERE shows an age; its frame is full.
- **Sidebar Motion (#140)**: the bounce (a hop every 2400 ms; a pure function of a 0..1 phase) is a function of `AnimationState::motion_origin` and of what appeals: a row or card hops when its `appeal` is set (the gui passes a phase only then) and its dot `StatusDot::bounces`, a tile when `RailTile::bounces` (itself `appeal` and `RailStatusIndicator::dot().bounces()`); `tree_has_bounce` arms frames from rows' and cards' `appeal` and tiles' `RailTile::bounces`; it is driven only by `DeadlineKind::Bounce` (#158: a full frame every 33 ms during the 650 ms hop and one wake-up at the next hop's start while it rests, so no frames at rest; not ambient) or, deferred in the background on battery with the opt-in, by `DeadlineKind::SidebarMotion` on the 250 ms ambient grid; never an `invalidate` inside `render`.
- **Header Label Tick (#158)**: the active terminal's header label is kept live only by `DeadlineKind::StatusLabel`, armed at the first ambient grid point at or after the label's next visible change counted from the label's own start (`App::sync_status_label_deadline`, `next_label_change`): "Running — Ns" from the command's `start` at each second; an OSC 7501 wait ("Question — 3s", `format_status_time`) from `waiting_since` at each second under a minute, then at each minute, hour and day boundary; the plain "Waiting for input — Nm" at each minute. It is replaced (never kept earlier) when the boundary moves, runs in Phase A before the hidden gate, and is disarmed when no counting label shows (idle active terminal, a remote active terminal whose one-second age refresh already redraws its wait counter) and while the window is hidden (a past-due slot would be replaced by every later `arm` and wake the hidden window); the first visible frame re-arms it. `render` never invalidates or requests a follow-up frame for it (an invalidate during render queued a second full macOS frame), so it neither doubles frames nor freezes in an unfocused window with no output.
- **Running Splits into Agent and Process (#144)**: `SessionStatus::Running` carries `by: RunBy` (`Agent` = OSC 7501 working, `Process` = a plain OSC 133 command; an agent's Idle report wins over a shell command) and `WireStatus::AgentWorking` is the remote agent form. Only an appealing agent wait, error, done or running dot bounces and arms `DeadlineKind::Bounce` (#158; a running agent bounces since #177); a process is the static grey `StatusDot::Process` and the grey tile dot (`RailStatusIndicator::Process`, ranked below an agent's), regardless of `[sidebar] motion`. The main terminal header label follows `by` too (#158 R10: an agent's dot and text are blue `StatusTone::Running`, a process's grey `StatusDot::Process` and `StatusTone::Neutral`); every other reader of `Running` (OS completion toasts, the header label tick, shared state, jump) ignores `by`.
- **Agent Standby (#177)**: an agent that reported OSC 7501 idle (`Session::is_osc7501_idle`) shows the static blue `StatusDot::AgentIdle` (`bounces()` is false; Panel `status_running`, header `status_running_on_header`) and the header label `Ready` (`StatusTone::Running`); a plain idle shell shows nothing. Ranks: badges Attention > Failed > Running (agent) > AgentIdle > Process; rail `Waiting(n)` > Error > Done > Running > `RailStatusIndicator::AgentIdle` > Process. `row_appeals(is_waiting, is_running)` is exactly `is_waiting || is_running` (agent running only): no suppression for the active terminal or a focused window, so a waiting or working row, card or tile keeps hopping while looked at; the main header dot never bounces. Remote peers get `WireStatus::AgentIdle` (appended last; `MIRROR_VERSION` stays 1).

---

## 11. Notifications and OS Notifications

### Notifications and Attention
- **Phase A Sync Entry**: `run_notification_syncs` is the single Phase A entry for attention / notification / focus reports; OSC 133 D is applied last.
- **Session Bell Draining**: BELs are drained exactly once per frame by `take_session_bells` (a waiting terminal's bell sounds, no unread badge).
- **Focus Reporting**: Each focus report is one `send`. Dead sessions are skipped; Reconnect reseeds the tracker and resets 1004.
- **Notification Cleanup**: `AppState::forget_terminal_notifications` drops a terminal's unread badges, attention, and viewer state on close / project delete; its OS completion notification is removed by `OsNotifyPlanner` once the terminal is gone (#213).

### OS Notifications (v0.5.2)
- **Central Decision Engine**: What to show and when is decided only by `os_notify::OsNotifyPlanner`, run last in `run_notification_syncs`; it diffs `AppState::attention`, so never add per-exit-path removal code. Platforms only show / remove / report clicks through `Window::apply_os_notifications` / `on_os_notification_clicked`.
- **Test Isolation**: Test windows (`create_test*`, `headless`) never touch the registry, `%LOCALAPPDATA%`, or OS notifications.
- **Windows Notification Requirements**: The HKCU AUMID `rocks.tably.noriba` is written on every boot; never set a process AUMID; never initialise COM for notifications; remove only this instance's group (`noriba-<instance key>`). Toast commands are queued and applied at dispatch depth 0, never inside an `App` handler.
- **macOS User Notifications**: Never touch `UNUserNotificationCenter` without a bundle id; UN / AppKit calls (and `bring_app_forward`) run on their own main-queue turn, never while `App` is borrowed; remove only identifiers / `userInfo.instance` of this instance. UN calls skip `platform/macos/side_effects` (manual OSNOTIFY-010) and the UN delegate selectors have no MEV rows.
- **Settings Hint Refresh**: An open Terminal Settings hint is refreshed in Phase A (`App::sync_os_notify_hint`), so a platform whose availability changes on its own must wake a frame (Windows `os_notify::flush` posts `WM_NORIBA_WAKE`, macOS dispatches `OsNotifyStatusChanged`).
- **Wait Kind in the Planner (v0.5.25)**: a new wait is keyed by `(since, kind)`, so a kind change inside one wait posts again; the body falls back to the kind's words (`fallback_body`) and Hide Message shows only that fallback; OSC 7501 `msg=` enters as the session's `NotificationText` (Blocked / Done / Error only) and beats an OSC 9 text of the same frame; a kind change without a new text drops `last_wait_text`.

### Status Item (#144)
- **Built in Phase A**: the tray icon / menu bar item view comes from `StatusSummary` and is built and pushed in Phase A (before the hidden gate in `render.rs`), so it stays current while the main window is hidden or minimized; the popup draws whether or not the main window is hidden. `DeadlineKind::StatusItemAge` wakes a hidden window while something waits.
- **Pushed Only on Change**: `App::sync_status_item` hands the platform a `StatusItemView` only when it differs from the last pushed one; an unchanged frame touches neither the shell nor AppKit. The one exception (#158): an OS light / dark change re-pushes the unchanged view (`App::on_os_appearance_changed` → `Window::refresh_status_item`) and recomposes the icon / title in the Sky Light / Dark colours of the OS appearance (Windows: `status_item::recolor` / `RECOLOR`, called by `wnd_proc` itself so a suspended handler cannot drop it; macOS: the `AppleInterfaceThemeChangedNotification` observer).
- **Unowned Popup**: the status popup window / panel has no owner and is never counted as noriba focus (`WindowState::focused`, `is_own_window`); opening it never acknowledges a wait. A row activates through `App::activate_from_outside`, which never calls `SetForegroundWindow` while `App` is borrowed.
- **One Icon per Exe Path**: the Windows tray `guidItem` derives from `instance_key_for_exe`; on `NIM_ADD` failure the stale registration of this GUID is deleted and the add retried with the GUID, then without it, then the app continues without a tray (logged).
- **Test Windows Never Touch the Shell**: `Window::create_test*` and macOS headless windows never create a real tray icon, status item or panel; they record the calls (`test_status_item*`).

---

## 12. App Themes (v0.5.3, Retro Themes #110)

- **Palette Token Restriction**: Colors come only from `Palette`; no `Rgb::new` outside `tokens/palette.rs`, `tokens/themes/`, and tests.
- **Theme Matrix & Contrast Rules**: 12 concepts × Light / Dark = 24 GUI themes (`ThemeConcept::ALL`, 4×3 grid in Appearance tab) and 27 built-in terminal color schemes (`BUILTIN_SCHEMES`). Every GUI theme passes the 22 WCAG contrast checks (`every_theme_meets_the_contrast_rules`, including active sidebar states); `EightBit` (`eightbit-light` / `eightbit-dark`) uses strictly pure 3-bit digital RGB (`0x00` or `0xFF` per channel) across all 24 core tokens and `on_danger`.
- **Theme Application**: A theme change goes only through `App::apply_theme` (swap palette, rebake shadows, `Window::set_dark_chrome`, invalidate).
- **Configuration Parsing**: `[appearance]` enums are lenient: an unknown value falls back to the default with a warning (never fails or quarantines `settings.toml`).
- **Platform Chrome Updates**: On Windows, the dark title bar DWM call is applied by `appearance::flush` at dispatch depth 0 (before `modal::flush_all`) or before the loop. On macOS, window appearance runs on its own main-queue turn through `side_effects` (`SideEffect::Appearance`).
- **Settings Tabs**: Internal names stay `TerminalSettings*`, modal size is 540 × 600 DIP, and focus order comes from `focus_order()`.

---

## 13. Terminal Messaging & Remote Terminal View

### Terminal Messaging (v0.5.4)
- **Master Key & Passcode Security**: Secret = `MasterKey` (Argon2id over the passcode, salt = project name), built only by `MasterKey::derive(project_name, passcode)`; the mDNS TXT `project` is the one-way `project_hash()`. Nothing derived from the passcode both ways goes on the wire unauthenticated.
- **MessagingHost Lifecycle**: One `MessagingHost` per project (`App.messaging`), picked by the requesting terminal's project, never the active one; built at boot off the UI thread for every project with a passcode (a request meanwhile is answered "starting" and the CLI retries), reconciled in Phase A by `sync_messaging_hosts` (dropped without passcode / project, rebuilt with its joins on rename). Test apps keep `messaging_mdns` off and build hosts synchronously.
- **UI Thread Non-Blocking**: Never block the UI thread: `MessagingHost::submit` answers from the worker (`IpcStep::Network`), `--wait` is clamped by `discovery_wait` under the IPC `REPLY_TIMEOUT`, and the blocking `handle_ipc_request` is for tests. `MessagingHost::drop` never joins the worker (a shutdown flag ends the browse; the daemon shutdown wait runs on its own thread). Each peer gets a short-lived thread (at most `MAX_INFLIGHT_PEERS`, more closed at accept) behind a `DeadlineStream` (absolute `PEER_DEADLINE`), then `WakeFn`; `send_message` is bounded the same way (connect + handshake + frame under one deadline).
- **Role Shape & Validation (#44)**: `validate_role` in `noriba-messaging::discovery` is the single source of truth for role validation (non-empty, at most 64 characters, no whitespace, no `@`, no `[` or `]`, no control / C1 characters). Enforced at CLI argument parsing (`msg join --role` and `terminal open --role`) and re-enforced at the UI thread IPC handlers (`IpcRequest::MsgJoin` and `answer_terminal_open`). The sender header line still filters all fields through `txt_value` to guarantee safety against forged mDNS records.
- **Message Routing & Injection**: The sender resolves roles / id prefixes (`select_targets`), addresses each payload to one exact peer id, names the requested role on a role-addressed send, and `deliver_plan` stops at the first peer that takes the frame unless `--all`. The receiver matches only an exact id of its own joined, alive terminals and, when the payload names a role, the role it joined with (roles are unauthenticated), runs `sanitize_content` (no ESC / C0 / C1) and injects via `paste_into` (one bracketed paste that strips `ESC[201~`, CR after the bracket only when `auto_enter && !no_enter`; without bracketed paste a delivery that may not execute has its CR / LF flattened).
- **Sender Header Formatting**: `MessagePayload.sender_role` is `#[serde(default)]` and `WIRE_VERSION` stays 1; the role is resolved on the UI thread (`dispatch_ipc_request`, from the host's join table), never by the worker. The receiver pastes `format_sender_header` (`[noriba msg from <role|->@<host> <id|->]`, every value through `txt_value`) + LF + text as one paste unless `TerminalMessagingInfo.raw` (`msg join --raw`); a `-` role also means a pre-v0.5.7 sender; the header is the sender's claim, never trusted; `raw` survives a rename's rebuild.
- **Discovery Registration & Browsing**: A terminal registers under `subtype_domain(project_hash)` (first 32 hex) but browsing queries the base `SERVICE_TYPE` and filters on TXT `project`; every other TXT value goes through `txt_value` (no control chars, capped) and `msg list` prints nothing else. `unregister` returns only after the daemon acknowledged the Goodbye and `Drop` / `shutdown` stops the daemon thread (both bounded by `DAEMON_REPLY_WAIT`), so never keep a `DiscoveryService` alive past its host.
- **Candidate Address Delivery**: Delivery tries `candidate_addrs` in order (IPv4 only: loopback for a same-host peer, then private, other, link-local last) through `deliver_first_reachable`, bounded by the job budget. A send without `--all` stops waiting for the `PeerTable` only on `send_can_stop` (a selected peer with a non-empty `candidate_addrs`), never on an id match alone. `ensure_messaging_host` says why a host is missing and the CLI shows it.
- **Join Persistence (v0.5.35, #65)**: a join is mirrored on `TerminalSpec.messaging` (`PersistedMessagingJoin { role, desc, auto_enter, raw, share_screen }`, saved in `workspace.toml` as an optional field, so an old file loads with no joins): set by `MsgJoin` and by `terminal open --role`, cleared by `MsgLeave`. `install_messaging_host` re-joins from the previous host's join table when a host is rebuilt, otherwise from the saved specs (boot / restore); a failed re-join is logged and never blocks startup. A project without a passcode has no host, so its saved joins wait until a passcode is set.

### Remote Terminal View (#87)
- **Mirror Protocol & Transport**: Mirror connections are their own kind on the messaging port: `MIRROR-CLIENT` / `MIRROR-SERVER` labels, their own cap `MAX_MIRROR_PEERS` (the `msg send` path is untouched), per-direction keys + counter nonces (a failed stream is poisoned), and `MAX_MIRROR_FRAME`; `apply_screen` refuses grids over `MAX_MIRROR_COLS` / `LINES`.
- **RemoteHub & Input Isolation**: `RemoteHub` (`AppState.remote`) holds no `Session`; ids are minted locally per (peer instance, remote UUID) and never persisted. Input to an active remote terminal goes nowhere and asks no frame (`active_is_remote`), unless the remote-input field has focus (`remote_input_has_focus`).
- **Remote Attention & Mirror Publishing**: Remote attention is injected by `sync_remote_terminals` (one `since` per wait epoch); the local tracker is never touched. Each host's continuous browse never calls `stop_browse`; `msg list` / `send` answer from the `PeerTable`. `publish_*` are called only from the UI thread (Phase A `sync_mirror_publish`). A subscriber's registration and a `Wants` that adds a terminal wake the UI thread (#154: the replayed list / screen is the one last published while anyone watched), and a due `Mirror` deadline on a hidden window runs Phase A through the wake path (`wake_hidden_for_phase_a_deadlines`, with the #144 tray age; it disarms a due `Mirror`, Phase A re-arms it, and asks for a pending one itself). A hidden window never arms the remote header age (`Mirror` too), so a minimized viewer does not wake every second.
- **Publisher Sharing Gate**: Publisher `sharing` gate: join / leave / rebuild keep it; `Wants` are intersected with it, `publish_screen` and the replay filter on it.
- **Remote Input (v0.5.17, ADR 0004)**: A reply is sent only from the GUI panel, never through `noriba-cli` / IPC (an agent must not approve another's push). `Input` goes only to a peer whose Hello `app_version` passes `supports_input` (>= 0.5.17); `MIRROR_VERSION` stays 1, `Hello` is unchanged, new `MirrorFrame` variants go last. The wire carries logical keys: the publisher encodes them from the terminal's own modes (`key_event_for`), cleans text (`clean_reply_text`: one line, `MAX_INPUT_TEXT`) and injects in Phase A (`sync_remote_input`) only into a joined, sharing (not `--no-screen`), alive terminal in that subscriber's `Wants`; one `InputResult` per input, a delivered reply acknowledges the wait, and logs never hold the text. The field takes keys / chars / paste / IME only while focused; the viewer's outbox is dropped on disconnect, and nothing is replayed (the publisher still applies inputs already received).
- **Wait Kinds on the Wire (v0.5.25)**: `MirrorFrame::TerminalsV2` (last variant) carries the OSC 7501 kinds of the listed waits (`--no-screen` included, legacy waits absent); the publisher writes it only to a subscriber whose `Hello.app_version` passes `supports_wait_kind` (>= 0.5.25) and `Terminals` to every other, so an old viewer never sees an unknown variant; `Terminals` and `Wait` bytes stay as v0.5.16; `Wait.text` is the latest `last_wait_text`, not a snapshot.
- **Viewer Wait Updates**: a remote wait is keyed by its epoch (`since` is computed once per epoch); inside one epoch a kind or text change updates `RemoteTerminal.wait_kind` / `wait_text` and the attention kind in place (never `since`), a text change is pushed to the planner once, a kind without a listed id is ignored, and an old publisher's wait is a plain hand (`wait_kind: None`).
- **Seen (v0.5.31, #155)**: a remote terminal that becomes looked at (the same newly-seen transition as a local one, `acknowledge_newly_seen_wait`) sends `MirrorFrame::Seen { terminal, epoch }` (last variant) for its current wait, only to a Live peer whose `Hello.app_version` passes `supports_seen` (>= 0.5.31), only from the GUI (never `noriba-cli` / IPC); it is no input and never reaches a PTY. The viewer's writer sends a changed `Wants` before a queued `Seen` (`next_frame`), because the publisher drops a `Seen` for a terminal not yet wanted. The publisher's reader takes it only for a terminal in that subscriber's `Wants` (own rate limit, `MAX_PENDING_INPUTS` queue), and Phase A (`sync_remote_seen`, after `sync_remote_input`) applies it through `acknowledge_wait` only for a joined, sharing, alive terminal whose `mirror_wait_epochs` still equals the epoch, so the tracker keeps Permission / Question / Auth (and a legacy wait after OSC 7501). The viewer clears its own ring at once only for `Done` / `Error` (`looking_clears`); inside one epoch a list whose kind looking does not clear puts a cleared ring back with the original `since`.
- **Remote Scrollback (v0.5.35, #174)**: `InputKey` gained `PageUp`, `PageDown`, `ScrollUp`, `ScrollDown` (appended; 12 keys) and the viewer sends them only to a peer whose `Hello.app_version` passes `supports_scroll_input` (>= 0.5.35). `PageUp` / `PageDown` go to the PTY as keys (`ESC[5~` / `ESC[6~`); `ScrollUp` / `ScrollDown` (the viewer's Shift+PgUp / PgDn and wheel) never reach the PTY: the publisher scrolls that session's own scrollback by one screen (`Session::scroll_by`) in `sync_remote_input`. None of the four acknowledges a wait. While the session is scrolled back, `snapshot_of` publishes the visible rows (`visible_row`) with the cursor hidden; at the live tail it publishes `live_rows` and the live cursor.
- **Peer Eviction & Forget Rules**: `PeerLost` -> Stale, forgotten after 150 s; `PeerGone` / `Gone` / an empty list -> removed at once; a new instance on the same host replaces a Stale peer; every forget calls `MessagingHost::forget_peer`.

---

## 14. Terminal Links (#3)

- **External Confirmation Dialog**: Anything leaving noriba (URL, folder, image, allowlisted file) opens only after the `OpenExternal` confirmation (focus on Cancel) via `open_path` / `open_url`; other files off `OPEN_ALLOWLIST` get a notice.
- **Probe Thread & Path Sanitization**: Every filesystem read runs on a probe thread; classify, confirmation, viewer, and `open_path` use `Probed.path` (canonical), never the raw link text. `link_path_shape_ok` refuses UNC / device / `\??\` paths except `\\wsl.localhost\` / `\\wsl$\` (SMB leaks NTLM) and `/net`, `/Network`; `resolve_link_path` also rejects control / bidi characters and (on Windows) drive-less results. Clicked URLs must pass `validate_link_url` (no userinfo allowed).
- **Hover, Clicks & Mouse Tracking**: Ctrl (Cmd) + click on a link never reaches the app; an unresolvable path / refused URL is no link; under mouse tracking only a probe-confirmed path (3 s cache) or a URL counts; hover ends on leave / focus loss / modifier release. Remote terminals have no links; OSC 8 stays out of `WireCell`.

---

## 15. Crash Diagnostics, Single Instance, Bundle

- **Crash Reporting & Handlers**: 1 crash -> 1 report: the panic hook claims `CRASH_IN_PROGRESS` before entering `CRASH_ONCE`. The unix signal handler is async-signal-safe (pre-serialized `PreparedCrashContext`, no allocation; call `crash::refresh_prepared_context` when the state it captures changes; it chains to the previous handler, then `SIG_DFL` + re-raise). Action history / PTY output in reports are opt-in (default off) and `ActionKind::KeyDown` carries only the VK code, never a Unicode scalar. DbgHelp calls are serialized by `DBGHELP_LOCK`.
- **Windows GUI Subsystem Output**: The GUI `noriba` is a Windows GUI-subsystem binary: its CLI modes write with `writeln!(std::io::stdout(), ..).ok()`, never `println!`.
- **Single Instance Enforcement**: The key is a fixed FNV-1a of the canonical exe path (never `DefaultHasher`); it is taken after CLI-only modes and before config / settings / workspace load, and a lock failure falls back to a normal launch. The lock fd stays `O_CLOEXEC`. The macOS lock file (in `confstr(_CS_DARWIN_USER_TEMP_DIR)`, not `$TMPDIR`) is never unlinked.
- **App Bundle Installation**: Never attach entitlements (`verify` rejects them); `--install` never deletes or replaces an app it cannot identify as noriba or that is currently running.
- **Windows Menu Bar**: Menu item ids are `MenuCommand::tag()`, `WM_INITMENUPOPUP` greys items via `App::menu_item_enabled`, and test windows get a menu only through `Window::test_install_menu`.
- **About & Pixel Harness**: `build.rs` watches `HEAD`, `packed-refs`, the branch ref, and `logs/HEAD`. The pixel harness panics at the first scene missing from the baseline: before a `qa bless`, compare against a copy of the baseline plus the new scenes.

---

## 16. Shell Backend Extension Guide

`ShellChoice` (`crates/noriba-gui/src/state/shell_choice/mod.rs`) is the extension point; the picker's enum is `NewTerminalShell` (`widget_id.rs`; `+` / `Ctrl+Shift+T` dispatch `OpenShellPicker`, entries dispatch `WidgetAction::ShellPickerConfirm(shell)`; macOS has one entry and spawns at once).

When adding a new shell backend variant:
1. **`to_pty_spec` Implementation**: Implement a `ShellChoice::to_pty_spec` case producing a `PtySpec` (encoding / argv / env / cwd) from `hook_dir: Option<&Path>` (never call `hook_dir()` inside; plain launch on `None`) and `lang`; declare availability in `ShellChoice::is_available()` (never cfg-gate the variant); provide a `shell_display_name`.
2. **Picker Entry (`NewTerminalShell`)**: Add a `NewTerminalShell` variant if the picker offers it (`PickerShellEntry` in `available_picker_shells()`, `state/shell_choice/picker.rs`, per OS).
3. **ShellChoice Mapping**: Add the `ShellChoice::from_new_shell` mapping (used by `App::spawn_terminal(shell)`).
4. **CLI and Persistence Plumbing**: Optional CLI plumbing (`cli.rs`, `--shell <kind>`): mirror `ShellKind` in `noriba-config` and map `PersistedShellChoice` (`noriba-config/src/workspace.rs`, `state/persist.rs`) for restore.
5. **UTF-8 Console Encoding**: UTF-8 console-encoding setup (template: PowerShell in `state/shell_choice/windows_args.rs`).
6. **CLI Shell Names**: if `noriba-cli terminal open --shell` should accept the new backend, add its name to `parse_shell_choice` (`app/terminal_ipc.rs`) and a command synthesis case to `apply_command_to_pty_spec`.

---

## 17. CLI Terminal Lifecycle (v0.5.36, #178)

- **Local Only**: `terminal open` / `terminal close` (`IpcRequest::TerminalOpen` / `TerminalClose`, answered by `App::answer_terminal_request` in `app/terminal_ipc.rs`) arrive only over the local, current-user IPC endpoint; nothing on the messaging bus or the mirror can open or close a terminal. Both act only inside the caller's project (`tid_and_project_of` on the caller's `NORIBA_TERMINAL_ID`).
- **Open**: the new terminal goes through `App::launch_spec` + `spawn_terminal_custom` like any other launch (so `apply_session_env` and the hook dir apply), defaults to the caller's shell and cwd, and is refused at 32 terminals per project. `--shell` accepts only `pwsh`, `powershell`, `wsl`, `wsl:<distro>`, `login` (`parse_shell_choice`). The reply data is the new terminal's UUID, printed by the CLI as one line on stdout.
- **Background Open (#210)**: `--background` (`--bg`, `-b`) passes `TerminalActivation::Background` to `spawn_terminal_custom`, creating the session without stealing focus or switching the active tab. It adopts the new tab only if no terminal is active in the currently viewed project, keeping the user's focus intact.
- **Command Quoting**: a `-- <command>...` is never concatenated raw: every argument goes through `powershell_quote_arg` / `posix_quote_arg` (`state/shell_choice/command_spec.rs`). Without `--close-on-exit` the shell stays (PowerShell keeps `-NoExit`; POSIX / WSL run `( cmd ) || true; exec $SHELL -l`); with it, the command is the session's last process, so the normal exit path decides (`exit_decision`: success closes the tab, a failure leaves it Dead with Reconnect).
- **Synchronous Join**: with `--role`, the host is ensured before the spawn and the join (plus `TerminalSpec.messaging`, §13 Join Persistence) is done before the reply, so a `msg send` right after `terminal open` finds the terminal. `--role` always implies auto-enter (the CLI sets it), and without a passcode the open fails with the messaging error instead of opening an unjoined terminal.
- **Close**: the target is an exact UUID or a unique prefix of at least 8 characters within the caller's project (`resolve_target_terminal`); it goes through `close_terminal`, the same path as the UI.
