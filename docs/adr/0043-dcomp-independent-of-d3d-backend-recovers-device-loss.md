# ADR 0043: The DirectComposition device is independent of the D3D device, and `D2dBackend` recovers from GPU device loss itself (WebView tree kept, WARP fallback)

**Status:** Accepted
**Date:** 2026-12-17
**Deciders:** Yoichiro
**Consulted:** Claude (Opus 5.5)
**Supersedes:** —

## Context

Issue #397: when Windows resets the GPU driver (TDR), the D3D11 / Direct2D device noriba draws with is lost. Before this change the `GraphicsDevice` was created once in `D2dBackend::new`, every `EndDraw` / `Present` / `ResizeBuffers` failure was only logged as `render failed`, and the window stayed white until a restart (the [spike](../superpowers/spikes/2026-12-17-issue-397-device-loss-spike.md) reproduced this on v0.14.0 with `dxcap -forcetdr`).

The hard part is DirectComposition. `RenderSurface` used to create the DComp device from the D3D DXGI device, and `D2dBackend::composition()` hands that DComp device and root visual to the WebView2 visual hosting of the viewer and the browser. A DComp device created that way is lost with the DXGI device and cannot be re-attached to a new one, so rebuilding D3D alone would force every WebView visual to be re-hooked ([design spec](../superpowers/specs/2026-12-17-noriba-issue397-gpu-device-loss-design.md) §1, §3).

## Decision

- **The composition tree is created with no rendering device and lives for the window.** `CompositionTree` (`crates/noriba-render/src/swapchain.rs`) calls `DCompositionCreateDevice2(None)` and keeps the DComp device, target and root visual until the window closes. A rebuilt swap chain is swapped in with `SetContent` + `Commit` on the same root visual (`RenderSurface::rebuild`).
- **`D2dBackend` recovers the device itself** (`d2d/backend.rs`, `d2d/recovery.rs`): the GPU device, the swap chain and the device-bound caches are rebuilt inside the backend. `composition()` returns the same thing before and after a loss.
- **WARP after 5 failed hardware attempts** (`HARDWARE_ATTEMPTS_BEFORE_WARP`); from a healthy WARP device the hardware driver is tried again every 60 s (`HARDWARE_RETRY_INTERVAL`). It is the same D3D11 / Direct2D path, so the single Direct2D render path of [ADR 0001](0001-ui-framework-not-adopted.md) is untouched.
- **The App only paces retries and redraws** (`crates/noriba-gui/src/app/device_recovery.rs`): a retry runs on `DeadlineKind::DeviceRecovery` and a changed `device_generation()` makes it reset its own bookkeeping.

## Alternatives considered

- **B: recreate DComp too and re-hook every WebView** (spec §3). Rejected. The spike showed it works, but the viewer and the browser would each need to be told that DComp was recreated and to re-attach, so the change would spread from `noriba-render` into the WebView layer of `noriba-gui`. A gives the same result without it.
- **C: move DComp to the window side and let the App rebuild the whole `D2dBackend`** (spec §3). Rejected. The backend would be simpler (throw away and rebuild), but handles the App holds, such as `ShadowId`, would all become invalid and be rebuilt by the App, and DComp ownership would move from `noriba-render` to the platform layer. The blast radius is larger than A.

## Unchanged ADRs

- [ADR 0007](0007-render-on-demand-on-ui-thread.md) (draw on the UI thread only when asked): still holds. A loss never becomes a repaint loop (see the hold below), and the retry rides the existing `DeadlineKind` mechanism.
- [ADR 0016](0016-viewer-shares-one-os-webview.md) (one shared viewer WebView): unchanged. The viewer code is not touched; only the tree it is attached to now survives.
- [ADR 0018](0018-in-app-browser-separate-subsystem.md) (the browser is a separate subsystem): unchanged. The trust boundary stays in the code boundary, and the browser code is not touched either.

## Consequences

