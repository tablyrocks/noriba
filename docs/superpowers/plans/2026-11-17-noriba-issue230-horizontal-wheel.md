# Horizontal Wheel on Windows Pages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On Windows, a touchpad's horizontal swipe (`WM_MOUSEHWHEEL`) scrolls the viewer page and the in-app browser page sideways, and does nothing anywhere else.

**Architecture:** A dedicated horizontal path next to the vertical one (spec §3, approach A): `WM_MOUSEHWHEEL` → `DispatchOp::HWheel` → `WindowHandler::on_hwheel` → `InputRouter::on_hwheel` → `ViewerMouseKind::HWheel` → `SendMouseInput(COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL)`. The vertical path and `App::handle_wheel` are not touched. `InputRouter::on_wheel` first moves, unchanged, to a new `router_wheel.rs` so `router.rs` stays under ~1,000 lines.

**Tech Stack:** Rust 1.98.1, `windows =0.62.2`, `webview2-com`, `noriba-gui` (shared router + Windows platform layer).

**Spec:** [`docs/superpowers/specs/2026-11-17-noriba-horizontal-wheel-design.md`](../specs/2026-11-17-noriba-horizontal-wheel-design.md)

**Issue:** #230 · **Branch:** `feat/230-horizontal-wheel`

**Security Review:** Not Required

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. macOS behaviour does not change (spec §5.3), but `cargo check-mac` must stay clean.
- Single-line English commit messages ending with `(#230)`, English comments.
- Source file size limit: ~1,000 lines (#77). `router.rs` is 983 lines today.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` clean.
- Preserve every existing comment and doc comment when moving code (Directive 2).
- LF line endings (no Python `write_text` / heredoc rewrites of source files on Windows).

---

## Phase 1: Shared router

### Task 1: Move `on_wheel` to `router_wheel.rs` (behaviour-neutral)

**Files:**
- Create: `crates/noriba-gui/src/app/input/router_wheel.rs`
- Modify: `crates/noriba-gui/src/app/input/router.rs` (remove `on_wheel`, lines ~920-947)
- Modify: `crates/noriba-gui/src/app/input/mod.rs` (add `mod router_wheel;`)

**Interfaces:**
- Produces: `impl InputRouter { pub fn on_wheel(&mut self, app: &mut App, host: &mut impl InputHost, delta_raw: i32, x: i32, y: i32, mods: u32) }` in `router_wheel.rs`, same signature and body as today.
- `InputRouter::over_page` and `InputRouter::forward_page_mouse` become `pub(super)` (they are private `fn`s in `router.rs`) so the sibling module can call them.

- [x] **Step 1: Confirm the existing wheel tests pass before the move**

Run: `cargo test -p noriba-gui --lib -- wheel_noop sidebar_scroll viewer_mouse browser_mouse remote_input`
Expected: all PASS (baseline).

- [x] **Step 2: Create `router_wheel.rs` with the moved method**

```rust
//! Wheel input of the shared `InputRouter`: the vertical wheel (pages,
//! sidebar, scrollback, TUI) and, from #230, the horizontal wheel (pages
//! only). Split out of `router.rs` to keep it under ~1,000 lines (#77).

use crate::viewer::mouse::ViewerMouseKind;

use super::super::{App, WheelOutcome};
use super::router::{InputHost, InputRouter};

impl InputRouter {
    pub fn on_wheel(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        delta_raw: i32,
        x: i32,
        y: i32,
        mods: u32,
    ) {
        if Self::over_page(app, host, x, y) {
            Self::forward_page_mouse(host, ViewerMouseKind::Wheel(delta_raw), x, y);
            return;
        }
        match app.handle_wheel(delta_raw, x, y, mods) {
            WheelOutcome::NoOp => {
                // Nothing changed on-screen: the accumulator is not yet at
                // a full notch (Precision Touchpad), or the notch could not
                // move the viewport (already at the live edge / oldest row).
            }
            WheelOutcome::LocalScrolled => {
                // Visible viewport changed; repaint via the normal path.
                app.invalidate();
            }
            WheelOutcome::PtyForwarded => {
                // Child will drive the next repaint via its wake, so no
                // invalidate here (avoids a redundant paint sandwich).
            }
        }
    }
}
```

Copy the body from `router.rs` verbatim (the block above is today's code); delete it from `router.rs`; drop `WheelOutcome` from `router.rs`'s `use super::super::{...}` only if nothing else there uses it (clippy will say). Add `mod router_wheel;` to `app/input/mod.rs` after `pub(in crate::app) mod router;`. Change `fn over_page` and `fn forward_page_mouse` in `router.rs` to `pub(super) fn`.

- [x] **Step 3: Run the same tests and both cross-target checks**

Run: `cargo test -p noriba-gui --lib -- wheel_noop sidebar_scroll viewer_mouse browser_mouse remote_input`
Expected: all PASS, same count as Step 1.
Run: `cargo check-win` and `cargo check-mac` — Expected: no warnings.
Run: `cargo fmt --all --check` — Expected: clean.

- [x] **Step 4: Commit, push and create the draft PR**

```bash
git add crates/noriba-gui/src/app/input/router.rs crates/noriba-gui/src/app/input/router_wheel.rs crates/noriba-gui/src/app/input/mod.rs
git commit -m "Move InputRouter::on_wheel to router_wheel.rs before adding the horizontal wheel (#230)"
git fetch origin && git push -u origin feat/230-horizontal-wheel
gh pr create --draft --title "Scroll Windows viewer and browser pages horizontally with WM_MOUSEHWHEEL (#230)" --body-file - <<'EOF'
Closes #230.

On Windows the viewer and in-app browser WebView2 is visually hosted, so noriba forwards every mouse event with `SendMouseInput`; `WM_MOUSEHWHEEL` (a touchpad's horizontal swipe) was never handled, so pages could not scroll sideways. This adds a dedicated horizontal path that reaches only the page.

Spec: docs/superpowers/specs/2026-11-17-noriba-horizontal-wheel-design.md
Plan: docs/superpowers/plans/2026-11-17-noriba-issue230-horizontal-wheel.md
EOF
```

---

### Task 2: `ViewerMouseKind::HWheel` and `InputRouter::on_hwheel`

**Files:**
- Modify: `crates/noriba-gui/src/viewer/mouse.rs`
- Modify: `crates/noriba-gui/src/app/input/router_wheel.rs`
- Test: `crates/noriba-gui/src/app/tests/viewer_mouse.rs`, `crates/noriba-gui/src/app/tests/browser_mouse.rs`

**Interfaces:**
- Consumes: `router_wheel.rs` (Task 1).
- Produces: `ViewerMouseKind::HWheel(i32)`; `InputRouter::on_hwheel(&mut self, app: &mut App, host: &mut impl InputHost, delta_raw: i32, x: i32, y: i32)`.

- [x] **Step 1: Write the failing viewer test** (append to `viewer_mouse.rs`)

```rust
/// #230: a horizontal wheel over the body goes to the page; over the
/// terminal, or with the page hidden, it is dropped.
#[test]
fn the_horizontal_wheel_goes_to_the_page_and_nothing_else() {
    let _guard = super::viewer_test_guard();
    let (mut app, body, term) = setup();
    let mut host = Rec {
        shown: true,
        ..Rec::default()
    };
    let mut r = router();
    r.on_hwheel(&mut app, &mut host, 120, body.0, body.1);
    r.on_hwheel(&mut app, &mut host, -30, body.0, body.1);
    let kinds: Vec<_> = host.sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![ViewerMouseKind::HWheel(120), ViewerMouseKind::HWheel(-30)]
    );
    host.sent.clear();
    r.on_hwheel(&mut app, &mut host, 120, term.0, term.1);
    assert!(host.sent.is_empty(), "the terminal has no horizontal scroll");
    let mut hidden = Rec::default();
    r.on_hwheel(&mut app, &mut hidden, 120, body.0, body.1);
    assert!(hidden.sent.is_empty());
}
```

- [x] **Step 2: Write the failing browser test** (append to `browser_mouse.rs`)

```rust
/// #230: a horizontal wheel over the browser body goes to the browser page,
/// never through the viewer's path.
#[test]
fn the_horizontal_wheel_over_the_browser_goes_to_the_browser_page() {
    let _guard = super::viewer_test_guard();
    let mut app = crate::app::App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .open_web(tid, WebUrl::parse("https://docs.example.org/").unwrap());
    app.resize(1600, 900);
    app.render().expect("render");
    let spec = app.browser_surface().expect("a surface");
    app.note_browser_declared_for_test(Some(&spec));
    let body = centre(
        app.test_widget_rect_px(&WidgetId::BrowserBody(tid))
            .expect("browser body drawn"),
    );
    let mut host = Rec {
        browser_shown: true,
        ..Rec::default()
    };
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    r.on_hwheel(&mut app, &mut host, -120, body.0, body.1);
    let kinds: Vec<_> = host.browser_sent.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(kinds, vec![ViewerMouseKind::HWheel(-120)]);
    assert!(host.viewer_sent.is_empty(), "the viewer's path was used");
}
```

- [x] **Step 3: Run to verify failure**

Run: `cargo test -p noriba-gui --lib -- horizontal_wheel`
Expected: compile error — no variant `HWheel`, no method `on_hwheel`.

- [x] **Step 4: Implement**

In `viewer/mouse.rs`, after `Wheel(i32),`:

```rust
    /// #230: raw `WM_MOUSEHWHEEL` delta (WHEEL_DELTA units, positive = right).
    HWheel(i32),
```

In `router_wheel.rs`, after `on_wheel`:

```rust
    /// #230: a horizontal wheel (`WM_MOUSEHWHEEL`) scrolls only a page; the
    /// terminal and the sidebar have no horizontal scroll, so it is dropped
    /// there without a repaint.
    pub fn on_hwheel(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        delta_raw: i32,
        x: i32,
        y: i32,
    ) {
        if Self::over_page(app, host, x, y) {
            Self::forward_page_mouse(host, ViewerMouseKind::HWheel(delta_raw), x, y);
        }
    }
```

`cargo check-win` will then fail on the non-exhaustive `match kind` in `platform/windows/webview_common/input.rs::kind_and_data`; that arm is Task 3. To keep this commit building, add it here too (Task 3 adds its test first and only confirms the mapping):

```rust
        // WHEEL_DELTA units, positive = right, as WM_MOUSEHWHEEL delivers.
        K::HWheel(d) => (
            COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL,
            (*d as i16) as u16 as u32,
        ),
```

- [x] **Step 5: Run tests and checks**

Run: `cargo test -p noriba-gui --lib -- viewer_mouse browser_mouse`
Expected: all PASS, including the two new tests.
Run: `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` — Expected: clean.

- [x] **Step 6: Commit, push, post review verdict to the PR**

```bash
git add crates/noriba-gui/src/viewer/mouse.rs crates/noriba-gui/src/app/input/router_wheel.rs crates/noriba-gui/src/app/tests/viewer_mouse.rs crates/noriba-gui/src/app/tests/browser_mouse.rs crates/noriba-gui/src/platform/windows/webview_common/input.rs
git commit -m "Route a horizontal wheel over a page to that page and drop it elsewhere (#230)"
git fetch origin && git push origin feat/230-horizontal-wheel
gh pr comment <PR> --body "<Task 2 review verdict>"
```

---

## Phase 2: Windows platform wiring

### Task 3: Map `HWheel` to WebView2's horizontal wheel

**Files:**
- Test: `crates/noriba-gui/src/platform/windows/webview_common/input.rs` (`mod tests`)

**Interfaces:**
- Consumes: `ViewerMouseKind::HWheel` and the `kind_and_data` arm (Task 2).
- Produces: a pinned mapping `HWheel(d)` → `(COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL, d as signed low word)`.

- [x] **Step 1: Write the test** (in `mod tests`, next to `wheel_and_double_click_map_to_webview2_kinds`)

```rust
    #[test]
    fn horizontal_wheel_maps_to_the_webview2_horizontal_kind() {
        assert_eq!(
            kind_and_data(&ViewerMouseKind::HWheel(-120)),
            (COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL, 0xFF88)
        );
        assert_eq!(
            kind_and_data(&ViewerMouseKind::HWheel(240)),
            (COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL, 240)
        );
    }
```

- [x] **Step 2: Verify it fails without the arm**

Temporarily change the Task 2 arm's kind to `COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL`, run `cargo test -p noriba-gui --lib -- horizontal_wheel_maps`, Expected: FAIL (kind mismatch). Restore `HORIZONTAL_WHEEL`.

- [x] **Step 3: Run to verify it passes**

Run: `cargo test -p noriba-gui --lib -- horizontal_wheel_maps wheel_and_double_click`
Expected: PASS.

- [x] **Step 4: Commit, push, post review verdict**

```bash
git add crates/noriba-gui/src/platform/windows/webview_common/input.rs
git commit -m "Pin the WebView2 horizontal wheel mapping with a test (#230)"
git fetch origin && git push origin feat/230-horizontal-wheel
gh pr comment <PR> --body "<Task 3 review verdict>"
```

---

### Task 4: Handle `WM_MOUSEHWHEEL` in `wnd_proc` and wire it to the router

**Files:**
- Modify: `crates/noriba-gui/src/platform/windows/wnd_proc.rs`
- Modify: `crates/noriba-gui/src/platform/windows/dispatcher.rs`
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs` (`WindowHandler`)
- Modify: `crates/noriba-gui/src/platform/windows/runner.rs`
- Modify: `crates/noriba-gui/src/platform/windows/test_synth.rs`
- Test: `crates/noriba-gui/tests/wnd_proc_translation.rs`

**Interfaces:**
- Consumes: `InputRouter::on_hwheel` (Task 2).
- Produces: `DispatchOp::HWheel { delta_raw: i32, x: i32, y: i32 }`; `WindowHandler::on_hwheel(&mut self, _delta_raw: i32, _x: i32, _y: i32) {}`; `HandlerHarness::hwheel(delta: i16, client_x: i32, client_y: i32)` / `hwheel_to(hwnd, ...)`; `RecordedOp::HWheel { delta_raw: i32, x: i32, y: i32 }`.

- [x] **Step 1: Write the failing translation tests** (after `zero_wheel_delta_sends_nothing`)

```rust
#[test]
fn hwheel_converts_screen_to_client_and_keeps_small_deltas() {
    let mut h = harness();
    h.hwheel(15, 100, 60);
    h.hwheel(-120, 3, 4);
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::HWheel {
                delta_raw: 15,
                x: 100,
                y: 60,
            },
            RecordedOp::HWheel {
                delta_raw: -120,
                x: 3,
                y: 4,
            },
        ]
    );
}

