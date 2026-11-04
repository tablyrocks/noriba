# Persist Messaging Joins Across Restarts (Issue #65) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Persist `msg join` state per terminal in `workspace.toml` so restored terminals automatically rejoin their messaging role and options when noriba boots.

**Architecture:**
1. Extend `PersistedTerminalSpec` in `crates/noriba-config/src/workspace.rs` with `pub messaging: Option<PersistedMessagingJoin>`.
2. Add `messaging: Option<PersistedMessagingJoin>` to `TerminalSpec` in `crates/noriba-gui/src/state/project.rs`, and bridge it in `crates/noriba-gui/src/state/persist.rs`.
3. In `crates/noriba-gui/src/app/messaging.rs`:
   - On `IpcRequest::MsgJoin`, store `PersistedMessagingJoin` on `TerminalSpec` and mark workspace dirty.
   - On `IpcRequest::MsgLeave`, clear `TerminalSpec.messaging` and mark workspace dirty.
   - In `install_messaging_host`, when a new host is installed for a project, iterate over its terminals and call `host.join(...)` for terminals with persisted join info.
4. Update tests in `workspace.rs`, `persist.rs`, `messaging_hosts.rs`, and QA manifest `MSG-013`.

**Tech Stack:** Rust 1.98.1, `serde`, `noriba-config`, `noriba-gui`.

**Spec:** `docs/superpowers/specs/2026-11-04-noriba-issue65-persist-messaging-joins-design.md`

## Global Constraints

- Comments, commit messages, PR and Issue text are single-line English (Directive 3). Commit subjects end with `(#65)`. Branch: `feature/issue65-persist-messaging-joins` (already created; Issue #65 is In Progress).
- Every source file stays under ~1,000 lines (Directive 4). `crates/noriba-config/src/workspace.rs` is ~350 lines, `persist.rs` is ~875 lines, `messaging.rs` is ~485 lines. All fit comfortably under the guideline.
- Both `cargo check-win` and `cargo check-mac` pass (Directive 5); `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Never set the Issue to Done by hand; the PR body starts with `Closes #65.`.

---

### Task 1: Extend `noriba-config` Workspace Schema

**Files:**
- Modify: `crates/noriba-config/src/workspace.rs`

- [x] **Step 1: Write failing unit test for `PersistedMessagingJoin` round-trip in `workspace.rs`**
  Add `messaging_join_round_trips_and_is_optional()` test to `crates/noriba-config/src/workspace.rs` verifying that:
  - `PersistedMessagingJoin` serializes and deserializes accurately with all fields (`role`, `desc`, `auto_enter`, `raw`, `share_screen`).
  - An older TOML without `messaging` deserializes with `messaging = None`.

- [x] **Step 2: Run test to confirm failure (Red)**
  Run: `cargo test -p noriba-config --lib workspace::tests::messaging_join`
  Confirm compilation/test failure.

- [x] **Step 3: Define `PersistedMessagingJoin` and update `PersistedTerminalSpec` (Green)**
  Add `PersistedMessagingJoin` struct and `messaging: Option<PersistedMessagingJoin>` field with `#[serde(default, skip_serializing_if = "Option::is_none")]` in `crates/noriba-config/src/workspace.rs`.
  Add `fn default_true() -> bool { true }`.

- [x] **Step 4: Run tests to confirm pass (Green)**
  Run: `cargo test -p noriba-config`
  Confirm all tests pass.

---

### Task 2: Update `TerminalSpec` and `AppState` Persistence Adapter

**Files:**
- Modify: `crates/noriba-gui/src/state/project.rs`
- Modify: `crates/noriba-gui/src/state/persist.rs`

- [x] **Step 1: Write failing unit test in `persist.rs`**
  Add unit test in `crates/noriba-gui/src/state/persist.rs` asserting that `TerminalSpec` with `messaging: Some(...)` survives a `snapshot` and `from_workspace` round-trip.

- [x] **Step 2: Run test to confirm failure (Red)**
  Run: `cargo test -p noriba-gui --lib state::persist::tests::messaging_join`
  Confirm failure.

- [x] **Step 3: Add `messaging` to `TerminalSpec` and map in `persist.rs` (Green)**
  - In `crates/noriba-gui/src/state/project.rs`: add `pub messaging: Option<PersistedMessagingJoin>` to `TerminalSpec` and initialize as `None` in `plant_with_id`.
  - In `crates/noriba-gui/src/state/persist.rs`: map `messaging` in `persisted_terminal` and `terminal_from_persisted`.

- [x] **Step 4: Run tests to confirm pass (Green)**
  Run: `cargo test -p noriba-gui --lib state::persist`
  Confirm all tests pass.

---

### Task 3: Implement Join Persistence and Restore in `App` Messaging

**Files:**
- Modify: `crates/noriba-gui/src/app/messaging.rs`
- Modify: `crates/noriba-gui/src/app/tests/messaging_hosts.rs`

- [x] **Step 1: Write failing integration tests in `messaging_hosts.rs`**
  - `a_joined_terminal_is_persisted_in_workspace_and_leave_clears_it`
  - `a_restored_workspace_rejoins_terminals_when_messaging_host_installs`

- [x] **Step 2: Run test to confirm failure (Red)**
  Run: `cargo test -p noriba-gui --lib app::tests::messaging_hosts`
  Confirm failure.

- [x] **Step 3: Implement join saving, leaving, and host installation re-join (Green)**
  In `crates/noriba-gui/src/app/messaging.rs`:
  - In `IpcRequest::MsgJoin`: set `t.messaging = Some(PersistedMessagingJoin { role, desc, auto_enter, raw, share_screen })` and call `self.mark_dirty()`.
  - In `IpcRequest::MsgLeave`: set `t.messaging = None` and call `self.mark_dirty()`.
  - In `install_messaging_host`: for a newly installed host, re-join any terminal in that project where `t.messaging.is_some()`.

- [x] **Step 4: Run tests to confirm pass (Green)**
  Run: `cargo test -p noriba-gui --lib app::tests::messaging_hosts`
  Confirm all tests pass.

---

### Task 4: QA Manifest, Quality Gates & Verification

**Files:**
- Modify: `docs/qa/messaging.toml`

- [x] **Step 1: Update QA Manifest `MSG-003` & `MSG-010`**
  Update `docs/qa/messaging.toml` items with the new tests.
  Run: `cargo xtask qa lint`
  Confirm validation passes.

- [x] **Step 2: Cross-target compilation checks**
  Run: `cargo check-win`
  Run: `cargo check-mac`

- [x] **Step 3: Clippy and Formatting**
  Run: `cargo clippy --workspace --all-targets -- -D warnings`
  Run: `cargo fmt --all --check`

- [x] **Step 4: Workspace test run**
  Run: `cargo test -p noriba-config`
  Run: `cargo test -p noriba-gui --lib app::tests::messaging_hosts`
