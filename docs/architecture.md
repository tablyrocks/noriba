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