1. **WebView code is untouched.** The WebView2 visuals under the composition tree keep their page state (scroll position, typed text, JS variables) across a loss; WebView2 restarts its own GPU process and the ignored `ProcessFailed` (`GPU_PROCESS_EXITED`) does not reload the page (spike evidence).
2. **`ShadowId`s are stable.** `ShadowStore` keeps its specs and re-bakes in place. The App resets its layer bookkeeping when `device_generation()` changes, invalidates the modals and redraws the status popup. One more full frame is requested after a rebuild (a partial `WM_PAINT` would otherwise leave stale areas).
3. **Policy.** Loss HRESULTs are `D2DERR_RECREATE_TARGET`, `DXGI_ERROR_DEVICE_REMOVED`, `DXGI_ERROR_DEVICE_RESET`, `DXGI_ERROR_DEVICE_HUNG` and `DXGI_ERROR_DRIVER_INTERNAL_ERROR`. The device is rebuilt at `begin_frame`. A loss seen in `end_frame` marks it lost for the next `begin_frame`; `resize` / `set_dpi` mark it and rebuild at once (at the new size / scale; `set_dpi` records the scale before the rebuild, so `App::rescale` adopts a DPI change even while the device stays lost and the painter and shadow specs follow), and `render_offscreen` rebuilds a lost device before it draws and marks a loss seen while drawing. WARP follows 5 failed hardware attempts; hardware is retried from a healthy WARP device every 60 s from `begin_frame` only. The App retries on `DeadlineKind::DeviceRecovery` at 250 ms, doubling to 4 s, and resets after a presented frame. Everything is logged only; there is no UI.
4. **The hold.** While a `DeviceRecovery` retry is ahead, Phase B holds the GPU draw (no `begin_frame`). Only the retry's own frame, a restore from hidden, or a rebuild outside `render` ends the hold; a device rebuilt and lost again inside a lost frame does not end it. This is an exception to the Ambient Tick (#148) rule that an explicit frame request draws at once. During a loss the draw-only timed deadlines are disarmed and past-due ones dropped (`frame_lost`), so a loss never becomes a repaint loop and ADR 0007 render-on-demand still holds.
5. **Known limits.**
   - `D2dBackend::resize` / `set_dpi` attempt a rebuild per call while lost, outside the App backoff, so a drag-resize during a TDR can spend the attempts.
   - A held frame that asks for a frame after `render` gets another held frame (bounded, no GPU call).
   - Native modals and the status popup have their own backends and their own attempt budgets.
   - If WARP rebuilds keep failing while lost, hardware is not retried until a WARP device works.
6. **Exit behaviour.** With the DirectComposition device independent of D3D, a leaked WebView now exits without the 0x87A teardown exception. The two `viewer_exit_windows` leak canaries became leak-free pins, and a synthetic teardown-exception canary proves the no-report tests can still fail (maintainer decision).
7. **Manual check.** A real TDR (`dxcap -forcetdr`) is checked by hand (plan Task 9, QA `RENDER-044`; the automated rows are `RENDER-040`..`RENDER-043`), because `SetContent` on the visual cannot be observed in a unit test.

## References

- Issue #397
- Design spec [`2026-12-17-noriba-issue397-gpu-device-loss-design.md`](../superpowers/specs/2026-12-17-noriba-issue397-gpu-device-loss-design.md) (§3, §5, §7)
- Spike [`2026-12-17-issue-397-device-loss-spike.md`](../superpowers/spikes/2026-12-17-issue-397-device-loss-spike.md)
- Plan [`2026-12-17-noriba-issue397-gpu-device-loss.md`](../superpowers/plans/2026-12-17-noriba-issue397-gpu-device-loss.md)
- [ADR 0001](0001-ui-framework-not-adopted.md), [ADR 0007](0007-render-on-demand-on-ui-thread.md), [ADR 0016](0016-viewer-shares-one-os-webview.md), [ADR 0018](0018-in-app-browser-separate-subsystem.md)
