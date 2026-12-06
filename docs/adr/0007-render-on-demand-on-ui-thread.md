# ADR 0007: Draw on the UI thread, only when something asks for it (no render thread)

**Status:** Accepted
**Date:** 2026-09-11
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

The 2026-09-11 UI architecture decision ([ADR 0001](0001-ui-framework-not-adopted.md)) decided to draw the chrome on the same single render path as the terminal. At that point we also had to decide what triggers drawing.

- Our own `WaitMessage()` loop stops while the OS modal loops run by `IFileDialog::Show()` / `TrackPopupMenu()` / `TaskDialogIndirect()` are running. The background terminal freezes, and moving the dialog leaves the background black. `WM_PAINT` still arrives during a modal loop (ui-arch §3-2).
- In noriba, `SetTimer` can fail silently, and the cursor blink was already run with "a dedicated thread + `PostMessageW`". Its precision is also coarse, in 10 ms / 15.6 ms steps (§3-2).
- For the battery, do not draw when nothing changes (§3-2). This direction was built up through v0.4.7 (power saving), v0.5.10 (wasted frames) and #140 / #148 (ambient updates).

## Decision

**Draw only on the UI thread, and only when something asks for a frame. Have no dedicated render thread and no draw loop running at a fixed interval. Drawing that depends on time is triggered by deadlines in `FrameDeadlines`.**

