# GPU Device Loss Recovery Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** After a TDR, noriba's main window, native modals and the status popup draw again without a restart, and the viewer / browser WebView2 pages keep their state.

**Architecture:** The DirectComposition device, target and root visual are created with no rendering device (`DCompositionCreateDevice2(None)`) and live for the window's lifetime, so the tree handed to the WebViews never changes. `D2dBackend` detects device loss (`GetDeviceRemovedReason` at `begin_frame`, loss HRESULTs from `EndDraw` / `Present` / `ResizeBuffers`), rebuilds the D3D / D2D device, the swap chain (`SetContent` on the same root visual) and every device-bound cache, keeps `ShadowId`s stable, and falls back to WARP after 5 failed hardware attempts. App only schedules retries (`DeadlineKind::DeviceRecovery`, 250 ms doubling to 4 s) and resets its own layer bookkeeping when `device_generation()` changes.

**Tech Stack:** Rust 1.98.1, `windows =0.62.2` (Direct3D11, Direct2D, DXGI, DirectComposition), `noriba-render`, `noriba-gui`.

**Spec:** [`docs/superpowers/specs/2026-12-17-noriba-issue397-gpu-device-loss-design.md`](../specs/2026-12-17-noriba-issue397-gpu-device-loss-design.md) (spike: [`docs/superpowers/spikes/2026-12-17-issue-397-device-loss-spike.md`](../spikes/2026-12-17-issue-397-device-loss-spike.md))

**Security Review:** Not Required (no IPC, PTY, crypto, WebView content or link changes; WARP is the in-box D3D software driver).

