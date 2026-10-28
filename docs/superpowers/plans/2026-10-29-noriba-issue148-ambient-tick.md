# Ambient Tick (v0.5.29, Issue #148) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Frames whose only change is background terminal output, a preview refresh or the sidebar motion are drawn on one shared tick (100 ms; 250 ms when deferred) instead of one full repaint each, cutting `App::render` CPU on battery by half or more.

**Architecture:** The window records *why* a frame was asked for (`FrameCause`: a PTY / messaging wake vs an explicit request). After Phase A, `App::render` asks a pure predicate whether the frame may be deferred (wake only, no explicit request, nothing in the active terminal, no deadline due); a deferred frame skips Phase B like the v0.5.10 echo-wait skip and arms `DeadlineKind::AmbientOutput`. All ambient deadlines (`AmbientOutput`, `PreviewRefresh`, `SidebarMotion`) snap to one time grid so they land in the same frame.

**Tech Stack:** Rust 1.98.1, `windows =0.62.2` (Win32 messages), `objc2` (macOS `RedrawScheduler`), `noriba-pty::FakePty` for tests.

**Spec:** `docs/superpowers/specs/2026-10-29-noriba-issue148-ambient-tick-design.md` (measurements: `docs/superpowers/spikes/2026-10-29-windows-power-frames.md`)

## Global Constraints

- Branch `feat/ambient-tick` (cut from `main`; never base on `spike/windows-power-frames`, its `render.rs` is 1,032 lines).
- Shared interval = `WindowState::motion_frame_interval_ms(settings.power.battery_defer_background_ticks)`: `MOTION_FRAME_MS` = 100, `MOTION_FRAME_DEFERRED_MS` = 250. Always on, no setting (D2).
- Phase A runs on every wake; only Phase B is skipped (D6). `DeadlineKind::Mirror`, `StatusItemAge`, `PageRequest` keep today's behaviour (D8).
- Unchanged: `ECHO_FALLBACK` (32 ms) and `may_skip_frame`, blink, hover / modal anim tick, bell flash, viewer `✨ Updated`, macOS partial blink frames, the swap chain.
- `crates/noriba-gui/src/app/render.rs` (973 lines) must stay under ~1,000 lines: new logic goes to `app/ambient.rs`.
- Both `cargo check-win` and `cargo check-mac` pass (`-D warnings`); `cargo fmt --all --check`.
- Source comments, commit messages and the PR: single-line English. Commits end with `(#148)`.

## Review Focus

