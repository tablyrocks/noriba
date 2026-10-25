# Issue #112: OSC 7501 (Program Status Protocol) Support Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Mitchell Hashimoto's OSC 7501 (Program Status Protocol) to enable zero-config, real-time agent status detection (approval, question, auth, turn complete, error, running) with full-color visual cues in sidebar, preview cards, main terminal header, and project rail.

**Architecture:**
1. **Phase 1 (Visual Verification First)**: Extend `noriba-gallery` widget and token layer with new badges (`✋`, `❓`, `🔑`, `✅`, `❌`), left accent bars, soft colored backgrounds, preview card border rings, and showcase them in the visual gallery for immediate human review.
2. **Phase 2 (VT Layer)**: Extend `noriba-terminal` with automatic responses to OSC 7501 feature queries (`ESC ] 7501 ; ? BEL`) and parse key-value status payloads (state, kind, base64 title/msg, progress, id).
3. **Phase 3 (GUI & Attention Integration)**: Extend `noriba-gui` `AttentionTracker` and `SessionStatus` to make OSC 7501 the single source of truth, suppress post-agent command toasts, wire full-color states to the widget tree, and support selective acknowledgment (input vs view).

**Tech Stack:** Rust 2024 edition, `noriba-terminal`, `noriba-gallery`, `noriba-gui`, Base64 decoding, Direct2D/Metal rendering abstractions.