#[test]
fn zero_hwheel_delta_sends_nothing() {
    let mut h = harness();
    h.hwheel(0, 1, 1);
    assert_eq!(h.handler_mut().take(), vec![]);
}
```

- [x] **Step 2: Add the synth helpers and recorder, then verify the tests fail**

In `test_synth.rs`: import `WM_MOUSEHWHEEL`; add next to `wheel` / `wheel_to`:

```rust
    /// #230: `WM_MOUSEHWHEEL` at client `(x, y)`: lParam carries screen
    /// coordinates, like `WM_MOUSEWHEEL`.
    pub fn hwheel(&mut self, delta: i16, client_x: i32, client_y: i32) {
        self.hwheel_to(self.hwnd(), delta, client_x, client_y);
    }

    /// `hwheel` at client `(x, y)` of `hwnd`.
    pub fn hwheel_to(&mut self, hwnd: HWND, delta: i16, client_x: i32, client_y: i32) {
        let mut pt = POINT {
            x: client_x,
            y: client_y,
        };
        unsafe {
            let _ = ClientToScreen(hwnd, &mut pt);
        }
        let wparam = (delta as u16 as usize) << 16;
        self.send_to(hwnd, WM_MOUSEHWHEEL, wparam, make_lparam(pt.x, pt.y));
    }
