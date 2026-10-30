# Remote terminal view: latest screen + clear a wait once seen (#154, #155) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A viewer always gets the publisher's current screen. Activating a remote terminal acknowledges its wait on the publisher with the local rules.

**Architecture:**
- The publisher's mirror reader thread wakes the UI thread when a subscriber registers or newly wants a terminal. Phase A (`sync_mirror_publish`) then publishes anything newer than the cached replay.
- A due `Mirror` deadline on a hidden window runs Phase A through the wake path, as the #144 tray age already does.
- A new last `MirrorFrame::Seen { terminal, epoch }` goes from viewer to publisher, gated by `supports_seen` (≥ 0.5.31). The publisher applies it in Phase A through the existing `acknowledge_wait` only when the epoch still matches.
- The viewer clears its own ring at once for Done / Error only. It brings the ring back when a same-epoch list still carries a kind that looking does not clear.

**Tech Stack:** Rust 1.98.1, `windows =0.62.2` / `objc2`, postcard mirror frames, `cargo test`, `cargo xtask qa`.

**Spec:** `docs/superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`

## Global Constraints

- Release v0.5.31. `SEEN_MIN_VERSION: (u64, u64, u64) = (0, 5, 31)`. `MIRROR_VERSION` stays 1, `Hello` is unchanged, and `Seen` is the **last** `MirrorFrame` variant.
- Never send `Seen` to a peer failing `supports_seen`, and never send it from `noriba-cli` / IPC.
- Looking never clears Permission / Question / Auth (`AttentionTracker::acknowledge` decides on the publisher). The viewer clears locally only `Some(WaitKind::Done | WaitKind::Error)`.
- `publish_*` and every `App` change run only on the UI thread (Phase A). Reader / writer threads only check, queue and `wake`.
- File size guideline ~1,000 lines. `messaging/host.rs` (998) and `messaging/mirror_watch.rs` (990) are split first (Task 1).
- Both OSes: `cargo check-win`, `cargo check-mac`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`.
- Comments and commit messages are single-line English. Commits end with `(#154)` or `(#155)`.
- Tests never touch user data. Mirror tests use `TestMirrorClient`, `new_test_app` and the fake PTY.

## Review Focus

1. A `Seen` for a terminal that left messaging or closed after the viewer sent it → ignored, no panic, no reply (Task 4 test `seen_after_leave_is_ignored`).
2. A passcode holder floods `Seen` frames → rate-limited on the reader thread, and the queue for the UI thread is capped (Task 4 test `seen_floods_are_capped`).
3. The viewer cycles quickly through remote terminals → one `Seen` per newly-seen terminal **with a wait**, none for a terminal without one (Task 5 test `no_seen_without_a_wait`).
4. A connection drops with a `Seen` still queued → dropped, never replayed to the next connection (Task 5 outbox test `seen_is_not_carried_to_a_new_connection`).
5. Two viewers watch one publisher → one viewer's `Seen` clears the wait in the list both receive (Task 4 test `a_seen_from_one_viewer_clears_the_wait_for_every_viewer`).

---

### Task 1: Behaviour-neutral split of `host.rs` and `mirror_watch.rs`

**Files:**
- Create: `crates/noriba-gui/src/messaging/host_mirror.rs`. It holds the mirror-facing `impl MessagingHost` methods now at `host.rs:742-846`: `instance`, `viewers`, `take_remote_inputs`, `reply_remote_input`, the test seams, `mirror_wants`, the `publish_*` calls, `remote_inbox`, `set_wants`, `forget_peer`, `send_remote_input`, `peer_last_heard`.
- Modify: `crates/noriba-gui/src/messaging/host.rs`. Declare `#[path = "host_mirror.rs"] mod mirror;` as a child module so the private fields stay reachable, and remove the moved methods.
- Create: `crates/noriba-gui/src/messaging/mirror_watch_tests.rs`. Its content is the current `mod tests` body of `mirror_watch.rs:867-990`.
- Modify: `crates/noriba-gui/src/messaging/mirror_watch.rs`. Use `#[cfg(test)] #[path = "mirror_watch_tests.rs"] mod tests;`.

**Interfaces:** none change. Every public path and signature stays the same.

- [ ] **Step 1: Move the code** (cut / paste only, doc comments kept verbatim).
- [ ] **Step 2: Verify**. Run `cargo test -p noriba-gui --lib messaging` and `cargo test -p noriba-gui --lib mirror`. Expected: same pass count as before the move. Then run `wc -l` on the four files: each is under 1,000.
- [ ] **Step 3: Commit**: `refactor(messaging): split mirror host methods and watcher tests out of oversized files (#154)`

---

### Task 2: Wake the publisher UI thread on register and on a new want (#154 A)

**Files:**
- Modify: `crates/noriba-gui/src/messaging/mirror_publish.rs` (`read_loop`)
- Create: `crates/noriba-gui/src/messaging/mirror_publish_wake_tests.rs`, declared `#[cfg(test)] mod mirror_publish_wake_tests;` in `messaging/mod.rs`

**Interfaces:**
- Consumes: `MessagingHost::new_with_discovery(name, pass, wake, DiscoveryService::disabled())`, `host.join(tid, "dev", None, true, false, true)`, `TestMirrorClient::connect`
- Produces: nothing new. The behaviour: `MirrorPublishers.wake` is called once after `register`, and once after a `Wants` whose stored set gained at least one terminal (called after `*w = new`).

- [ ] **Step 1: Write the failing tests.** The fixture is a host with a counting `WakeFn` and one joined sharing terminal, as in spike commit 363872f3 `spike_wake_tests.rs`.
  - `a_new_subscriber_wakes_the_ui_thread`: once `viewers() > 0`, `wakes >= 1`.
  - `a_new_want_wakes_the_ui_thread`: after `Wants [tid]` reaches `mirror_wants()`, wakes grew by ≥ 1.
  - `a_want_that_adds_nothing_does_not_wake`: send `Wants [tid]` and wait, read the count, send `Wants [tid]` again and then `Wants []` (wait 200 ms after each). The count is unchanged.
- [ ] **Step 2: Run them.** `cargo test -p noriba-gui --lib mirror_publish_wake`. Expected: the first two FAIL (0 wakes), the third passes.
- [ ] **Step 3: Implement.** Add `(publishers.wake)()` after `register`, and after the `Wants` replay loop when `added` was non-empty. Use one-line comments, as in the spike.
- [ ] **Step 4: Run.** `cargo test -p noriba-gui --lib mirror`. Expected: all pass.
- [ ] **Step 5: Commit**: `fix(remote): wake the publisher's UI thread when a viewer registers or wants a terminal (#154)`

---

### Task 3: A due publish deadline on a hidden window runs Phase A (#154 B)

**Files:**
- Modify: `crates/noriba-gui/src/app/status_item.rs`. Rename `wake_hidden_for_status_item_age(now) -> bool` to `wake_hidden_for_phase_a_deadlines(now) -> bool` and extend it to `DeadlineKind::Mirror`.
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs:296-299` (`on_deadline` calls the renamed fn; update the `#144` comment)
- Test: `crates/noriba-gui/src/app/tests/mirror_publish.rs`

**Interfaces:**
- Produces: `pub(super) fn wake_hidden_for_phase_a_deadlines(&mut self, now: Instant) -> bool`. It returns `true` when it asked for a Phase-A wake.
- Behaviour:
  - When `Mirror` is due (`<= now`): disarm `Mirror` (Phase A re-arms it if the throttle still holds a screen back), call `request_frame_after_render()` once, and return `true`.
  - `StatusItemAge` keeps its current behaviour exactly. When both are due, one `request_frame_after_render()` serves both. A not-yet-due `StatusItemAge` is still asked for with `request_frame_at(at)`.
  - Other kinds are untouched.

- [ ] **Step 1: Write the failing test** (`#[cfg(target_os = "windows")]`, modeled on `status_item.rs` test `a_due_tray_age_wakes_a_minimized_window_and_is_rearmed_by_its_frame`):
  - `a_due_publish_deadline_wakes_a_minimized_window`:
    - Setup: `fixture()`, `minimized = true`, `frame_deadlines.arm(DeadlineKind::Mirror, now - 1s, now)`.
    - Call `InputRouter::new().on_deadline(&mut app)`.
    - Assert: full invalidations `+1`, and `frame_deadlines.deadline_of(DeadlineKind::Mirror) == None`.
  - `a_due_publish_deadline_on_a_visible_window_still_paints`:
    - Setup: not minimized, same arm.
    - Assert: full invalidations `+1`, and the deadline is still armed (Phase B clears it).
- [ ] **Step 2: Run.** `cargo test -p noriba-gui --lib due_publish_deadline`. Expected: the minimized test FAILS (the deadline is still armed).
- [ ] **Step 3: Implement** as described in Interfaces.
- [ ] **Step 4: Run.** `cargo test -p noriba-gui --lib status_item` and `cargo test -p noriba-gui --lib due_publish_deadline`. Expected: all pass, including the existing tray-age tests.
- [ ] **Step 5: Commit**: `fix(remote): run Phase A for a due publish deadline while the window is minimized (#154)`

---

### Task 4: `Seen` on the wire and on the publisher (#155)

**Files:**
- Modify: `crates/noriba-messaging/src/mirror/wire.rs`. Add `pub const SEEN_MIN_VERSION`, `pub fn supports_seen(app_version: &str) -> bool`, and the last variant `Seen { terminal: TerminalUuid, epoch: u64 }`. Extend the round-trip test list and add `supports_seen_compares_numbers_only`. Re-export from `mirror/mod.rs` as the other gates are.
- Modify: `crates/noriba-gui/src/messaging/remote_input.rs`. Add `pub struct IncomingSeen { pub subscriber: u64, pub host: String, pub terminal: TerminalUuid, pub epoch: u64 }`.
- Modify: `crates/noriba-gui/src/messaging/mirror_publish.rs`:
  - add the `MirrorPublishers` field `seens: Mutex<Vec<IncomingSeen>>`, plus `push_seen(&self, IncomingSeen) -> bool` (cap `MAX_PENDING_INPUTS`, then `wake`) and `take_seens(&self) -> Vec<IncomingSeen>`;
  - in `read_loop`, a `Some(MirrorFrame::Seen { terminal, epoch })` arm: it needs its own `InputRateLimit` (`seen_rate`) and the terminal in this subscriber's `wants`, else it ignores the frame silently; otherwise it calls `push_seen`.
- Modify: `crates/noriba-gui/src/messaging/host_mirror.rs`. Add `pub fn take_remote_seens(&self) -> Vec<IncomingSeen>`.
- Create: `crates/noriba-gui/src/app/remote_seen.rs` (declared in `app/mod.rs`). Add `pub(crate) fn sync_remote_seen(&mut self)`. For every host it drains the seens and applies each.
  - Apply only when all of these hold:
    - joined to this host with `share_screen`;
    - the spec is `Alive` and the session exists;
    - `self.mirror_wait_epochs.get(&tid) == Some(&epoch)`.
  - Then call `self.acknowledge_wait(tid)`.
  - Log at info: `host`, short terminal id, `applied: bool`.
- Modify: `crates/noriba-gui/src/app/render.rs:405`. Call `self.sync_remote_seen();` right after `self.sync_remote_input();`, so the following `sync_mirror_publish` publishes the cleared state in the same frame.
- Test: `crates/noriba-gui/src/app/tests/remote_seen.rs` (declared in `app/tests/mod.rs`). Reuse the `fixture()` / `connect_v2()` pattern of `app/tests/mirror_publish.rs`, and drive the waits through the fake PTY with OSC 7501 bytes, as that file's test at ~l.365 does.

**Interfaces:**
- Produces:
  - `MirrorFrame::Seen { terminal: TerminalUuid, epoch: u64 }`
  - `noriba_messaging::mirror::{SEEN_MIN_VERSION, supports_seen}`
  - `MessagingHost::take_remote_seens()`
  - `App::sync_remote_seen()`
  - `IncomingSeen`

- [ ] **Step 1: Write the failing tests.**
  - Wire:
    - `Seen` round-trips;
    - `supports_seen`: yes `["0.5.31", "0.6.0", "0.5.31-rc1", "1.0.0"]`, no `["0.5.30", "test", "", "0.5"]`.
  - Publisher, `remote_seen.rs`. Each test connects a v2 subscriber, wants the terminal, and reads the wait's epoch from the published `TerminalsV2`.
    - `seen_with_the_current_epoch_clears_a_done_wait_and_republishes`: OSC 7501 done → `Seen{epoch}` → `sync_remote_seen()` + `sync_mirror_publish(now)` → the next list has `waiting == None`.
    - `seen_never_clears_a_permission_wait`: OSC 7501 blocked kind=permission → `Seen` → the list still waits with the same epoch.
    - `seen_for_an_older_epoch_is_ignored`: done (epoch e1), then input clears it, then done again (e2). `Seen{e1}` → still waiting with e2.
    - `seen_for_an_unwanted_terminal_is_ignored`: no `Wants` → `Seen` → `take_remote_seens()` is empty.
    - `seen_after_leave_is_ignored`: `Seen` queued, then `MsgLeave`, then `sync_remote_seen()` → no panic, and the terminal's session attention is unchanged.
    - `seen_floods_are_capped`: send 200 `Seen` frames → `take_remote_seens().len() <= MAX_PENDING_INPUTS`.
    - `a_seen_from_one_viewer_clears_the_wait_for_every_viewer`: two subscribers (instances `[7;16]`, `[8;16]`), both want it, one sends `Seen` → both get a list with `waiting == None`.
- [ ] **Step 2: Run.** `cargo test -p noriba-messaging supports_seen` and `cargo test -p noriba-gui --lib remote_seen`. Expected: FAIL (they do not compile).
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Run.** `cargo test -p noriba-messaging` and `cargo test -p noriba-gui --lib mirror remote`. Expected: all pass.
- [ ] **Step 5: Commit**: `feat(remote): a Seen frame acknowledges a remote terminal's wait on the publisher (#155)`

---

### Task 5: The viewer sends `Seen` and clears or restores its ring (#155)

**Files:**
- Modify: `crates/noriba-gui/src/messaging/mirror_outbox.rs`:
  - `ConnState` gets `seen: VecDeque<(TerminalUuid, u64)>`, capped at `MAX_QUEUED_INPUTS`;
  - `Conn` gets `supports_seen: bool`;
  - `Outbox::open(peer, supports_input, supports_seen)`;
  - add `Outbox::send_seen(&self, peer: &PeerKey, terminal: TerminalUuid, epoch: u64) -> bool` and `Conn::pop_seen(&self) -> Option<(TerminalUuid, u64)>`;
  - `wait` also wakes for a queued seen;
  - `drain` drops seens silently (no seqs).
- Modify: `crates/noriba-gui/src/messaging/mirror_watch.rs`:
  - `run_client` passes `supports_seen(&app_version)` to `outbox.open`;
  - `write_loop` writes a `MirrorFrame::Seen` after the queued inputs and before `Wants` / heartbeat;
  - add `MirrorWatcher::send_seen(&self, peer, terminal, epoch) -> bool`.
- Modify: `crates/noriba-gui/src/messaging/host_mirror.rs`. Add `pub fn send_remote_seen(&self, peer: &PeerKey, terminal: TerminalUuid, epoch: u64) -> bool`.
- Modify: `crates/noriba-gui/src/app/attention.rs`. `acknowledge_newly_seen_wait` calls `self.acknowledge_remote_wait(tid)` when `self.state.remote.get(tid).is_some()`, else `acknowledge_wait(tid)` as now.
- Modify: `crates/noriba-gui/src/app/remote_seen.rs`:
  - `pub(in crate::app) fn acknowledge_remote_wait(&mut self, tid: TerminalId)`;
  - `pub(crate) fn looking_clears(kind: Option<WaitKind>) -> bool`, true only for `Some(Done | Error)`;
  - a test seam `test_record_remote_seen(&mut self)` / `test_remote_seen_sent(&self) -> Vec<(PeerKey, TerminalUuid, u64)>` (App field `remote_seen_recorder: Option<Vec<...>>`, initialised `None` in `lifecycle/mod.rs`).
- Modify: `crates/noriba-gui/src/app/remote.rs` (`apply_terminals`, same-epoch `Some(w)` arm). After the kind update, if `!looking_clears(kind)` and `self.state.attention` has no entry for `tid`, insert `Attention::Waiting { since: t.waiting_since.unwrap_or(now), source: AttentionSource::Notification, kind: kind.unwrap_or(WaitKind::Permission) }`.
- Test: `crates/noriba-gui/src/app/tests/remote_seen_viewer.rs`, plus outbox unit tests in `mirror_outbox.rs`.

**Interfaces:**
- Consumes: `supports_seen` (Task 4), `RemoteTerminal { wait_epoch, wait_kind, waiting_since, peer, remote_id, project }`, `RemotePeer.app_version`, `set_window_active_for_test`, `test_seed_remote_terminal`, `test_run_notification_syncs`.
- Produces: `Outbox::send_seen`, `MirrorWatcher::send_seen`, `MessagingHost::send_remote_seen`, `App::acknowledge_remote_wait`, `looking_clears`.
- `acknowledge_remote_wait` behaviour:
  - no `wait_epoch` → nothing;
  - else, if `supports_seen(peer.app_version)` and the peer is `LinkState::Live`, send (or record) `(peer, remote_id, epoch)`;
  - if `looking_clears(wait_kind)`, remove `state.attention[tid]` and invalidate.

- [ ] **Step 1: Write the failing tests.**
  - Outbox:
    - `an_old_peer_takes_no_seen`;
    - `seen_is_not_carried_to_a_new_connection`.
  - Viewer, `remote_seen_viewer.rs`. Seed a remote terminal, set the peer's `app_version`, deliver a `Terminals` event carrying a wait and kind through the inbox and `sync_remote_terminals`, make a local terminal active, then activate the remote with the window active and call `test_run_notification_syncs()`.
    - `activating_a_remote_done_clears_the_ring_and_sends_seen` (0.5.31): attention gone, and one `(peer, remote_id, epoch)` recorded.
    - `a_remote_permission_is_sent_but_kept`: recorded, attention kept.
    - `a_legacy_remote_wait_is_sent_but_kept_until_the_publisher_clears` (kind `None`): recorded, kept. Then a list with `waiting: None` removes it.
    - `an_old_peer_gets_no_seen_but_done_clears_locally` (0.5.30): nothing recorded, attention gone.
    - `no_seen_without_a_wait`: activating a remote terminal without a wait records nothing.
    - `a_wait_that_starts_on_the_remote_terminal_being_looked_at_stays`: the remote is already active and the window active; a new epoch Done arrives → attention present, and nothing recorded after another `test_run_notification_syncs()`.
    - `a_same_epoch_turn_to_permission_brings_the_ring_back`: after the Done clear, a list with the same epoch and kind Permission → attention back, `since` equal to the original.
    - `a_same_epoch_done_list_does_not_bring_the_ring_back`: the same epoch, kind Done → still none.
- [ ] **Step 2: Run.** `cargo test -p noriba-gui --lib remote_seen_viewer` and `cargo test -p noriba-gui --lib mirror_outbox`. Expected: FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Run.** `cargo test -p noriba-gui --lib` and `cargo test -p noriba-gui --test attention_pipeline`. Expected: all pass (the local acknowledge tests are unchanged).
- [ ] **Step 5: Commit**: `feat(remote): activating a remote terminal sends Seen and clears a Done ring at once (#155)`

---

### Task 6: Rules, QA manifest, history, version, gates

**Files:**
- Modify: `.agents/rules/invariants.md` §13 "Remote Terminal View". Add a bullet **"Seen (v0.5.31)"** covering: the last variant, the `supports_seen` gate, the publisher's checks (wanted, joined, sharing, alive, epoch match) through `acknowledge_wait`, the viewer clearing locally only for Done / Error and restoring the ring on a same-epoch non-clearing kind, and GUI-only. Extend "Remote Attention & Mirror Publishing" with "a register or a newly wanted terminal wakes the UI thread; a due `Mirror` deadline on a hidden window runs Phase A via `wake_hidden_for_phase_a_deadlines`".
- Modify: `docs/qa/messaging.toml`, auto items with `introduced = "v0.5.31"`:
  - `MSG-042` (wake): the Task 2 and Task 3 tests;
  - `MSG-043` (`Seen` on the publisher): the Task 4 tests plus the wire tests;
  - `MSG-044` (`Seen` on the viewer): the Task 5 tests;
  - `MSG-045`, a manual item (`reason = "os-event"`, `recheck = "when-touched"`), with two scenarios: Windows views Mac, a Done there is cleared on both machines by activating it on Windows; and with the publisher minimized, switching projects back and forth shows the current screen.
- Modify: `docs/history.md`. Add a `## v0.5.31 ...` section in the style of v0.5.30 (why / what / gates).
- Modify: the workspace version 0.5.30 → 0.5.31 (`Cargo.toml` workspace package, before any tag) and the version line of `CLAUDE.md`.
- [ ] **Step 1: Write the docs and manifest.** Run `cargo xtask qa lint`. Expected: OK.
- [ ] **Step 2: Run the full checks.** `cargo fmt --all --check`, `cargo check-win`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (aggregate with the awk one-liner; no failures).
- [ ] **Step 3: Commit**: `docs: record v0.5.31 remote fresh screens and Seen in rules, QA and history (#154, #155)`
- [ ] **Step 4: Gate 1 (Windows).** `cargo xtask qa run --record v0.5.31` on a clean tree, then commit the result. Gate 1 on macOS is requested from role `mac` over `noriba-cli msg`.
- [ ] **Step 5: Gate 2.** A whole-branch review by a fresh reviewer, then fix what it finds.
- [ ] **Step 6: File the follow-up Issues** for spike C and D, with the user's OK (outward-facing).
