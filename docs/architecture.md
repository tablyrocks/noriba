# noriba runtime architecture

Moved out of `CLAUDE.md` on 2026-10-08 (verbatim) to keep the always-loaded context small,
and brought up to date for v0.5.36. The first diagram shows the P3 composition pipeline as of
v0.3.0 on Windows; the runtime key patterns that must not be broken live in
`.agents/rules/architecture.md`, and the subsystem invariants in `.agents/rules/invariants.md`.
The crate graph is in `docs/crate-structure.md`. For the reasons behind each change see
`docs/history.md`.

## Runtime data flow (P3 composition, v0.3.0)

`App` in `crates/noriba-gui/src/app/mod.rs` wires the whole thing together
around **one `AppState` + one `HashMap<TerminalId, Session>` + a
per-frame taffy widget tree**:

```
Win32 message loop (platform/windows/wnd_proc.rs)
  ├─ WM_KEYDOWN / WM_CHAR ─→ input::vk_to_key_event / char_to_key_event
  │                            ─→ App::handle_key → active_session's PTY.write
  │                                                                    │
  │                                                            (ConPTY child)
  │
  ├─ WM_MOUSEDOWN ─→ App::hit_test_at(x, y) → WidgetId
  │                    │
  │                    ↓ widget_id_to_action (dispatch.rs)
  │                    ↓
  │                    App::dispatch(WidgetAction) → state / spawn / close / …
  │
  │  ┌──── background reader thread per PTY ← NativePty::spawn_with_wake ───┐
  │  │       reads chunks → mpsc::channel → WakeFn on every chunk           │
  │  │  ┌── waiter thread per PTY: blocks on child.wait() ──────────────────┤
  │  │  │  on exit: alive=false, WakeFn (so App::render reaps the session)  │
  │  └──└─ WakeFn = PostMessage(hwnd, WM_NORIBA_WAKE, …)   (thread-safe)   ─┘
  │
  ├─ WM_NORIBA_WAKE (= WM_APP + 1) ─→ InvalidateRect ─→ WM_PAINT
  │
  └─ WM_PAINT ─→ App::render
                    ├─ pump every session (Session.pump → Terminal.feed → Parser → Grid)
                    ├─ reap sessions whose alive flipped false (terminal_exited)
                    ├─ sync OSC 0/2 titles into TerminalSpec.name
                    ├─ viewport_rect_dip = surface.size() / dpi_scale, inset by WINDOW_PADDING_DIP
                    ├─ build_widget_tree(&mut state, viewport, cell_metrics)
                    │     ├─ taffy layout → LayoutSlot rects (Sidebar / Splitter /
                    │     │                                    RightSide / ProjectHeaderBar /
                    │     │                                    PreviewCarousel / MainTerminalContainer)
                    │     └─ WidgetNode variants shaped from AppState + slot rects
                    ├─ resize_all_project_sessions_to_layout (grid → main container's grid_area)
                    ├─ backend.begin_frame → Clear(canvas_bg) → walk_and_draw(tree, canvas, …)
                    │     │  ├─ Sidebar / Splitter / ProjectHeaderBar / PreviewCarousel /
                    │     │  │   MainTerminalContainer draw impls in noriba-gallery
                    │     │  ├─ Preview / Main grid painted by noriba-render's GridPainter
                    │     │  │   (wrapped in push_clip so per-cell FillRectangles honour
                    │     │  │    the card's rounded bottom corners)
                    │     │  └─ each hit-testable rect pushed onto HitTestMap alongside its draw
                    │     └─ frame.present → DXGI Present → dcomp
                    └─ swap in the new HitTestMap for next frame's mouse events
```

