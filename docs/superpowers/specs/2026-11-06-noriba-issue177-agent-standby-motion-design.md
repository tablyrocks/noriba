# Issue #177: Agent Standby Status Dot & Always-Bouncing Motion Design

- **Status**: Draft (Reviewed with 洋一郎さん)
- **Author**: Antigravity & 洋一郎さん
- **Date**: 2026-11-06
- **Issue**: [#177](https://github.com/tablyrocks/noriba/issues/177)

---

## 1. Background & Motivation

Noriba v0.5.21 (Issue #112) introduced support for Mitchell Hashimoto's **OSC 7501 (Program Status Protocol)**, and Issue #158 unified all terminal status indicators into pure `StatusDot` discs and monochrome glyphs.

However, a noticeable UX gap exists in how an agent's idle/standby state is visualized:
1. **Agent Standby vs. Empty Shell Indistinguishable**:
   When an AI coding agent (such as Claude Code or Antigravity CLI `agy`) completes a command or turn and waits at its interactive prompt for the user's next instruction, it emits `OSC 7501; state=idle`. Currently, `AttentionTracker` resets `attention` to `None`, and `Session::status()` overrides the shell integration status to `SessionStatus::Idle`. Consequently, `TerminalBadges::status_dot()` returns `None`, completely erasing any status dot from the sidebar, preview cards, and rail. A terminal with Claude Code ready and standing by looks identical to an empty shell with nothing running.
2. **Motion Suppression on Active Terminal**:
   In Issue #140 and Issue #158, `row_appeals` was designed with the logic `is_waiting && !(is_active_terminal && window_focused)`. The dot bounced only when the user was *not* looking at the terminal. While the original intent was to avoid distraction, users looking at the terminal cannot perceive live heartbeat feedback during agent execution, nor does it provide a continuous sense of activity.
3. **Working vs. Standby Differentiation**:
   Currently, an agent actively working (`state=working`) is shown as a static blue dot (`StatusDot::Running`). To cleanly distinguish "Agent is actively thinking / running" from "Agent is standing by and waiting for user prompt", the motion of the dot should differentiate them: **Running hops, Standby stays still**.

---

## 2. Goals & Non-Goals

### Goals
- **Clear Standby Indication**: Provide immediate visual feedback when an agent is loaded and standing by (`OSC 7501; state=idle`) via a static blue status dot (`StatusDot::AgentIdle`) and an active header label `Ready`.
- **Lively Agent Execution Feedback**: Give `StatusDot::Running` (agent working) a bouncing animation (`bounces() = true`), making it easy to recognize that work is in progress.
- **Unified Bounce Invariant**: Remove the active-terminal suppression rule in `row_appeals`. All states that bounce (`Working`, `Waiting`, `Done`, `Error`) will bounce continuously regardless of active terminal or window focus.
- **Coherent Lifecycle Transitions**:
  - Agent working: Bouncing blue dot (`Running`), header `Running — Xs`
  - Needs attention (question/permission): Bouncing amber dot (`Waiting`), header `Question — Xs`
  - Turn completed: Bouncing green dot (`Done`), header `Turn complete — Xs`
  - Viewed / acknowledged: Transitions cleanly to static blue dot (`AgentIdle`), header `Ready`
  - Agent exits (`/exit`): Dot clears completely back to empty shell state (`None`).
- **Surface Consistency**: Integrate `AgentIdle` into sidebar rows, preview cards, main terminal header, project rail tiles, and status popup / tray.

### Non-Goals
- Modifying the timing or easing function of the bounce hop (the 2,400 ms cycle / 650 ms hop remains unchanged).
- Animating the main terminal header status dot (the header dot remains strictly static per invariant).
- Changing plain process execution behavior (OSC 133 plain processes remain static grey `StatusDot::Process`).

---

## 3. Architecture & Key Decisions

### Decisions Table

| # | Topic | Decision | Rationale |
|---|---|---|---|
| **D1** | **`StatusDot::AgentIdle`** | Introduce `StatusDot::AgentIdle` with color `palette.status_running` (Panel) and `palette.status_running_on_header` (Header). `bounces()` returns `false`. | Reuses the established blue tone for agents, maintaining visual calm when standby. |
| **D2** | **`StatusDot::Running` Bounces** | `StatusDot::Running.bounces()` returns `true`. | Distinguishes working from standby using motion rather than adding competing palette colors. |
| **D3** | **Unconditional Bounce Motion** | `appeal` is true whenever a terminal has any bouncing status (`Waiting`, `Done`, `Error`, or `Running`). Remove `!(is_active_terminal && window_focused)`. | Direct user request: lively feedback is desirable even on the active terminal. |
| **D4** | **Main Header Label** | When in `AgentIdle`, header shows `🔵 Ready` with `StatusTone::Running`. When in `Running`, keeps `🔵 Running — Xs`. When shell idle, returns `None`. | Clean, concise confirmation of agent readiness without cluttering normal shell usage. |
| **D5** | **Badge Priority Order** | `Attention` (Permission, Question, Auth, Done, Error) > `Failed` > `Running` (Agent) > `AgentIdle` (Agent) > `Process` (Plain command) > `None`. | Ensures critical attention and failures preempt idle standby, while standby preempts background shell processes. |
| **D6** | **Project Rail Indicator** | Priority: `Waiting(n)` > `Error` > `Done` > `Running` (bouncing blue) > `AgentIdle` (static blue) > `Process` (static grey) > `None`. | Project tiles accurately reflect whether an agent is standing by in that project. |
| **D7** | **Remote Terminal Wire Format** | Add `WireStatus::AgentIdle` appended to `WireStatus` in `noriba-messaging`. | Supports remote viewing peers seeing agent standby state across machines. |

---

## 4. Component Details

### 4.1 `noriba-gallery`

#### `widgets/status_badges.rs`
- Add `StatusDot::AgentIdle` to `pub enum StatusDot`.
- `StatusDot::AgentIdle.color()`:
  - `(DotSurface::Panel, StatusDot::AgentIdle) => palette.status_running`
  - `(DotSurface::TerminalHeader, StatusDot::AgentIdle) => palette.status_running_on_header`
- `StatusDot::bounces()`:
  ```rust
  pub fn bounces(self) -> bool {
      matches!(
          self,
          StatusDot::Waiting | StatusDot::Done | StatusDot::Error | StatusDot::Running
      )
  }
  ```

#### `widgets/terminal_badges.rs`
- Add `pub agent_idle: bool` to `TerminalBadges`.
- In `status_dot()`:
  ```rust
  pub fn status_dot(&self) -> Option<StatusDot> {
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
  }
  ```

#### `widgets/project_rail.rs`
- Add `RailStatusIndicator::AgentIdle` to `pub enum RailStatusIndicator`.
- In `RailStatusIndicator::dot(self)`: maps to `StatusDot::AgentIdle`.
- In `RailTile::status_indicator(&self)`: checks `self.agent_idle` between `running` and `process`.

---

### 4.2 `noriba-gui`

#### `session.rs`
- Add helper method `pub fn is_osc7501_idle(&self) -> bool`:
  Returns `true` when `self.osc7501_active && matches!(self.osc7501_state, Some(ProgramState::Idle))`.

#### `state/session_status.rs`
- In `main_terminal_status_label`:
  Accept `agent_idle: bool` parameter.
  When `agent_idle && waiting_since.is_none()`:
  Returns `Some(StatusLabel::with_dot(StatusDot::AgentIdle, "Ready", StatusTone::Running))`.

#### `app/badges.rs`
- Simplify `row_appeals`:
  ```rust
  pub(crate) fn row_appeals(has_bouncing_status: bool) -> bool {
      has_bouncing_status
  }
  ```
  Where `has_bouncing_status` is true if `wait_kind.is_some() || is_running_agent`.
- In `apply_session_badges`:
  - Set `terminal.agent_idle` and `card.agent_idle` from session / remote.
  - Set `tile.agent_idle` if any terminal in the project has agent idle.
  - Pass `agent_idle` to `main_terminal_status_label`.

---

### 4.3 `noriba-messaging`

#### `mirror/wire.rs`
- Append `AgentIdle` to `WireStatus`:
  ```rust
  pub enum WireStatus {
      Idle,
      Running,
      Finished,
      Dead,
      AgentWorking,
      AgentIdle,
  }
  ```
  Appending last preserves postcard binary deserialization compatibility for older variants.

---

## 5. Verification Strategy

### Automated Tests
1. **Unit Tests in `noriba-gallery`**:
   - `status_dot_priority_follows_the_rail`: verifies `AgentIdle` ranks below `Running` and above `Process`.
   - `status_dot_bounces`: verifies `StatusDot::Running.bounces() == true` and `StatusDot::AgentIdle.bounces() == false`.
   - `project_rail`: verifies tile shows `AgentIdle` indicator when terminal is in standby.
2. **Unit & Integration Tests in `noriba-gui`**:
   - `osc7501_idle_sets_agent_idle_badge`: verifies `terminal.agent_idle` is true when OSC 7501 is `state=idle`.
   - `header_label_shows_ready_on_agent_idle`: verifies active terminal header shows `Ready`.
   - `running_and_waiting_bounce_even_when_active`: verifies `appeal == true` for active, focused terminals when running or waiting.
3. **Cross-Platform Verification**:
   - `cargo check-win`
   - `cargo check-mac`
   - `cargo test --workspace`
   - `cargo xtask qa bless` / compare visual baselines.