**Spec:** [`docs/superpowers/specs/2026-10-24-noriba-issue112-osc7501-program-status-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-10-24-noriba-issue112-osc7501-program-status-design.md)

## Global Constraints

- Comments must be written in English only.
- Git commit messages must be written in English only, exactly one line.
- Tests must use standard Rust unit test practices (`#[test]`) and maintain 100% pass rates across `cargo test`.
- All visual widgets in `noriba-gallery` must stay isolated from `noriba-gui` dependencies.

---

## Phase 1: Visual Presentation in noriba-gallery (見た目先行実装＆確認)

### Task 1: Add OSC 7501 Badges to `BadgeKind`

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs:11-60`
- Test: `crates/noriba-gallery/src/widgets/status_badges.rs:135-170`

**Interfaces:**
- Produces:
  ```rust
  pub enum BadgeKind {
      // ... existing
      AttentionQuestion, // ❓
      AttentionAuth,     // 🔑
      AttentionDone,     // ✅
      AttentionError,    // ❌
  }
  impl BadgeKind {
      pub fn glyph(self) -> &'static str;
  }
  ```

- [ ] **Step 1: Write failing unit test for new badge glyphs**

In `crates/noriba-gallery/src/widgets/status_badges.rs`:
```rust
#[test]
fn osc7501_badge_glyphs_match_spec() {
    assert_eq!(BadgeKind::AttentionQuestion.glyph(), "❓");
    assert_eq!(BadgeKind::AttentionAuth.glyph(), "🔑");
    assert_eq!(BadgeKind::AttentionDone.glyph(), "✅");
    assert_eq!(BadgeKind::AttentionError.glyph(), "❌");
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gallery --lib osc7501_badge_glyphs_match_spec`
Expected: FAIL with unknown variants in `BadgeKind`

- [ ] **Step 3: Implement new variants in `BadgeKind`**

In `crates/noriba-gallery/src/widgets/status_badges.rs`:
Add variants `AttentionQuestion`, `AttentionAuth`, `AttentionDone`, `AttentionError` to `BadgeKind`, and map them in `glyph()`:
```rust
BadgeKind::AttentionQuestion => "❓",
BadgeKind::AttentionAuth => "🔑",
BadgeKind::AttentionDone => "✅",
BadgeKind::AttentionError => "❌",
```

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-gallery --lib osc7501_badge_glyphs_match_spec`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/status_badges.rs
git commit -m "feat(gallery): add OSC 7501 badge kinds for question, auth, done, and error"
```

---

### Task 2: Extend `TerminalBadges` and Define `WaitKind`

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/terminal_list_item.rs:20-80`
- Test: `crates/noriba-gallery/src/widgets/terminal_list_item.rs:770-840`

**Interfaces:**
- Consumes: `BadgeKind`
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum WaitKind {
      Permission, // ✋
      Question,   // ❓
      Auth,       // 🔑
      Done,       // ✅
      Error,      // ❌
  }

  pub struct TerminalBadges {
      pub running: bool,
      pub attention: Option<WaitKind>,
      // ... existing fields
  }
  ```

- [ ] **Step 1: Write failing unit test for `TerminalBadges::stack` with `WaitKind`**

In `crates/noriba-gallery/src/widgets/terminal_list_item.rs`:
```rust
#[test]
fn wait_kind_emits_corresponding_badge_and_hides_running_and_bell() {
    let mut b = TerminalBadges::default();
    b.running = true;
    b.bell = true;
    b.attention = Some(WaitKind::Question);
    let s = b.stack();
    assert!(s.contains(&BadgeKind::AttentionQuestion));
    assert!(!s.contains(&BadgeKind::Running));
    assert!(!s.contains(&BadgeKind::Bell));

    b.attention = Some(WaitKind::Done);
    assert!(b.stack().contains(&BadgeKind::AttentionDone));
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gallery --lib wait_kind_emits_corresponding_badge_and_hides_running_and_bell`
Expected: FAIL

- [ ] **Step 3: Implement `WaitKind` and update `TerminalBadges`**

Update `TerminalBadges`:
- Change `pub attention: bool` to `pub attention: Option<WaitKind>` (or provide backwards-compatible helper `with_attention(Option<WaitKind>)`).
- In `stack()`:
  ```rust
  if let Some(kind) = self.attention {
      let badge = match kind {
          WaitKind::Permission => BadgeKind::Attention,
          WaitKind::Question => BadgeKind::AttentionQuestion,
          WaitKind::Auth => BadgeKind::AttentionAuth,
          WaitKind::Done => BadgeKind::AttentionDone,
          WaitKind::Error => BadgeKind::AttentionError,
      };
      out.push(badge);
  }
  if self.bell && self.attention.is_none() {
      out.push(BadgeKind::Bell);
  }
  if self.running && self.attention.is_none() {
      out.push(BadgeKind::Running);
  }
  ```
- Update existing tests in `terminal_list_item.rs` that constructed `attention: true` to `attention: Some(WaitKind::Permission)`.

- [ ] **Step 4: Run tests to verify passing**

Run: `cargo test -p noriba-gallery --lib terminal_list_item`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/terminal_list_item.rs
git commit -m "feat(gallery): integrate WaitKind into TerminalBadges stack"
```

---

### Task 3: `TerminalListItem` Full-Color Styling (Amber, Green, Red)

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/terminal_list_item.rs:250-370`
- Test: `crates/noriba-gallery/src/widgets/terminal_list_item.rs:740-800`

**Interfaces:**
- Consumes: `WaitKind`, `Palette`
- Produces: `attention_bar_rect(&self) -> Option<(Rect, Rgb)>`, row background fill based on `WaitKind`

- [ ] **Step 1: Write failing test for left accent bar and soft fill colors per `WaitKind`**

In `crates/noriba-gallery/src/widgets/terminal_list_item.rs`:
```rust
#[test]
fn item_shows_colored_accent_bar_and_fill_for_wait_kinds() {
    let mut item = item();
    item.badges.attention = Some(WaitKind::Done);
    assert!(item.attention_bar_rect().is_some());
    let (bar, bar_color) = item.colored_attention_bar(&Palette::cool_dark()).unwrap();
    assert_eq!(bar_color, Palette::cool_dark().status_success);

    item.badges.attention = Some(WaitKind::Error);
    let (_, bar_color_err) = item.colored_attention_bar(&Palette::cool_dark()).unwrap();
    assert_eq!(bar_color_err, Palette::cool_dark().status_failed);
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gallery --lib item_shows_colored_accent_bar_and_fill_for_wait_kinds`
Expected: FAIL

- [ ] **Step 3: Implement colored accent bar and background fill in `TerminalListItem::draw`**

In `crates/noriba-gallery/src/widgets/terminal_list_item.rs`:
- Update `colored_attention_bar(&self, palette: &Palette) -> Option<(Rect, Rgb)>`:
  - Permission / Question / Auth -> `palette.attention`
  - Done -> `palette.status_success`
  - Error -> `palette.status_failed`
- In `draw()`:
  - If `self.badges.attention.is_some()` and `self.state != InteractionState::Active`:
    - Pick `(fill_color, fill_alpha)`:
      - Permission / Question / Auth: `(palette.attention_soft, 1.0)`
      - Done: `(palette.status_success, 0.15)`
      - Error: `(palette.status_failed, 0.15)`
    - Draw `RoundedRect` with this fill, followed by the accent bar with its solid bar color.

- [ ] **Step 4: Run tests to verify passing**

Run: `cargo test -p noriba-gallery --lib terminal_list_item`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/terminal_list_item.rs
git commit -m "feat(gallery): add full-color background fills and accent bars to TerminalListItem"
```

---

### Task 4: `PreviewCard` Full-Color Border Rings (Amber, Green, Red)

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/preview_card.rs:275-300, 420-460`
- Test: `crates/noriba-gallery/src/widgets/preview_card.rs:710-750`

**Interfaces:**
- Consumes: `WaitKind`, `Palette`
- Produces: `resolve_border(state: InteractionState, attention: Option<WaitKind>, palette: &Palette) -> StrokeSpec`

- [ ] **Step 1: Write failing test for border ring colors**

In `crates/noriba-gallery/src/widgets/preview_card.rs`:
```rust
#[test]
fn preview_card_borders_reflect_wait_kind() {
    let p = Palette::cool_dark();
    let b_perm = resolve_border(InteractionState::Idle, Some(WaitKind::Permission), &p);
    assert_eq!(b_perm.color, p.attention);
    assert_eq!(b_perm.width_px, 2.0);

    let b_done = resolve_border(InteractionState::Idle, Some(WaitKind::Done), &p);
    assert_eq!(b_done.color, p.status_success);
    assert_eq!(b_done.width_px, 2.0);

    let b_err = resolve_border(InteractionState::Idle, Some(WaitKind::Error), &p);
    assert_eq!(b_err.color, p.status_failed);
    assert_eq!(b_err.width_px, 2.0);
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gallery --lib preview_card_borders_reflect_wait_kind`
Expected: FAIL

- [ ] **Step 3: Update `resolve_border` and `PreviewCard::draw`**

In `crates/noriba-gallery/src/widgets/preview_card.rs`:
- Update `resolve_border(state, attention: Option<WaitKind>, palette)`:
  - If `state != InteractionState::Active` and `let Some(kind) = attention`:
    - `WaitKind::Permission | WaitKind::Question | WaitKind::Auth` -> `StrokeSpec { color: palette.attention, alpha: 1.0, width_px: 2.0 }`
    - `WaitKind::Done` -> `StrokeSpec { color: palette.status_success, alpha: 1.0, width_px: 2.0 }`
    - `WaitKind::Error` -> `StrokeSpec { color: palette.status_failed, alpha: 1.0, width_px: 2.0 }`
- Update existing tests that passed `waiting: bool`.

- [ ] **Step 4: Run tests to verify passing**

Run: `cargo test -p noriba-gallery --lib preview_card`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/preview_card.rs
git commit -m "feat(gallery): colorize PreviewCard border rings based on WaitKind"
```

---

### Task 5: `MainTerminalContainer` Status Labels & `ProjectRail` Priorities

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs:360-385`
- Test: `crates/noriba-gallery/src/widgets/project_rail.rs:400-450`

**Interfaces:**
- Consumes: `Palette`, `RailTile`
- Produces: Project rail priority dot rendering (Waiting > Error > Done > Running)

- [ ] **Step 1: Write failing test for ProjectRail tile with error and done status**

In `crates/noriba-gallery/src/widgets/project_rail.rs`:
Add fields to `RailTile`: `pub errors: usize`, `pub done: usize`.
```rust
#[test]
fn rail_tile_presents_highest_priority_status_indicator() {
    let mut tile = RailTile::default();
    tile.done = 1;
    tile.running = true;
    // Done dot displays green
    // If errors > 0, errors display red
    // If waiting > 0, amber count badge wins
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gallery --lib rail_tile_presents_highest_priority_status_indicator`
Expected: FAIL

- [ ] **Step 3: Implement priority rendering in `project_rail.rs`**

Draw dots with priority:
1. `tile.waiting > 0`: amber count badge (`palette.attention`)
2. `tile.errors > 0`: red dot (`palette.status_failed`)
3. `tile.done > 0`: green dot (`palette.status_success`)
4. `tile.running`: teal running dot (`palette.status_running`)

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-gallery --lib project_rail`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/project_rail.rs
git commit -m "feat(gallery): support error and done status indicators on ProjectRail"
```

---

### Task 6: Gallery Showcase Page & Visual Verification Gate (洋一郎さん確認)

**Files:**
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs`

- [ ] **Step 1: Add showcase items for all OSC 7501 states to `widget_sections.rs`**

Add a dedicated visual row/section in `widget_sections.rs` displaying:
1. `TerminalListItem`:
   - ✋ `claude (permission)` -> Amber soft fill + amber bar
   - ❓ `claude (question)` -> Amber soft fill + amber bar
   - 🔑 `agy (auth)` -> Amber soft fill + amber bar
   - ✅ `agy (done)` -> Green soft fill + green bar
   - ❌ `claude (error)` -> Red soft fill + red bar
   - ⏳ `codex (working)` -> Default fill + ⏳ badge
2. `PreviewCard`:
   - ✋ Permission (Amber ring)
   - ❓ Question (Amber ring)
   - ✅ Done (Green ring)
   - ❌ Error (Red ring)
3. `MainTerminalContainer`:
   - Header labels with `✋ Action Required — 12s`, `❓ Question — 1m`, `✅ Turn complete — 5s`, `❌ Error — 2s`.

- [ ] **Step 2: Verify `noriba-gallery` compiles and runs**

Run: `cargo check -p noriba-gallery`
Expected: PASS

- [ ] **Step 3: Commit visual showcase**

```bash
git add crates/noriba-gallery/src/viewer/widget_sections.rs
git commit -m "feat(gallery): add OSC 7501 status showcase to widget sections"
```

- [ ] **Step 4: Checkpoint:洋一郎さんによる gallery ビジュアル確認**

Run: `cargo run -p noriba-gallery`
Have 洋一郎さん inspect the actual UI rendering of all 6 states in the sidebar rows, preview cards, and headers. Wait for approval before proceeding to Phase 2.

---

## Phase 2: VT Parsing Layer in noriba-terminal

### Task 7: OSC 7501 Feature Query Automatic Response

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`, `crates/noriba-terminal/src/parser.rs` (or OSC handling module)
- Test: `crates/noriba-terminal/tests/vt_osc.rs`

**Interfaces:**
- Input: `ESC ] 7501 ; ? BEL` (`\x1b]7501;?\x07`) or `ESC ] 7501 ; ? ESC \`
- Output: `Terminal::push_out(b"\x1b]7501;?\x07")`

- [ ] **Step 1: Write failing test in `tests/vt_osc.rs`**

```rust
#[test]
fn osc_7501_query_triggers_response() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;?\x07");
    let mut out = Vec::new();
    term.drain_out(&mut out);
    assert_eq!(out, b"\x1b]7501;?\x07");
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-terminal --test vt_osc osc_7501_query_triggers_response`
Expected: FAIL (empty out buffer)

- [ ] **Step 3: Implement query handler in OSC parser**

When OSC code is 7501 and payload is `?`, call `self.push_out(b"\x1b]7501;?\x07")`.

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-terminal --test vt_osc osc_7501_query_triggers_response`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-terminal/
git commit -m "feat(terminal): auto-reply to OSC 7501 capability queries"
```

---

### Task 8: OSC 7501 Payload Parsing and Event Delivery

**Files:**
- Create: `crates/noriba-terminal/src/osc/program_status.rs`
- Modify: `crates/noriba-terminal/src/lib.rs`, `crates/noriba-terminal/src/terminal.rs`
- Test: `crates/noriba-terminal/tests/vt_osc_7501.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum ProgramState {
      Idle,
      Working,
      Blocked,
      Done,
      Error,
      Clear,
  }

  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum ProgramBlockedKind {
      Permission,
      Question,
      Auth,
  }

  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct ProgramStatusEvent {
      pub state: ProgramState,
      pub kind: Option<ProgramBlockedKind>,
      pub title: Option<String>,
      pub message: Option<String>,
      pub progress: Option<u8>,
      pub id: Option<String>,
  }
  ```

- [ ] **Step 1: Write failing tests for key-value parsing & Base64 decoding**

In `crates/noriba-terminal/tests/vt_osc_7501.rs`:
Test:
1. `state=working:progress=45`
2. `state=blocked:kind=permission:msg=<base64>` (decode verify)
3. Corrupted base64 & overlength sanitization (max 2048 bytes, strip control codes)
4. Event retrieval via `term.drain_program_status_events(&mut vec)`

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-terminal --test vt_osc_7501`
Expected: FAIL

- [ ] **Step 3: Implement OSC 7501 parser and event buffer**

Parse key=value pairs separated by `:` or `;`.
Decode standard base64 for `title` and `msg`.
Push `ProgramStatusEvent` into internal queue on `Terminal`.

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-terminal --test vt_osc_7501`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-terminal/
git commit -m "feat(terminal): parse OSC 7501 program status events"
```

---

## Phase 3: GUI Session State & Attention Integration in noriba-gui

### Task 9: Extend `AttentionTracker` with `WaitKind` and OSC 7501 Priority

**Files:**
- Modify: `crates/noriba-gui/src/attention/tracker.rs`
- Test: `crates/noriba-gui/src/attention/tracker.rs`

**Interfaces:**
- Consumes: `ProgramStatusEvent`
- Produces:
  ```rust
  pub enum Attention {
      None,
      Waiting {
          since: Instant,
          source: AttentionSource,
          kind: WaitKind,
      },
  }
  ```

- [ ] **Step 1: Write failing tests for `AttentionTracker` with `ProgramStatusEvent`**

Verify that:
1. Receiving `ProgramStatusEvent` with `state=blocked:kind=permission` sets `Attention::Waiting` with `WaitKind::Permission`.
2. While OSC 7501 is active, title updates (`OSC 0/2`) and BEL do not override or clear the attention kind.
3. Receiving `state=done` sets `WaitKind::Done`.

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gui --lib attention::tracker`
Expected: FAIL

- [ ] **Step 3: Implement `AttentionTracker` extension**

Update `AttentionTracker` state machine to incorporate `WaitKind` and lock onto OSC 7501 as single source of truth.

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-gui --lib attention::tracker`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/attention/tracker.rs
git commit -m "feat(gui): integrate WaitKind and OSC 7501 priority in AttentionTracker"
```

---

### Task 10: Session State Override & Command Completion Toast Suppression

**Files:**
- Modify: `crates/noriba-gui/src/session/mod.rs`, `crates/noriba-gui/src/state/session_status.rs`
- Test: `crates/noriba-gui/src/state/session_status.rs`

**Interfaces:**
- Consumes: `ProgramStatusEvent`, `SessionStatus`
- Behavior:
  - If `osc7501_active`:
    - `Session::status()` reports `Running` only when `state == Working`, otherwise `Idle`.
    - `OSC 133 ; D` command finish event does NOT trigger `completion_toasts` nor `unread_failures`.

- [ ] **Step 1: Write failing test for session status override & toast suppression**

```rust
#[test]
fn session_with_active_osc7501_suppresses_exit_toast_and_derives_status() {
    // Assert SessionStatus::Running only when Working
    // Assert OSC 133;D does not push to completion_toasts
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gui --lib session_with_active_osc7501`
Expected: FAIL

- [ ] **Step 3: Implement session status override and toast bypass**

Update `Session` to hold `osc7501_active: bool` and current `osc7501_state`.
Filter out `completion_toasts` generation when `osc7501_active` is true.

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-gui --lib session_with_active_osc7501`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/session/ crates/noriba-gui/src/state/session_status.rs
git commit -m "feat(gui): override session status and suppress completion toast for OSC 7501"
```

---

### Task 11: Wire Events to Widget Tree and `apply_session_badges`

**Files:**
- Modify: `crates/noriba-gui/src/app/badges.rs`, `crates/noriba-gui/src/app/render.rs`
- Test: `crates/noriba-gui/src/app/badges.rs`

- [ ] **Step 1: Write failing test in `app/badges.rs`**

Test that `apply_session_badges` populates `TerminalBadges.attention = Some(WaitKind::...)` and passes the correct `StatusLabel` tone and message to `MainTerminalContainer`.

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gui --lib app::badges`
Expected: FAIL

- [ ] **Step 3: Implement wiring in `apply_session_badges`**

Map `Attention::Waiting { kind, .. }` directly into `TerminalBadges.attention = Some(kind)`.
Generate `StatusLabel` with:
- Permission / Question / Auth -> `StatusTone::Waiting`
- Done -> `StatusTone::Success`
- Error -> `StatusTone::Failed`
- Working -> `StatusTone::Running`

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-gui --lib app::badges`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/app/badges.rs crates/noriba-gui/src/app/render.rs
git commit -m "feat(gui): wire OSC 7501 attention state and badges into widget tree"
```

---

### Task 12: Selective Acknowledgment and Navigation (`Ctrl+Shift+J`)

**Files:**
- Modify: `crates/noriba-gui/src/app/input.rs`, `crates/noriba-gui/src/app/navigation.rs`
- Test: `crates/noriba-gui/tests/attention_navigation.rs`

**Interfaces:**
- Consumes: User click / activate event, User keypress event
- Behavior:
  - `WaitKind::Done` and `WaitKind::Error`: Cleared on terminal activation (switching to the terminal).
  - `WaitKind::Permission`, `Question`, `Auth`: Kept until user sends keyboard input.
  - `Ctrl+Shift+J`: Jumps between all waiting terminals (`Permission`, `Question`, `Auth`, `Done`, `Error`).

- [ ] **Step 1: Write failing tests for acknowledge rules and jump targets**

Test activation clears `Done` and `Error`.
Test activation does NOT clear `Permission`/`Question`/`Auth` until key input.
Test `Ctrl+Shift+J` visits all 5 wait kinds.

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gui --test attention_navigation`
Expected: FAIL

- [ ] **Step 3: Implement acknowledgment distinction and navigation matching**

In `App::select_terminal` / `App::on_user_input`:
Apply selective clearing based on `WaitKind`.

- [ ] **Step 4: Run test to verify passing**

Run: `cargo test -p noriba-gui --test attention_navigation`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/app/input.rs crates/noriba-gui/src/app/navigation.rs
git commit -m "feat(gui): implement selective acknowledgment and jump navigation for OSC 7501"
```

---

### Task 13: End-to-End Verification & Workspace Check

**Files:**
- All crates

- [ ] **Step 1: Run full workspace test suite**

Run: `cargo test --workspace`
Expected: All tests PASS

- [ ] **Step 2: Run full workspace check and clippy**

Run: `cargo clippy --workspace --all-targets`
Expected: 0 warnings, 0 errors

- [ ] **Step 3: Commit completion and handoff**

```bash
git commit --allow-empty -m "chore: complete implementation of issue 112 OSC 7501 support"
```
