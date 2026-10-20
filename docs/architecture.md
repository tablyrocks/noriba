# noriba runtime architecture

Moved out of `CLAUDE.md` on 2026-10-08 (verbatim) to keep the always-loaded context small.
The diagram shows the P3 composition pipeline as of v0.3.0 on Windows; the "Key patterns"
that must not be broken stay in `CLAUDE.md`. For later changes (InputRouter, macOS host,
native modals, viewer) see `CLAUDE.md` and `docs/history.md`.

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

## Terminal messaging threads (v0.5.4, discovery / delivery updated in v0.5.5 / v0.5.6, sender header in v0.5.7)

Per project with a passcode, `App.messaging` holds one `MessagingHost`
(`crates/noriba-gui/src/messaging/host.rs`); the `App` side is `app/messaging.rs`.

```
noriba-cli msg …  ─→ IPC server (viewer/ipc.rs; app/viewer.rs sync_viewer_requests pumps it in Phase A)
                        └─ App::dispatch_ipc_request
                              ├─ join / leave / status  → answered on the UI thread
                              └─ list / send            → MessagingHost::submit(NetJob)
                                                              │
                              worker thread (one per host) ←──┘
                                ├─ DiscoveryService::browse_peers_continuous -> PeerTable (mdns-sd, base type, TXT project filter; list answers from the table, a send waits until send_can_stop)
                                ├─ candidate_addrs → deliver_first_reachable (TCP, handshake, frame)
                                └─ reply closure → IPC response to the CLI (never the UI thread)

peer ─→ listener thread (port 0, IPv4) ─→ short-lived peer thread (≤ MAX_INFLIGHT_PEERS,
                                            DeadlineStream under PEER_DEADLINE)
                                              ├─ server_handshake + read_encrypted_frame
                                              └─ incoming queue + WakeFn
                                                     └─ Phase A sync_messaging_incoming
                                                           → exact terminal id → format_sender_header + LF + text
                                                              (bare text for a --raw join) → paste_into
```

## Viewer assets and the PDF path (v0.5.8)

The viewer page is one WebView per window. Its shell files (`index.html`, `viewer.js`, `pdf-view.js`,
CSS) live in `crates/noriba-viewer/assets/` and are served by `noriba_viewer::shell`. The bundled pdf.js
runtime (`assets/pdfjs/`, modern build 6.4.299) is not hand-listed: `build.rs` enumerates the folder and
generates an `include_bytes!` table that `shell` serves with MIME types, and nothing outside the table is
reachable. The document itself is never read from disk by the page: the loader thread's snapshot of a PDF
(`DocContent::Pdf`, bytes + digest) is declared on the viewer surface (`PdfBytes { version, content }`) and
served to the page at `pdf/<version>`; the page `fetch`es it and calls `getDocument({data})`. `PageSync`
decides what to push (`setDocument({kind: "pdf"}, position)`); `pdf-position`,
`pdf-info` and `pdf-error` messages come back and are applied in Phase A.