- **Entry**: on Windows, `WM_PAINT` -> `App::render`. Background threads such as the PTY reader thread only wake the UI with `WakeFn` (`WM_NORIBA_WAKE`) and never draw themselves (ui-reset §4.2). On macOS, `drawRect:` does not arrive for a layer-hosting view, so `RedrawScheduler` calls `App::render` directly from requests coalesced into one on the GCD main queue (mac.3 D11).
- **Two-phase drawing**: Phase A (pump / reap / notifications) always runs on every request. Phase B (widget tree + GPU + Present) is skipped while the window is not visible. v0.4.7 skips only while minimized (§4.1); also skipping while covered by other windows is macOS from mac.5b on (mac.5b Q3). On Windows while minimized, `WM_NORIBA_WAKE` calls Paint directly (v0.4.7 §9.2).
- **Drawing that depends on time**: deadlines per `DeadlineKind` live in `FrameDeadlines`. v0.5.10 §5 D decided the form "one condvar thread sleeps until the nearest deadline and wakes the UI", and the name came with the implementation (the v0.5.10 plan). On Windows that thread posts `WM_NORIBA_DEADLINE`; macOS asks with `dispatch_after`. On Windows an `invalidate` called inside `render` is cancelled by `ValidateRect`, so a follow-up frame is requested with `request_frame_after_render` / `request_frame_at`.
- **Ambient grid**: ambient updates (output of background terminals, preview card updates, sidebar motion, remote arrivals) are aligned to one shared grid and drawn in one frame. The interval is 100 ms, and 250 ms when unfocused + power saving + `battery_defer_background_ticks` (#140 D8 / D9, #148 D3 / D4). The header's elapsed time also later joined this grid in #158 (`DeadlineKind::StatusLabel`). Key input, output of the active terminal, the pointer and explicit requests are drawn at once (#148 D5).
- **Deadlines off the grid are intentional**: animation frames (`Bounce`, `Spin`), things shown at a set time (`Tooltip` 500 ms, `EchoFallback` 32 ms), things that need only Phase A (`Mirror`, `Delivery`, `StatusItemAge`, `PageRequest`) and so on.
- Only 2 tick threads remain: blink (400 ms) and hover / modal animation (16 ms). Both sit stopped on a condvar when not needed (v0.4.7 §3, mac.3 D12).

## Alternatives considered

- **A draw loop based on `WaitMessage()`**: it stops during OS modal loops (ui-arch §3-2).
- **Run animation with `SetTimer`**: it can fail silently, and its precision is not enough (ui-arch §3-2).
- **A Windows Terminal AtlasEngine-style dedicated render thread + waitable swap chain**: deferred as YAGNI. A reconsideration condition was set: move up if "1 Present per `WM_PAINT`" collides with high-frequency output and dropped frames are observed (ui-arch §6, ui-reset §10). For the sluggishness when maximized, making the hot path more efficient was judged enough, and we did not move to a render thread (render-perf §2 / §2.2).
- **Draw sidebar motion with the 16 ms tick thread**: not adopted; instead the whole screen is drawn every 100 ms with `DeadlineKind::SidebarMotion` (#140 D8). The spec has no sentence giving the reason. Windows draws the whole screen every frame, so the interval was chosen after measuring the cost of one frame (4.17 ms) (#140 §4).
- **Partial drawing on Windows (keep `FLIP_SEQUENTIAL`, clip and `Present`)**: added in v0.4.7 (§4.2-§4.4) but withdrawn right away (§9.1). Because the queue has two stages, undrawn areas kept the contents of N frames before, and the sidebar and other parts disappeared at every blink. Doing it correctly needs `Present1` + `pDirtyRects`. In #148, "fewer frames" came first and "lighter frames" (#70) was put off (D1, Yoichiro: "I want to avoid doing complex things at the same time").
- **Drive ticks with `CAMetalDisplayLink` on macOS**: mac.3 sent it to mac.5 (D12), and mac.5b put it in the Backlog (Q3). The tick threads already stop when idle, and the benefits of a display link (vsync sync, ProMotion) were expected to contribute little to power saving.

## Consequences

- **Good**: the background stays alive while a dialog is open. If nothing changes, not a single frame is produced.
- **Partial frames are macOS only**: `RenderBackend::begin_partial_frame` was added to all backends in mac.1b, but the Direct2D implementation just calls `begin_frame` (mac.1b D11, `noriba-render/src/d2d/backend.rs`). On Windows, `Window::supports_partial_redraw()` is `false`, and even a blink redraws the whole screen (`invalidate_for_blink` in `app/render.rs`). v0.5.10 did not add partial frames on Windows either (§0, §10 "not doing"). Real partial frames exist only on macOS from mac.5b on (blink-only frames, decided by `FramePolicy`).
- On Windows, every time-triggered frame is a full screen, so keeping their number down directly affects power. That is why the ambient grid exists, and why `Spin` is held to 66 ms (15 fps).
- Only the sync watchdog (50 ms) uses `SetTimer`. The reason, that a miss only delays drawing, is left in `platform/windows/timer.rs`.
- The reconsideration conditions of ui-arch §6 (cannot keep 60 fps, swap chain conflict) are still valid.
- The rules are in `.agents/rules/invariants.md` §3 (Two-Phase Render Model, Windows Painting & Follow-up Frames, Ambient Tick, Delivery Deadline).

## References

- [`2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md) §3-2 / §6
- [`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §4.2 / §10
- [`2026-09-16-noriba-render-perf-design.md`](../superpowers/specs/2026-09-16-noriba-render-perf-design.md) §2 / §2.2
- [`2026-09-23-noriba-v0.4.7-power-optimization-design.md`](../superpowers/specs/2026-09-23-noriba-v0.4.7-power-optimization-design.md) §1.1 / §4 / §9.1 / §9.2
- [`2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md) D11 / D12
- [`2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`](../superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md) Q3 (macOS partial frames, `CAMetalDisplayLink` to the Backlog)
- [`2026-10-17-noriba-v0.5.10-render-latency-design.md`](../superpowers/specs/2026-10-17-noriba-v0.5.10-render-latency-design.md) §5 D / §10
- [`2026-10-28-noriba-issue140-sidebar-motion-design.md`](../superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md) D8 / D9 / §4
- [`2026-10-29-noriba-issue148-ambient-tick-design.md`](../superpowers/specs/2026-10-29-noriba-issue148-ambient-tick-design.md) D1-D5
- [ADR 0001](0001-ui-framework-not-adopted.md), [ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md)