1. A Phase A sync that changes something visible without calling `invalidate` (it relied on the wake's frame being drawn) must still reach the screen within one interval: every deferred frame arms `AmbientOutput`, even with no background output (Task 3 test `deferred_frame_always_arms_the_ambient_deadline`).
2. An OS-originated paint (resize, uncover, DPI change, `render()` called directly) carries no cause flags and must draw at once (Task 3 test `render_without_a_wake_draws_at_once`).
3. Switching the active terminal while another streams output: the switch draws at once, and the newly active terminal's output is then never deferred (Task 3 test `output_of_a_newly_active_terminal_is_not_deferred`).
4. A key typed while background output is being deferred: the echo of the active terminal draws at once, and `EchoFallback` still fires (Task 3 test `echo_draws_at_once_during_background_output`).
5. Leaving focus on battery changes the interval from 100 to 250 ms mid-stream: deadlines already armed keep their time and new ones snap to the 250 ms grid, never later than one interval (Task 1 test `snap_never_waits_more_than_one_interval_after_an_interval_change`).

---

### Task 1: Ambient deadlines on one grid (pure)

**Files:**
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs` (enum, struct, `arm` / `disarm` / `rendered` / `earliest` / `deadline_of`, `App::arm_frame_deadline`, tests)
- Modify: `crates/noriba-gui/src/app/sidebar.rs:111-135` (`sync_sidebar_motion_deadline` arms through the grid)
- Modify: `crates/noriba-gui/src/app/render.rs:560-561` (the `PreviewRefresh` arm goes through the grid)

**Interfaces:**
- Produces:
  - `DeadlineKind::AmbientOutput` (doc: "#148: draw background output, or anything a deferred frame left undrawn, on the shared ambient tick").
  - `DeadlineKind::is_ambient(self) -> bool` — true for `AmbientOutput`, `PreviewRefresh`, `SidebarMotion`.
  - `FrameDeadlines::snap_ambient(&mut self, at: Instant, interval: Duration) -> Instant` — the first grid point `>= at` on the grid `origin + k * interval`; `origin` is set to `at` on the first call (`ambient_origin: Option<Instant>` field).
  - `App::arm_ambient_deadline(&mut self, kind: DeadlineKind, at: Instant)` — `debug_assert!(kind.is_ambient())`, snaps `at` with the current interval (`self.state.window_state.motion_frame_interval_ms(self.settings.power.battery_defer_background_ticks)`), then `arm_frame_deadline`.
  - `rendered(now)` clears `AmbientOutput` on every presented frame (like `echo_fallback`); `PreviewRefresh` / `SidebarMotion` stay "only once due" (spec §2.1).

- [ ] **Step 1: Write the failing tests** in `frame_deadlines.rs` `mod tests`:
  - `snap_puts_ambient_deadlines_on_one_grid`: first `snap_ambient(t0, 100ms)` = `t0`; `snap_ambient(t0 + 30ms, 100ms)` = `t0 + 100ms`; `snap_ambient(t0 + 100ms, 100ms)` = `t0 + 100ms`; `snap_ambient(t0 + 170ms, 100ms)` = `t0 + 200ms`.
  - `snap_never_waits_more_than_one_interval_after_an_interval_change`: after a 100 ms snap, `snap_ambient(t, 250ms)` for `t` in `t0+1ms ..= t0+600ms` (step 7 ms) is `>= t` and `< t + 250ms`.
  - `ambient_output_is_cleared_by_any_presented_frame`: arm `AmbientOutput` at `t0+100ms`, `rendered(t0+10ms)` → `deadline_of(AmbientOutput)` is `None`; `SidebarMotion` armed at `t0+100ms` survives `rendered(t0+10ms)`.
  - `is_ambient_covers_exactly_three_kinds`.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib app::frame_deadlines` — Expected: FAIL (no `AmbientOutput` / `snap_ambient`).
- [ ] **Step 3: Implement** the Interfaces above; route `sync_sidebar_motion_deadline` and the `PreviewRefresh` arm in `render` through `arm_ambient_deadline`. `may_skip_frame` / `due` / `earliest` include the new slot.
- [ ] **Step 4: Run** `cargo test -p noriba-gui --lib app::frame_deadlines` and `cargo test -p noriba-gui --lib app::tests::sidebar_motion app::tests::preview_refresh` — Expected: PASS (existing motion / preview tests still pass; adjust only assertions that compare an exact deadline instant, to the snapped one).
- [ ] **Step 5: Commit** — `git commit -m "feat(render): snap ambient deadlines to one shared grid (#148)"`

---

### Task 2: Frame cause on the window (both OSes)

**Files:**
- Create: `crates/noriba-gui/src/platform/frame_cause.rs` (OS-neutral `FrameCause` + `FrameCauseFlags`)
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs` (`invalidate`, `invalidate_body_rect`, `make_wake_fn`), `platform/windows/deadline.rs:108` (`request_frame_after_render` posts `WPARAM(1)`), `platform/windows/wnd_proc.rs` (`WM_NORIBA_WAKE` arm: `wparam == 1` → `note_explicit()`), `platform/macos/window.rs` (`invalidate`, `request_frame_after_render`, `invalidate_body_rect`, `make_wake_fn`)
- Test: `crates/noriba-gui/tests/windows_frame_requests.rs` (Windows), `platform/frame_cause.rs` unit tests, and a headless test in `crates/noriba-gui/src/app/tests/ambient_frames.rs` (created here, extended in Task 3)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub struct FrameCause { pub wake: bool, pub explicit: bool }`
  - `pub(crate) struct FrameCauseFlags { wake: AtomicBool, explicit: AtomicBool }` behind `Arc`, with `note_wake(&self)` (any thread; called by the `WakeFn` before it posts / requests), `note_explicit(&self)` (UI thread), `take(&self) -> FrameCause` (swap both to false).
  - `Window::take_frame_cause(&self) -> FrameCause` and `Window::end_render(&self)` on both OSes. Windows `end_render` clears `explicit` (an `invalidate` made inside `render` is wiped by the post-paint `ValidateRect`; a `request_frame_after_render` re-marks it when its `WM_NORIBA_WAKE` with `wparam == 1` is dispatched). macOS `end_render` is a no-op (`RedrawScheduler` keeps requests made during render).
  - Test seams: `#[doc(hidden)] pub fn test_note_wake(&self)` on `Window` (both OSes, also for test / headless windows).
- Rule: `invalidate`, `invalidate_body_rect`, `request_frame_at`'s deadline wake (`on_deadline` calls `invalidate`, so it is covered) and `request_frame_after_render` mark `explicit`; only the `WakeFn` marks `wake`. Callers of `invalidate` are not touched (~120 sites). `os_notify.rs:335` (`wake_reader`) also posts `WM_NORIBA_WAKE` with `WPARAM(0)` but not through the `WakeFn`: it sets neither flag, so its frame has `wake == false` and draws at once; leave it so.

- [ ] **Step 1: Write the failing tests:**
  - unit `take_reads_and_clears_both_flags` (`note_wake` → `take() == FrameCause { wake: true, explicit: false }` → `take() == FrameCause::default()`).
  - Windows integration (`windows_frame_requests.rs`, real proc like the existing tests): `wake_fn_marks_a_wake_and_invalidate_marks_explicit` (call `window.make_wake_fn()()`, pump messages, `take_frame_cause().wake`; then `window.invalidate()` → `explicit`), `request_after_render_is_explicit_after_end_render` (inside `on_paint`: `request_frame_after_render(); end_render();` → after the next dispatch `take_frame_cause().explicit` is true), `invalidate_inside_render_does_not_leak_into_the_next_frame` (inside `on_paint`: `invalidate(); end_render();` → `take_frame_cause().explicit` is false).
  - headless (`app/tests/ambient_frames.rs`): `test_window_records_wake_and_explicit` via `app.window().test_note_wake()` / `app.window().invalidate()`.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --test windows_frame_requests` and `cargo test -p noriba-gui --lib platform::frame_cause app::tests::ambient_frames` — Expected: FAIL.
- [ ] **Step 3: Implement.** `Window` owns one `Arc<FrameCauseFlags>`; the `WakeFn` closure clones it.
- [ ] **Step 4: Run** the same commands plus `cargo check-mac` — Expected: PASS / clean.
- [ ] **Step 5: Commit** — `git commit -m "feat(window): record whether a frame was asked for by a wake or an explicit request (#148)"`

---

### Task 3: Defer ambient-only frames in `render`

**Files:**
- Create: `crates/noriba-gui/src/app/ambient.rs` (pure predicate + `App` glue; `mod ambient;` in `app/mod.rs`)
- Modify: `crates/noriba-gui/src/app/render.rs` (Phase A pump loop: active vs background; call site after the echo-wait skip; `end_render` at every exit of Phase B)
- Modify: `crates/noriba-gui/src/app/remote.rs:51` (`sync_remote_terminals` reports whether the **active** remote terminal changed)
- Modify: `crates/noriba-gui/src/app/frame_stats.rs` (`FrameKind::SkippedAmbient`, `FrameCounts::skipped_ambient`, log field `skipped_ambient`)
- Test: `crates/noriba-gui/src/app/tests/ambient_frames.rs`

**Interfaces:**
- Consumes: Task 1 `DeadlineKind::AmbientOutput`, `App::arm_ambient_deadline`; Task 2 `Window::take_frame_cause`, `Window::end_render`, `Window::test_note_wake`.
- Produces:
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub(crate) struct FedSummary { pub active: bool, pub background: bool }` — `active`: the active terminal (local `FedChange::Content`, or an active remote terminal's state / screen) changed; `background`: any other terminal did.
  - `pub(crate) fn may_defer_frame(cause: FrameCause, fed: FedSummary, deadline_due: bool) -> bool` = `cause.wake && !cause.explicit && !fed.active && !deadline_due`.
  - In `render`, right after the `may_skip_frame` early return: `let cause = self.window().take_frame_cause();` then if `may_defer_frame(cause, fed_summary, self.frame_deadlines.due(now))` → `self.arm_ambient_deadline(DeadlineKind::AmbientOutput, now)`, `note_frame(FrameKind::SkippedAmbient, now)`, `self.window().end_render()`, `return Ok(())`. Always arm when deferring (Review Focus 1). `FramePolicy` and the preview plan are untouched by a deferred frame (same as `SkippedEchoWait`).

- [ ] **Step 1: Write the failing tests** (`ambient_frames.rs`, `App::new_test_app` + `test_seed_fake_session` (active) + `test_seed_fake_session_inactive` (background), first frame presented; "a wake" = `app.window().test_note_wake()` before `app.render()`):
  - unit `may_defer_only_a_wake_with_nothing_active_and_nothing_due` (table over the 4 inputs).
  - `background_output_on_a_wake_is_deferred_and_drawn_on_the_tick`: push bytes to the background fake, wake, render → `test_presented_frames()` unchanged, `deadline_of(AmbientOutput)` is `Some(at)` with `at <= now + 100ms`; render again with `now >= at` simulated by `app.test_force_deadline_due(DeadlineKind::AmbientOutput)` (add this seam if absent: sets the slot to `Instant::now()`) and a wake → frame presented, slot cleared.
  - `deferred_frame_always_arms_the_ambient_deadline`: wake with no bytes at all → not presented, `AmbientOutput` armed.
  - `render_without_a_wake_draws_at_once`: push background bytes, `render()` with no cause flags → presented.
  - `explicit_request_draws_at_once`: background bytes + wake + `app.invalidate()` → presented.
  - `active_output_draws_at_once`: active bytes + wake → presented.
  - `echo_draws_at_once_during_background_output`: background bytes + wake + render (deferred), then `InputRouter::on_scalar('a')`, active bytes `a` + wake → presented, visible text contains `a`.
  - `output_of_a_newly_active_terminal_is_not_deferred`: switch active to the former background session (through the existing activate path), then its bytes + wake → presented.
  - `due_deadline_draws_at_once`: arm `EchoFallback` due, background bytes + wake → presented.
  - `frame_stats_counts_skipped_ambient` (in `frame_stats.rs` tests).
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib app::tests::ambient_frames app::frame_stats` — Expected: FAIL.
- [ ] **Step 3: Implement** the Interfaces above. Remote: make `sync_remote_terminals` return `FedSummary` for remote terminals (active id = `self.state.active_terminal`) and merge it with the local one.
- [ ] **Step 4: Run** `cargo test -p noriba-gui` (all of noriba-gui, since every frame path passes here) — Expected: PASS, no existing test changed except ones that rely on a wake; `wc -l crates/noriba-gui/src/app/render.rs` under 1,000.
- [ ] **Step 5: Commit** — `git commit -m "feat(render): defer frames that only show background output to the ambient tick (#148)"`

---

### Task 4: Background-caused requests from Phase A go to the ambient tick

**Files:**
- Modify: `crates/noriba-gui/src/app/render.rs:362-364` (backlog), `crates/noriba-gui/src/app/attention.rs:136-138` (attention change), `crates/noriba-gui/src/app/sync.rs:191-193` (bell)
- Test: `crates/noriba-gui/src/app/tests/ambient_frames.rs`

**Interfaces:**
- Consumes: Task 1 `App::arm_ambient_deadline(DeadlineKind::AmbientOutput, now)`.
- Produces: `App::request_ambient_frame(&mut self)` in `ambient.rs` (arms `AmbientOutput` at `Instant::now()`, snapped). Each of the three sites calls `invalidate` / `request_frame_after_render` as today when the change concerns the active terminal (or any toast / modal / bell flash that shows over the active area), and `request_ambient_frame` when it concerns only background terminals. The taskbar flash and OS notifications stay immediate (they are not frames).

- [ ] **Step 1: Write the failing tests:** `background_attention_change_waits_for_the_tick` (background session emits OSC 7501 `state=blocked:kind=question` + wake → not presented, `AmbientOutput` armed; same on the active session → presented), `background_backlog_rearms_the_tick_not_a_wake` (background session over its pump budget: `take_frame_cause()` after render has `explicit == false` and `AmbientOutput` is armed), `active_bell_flashes_at_once` (BEL on the active session → presented).
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib app::tests::ambient_frames` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p noriba-gui` — Expected: PASS.
- [ ] **Step 5: Commit** — `git commit -m "feat(render): let background attention, bells and backlog wait for the ambient tick (#148)"`

---

### Task 5: Measure on Windows (throwaway probe)

**Files:**
- Modify: `docs/superpowers/spikes/2026-10-29-windows-power-frames.md` (append "After #148")

- [ ] **Step 1:** `git stash`-free: in a scratch worktree (`git worktree add ../noriba-measure feat/ambient-tick`), `git cherry-pick -n 7aefff35` (resolve conflicts in `render.rs` by keeping both sides), `cargo build -p noriba-gui --release`. The probe and this worktree are never committed or merged.
- [ ] **Step 2:** Launch with `NORIBA_POWER_PROBE=1` and `NORIBA_TRACE_LOG=<scratchpad>\probe-after.log`, run `sample-usage.ps1`, and ask 洋一郎さん to repeat S0–S3 of the spike (S3 = Claude Code 4–5 sessions, noriba in front, 2–3 min).
- [ ] **Step 3:** Append the same tables as the spike, side by side with the "before" numbers. Pass = busy-period `render busy` at most half of the spike's (spec success criterion 1), ambient frames ≤ ~10 fps (criterion 2). If it fails, stop and report to 洋一郎さん before Task 6.
- [ ] **Step 4:** `git worktree remove ../noriba-measure`; commit the findings only — `git commit -m "docs(spike): power frames after the ambient tick (#148)"`

---

### Task 6: QA manifests, rules, history, version, gates

**Files:**
- Modify: `docs/qa/render.toml` (new `RENDER-034`: "Background output, preview refreshes and sidebar motion draw on one shared tick; active output, input and due deadlines draw at once", `os = ["windows", "macos"]`, `kind = "auto"`, `tests` = the Task 1–4 test names; and `RENDER-035`: "A wake and an explicit request are told apart; an invalidate inside render does not leak into the next frame", Windows, Task 2 integration tests)
- Modify: `.agents/rules/invariants.md` (Render: "a frame asked for only by a wake, with nothing in the active terminal and no deadline due, is deferred to the ambient tick and always arms `AmbientOutput`; every explicit request draws at once; ambient deadlines share one grid")
- Modify: `docs/history.md`, `CLAUDE.md` (version line, v0.5.29), workspace `Cargo.toml` version `0.5.29` (before the tag)

- [ ] **Step 1: Write the manifest rows.**
- [ ] **Step 2: Run** `cargo xtask qa lint` — Expected: PASS.
- [ ] **Step 3: Update rules, history, CLAUDE.md, version.**
- [ ] **Step 4: Gate 1 (Windows)** — `cargo xtask qa run --record 0.5.29` on a clean tree, exit 0 (check `df -h /c` first). Push, then ask the Mac (`noriba-cli msg send --role mac`) for its Gate 1 on `feat/ambient-tick` and wait for the reply; then `cargo xtask qa merge 0.5.29` / `cargo xtask qa status 0.5.29`.
- [ ] **Step 5: Commit** — `git commit -m "docs(qa): ambient tick manifests, rules and v0.5.29 history (#148)"`; then Gate 2 (whole-branch review) and the PR (`Closes #148.`).
