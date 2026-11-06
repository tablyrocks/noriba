# Issue #177: Agent Standby Status Dot & Always-Bouncing Motion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Introduce `StatusDot::AgentIdle` (static blue dot) and active header label `Ready` when an AI agent is in standby (`OSC 7501; state=idle`), make `StatusDot::Running` bounce to distinguish active execution from standby, and remove the active-terminal suppression so that bouncing states bounce continuously.

**Architecture:** Extend `StatusDot` in `noriba-gallery` with `AgentIdle` and enable `bounces()` for `Running`. Update `TerminalBadges` and `ProjectRail` priority to incorporate `AgentIdle`. Remove `!(is_active_terminal && window_focused)` in `row_appeals` in `noriba-gui/src/app/badges.rs` so that appealing states bounce everywhere. Append `WireStatus::AgentIdle` to `noriba-messaging`.

**Tech Stack:** Rust 1.98.1, `noriba-gallery` widgets & tokens, `noriba-gui` session & widget tree pipeline, `noriba-messaging` postcard wire protocol.

**Spec:** [`docs/superpowers/specs/2026-11-06-noriba-issue177-agent-standby-motion-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-06-noriba-issue177-agent-standby-motion-design.md)

## Global Constraints
- Single line commit messages in English ending with `(#177)` per Directive 3.
- All code comments and docstrings in English per Directive 3.
- Preserve file size guideline (~1,000 lines) per Directive 4.
- Cross-platform verification clean on both Windows (`cargo check-win`) and macOS (`cargo check-mac`) per Directive 5.
- No colour emojis in status draw paths; status dot single source of truth is `status_badges::draw_status_dot`.

---

### Task 1: Add `StatusDot::AgentIdle` & Update `StatusDot::Running` Bounce in `noriba-gallery`

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs`
- Modify: `crates/noriba-gallery/src/widgets/terminal_badges.rs`
- Test: `crates/noriba-gallery/src/widgets/terminal_badges.rs` (in `mod tests`)

**Interfaces:**
- Consumes: `Palette::status_running`, `Palette::status_running_on_header`
- Produces: `StatusDot::AgentIdle`, `StatusDot::Running.bounces() == true`, `TerminalBadges.agent_idle: bool`

- [ ] **Step 1: Write the failing tests** in `crates/noriba-gallery/src/widgets/terminal_badges.rs`:
```rust
#[test]
fn agent_idle_dot_ranks_between_running_and_process() {
    let mut b = TerminalBadges::default();
    b.agent_idle = true;
    assert_eq!(b.status_dot(), Some(StatusDot::AgentIdle));

    b.process = true;
    assert_eq!(b.status_dot(), Some(StatusDot::AgentIdle));

    b.running = true;
    assert_eq!(b.status_dot(), Some(StatusDot::Running));
}

#[test]
fn running_bounces_and_agent_idle_stays_still() {
    assert!(StatusDot::Running.bounces());
    assert!(!StatusDot::AgentIdle.bounces());
}
```

- [ ] **Step 2: Run tests to verify failure**:
```powershell
cargo test -p noriba-gallery terminal_badges
```
Expected: Compilation failure due to missing `StatusDot::AgentIdle` and `TerminalBadges.agent_idle`.

- [ ] **Step 3: Implement `StatusDot::AgentIdle` and `agent_idle` field**:
In `crates/noriba-gallery/src/widgets/status_badges.rs`:
1. Add `AgentIdle` to `pub enum StatusDot`.
2. In `StatusDot::color`:
   - `(DotSurface::Panel, StatusDot::AgentIdle) => palette.status_running`
   - `(DotSurface::TerminalHeader, StatusDot::AgentIdle) => palette.status_running_on_header`
3. In `StatusDot::bounces`:
   - Add `StatusDot::Running` to matches pattern:
   ```rust
   matches!(
       self,
       StatusDot::Waiting | StatusDot::Done | StatusDot::Error | StatusDot::Running
   )
   ```
In `crates/noriba-gallery/src/widgets/terminal_badges.rs`:
1. Add `pub agent_idle: bool` to `TerminalBadges`.
2. In `TerminalBadges::status_dot`:
   ```rust
   if let Some(kind) = self.attention {
       return Some(StatusDot::for_wait(kind));
   }
   if self.failed {
       Some(StatusDot::Failed)
   } else if self.running {
       Some(StatusDot::Running)
   } else if self.agent_idle {
       Some(StatusDot::AgentIdle)
   } else if self.process {
       Some(StatusDot::Process)
   } else {
       None
   }
   ```
Fix any exhaustive matches on `StatusDot` across `noriba-gallery` (e.g. `status_marks_section.rs`, `status_popup_section.rs`).

- [ ] **Step 4: Run tests and cross-target check**:
```powershell
cargo test -p noriba-gallery
cargo check-win
cargo check-mac
```
Expected: All tests pass.

- [ ] **Step 5: Commit**:
```powershell
git add crates/noriba-gallery
git commit -m "feat(gallery): add StatusDot::AgentIdle and make running dot bounce (#177)"
```

---

### Task 2: Update `ProjectRail` and `WireStatus` with `AgentIdle`

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs`
- Modify: `crates/noriba-messaging/src/mirror/wire.rs`
- Test: `crates/noriba-gallery/src/widgets/project_rail.rs` (in `mod tests`)
- Test: `crates/noriba-messaging/src/mirror/wire.rs` (in `mod tests`)

**Interfaces:**
- Consumes: `StatusDot::AgentIdle`
- Produces: `RailStatusIndicator::AgentIdle`, `RailTile.agent_idle: bool`, `WireStatus::AgentIdle`

- [ ] **Step 1: Write the failing tests**:
In `crates/noriba-gallery/src/widgets/project_rail.rs`:
```rust
#[test]
fn agent_idle_dot_ranks_between_running_and_process_on_tile() {
    let mut t = RailTile {
        agent_idle: true,
        process: true,
        ..Default::default()
    };
    assert_eq!(t.status_indicator(), Some(RailStatusIndicator::AgentIdle));
    assert_eq!(t.status_indicator().unwrap().dot(), StatusDot::AgentIdle);
    t.running = true;
    assert_eq!(t.status_indicator(), Some(RailStatusIndicator::Running));
}
```
In `crates/noriba-messaging/src/mirror/wire.rs`:
```rust
#[test]
fn agent_idle_round_trips() {
    let mut s = state(1);
    s.status = WireStatus::AgentIdle;
    let frame = MirrorFrame::Terminals { all: vec![s] };
    assert_eq!(MirrorFrame::decode(&frame.encode()).unwrap(), frame);
}
```

- [ ] **Step 2: Run tests to verify failure**:
```powershell
cargo test -p noriba-gallery project_rail
cargo test -p noriba-messaging wire
```
Expected: Compilation failure due to missing `RailStatusIndicator::AgentIdle` and `WireStatus::AgentIdle`.

- [ ] **Step 3: Implement `RailStatusIndicator::AgentIdle` and `WireStatus::AgentIdle`**:
In `crates/noriba-gallery/src/widgets/project_rail.rs`:
1. Add `AgentIdle` to `pub enum RailStatusIndicator`.
2. Map `RailStatusIndicator::AgentIdle => StatusDot::AgentIdle` in `RailStatusIndicator::dot()`.
3. Add `pub agent_idle: bool` to `RailTile`.
4. In `RailTile::status_indicator(&self)`:
   ```rust
   } else if self.running {
       Some(RailStatusIndicator::Running)
   } else if self.agent_idle {
       Some(RailStatusIndicator::AgentIdle)
   } else if self.process {
   ```
In `crates/noriba-messaging/src/mirror/wire.rs`:
1. Append `AgentIdle` as the last variant of `WireStatus`.
2. Update any match patterns handling `WireStatus`.

- [ ] **Step 4: Run tests and cross-target check**:
```powershell
cargo test -p noriba-gallery -p noriba-messaging
cargo check-win
cargo check-mac
```
Expected: PASS.

- [ ] **Step 5: Commit**:
```powershell
git add crates/noriba-gallery crates/noriba-messaging
git commit -m "feat(rail,messaging): add AgentIdle rail indicator and wire status (#177)"
```

---

### Task 3: Support `AgentIdle` in `Session` and `main_terminal_status_label`

**Files:**
- Modify: `crates/noriba-gui/src/session.rs`
- Modify: `crates/noriba-gui/src/state/session_status.rs`
- Test: `crates/noriba-gui/src/state/session_status.rs` (in `mod tests`)

**Interfaces:**
- Consumes: `Session::is_osc7501_idle(&self) -> bool`
- Produces: `main_terminal_status_label` returning `Ready` when `agent_idle` is true.

- [ ] **Step 1: Write the failing tests** in `crates/noriba-gui/src/state/session_status.rs`:
```rust
#[test]
fn header_label_shows_ready_when_agent_idle() {
    let now = Instant::now();
    let label = main_terminal_status_label(
        &SessionStatus::Idle,
        None,
        None,
        None,
        true, // agent_idle
        now,
    );
    let l = label.expect("label present");
    assert_eq!(l.tone, StatusTone::Running);
    assert_eq!(l.parts, vec![
        LabelPart::Dot(StatusDot::AgentIdle),
        LabelPart::Text("Ready".to_string()),
    ]);
}
```

- [ ] **Step 2: Run tests to verify failure**:
```powershell
cargo test -p noriba-gui session_status
```
Expected: Fail to compile due to missing `agent_idle` parameter or method.

- [ ] **Step 3: Implement `is_osc7501_idle` and `agent_idle` label handling**:
In `crates/noriba-gui/src/session.rs`:
```rust
pub fn is_osc7501_idle(&self) -> bool {
    self.osc7501_active && matches!(self.osc7501_state, Some(ProgramState::Idle))
}
```
In `crates/noriba-gui/src/state/session_status.rs`:
Add `agent_idle: bool` parameter to `main_terminal_status_label`:
```rust
pub fn main_terminal_status_label(
    status: &SessionStatus,
    by: Option<RunBy>,
    waiting_since: Option<Instant>,
    wait_kind: Option<WaitKind>,
    agent_idle: bool,
    now: Instant,
) -> Option<StatusLabel> {
    if let Some(since) = waiting_since {
        ...
    }
    if agent_idle {
        return Some(StatusLabel::with_dot(
            StatusDot::AgentIdle,
            "Ready".to_string(),
            StatusTone::Running,
        ));
    }
    match status {
        SessionStatus::Unknown | SessionStatus::Idle => None,
        ...
    }
}
```
Update all call sites of `main_terminal_status_label` in `noriba-gui` tests and implementation.

- [ ] **Step 4: Run tests and cross-target check**:
```powershell
cargo test -p noriba-gui session_status
cargo check-win
cargo check-mac
```
Expected: PASS.

- [ ] **Step 5: Commit**:
```powershell
git add crates/noriba-gui/src/session.rs crates/noriba-gui/src/state/session_status.rs
git commit -m "feat(gui): show Ready status label when agent is in standby (#177)"
```

---

### Task 4: Connect `AgentIdle` Badges & Simplify `row_appeals` to Always Bounce

**Files:**
- Modify: `crates/noriba-gui/src/app/badges.rs`
- Modify: `crates/noriba-gui/src/widget_tree/node.rs`
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs`
- Modify: `crates/noriba-gui/src/widget_tree/draw/preview.rs`
- Test: `crates/noriba-gui/src/app/badges.rs` (in `mod tests`)
- Test: `crates/noriba-gui/src/app/tests/sidebar_motion.rs`

**Interfaces:**
- Consumes: `Session::is_osc7501_idle()`, `TerminalBadges.agent_idle`, `StatusDot::Running.bounces()`
- Produces: `terminal.agent_idle`, `card.agent_idle`, `tile.agent_idle`, always-bouncing `appeal`

- [ ] **Step 1: Write the failing tests** in `crates/noriba-gui/src/app/badges.rs`:
```rust
#[test]
fn row_appeals_always_for_waiting_and_running() {
    // Both active and non-active terminals appeal when waiting or running
    assert!(row_appeals(true, true, true));
    assert!(row_appeals(true, false, false));
    assert!(!row_appeals(false, true, true));
    assert!(!row_appeals(false, false, false));
}
```
And in `crates/noriba-gui/src/app/tests/sidebar_motion.rs`:
Verify that an agent working in the active focused terminal arms motion deadlines and sets `appeal = true`.

- [ ] **Step 2: Run tests to verify failure**:
```powershell
cargo test -p noriba-gui row_appeals
```
Expected: Failure on `assert!(row_appeals(true, true, true))`.

- [ ] **Step 3: Implement badge wiring and always-bounce appeal**:
In `crates/noriba-gui/src/app/badges.rs`:
1. Change `row_appeals`:
   ```rust
   pub(crate) fn row_appeals(has_bouncing_status: bool) -> bool {
       has_bouncing_status
   }
   ```
2. In `apply_session_badges`:
   For each terminal row and preview card:
   - Determine `is_agent_idle = sessions.get(&tid).map_or(false, Session::is_osc7501_idle);` (or remote `WireStatus::AgentIdle`).
   - Set `terminal.agent_idle = is_agent_idle;`
   - Set `terminal.appeal = row_appeals(wait_kind.is_some() || terminal.is_running);`
   - For tiles: `tile.agent_idle = ...; tile.appeal |= row_appeals(wait_kind.is_some() || is_running);`
3. Wire `agent_idle` into `terminal_row_badges` in `sidebar.rs` and `draw/preview.rs`.

- [ ] **Step 4: Run tests and verify workspace**:
```powershell
cargo test --workspace
cargo check-win
cargo check-mac
```
Expected: All tests compile and pass.

- [ ] **Step 5: Commit**:
```powershell
git add crates/noriba-gui
git commit -m "feat(gui): wire AgentIdle badges and make running and waiting appeal always (#177)"
```

---

### Task 5: Tray / StatusPopup Integration & Visual Blessing

**Files:**
- Modify: `crates/noriba-gui/src/status_item/summary.rs`
- Modify: `crates/noriba-gallery/src/viewer/status_marks_section.rs` (gallery showcase)
- Test: `cargo test --workspace`
- Blessing: `cargo xtask qa bless`

- [ ] **Step 1: Update `StatusPopup` and showcase**:
In `crates/noriba-gallery/src/viewer/status_marks_section.rs`:
Add `StatusDot::AgentIdle` to `DOTS` list in showcase.
In `crates/noriba-gui/src/status_item/summary.rs`:
Ensure `AgentIdle` terminals are grouped and listed cleanly under agent standby.

- [ ] **Step 2: Run workspace tests and cross-platform verification**:
```powershell
cargo check-win
cargo check-mac
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

- [ ] **Step 3: Run QA and visual blessing**:
```powershell
cargo xtask qa bless
```
Review generated/updated pixel baseline PNGs to confirm:
- `StatusDot::AgentIdle` appears cleanly in gallery.
- `StatusDot::Running` animated baselines reflect the updated bounce hop.

- [ ] **Step 4: Commit**:
```powershell
git add -A
git commit -m "feat(popup,gallery): showcase AgentIdle and bless updated visual baselines (#177)"
```