**Issue / branch:** #397, `feature/issue-397-gpu-device-loss`. Commit messages end with `(#397)`.

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. Only Windows behavior changes; macOS must still build (`RenderError::DeviceLost` is never returned by Metal).
- Single-line English commit messages and English source comments; preserve existing comments.
- Source files ~1,000 lines (#77): `app/render.rs` (920) gets no new logic; new App logic goes in `app/device_recovery.rs`, new render logic in `d2d/recovery.rs`.
- `cargo check-win` and `cargo check-mac` pass with `-D warnings`; `cargo fmt --all --check` clean.
- Loss HRESULTs (exact): `D2DERR_RECREATE_TARGET` 0x8899000C, `DXGI_ERROR_DEVICE_REMOVED` 0x887A0005, `DXGI_ERROR_DEVICE_HUNG` 0x887A0006, `DXGI_ERROR_DEVICE_RESET` 0x887A0007, `DXGI_ERROR_DRIVER_INTERNAL_ERROR` 0x887A0020.
- Policy values (exact): WARP after **5** consecutive failed hardware attempts; while on WARP, try hardware again when **60 s** have passed since the last attempt, only from `begin_frame`; App retry delay **250 ms**, doubling, capped at **4 s**; reset to 250 ms after a presented frame.
- Recovery is reported only through `tracing` (no UI): `warn` on loss (HRESULT + where), `info` on rebuild success (elapsed ms + `Hardware`/`Warp`), `warn` on each failed attempt (count), `warn` when switching to WARP, `info` when back on hardware.
- WebView code (`platform/windows/webview_common`, `viewer`, `browser`) is not modified.
- Tests never touch the user's profile; no test runs `dxcap`.

## Review Focus

1. **A second loss right after a rebuild** (two TDRs in a row): expect a second rebuild, `device_generation()` +2 in total, pixels still correct. Pinned in Task 3 (`second_loss_after_rebuild_rebuilds_again`).
2. **Resize or DPI change while the device is lost** (a TDR during a window drag): expect the rebuild to use the new size / scale, and no `RenderError::Hr` leak. Pinned in Task 5 (`resize_on_lost_device_rebuilds_at_the_new_size`, `set_dpi_on_lost_device_marks_lost_and_next_frame_rebuilds`).
3. **`render_offscreen` (pixel snapshots) on a lost device**: expect `RenderError::DeviceLost`, never a panic, and the next `begin_frame` rebuilds. Pinned in Task 5 (`render_offscreen_on_lost_device_reports_device_lost`).
4. **The window is minimized while a `DeviceRecovery` retry is armed**: expect no repaint loop while hidden (Phase B does not run), and a retry on restore. Pinned in Task 6 (`device_recovery_is_dropped_while_hidden`).
5. **The status popup is open during the loss**: expect it to be redrawn after the main window recovers (it is outside `App::invalidate`). Pinned in Task 7 (`status_popup_is_redrawn_after_main_window_recovery`).

---

## Phase 1: noriba-render

### Task 1: Loss classification, `RenderError::DeviceLost`, device split with `DeviceKind`

**Files:**
- Modify: `crates/noriba-render/src/lib.rs` (`RenderError`)
- Modify: `crates/noriba-render/src/device.rs`
- Create: `crates/noriba-render/src/d2d/recovery.rs` (+ `mod recovery;` in `d2d/mod.rs`)
- Modify: `crates/noriba-render/src/d2d/backend.rs`, `offscreen.rs`, `shadow.rs`, `bake.rs`, `swapchain.rs` (call sites only: `GraphicsDevice` field access)
- Test: unit tests in `d2d/recovery.rs`; `crates/noriba-render/tests/device_smoke.rs`

**Interfaces:**
- Produces:
  - `RenderError::DeviceLost(String)` (`#[error("device lost: {0}")]`), available on every OS.
  - `pub(crate) fn is_device_loss(code: windows::core::HRESULT) -> bool` in `d2d/recovery.rs` (exactly the five Global Constraints codes).
  - `pub(crate) fn lost_or_hr(what: &str, e: windows::core::Error) -> RenderError` in `d2d/recovery.rs`: `DeviceLost("{what}: 0x{code:08X}")` when `is_device_loss`, else `Hr("{what}: {e}")`.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum DeviceKind { Hardware, Warp }`, re-exported as `noriba_render::d2d::DeviceKind`.
  - `pub(crate) struct DeviceFactories { d2d_factory: ID2D1Factory1, pub(crate) dwrite_factory: IDWriteFactory }` with `fn new() -> Result<Self, RenderError>` (device-independent, kept across rebuilds).
  - `GraphicsDevice::new(factories: &DeviceFactories, kind: DeviceKind) -> Result<GraphicsDevice, RenderError>`; `GraphicsDevice` keeps `d3d_device`, `d2d_device`, `d2d_context`, `kind`; `dwrite_factory()` moves to `DeviceFactories`.
  - `GraphicsDevice::removed_reason(&self) -> windows::core::Result<()>` (wraps `ID3D11Device::GetDeviceRemovedReason`).

- [x] **Step 1: Write failing tests**
  - In `d2d/recovery.rs` `#[cfg(test)]`: `each_loss_code_is_a_device_loss` (the five codes → `true`), `other_failures_are_not_device_loss` (`E_FAIL`, `E_OUTOFMEMORY`, `D2DERR_WRONG_STATE` 0x88990001 → `false`), `lost_or_hr_maps_loss_to_device_lost` (`lost_or_hr("EndDraw", 0x8899000C)` matches `RenderError::DeviceLost(s)` with `s.contains("0x8899000C")`; `E_FAIL` gives `RenderError::Hr`).
  - In `tests/device_smoke.rs`: `warp_device_draws_and_reads_back` — `D2dBackend::new_offscreen_with_kind(4, 4, 1.0, DeviceKind::Warp)` fills red, `read_back` gives BGRA `[0, 0, 255, 255]` at (1, 1), `test_device_kind() == DeviceKind::Warp`.
- [x] **Step 2: Run `cargo test -p noriba-render recovery device_smoke` and verify they fail to compile (missing items)**
- [x] **Step 3: Implement the items above.** `GraphicsDevice::new` passes `D3D_DRIVER_TYPE_HARDWARE` or `D3D_DRIVER_TYPE_WARP` to `D3D11CreateDevice` (same flags and feature level 11_0). `D2dBackend` gains a `factories: DeviceFactories` field (declared after `device` so it drops last) and test-only `#[doc(hidden)] pub fn new_offscreen_with_kind(w, h, scale, kind)` and `#[doc(hidden)] pub fn test_device_kind(&self) -> DeviceKind`. All existing constructors use `DeviceKind::Hardware`.
- [x] **Step 4: Run `cargo test -p noriba-render`, `cargo check-win`, `cargo check-mac`; all pass, no warnings**
- [x] **Step 5: Commit, push, create the draft PR**
  Commit: `feat(render): classify device loss and split device-independent factories (#397)`
  `git push -u origin feature/issue-397-gpu-device-loss`
  `gh pr create --draft --title "Render: recover from GPU device loss (#397)" --body "Closes #397.<blank line>Spec: docs/superpowers/specs/2026-12-17-noriba-issue397-gpu-device-loss-design.md<blank line>Plan: docs/superpowers/plans/2026-12-17-noriba-issue397-gpu-device-loss.md"`

### Task 2: Device-bound stores can drop their resources; `ShadowStore` keeps specs and re-bakes

**Files:**
- Modify: `crates/noriba-render/src/d2d/shadow.rs`, `glyph_cache.rs`, `layer_cache.rs`, `canvas.rs` (`BrushCache`)
- Test: unit tests in those files' existing `#[cfg(test)]` modules (or `tests/d2d_backend.rs` where a device is needed)

**Interfaces:**
- Consumes: `GraphicsDevice` (Task 1).
- Produces:
  - `ShadowStore` stores `specs: Vec<ShadowSpec>` parallel to `bakes`; `pub(crate) fn rebake_all(&mut self, device: &GraphicsDevice) -> Result<(), RenderError>` re-bakes every spec into the same index; on error the store is left with no bakes for the failed and later ids (the caller treats the rebuild as failed).
  - `D2dGlyphCache::drop_device_resources(&mut self)`, `LayerStore::drop_device_resources(&mut self)`, `BrushCache::drop_device_resources(&mut self)`, `ShadowStore::drop_device_resources(&mut self)` (drops bitmaps / brushes, keeps specs and **keeps `bake_count` counters monotonic**).

- [x] **Step 1: Write failing tests**
  - `rebake_all_keeps_ids` (`tests/d2d_backend.rs`, offscreen): create two different shadows (ids `a`, `b`), call `D2dBackend::test_rebake_shadows()`, draw `a` and `b`; pixels equal the pre-rebake frame; `create_shadow` with `a`'s spec still returns `a`.
  - `glyph_drop_keeps_bake_count_monotonic`: draw text, note `glyph_bake_count()` = n, call `test_drop_device_resources()`, draw the same text, `glyph_bake_count() > n`.
- [x] **Step 2: Run the tests; they fail (missing seams / methods)**
- [x] **Step 3: Implement the store methods and two `#[doc(hidden)] pub` seams on `D2dBackend`: `test_rebake_shadows(&mut self) -> Result<(), RenderError>` and `test_drop_device_resources(&mut self)` (calls the four `drop_device_resources`)**
- [x] **Step 4: Run `cargo test -p noriba-render`, `cargo check-win`, `cargo check-mac`**
- [x] **Step 5: Commit, push, post the task review verdict as a PR comment**
  Commit: `feat(render): let device-bound caches drop their resources and re-bake shadows in place (#397)`

### Task 3: `D2dBackend::rebuild_device` and loss detection at `begin_frame` (offscreen)

**Files:**
- Modify: `crates/noriba-render/src/d2d/backend.rs`, `d2d/recovery.rs`, `d2d/offscreen.rs`
- Test: `crates/noriba-render/tests/device_loss.rs` (new, `#![cfg(target_os = "windows")]`)

**Interfaces:**
- Consumes: Tasks 1–2.
- Produces:
  - `D2dBackend` field `recovery: Recovery` (in `d2d/recovery.rs`) holding `lost: Option<String>` (reason), `generation: u64`, `hardware_failures: u32`, `last_hardware_try: Option<Instant>`, `clock_offset: Duration`, test injections.
  - `fn rebuild_device(&mut self, kind: DeviceKind) -> Result<(), RenderError>` (private): drops device resources (Task 2), creates `GraphicsDevice::new(&self.factories, kind)`, `apply_text_rendering_params`, two new `BakeContext`s, rebuilds the target (offscreen: `OffscreenTarget::try_new` at the same size / scale; swap chain: Task 4), `shadows.rebake_all`, then `generation += 1`, `lost = None`. Any failure leaves `lost` set.
  - `begin_frame` / `begin_partial_frame` first call `fn ensure_device(&mut self) -> Result<(), RenderError>`: if `lost` is `None` and `device.removed_reason()` is `Err`, set `lost` (log `warn`); if `lost` is set, try `rebuild_device` with the kind chosen by Task 5's policy (until Task 5: always `Hardware`); on failure return `RenderError::DeviceLost(reason)`.
  - `pub fn device_generation(&self) -> u64`.
  - Seams (`#[doc(hidden)] pub`): `test_simulate_device_loss(&mut self)` (next `ensure_device` sees removed reason `DXGI_ERROR_DEVICE_RESET`), `test_fail_next_device_creations(&mut self, n: u32)` (the next `n` `GraphicsDevice::new` calls of any kind fail with `DeviceLost`).

- [ ] **Step 1: Write failing tests in `tests/device_loss.rs`** (offscreen 64×64, a scene with a fill, text, a shadow and a cached layer, drawn by one helper `draw_scene(&mut D2dBackend) -> Vec<u8>`)
  - `simulated_loss_rebuilds_and_redraws_identically`: before = `draw_scene`; `test_simulate_device_loss()`; after = `draw_scene`; `after == before`; `device_generation()` went 0 → 1.
  - `shadow_ids_survive_a_rebuild`: shadow id created before the loss draws the same pixels after it.
  - `glyphs_and_layers_are_rebaked_after_a_rebuild`: `glyph_bake_count()` and `layer_bake_count()` grow across the post-loss frame.
  - `second_loss_after_rebuild_rebuilds_again` (Review Focus 1): two simulated losses with a frame between; generation 2; pixels equal.
  - `failed_rebuild_reports_device_lost_and_retries_next_frame`: `test_simulate_device_loss(); test_fail_next_device_creations(1)`; first `begin_frame` is `Err(RenderError::DeviceLost(_))`; second succeeds; generation 1.
- [ ] **Step 2: Run `cargo test -p noriba-render --test device_loss`; tests fail**
- [ ] **Step 3: Implement as in Interfaces**
- [ ] **Step 4: Run `cargo test -p noriba-render`, `cargo check-win`, `cargo check-mac`**
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `feat(render): rebuild the Direct2D device and caches when the device is removed (#397)`

### Task 4: DirectComposition independent of D3D; swap-chain rebuild keeps the composition tree

**Files:**
- Modify: `crates/noriba-render/src/swapchain.rs`, `d2d/backend.rs`
- Test: `crates/noriba-render/tests/device_loss.rs` (swap-chain tests using a hidden `WS_POPUP` window, copied from `tests/d2d_backend.rs::hidden_window`)

**Interfaces:**
- Consumes: Task 3 (`rebuild_device`, seams).
- Produces:
  - `struct CompositionTree { device: IDCompositionDevice, _target: IDCompositionTarget, root: IDCompositionVisual }` created once in `RenderSurface::new` via `DCompositionCreateDevice2::<_, IDCompositionDevice>(None::<&IUnknown>)`, `CreateTargetForHwnd(hwnd, true)`, `CreateVisual`, `SetRoot`.
  - `RenderSurface::rebuild(&mut self, device: &GraphicsDevice) -> Result<(), RenderError>`: `SetTarget(None)`, drop the old bitmap, new swap chain at `self.size`, `root.SetContent(&new)`, `Commit`, new target bitmap at `self.dpi_scale`. Errors go through `lost_or_hr`.
  - `RenderSurface::composition()` returns clones from `CompositionTree` (unchanged public `Composition` type).

- [ ] **Step 1: Write failing tests**
  - `swap_chain_rebuild_keeps_the_composition_tree`: `D2dBackend::new(hidden_window(), 64, 64, 1.0)`; `c0 = composition().unwrap()`; draw a frame; `test_simulate_device_loss()`; draw a frame (`Ok`); `present_count()` grew; `c1 = composition().unwrap()`; `c0.device.as_raw() == c1.device.as_raw()` and `c0.root.as_raw() == c1.root.as_raw()`.
  - `swap_chain_survives_two_rebuilds_and_a_resize`: loss, frame, resize to 80×48, loss, frame; `size() == (80, 48)`; both frames `Ok`.
- [ ] **Step 2: Run; tests fail (the swap-chain path does not rebuild yet)**
- [ ] **Step 3: Implement; wire `rebuild_device` to call `RenderSurface::rebuild` for `Target::Surface`**
- [ ] **Step 4: Run `cargo test -p noriba-render`, `cargo test -p noriba-gui --test viewer_exit_windows -- --include-ignored` (WebView attach on the new tree), `cargo check-win`, `cargo check-mac`**
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `feat(render): create the DirectComposition device without a rendering device and swap content on rebuild (#397)`

### Task 5: Loss from `end_frame` / `resize` / `set_dpi` / `render_offscreen`; retry and WARP policy

**Files:**
- Modify: `crates/noriba-render/src/d2d/backend.rs`, `d2d/recovery.rs`, `swapchain.rs` (`present`, `resize`, `set_dpi` error mapping via `lost_or_hr`)
- Test: `crates/noriba-render/tests/device_loss.rs`, unit tests in `d2d/recovery.rs`

**Interfaces:**
- Consumes: Tasks 3–4.
- Produces:
  - `Recovery::next_kind(&mut self, now: Instant) -> DeviceKind`: `Warp` once `hardware_failures >= 5`, else `Hardware`; `Recovery::note_result(kind, ok)` updates `hardware_failures` (reset to 0 on hardware success).
  - While `device.kind == Warp` and `lost` is `None`, `ensure_device` tries hardware when `now - last_hardware_try >= 60 s` (`now` = `Instant::now() + clock_offset`): creates a hardware `GraphicsDevice` first and only on success runs `rebuild_device(Hardware)`; on failure stays on WARP and records `last_hardware_try`.
  - `end_frame`: `EndDraw` / `Present` errors through `lost_or_hr`; a `DeviceLost` marks `recovery.lost` (the frame borrows `&mut Recovery` alongside `present_count`) and returns `Err(RenderError::DeviceLost)`.
  - `resize` / `set_dpi`: a loss result marks lost and immediately calls `ensure_device` (which rebuilds at the new size / scale); returns `DeviceLost` only if that fails. `render_offscreen` calls `ensure_device` first and maps loss the same way.
  - Seams: `#[doc(hidden)] pub fn test_advance_clock(&mut self, by: Duration)`, `#[doc(hidden)] pub fn test_fail_next_end_draw(&mut self)` (next `end_frame` acts as if `EndDraw` returned `D2DERR_RECREATE_TARGET`).

- [ ] **Step 1: Write failing tests**
  - `five_hardware_failures_switch_to_warp` (offscreen): `test_simulate_device_loss(); test_fail_next_device_creations(5)`; five `begin_frame`s are `DeviceLost`; the sixth is `Ok` and `test_device_kind() == DeviceKind::Warp`; `draw_scene` pixels equal the hardware baseline (WARP output matches for this scene; if a pixel differs by more than 2 per channel, compare with that tolerance and say so in the test comment).
  - `warp_returns_to_hardware_after_60_seconds`: from WARP, `test_advance_clock(59 s)` + frame → still `Warp`; `test_advance_clock(1 s)` + frame → `Hardware`, generation +1.
  - `end_draw_loss_reports_device_lost_then_rebuilds`: `test_fail_next_end_draw()`; `end_frame()` is `Err(RenderError::DeviceLost(s))` with `s.contains("0x8899000C")`; next frame `Ok`, generation 1.
  - `resize_on_lost_device_rebuilds_at_the_new_size` (Review Focus 2, swap chain): simulate loss, `resize(96, 40)` is `Ok`, `size() == (96, 40)`, generation 1.
  - `set_dpi_on_lost_device_marks_lost_and_next_frame_rebuilds` (Review Focus 2): simulate loss, `set_dpi(1.5)` is `Ok`, `dpi_scale() == 1.5`, next frame `Ok`.
  - `render_offscreen_on_lost_device_reports_device_lost` (Review Focus 3): simulate loss + `test_fail_next_device_creations(1)`; `render_offscreen(..)` is `Err(RenderError::DeviceLost(_))`, no panic; next `begin_frame` is `Ok`.
  - Unit (`recovery.rs`): `next_kind_is_warp_from_the_sixth_attempt`, `hardware_success_resets_the_failure_count`.
- [ ] **Step 2: Run; tests fail**
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run `cargo test -p noriba-render`, `cargo check-win`, `cargo check-mac`**
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `feat(render): detect device loss on present, resize and DPI change, and fall back to WARP (#397)`

---

## Phase 2: noriba-gui

### Task 6: `device_generation` on `RenderBackend`; App retries with `DeadlineKind::DeviceRecovery` and resets its layer bookkeeping

**Files:**
- Modify: `crates/noriba-render/src/backend.rs` (`RenderBackend::device_generation`, default `0`), `d2d/backend.rs` (impl)
- Create: `crates/noriba-gui/src/app/device_recovery.rs` (+ `mod device_recovery;` in `app/mod.rs`)
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs` (new kind: field, `arm`, `disarm`, `deadline_of`, `earliest`; non-ambient), `app/render.rs` (two one-line calls only), `app/mod.rs` (App fields)
- Test: `crates/noriba-gui/src/app/tests/device_recovery.rs` (+ entry in `app/tests/mod.rs`), `frame_deadlines.rs` unit test

**Interfaces:**
- Consumes: `RenderError::DeviceLost`, `D2dBackend::{device_generation, test_simulate_device_loss, test_fail_next_device_creations}`.
- Produces:
  - `fn device_generation(&self) -> u64 { 0 }` on `RenderBackend` (Metal keeps the default).
  - `DeadlineKind::DeviceRecovery` (doc: `#397: retry rebuilding a lost GPU device; never ambient`).
  - `App` fields `device_retry: Option<Duration>` (current delay, `None` = no retry pending) and `seen_device_generation: u64`.
  - In `app/device_recovery.rs` (`impl App`):
    - `pub(super) fn on_frame_result_device(&mut self, result: &Result<_, AppError>, now: Instant)` — called once from the frame-result `match` in `render.rs` (both arms). On `Err(AppError::Render(RenderError::DeviceLost(_)))`: delay = `device_retry` doubled (start 250 ms, cap 4 s), store it, `arm_frame_deadline(DeadlineKind::DeviceRecovery, now + delay)`, log `warn`. On `Ok`: `device_retry = None`, `frame_deadlines.disarm(DeviceRecovery)`.
    - `pub(super) fn sync_device_generation(&mut self)` — called at the top of Phase B, before preview cards are planned: if `backend.device_generation() != seen_device_generation`, `preview_cache.frame_failed()` (forget every card), set `seen_device_generation`, `self.invalidate()` (repaints native modals, spec §5.5), and redraw the status popup if open (Task 7 wires the popup).
  - While the window is hidden, Phase A disarms `DeviceRecovery` (restore's `WM_PAINT` retries).
- Note: the generation changes inside the `begin_frame` of the frame that recovers. That frame already draws everything fresh (rebuilt caches), so detecting it at the start of the **next** frame is enough; `sync_device_generation` runs at the top of every Phase B.

- [ ] **Step 1: Write failing tests (`app/tests/device_recovery.rs`, `App::new_test_app()`)**
  - `device_lost_arms_recovery_with_doubling_delay_capped_at_4s`: `app.backend.test_simulate_device_loss(); app.backend.test_fail_next_device_creations(6)`; for each expected delay in `[250, 500, 1000, 2000, 4000, 4000]` ms: `t = Instant::now()`; `app.render()` is `Err(AppError::Render(RenderError::DeviceLost(_)))`; `app.frame_deadlines.deadline_of(DeadlineKind::DeviceRecovery)` is within `[t + d, Instant::now() + d]`. Then `app.render()` is `Ok` (on WARP) and the deadline is `None`. (Six failures = five hardware attempts + the first WARP attempt; the sixth delay checks the cap.)
  - `recovery_resets_preview_bookkeeping`: seed two fake sessions (as `preview_refresh.rs` does), render; `test_simulate_device_loss()`; render (recovers, generation 1); render again; `test_preview_layer_request(tid)` shows a refresh planned for every card (cards were forgotten) and `backend.layer_bake_count()` grew.
  - `device_recovery_is_dropped_while_hidden` (Review Focus 4): arm a failing loss as above, render once (`DeviceLost`, deadline armed); `app.test_state_mut().window_state.minimized = true`; `app.render()`; `deadline_of(DeviceRecovery)` is `None`.
  - `frame_deadlines.rs`: `device_recovery_is_not_ambient` (`!DeadlineKind::DeviceRecovery.is_ambient()`).
- [ ] **Step 2: Run `cargo test -p noriba-gui device_recovery`; tests fail**
- [ ] **Step 3: Implement as in Interfaces** (`render.rs` gains only the two call lines; `router.rs` is unchanged: it keeps logging `render failed`, now with the `device lost` text)
- [ ] **Step 4: Run `cargo test -p noriba-gui`, `cargo check-win`, `cargo check-mac`**
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `feat(gui): retry a lost GPU device on a DeviceRecovery deadline and reset layer bookkeeping (#397)`

### Task 7: Native modals and the status popup recover on their own; popup redrawn after main recovery

**Files:**
- Modify: `crates/noriba-gui/src/platform/windows/modal.rs` (test seam), `platform/windows/status_popup.rs` (test seam, loss log), `app/native_modal.rs` (log `DeviceLost` at `warn` instead of `error`), `app/device_recovery.rs` (popup redraw in `sync_device_generation`)
- Test: `crates/noriba-gui/src/app/tests/device_recovery.rs`

**Interfaces:**
- Consumes: Task 6 (`sync_device_generation`), Task 3 seams.
- Produces:
  - `modal::test_seams::simulate_device_loss(index: usize)` and `status_popup::test_seams::simulate_device_loss()` (call `test_simulate_device_loss` on that window's `D2dBackend`); exposed through `#[doc(hidden)] pub fn Window::test_simulate_modal_device_loss(&self, index: usize)` / `test_simulate_status_popup_device_loss(&self)`.
  - `sync_device_generation` calls `self.render_status_popup()` when `self.status_popup.is_some()`.
  - Uses the existing `Window::test_status_popup_present_count(&self) -> Option<u64>` (`platform/windows/status_popup.rs:671`).

- [ ] **Step 1: Write failing tests**
  - `modal_recovers_on_its_own_paint`: open a native modal the way `app/tests/project_peers_modal.rs` (or another native-modal test) does; `window().test_simulate_modal_device_loss(0)`; `app.render_modal_surface(0)`; the modal is drawn (assert that `app.modal_hits` is non-empty again after being cleared, or add `#[doc(hidden)] Window::test_modal_present_count(index) -> Option<u64>` and assert it grew).
  - `status_popup_is_redrawn_after_main_window_recovery` (Review Focus 5): open the popup with `app.on_status_item_input(StatusItemInput::IconClicked)` (as `app/tests/status_item.rs` does); `p0 = window().test_status_popup_present_count()`; `app.backend.test_simulate_device_loss()`; `app.render()` twice; the count is greater than `p0`.
- [ ] **Step 2: Run; tests fail**
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run `cargo test -p noriba-gui`, `cargo check-win`, `cargo check-mac`**
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `feat(gui): recover native modals and the status popup after a GPU device loss (#397)`

---

## Phase 3: Decision record and manual check

### Task 8: ADR 0043

**Files:**
- Create: `docs/adr/0043-dcomp-independent-of-d3d-backend-recovers-device-loss.md`
- Modify: `docs/adr/README.md` (index row)

- [ ] **Step 1: Write the ADR in English** in the README format (Status Accepted, Date 2026-12-17, Deciders Yoichiro, Consulted Claude (Opus 5.5), Supersedes —). Decision: the DComp device is created with no rendering device and lives for the window; `D2dBackend` recovers device loss itself; WARP after 5 failures. Alternatives: B (recreate DComp and re-hook WebViews — spec §3) and C (App rebuilds the whole backend — spec §3), with the reasons the spec gives. Consequences: WebView code untouched; `ShadowId`s stable; App resets layer bookkeeping on `device_generation`. Link the spec and the spike with relative links. Note that ADR 0007 / 0016 / 0018 are unchanged.
- [ ] **Step 2: Add the index row** `| [0043](0043-...) | The DirectComposition device is independent of the D3D device, and D2dBackend recovers from GPU device loss itself (WebView tree kept, WARP fallback) | 2026-12-17 | Accepted |`
- [ ] **Step 3: Commit, push, PR comment**
  Commit: `docs(adr): record DirectComposition independent of the D3D device for device-loss recovery (#397)`

### Task 9: Manual TDR check (recorded, not a completion condition)

The change is visible only when a TDR happens, so the look task is a real TDR.

- [ ] **Step 1: Ask Yoichiro before running anything.** Claude must run **outside noriba** (e.g. Windows Terminal + `claude --resume`), because a TDR blanks any noriba that has not been fixed and a restart ends the session.
- [ ] **Step 2: Start the branch build with an isolated profile:** `NORIBA_DEV_PROFILE=<absolute temp folder> cargo run -p noriba-gui`. Open a terminal, a Markdown file in the viewer, and a web page in the browser pane on another terminal; scroll the page and type into a page field.
- [ ] **Step 3: From an elevated prompt, run** `C:\Windows\System32\dxcap.exe -forcetdr`.
- [ ] **Step 4: Expected:** about 10–15 s of frozen screen (every app), then noriba draws again without a restart; the viewer and browser pages are not reloaded (scroll position and typed text kept); the log shows `warn` device lost with `0x887A0007` and `info` rebuild on `Hardware`. Open the settings modal and repeat once; the modal draws again.
- [ ] **Step 5: Record the result** (date, GPU, outcome) as a PR comment.

## After this plan

Phase 6 (`noriba-qa-manifest`: RENDER-040..043 per spec §6.3) and Phase 7 (`noriba-doc-sync`: `.agents/rules/invariants.md` §3 additions from spec §7) follow as separate skills.