```

Add `HWheel { delta_raw: i32, x: i32, y: i32 },` to `RecordedOp` after `Wheel`, and to `impl WindowHandler for RecordingHandler`:

```rust
    fn on_hwheel(&mut self, delta_raw: i32, x: i32, y: i32) {
        self.ops.push(RecordedOp::HWheel { delta_raw, x, y });
    }
```

…which needs the trait method. In `platform/windows/mod.rs`, after `on_wheel`:

```rust
    /// #230: horizontal wheel (`WM_MOUSEHWHEEL`, a touchpad's sideways
    /// swipe or a tilt wheel) at client-area pixel `(x, y)`. `delta_raw` is
    /// the raw signed 16-bit delta, positive to the right. Default no-op.
    fn on_hwheel(&mut self, _delta_raw: i32, _x: i32, _y: i32) {}
```

Run: `cargo test -p noriba-gui --test wnd_proc_translation -- hwheel`
Expected: FAIL — `hwheel_converts_…` records nothing (`wnd_proc` still drops the message); `zero_hwheel_…` passes.

- [x] **Step 3: Implement the `wnd_proc` arm and the dispatch**

`dispatcher.rs`: add after `Wheel { .. },`

```rust
    /// #230: `WM_MOUSEHWHEEL`, client coordinates.
    HWheel {
        delta_raw: i32,
        x: i32,
        y: i32,
    },