**GPU device loss (#397, Windows, [ADR 0043](adr/0043-dcomp-independent-of-d3d-backend-recovers-device-loss.md)).**
The DirectComposition tree (device, target, root visual) is created without a rendering
device and lives for the window, so the WebView2 visuals hung on it survive a driver reset.
`D2dBackend::begin_frame` checks `GetDeviceRemovedReason` and rebuilds the D3D / Direct2D
device, the swap chain (swapped in with `SetContent` on the same root) and its caches
itself, keeping every `ShadowId`; after five failed hardware attempts it uses WARP and tries
hardware again every 60 s. A frame that still fails returns `RenderError::DeviceLost`, and
the App (`app/device_recovery.rs`) retries on `DeadlineKind::DeviceRecovery` (250 ms
doubling to 4 s), holding the GPU draw between retries; a new `device_generation()` makes it
forget its preview-card images and redraw the modals and the status popup.

## `noriba-cli` requests (v0.5.0, `msg` since v0.5.4, `terminal` since v0.5.36, `list` #298)

`noriba-cli` (`crates/noriba-gui/src/bin/noriba-cli/`) is a separate console binary. It
finds the hosting noriba through the `NORIBA_IPC` / `NORIBA_TERMINAL_ID` environment of the
terminal it runs in, sends one `IpcRequest` (`noriba_viewer::protocol`) per connection over the
current-user-only endpoint (named pipe on Windows, unix socket on macOS), and prints the reply.
In WSL the command is a sh script that runs the Windows `noriba-cli.exe`; on a terminal stdin it
gives the exe `/dev/null` and `NORIBA_CLI_STDIN_TTY=1` (#442), so an agent whose command terminal
never answers WSL's cursor position query (Antigravity CLI) still gets the command back.

```
noriba-cli view … / msg … / terminal … / list …
   └─ IPC server thread (viewer/ipc.rs) ─→ channel + WakeFn
         └─ Phase A: sync_viewer_requests → App::dispatch_ipc_request (app/messaging.rs)
               ├─ view open / close / goto / find / outline / status → viewer (app/viewer*.rs);
               │     a PDF find / outline is parked until the page answers
               ├─ view open <URL>             → OpenUrl: App::answer_browser_ipc (app/browser/ipc.rs);
               │     view status / close with slot=web reach the web slot only
               ├─ msg join / leave / status   → answered on the UI thread
               ├─ msg list / send             → MessagingHost::submit(NetJob) (below); a send to a full 36-character
               │     UUID of a terminal of this noriba is answered on the UI thread (deliver_same_noriba_now) without the worker
               ├─ terminal open / close       → App::answer_terminal_request (app/terminal_ipc.rs)
               │     open:  launch_spec + spawn_terminal_custom (+ quoted `-- <cmd>`),
               │            optional synchronous msg join, reply = new terminal UUID
               │     close: exact UUID or ≥ 8-char prefix in the caller's project → close_terminal
               ├─ terminal peek               → App::answer_terminal_peek (app/terminal_peek.rs, &self, #383):
               │     target resolved like close; refused for a --no-screen join (live or saved);
               │     Terminal::live_text_tail (live rows, blank bottom rows dropped, last N) →
               │     clean_row (control and hidden format characters stripped) → reply data
               └─ list set / clear            → App::answer_list_request (app/list_ipc.rs)
                     set:   rows built by the CLI (bin/noriba-cli/list_input.rs) are checked again
                            (noriba_viewer::list::validate + validate_link_web), then replace
                            AppState.lists[tid] (ListHub, runtime only); the pane is drawn by
                            SidebarListPane in the lower part of the sidebar panel;
                            --display-only (#318) lists have no insert button or target search
                            and keep their scroll across display-only replacements
                     click: open_list_row → queue_link_probe / route_web_link;
                            insert_list_row → paste_into (no Enter) (app/list_ops.rs;
                            a no-op for a display-only list)
```

`terminal open` / `close` / `peek` exist only on this local endpoint: no messaging or mirror frame
can open, close or read a terminal (ADR 0041 for `peek`).

`noriba-cli demo sdd` (#370, ADR 0037) sends no request of its own: it is a rehearsal built
only from child `noriba-cli` processes (`msg status` / `list` / `send`, `terminal open` /
`close`, `list set`, `view open` / `find`). It runs a controller (`demo controller`) and
scripted agents (`demo agent`) in tabs of their own, which talk over messaging and share a run
directory in the temp folder (`bin/noriba-cli/demo/`).

## Terminal messaging threads (v0.5.4, discovery / delivery updated in v0.5.5 / v0.5.6, sender header in v0.5.7, join persistence in v0.5.35)

Per project with a passcode, `App.messaging` holds one `MessagingHost`
(`crates/noriba-gui/src/messaging/host.rs`); the `App` side is `app/messaging.rs`.

```
noriba-cli msg …  ─→ IPC server (viewer/ipc.rs; app/viewer.rs sync_viewer_requests pumps it in Phase A)
                        └─ App::dispatch_ipc_request
                              ├─ join / leave / status  → answered on the UI thread
                              │                           (join / leave also update TerminalSpec.messaging)
                              └─ list / send            → MessagingHost::submit(NetJob)
                                                          (a full-UUID send to a terminal of this noriba is answered on the UI thread by
                                                           deliver_same_noriba_now; the others go to the worker)
                                                              │
                              worker thread (one per host) ←──┘
                                ├─ DiscoveryService::browse_peers_continuous -> PeerTable (mdns-sd, base type, TXT project filter; it only feeds the mirror watcher's candidates, list and send read the authenticated directory; the browse is re-issued every 5 min and after a wall-clock jump, and terminals register without probing under a per-daemon noriba-<hex8>.local. host, #237)
                                ├─ same-noriba terminals first (deliver_local, straight into the incoming queue), then directory rows → select_destinations → deliver_plan → send_to (offer sequence: tickets, one bare try; TCP, handshake, frame)
                                ├─ mirror watcher sessions feed the authenticated Directory (claim, first list, lists, end) that msg list and send read
                                └─ reply closure → IPC response to the CLI (never the UI thread)

peer ─→ listener thread (port 0, IPv4; never waits: Admission decides from a table lookup,
        no thread for a refused connection) ─→ short-lived peer thread (one per admitted connection,
                                            DeadlineStream under PEER_DEADLINE)
                                              ├─ respond (CPace + key confirmation; a ticket skips the guess budget) + net::receive_message (the reader of the frame)
                                              └─ IncomingQueue (256) + WakeFn
                                                     └─ Phase A sync_messaging_incoming
                                                           → exact terminal id → format_sender_header + LF + text
                                                              (bare text for a --raw join) → enqueue_delivery
                                                           → sync_deliveries (per-terminal TerminalQueue, #288)
                                                              → paste_into, then \r as its own write enter_delay(text) later
```

Named peers (#375, ADR 0040): the `App` owns one `NamedPeers` (one per process, not per project; the code is
`noriba-gui::messaging::named`, with the `NamedScope` type and `named_route` in `noriba-messaging`) with two threads.
The resolve thread (`service.rs`) turns the names of Settings > Network into the `NamedScope` (name -> IPv4s); it is the
single writer and wakes every 5 s to see the 5-minute refresh, a sleep jump or an interface change. The lookup thread
(`lookup_thread.rs`) binds one UDP socket on the lookup port (default 41100), answers only source IPs in the scope with
the tag's listening port (token bucket per IP), probes each routable scope IP (no tag, so a PC with no project still
answers) and asks it for each project's tag. An answer goes to the project's watcher as a `NAMED` dial candidate
(`watch_targets`), and the state of each name wakes the UI through `WakeFn`. Neither thread blocks the UI thread; the
Network tab shows only the PC layer (the probe's answer: `Reachable`, `No answer`, ...), and `peer_links` builds the
per-project layer (the Edit project "Other PCs" list and the sidebar ⚠ mark) on the UI thread from short-locked copies
of the hub, the directory, the LAN snapshot and the outcome records.

```
resolve thread ─→ NamedScope ─→ lookup thread ─→ watcher (watch_targets NAMED) ─→ CPace dial
```

Delivery queue (#288): messages and remote replies go through one `TerminalQueue` per terminal
(`app/delivery_queue.rs`, a pure state machine; glue in `app/deliveries.rs`). The Enter is its own
write 300 ms plus 2 ms for each character after the paste (30 s at most; Codex CLI on Windows
takes a paste in at about 0.8 ms per character and takes an earlier Enter as a line break, #310),
a terminal opened by `terminal open` with a command holds deliveries
until bracketed paste is on and it has been quiet for 1 s (30 s at most), and
`DeadlineKind::Delivery` wakes Phase A for the next step, on a hidden window too.

Input hold (#438, ADR 0051): `Session` keeps an `InputLedger` (`session_input_ledger.rs`), fed by
`send_input`; while OSC 7501 is active and input may be unfinished, `sync_deliveries` passes a
hold time to `TerminalQueue::step` and pastes wait (3 minutes after the last input, a pile-up of
8 deliveries / 128 KiB, or the header's `Deliver`). Deliveries held when the program exits are
parked until OSC 7501 is active again or `Deliver`. A viewer's own keys do not hold its reply.

Joins survive a restart (v0.5.35, #65): a join is mirrored on `TerminalSpec.messaging`
(`PersistedMessagingJoin` in `workspace.toml`), and `install_messaging_host` re-joins every saved
terminal when the project's host is built at boot / restore (or carries the old host's joins over
when a rename or passcode change rebuilds it).

Passcode store (#332): a project's passcode lives in the OS credential store, not in `workspace.toml`
(`crates/noriba-gui/src/passcode_store/`; the `App` side is `app/passcodes.rs`). Every store call runs on
the `noriba-passcode-store` thread, so a keychain dialog blocks only that thread, never the UI thread.

```
UI thread ─→ StoreJob ─→ noriba-passcode-store thread ─→ PasscodeStore (Credential Manager / login keychain)
                                                            └─ StoreOutcome + WakeFn
                                                                  └─ Phase A sync_passcode_store
                                                                        → sync_messaging_hosts
```

Shell availability (#359): which shells this PC can start is probed on the `noriba-shell-probe` thread
(`crates/noriba-gui/src/shell_probe/`; the `App` side is `app/shell_probe.rs`), at boot and on every picker open.
The Windows probe reads files and the registry only (the spawn's PATH, `Lxss`), so a slow PATH entry never freezes the window.

```
UI thread ─→ ProbeWorker::request ─→ noriba-shell-probe thread ─→ ShellProbe (Windows: PATH + Lxss; else NullProbe)
                                         └─ ShellAvailability + WakeFn
                                               └─ Phase A sync_shell_probe → AppState cache → open picker
                                                     (size change → sync_modal_surfaces → SurfaceStep::Resize)
```

A failed terminal start becomes a Notice: `report_spawn_failure` / boot `BootIssue`s → `App.pending_notices` → `flush_pending_notices`
pushes one when no modal is open.

## Remote terminal view (v0.5.15, input v0.5.17, wait kinds v0.5.25, Seen v0.5.31, scrollback v0.5.35, sidebar list v1.2.0)

Mirror connections share the messaging port but are their own connection kind
(`Kind::Mirror`, chosen by the kind byte of ADa in msg1: after the magic, the sid and the AD length byte); the wire types (`MirrorFrame`, `WireStatus`, `InputKey`)
live in `noriba-messaging/src/mirror/`, the GUI side in `crates/noriba-gui/src/messaging/`
(`host_mirror.rs`, `mirror_publish.rs`, `mirror_watch.rs`, `remote_input.rs`) and `app/`.

```
publisher (the machine running the terminal)            viewer (another machine)
  Phase A sync_mirror_publish ─→ screens / terminal list    mirror_watch thread ─→ RemoteHub (AppState.remote)
     (snapshot_of: live rows, or the visible rows                └─ Phase A sync_remote_terminals
      with the cursor hidden while scrolled back)                      → sidebar rows / cards / header,
                                                                         remote attention (one `since` per wait epoch)
  Phase A sync_remote_input  ←── Input (keys / text) ────── ⌨ Type panel (GUI only, never noriba-cli)
     keys → PTY; ScrollUp / Down → Session::scroll_by           PageUp / PageDown / Scroll ▲▼ need
     (no PTY bytes, no wait acknowledged)                       supports_scroll_input (>= 0.5.35)
                                                                BS / Del / Home / End need
                                                                supports_edit_keys (>= 1.1.0)
  Phase A sync_remote_seen   ←── Seen { terminal, epoch } ── looking at a remote wait (>= 0.5.31)
  Phase A sync_mirror_publish ── List { terminal, list } ─→ checked, then AppState.lists (view-only)
     (title and row labels only, sharing terminals)            needs supports_list (>= 1.2.0)
```

New frames and enum variants are appended last and sent only to peers whose `Hello.app_version`
passes the matching `supports_*` check; `MIRROR_VERSION` stays 1. One exception: `Hello.listen_port` (the sender's own messaging port) was added to the `Hello` (postcard has no optional field), so the wire magic became `NRB2` and older versions do not talk to this one at all (ADR 0038).

## Viewer assets and the PDF path (v0.5.8; code v0.5.13, images v0.5.26, Mermaid v0.5.34)

The viewer page is one WebView per window. Its shell files (`index.html`, `viewer.js`, `pdf-view.js`,
CSS) live in `crates/noriba-viewer/assets/` and are served by `noriba_viewer::shell`. The bundled pdf.js
runtime (`assets/pdfjs/`, modern build 6.4.299) is not hand-listed: `build.rs` enumerates the folder and
generates an `include_bytes!` table that `shell` serves with MIME types, and nothing outside the table is
reachable. The four Liberation Sans files under `standard_fonts/` are not the ones pdf.js ships: they are
replaced with the Liberation Sans 2.1.5 files (OFL-1.1) under the same names. The document itself is never read from disk by the page: the loader thread's snapshot of a PDF
(`DocContent::Pdf`, bytes + digest) is declared on the viewer surface (`PdfBytes { version, content }`) and
served to the page at `pdf/<version>`; the page `fetch`es it and calls `getDocument({data})`. `PageSync`
decides what to push (`setDocument({kind: "pdf"}, position)`); `pdf-position`,
`pdf-info` and `pdf-error` messages come back and are applied in Phase A.

`noriba_viewer::resolve::document_kind` picks the path by extension: Markdown, PDF, image
(`.png` / `.jpg` / `.jpeg` / `.gif` / `.webp` / `.svg`), Mermaid (`.mmd` / `.mermaid`), and source /
text for everything else (line numbers plus highlighting by `noriba_viewer::code::language_for`).
Images and Mermaid diagrams are shown fitted, with zoom and pan, and have no lines or pages.
`mermaid.min.js` is embedded and served by `noriba_viewer::shell` like the other shell files;
the page loads it only when a document has a ```` ```mermaid ```` block or is a Mermaid file,
and renders the diagram to inline SVG (a syntax error shows a banner with the source).

## In-app browser (v0.6.0, #169)

A terminal can show a web page in a second slot (`slot = web`) next to its file viewer. The OS-neutral
state lives in `noriba-gui/src/browser/` (`BrowserState`, `link_route`, `scheme_policy::navigation_allowed`,
the dialog and download gates, the focus mark) and `AppState.browser`; `app/browser/` is the `App` side:
`ipc.rs` (`OpenUrl`, `view status` of a page), `links.rs` (the link entrances and `link_route`),
`modals.rs` (the link confirmation, dialog, download and Clear browser data modals). The persisted form
is the URL's origin and path only (`state/persist.rs`).

Each OS has its own host: `platform/windows/browser/` (WebView2: `host.rs` owns the views, the
environment and the throwaway controller, `view.rs` one view, `events.rs` / `guards.rs` the navigation and
permission guards, `dialogs.rs`, `downloads.rs`, `profile.rs` the clear plan and the tombstone sweep; `platform/windows/webview_common/env_scrub.rs` sets the
`WEBVIEW2_*` variables aside while an environment is made) and `platform/macos/browser/` (WKWebView: `web_view.rs`,
`navigation.rs`, `loads.rs` the state report and host loads, `download.rs`, `download_delegate.rs`, `place.rs` placing and
quarantine, `clear.rs`, `ui.rs` for the sheets). Both talk to
the App through the window's browser slot (`api.rs` / `window_api.rs`): the App declares a
`BrowserSurfaceSpec` each frame and queues `BrowserCommand`s; the host sends `BrowserEvent`s back (Windows queues them and posts `WM_NORIBA_BROWSER`; macOS delivers them on the main thread with `send_event`). The OS-neutral half is `browser/` (state hub, dialogs, `security.rs` for the one lock rule, `download_flood.rs` for the macOS automatic-download gate, link routing) and `noriba_viewer::web` (the one `WebUrl` parser on the `url` and `psl` crates, display split, file-name rules). Neither host registers a page-to-host channel, and neither shares an environment, data store or
resource handler with the document viewer. On Windows both hosts initialise COM through `ensure_com`, and
`shutdown_webviews()` closes the browser, then the viewer, then COM.

When a sheet cannot be made and the modal is drawn inline (fallback), a focused viewer or browser page
keeps the keyboard; this predates the browser and is a follow-up candidate.