```

and in the dispatch `match`, after the `DispatchOp::Wheel` arm:

```rust
            DispatchOp::HWheel { delta_raw, x, y } => {
                h.on_hwheel(delta_raw, x, y);
                None
            }
```

`wnd_proc.rs`: import `WM_MOUSEHWHEEL`; add after the `WM_MOUSEWHEEL` arm:

```rust
            WM_MOUSEHWHEEL => {
                // #230: a touchpad's sideways swipe. Same layout as
                // WM_MOUSEWHEEL (raw signed delta in the high word, screen
                // coordinates in lparam), positive to the right. Only a page
                // uses it, so the MK_ flags are not read.
                let delta_raw = ((wparam.0 >> 16) as u16) as i16 as i32;
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut pt);
                if delta_raw != 0 {
                    call_handler(DispatchOp::HWheel {
                        delta_raw,
                        x: pt.x,
                        y: pt.y,
                    });
                }
                LRESULT(0)
            }
```

`runner.rs`: after `on_wheel`:

```rust
    fn on_hwheel(&mut self, delta_raw: i32, x: i32, y: i32) {
        self.router
            .on_hwheel(&mut self.app, &mut self.host, delta_raw, x, y);
    }
```

- [x] **Step 4: Run tests and checks**

Run: `cargo test -p noriba-gui --test wnd_proc_translation`
Expected: all PASS, including the two new tests and WEV-004's.
Run: `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` — Expected: clean.
Run: `wc -l` on every touched file — Expected: each under ~1,000 lines.

- [x] **Step 5: Commit, push, post review verdict**

```bash
git add crates/noriba-gui/src/platform/windows/wnd_proc.rs crates/noriba-gui/src/platform/windows/dispatcher.rs crates/noriba-gui/src/platform/windows/mod.rs crates/noriba-gui/src/platform/windows/runner.rs crates/noriba-gui/src/platform/windows/test_synth.rs crates/noriba-gui/tests/wnd_proc_translation.rs
git commit -m "Handle WM_MOUSEHWHEEL and hand it to the router as a horizontal wheel (#230)"
git fetch origin && git push origin feat/230-horizontal-wheel
gh pr comment <PR> --body "<Task 4 review verdict>"
```

---

## Phase 3: Verification

### Task 5: Full verification and real-device check

**Files:** none (verification only).

- [x] **Step 1: Whole workspace**

Run: `cargo test --workspace`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`
Expected: all PASS / clean. Paste the summary lines into the PR comment.

- [x] **Step 2: Real-device check on a Windows laptop with a Precision Touchpad** (洋一郎さん; spec §6.3)

`cargo run -p noriba-gui`, then:
1. Open a PDF in the viewer, zoom it wider than the pane, two-finger swipe left/right → it scrolls sideways.
2. Same with an image.
3. Open a wide page in the in-app browser → a sideways swipe scrolls it.
4. Sideways swipe over the terminal → nothing happens; vertical scrolling is unchanged.

- [x] **Step 3: Post the verdict to the PR**

```bash
gh pr comment <PR> --body "<whole-branch verification and real-device results>"
```

QA manifest entries (spec §6.4: `windows-events.toml`, `viewer.toml`, `browser.toml`, plus a manual item) are added in the next lifecycle phase with `noriba-qa-manifest`.
