# View-only Sidebar List of a Remote Terminal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** While a remote terminal is selected, the sidebar shows the list that terminal has on its own PC (`noriba-cli list set`), view-only, and follows every replacement and removal there.

**Architecture:** A new last `MirrorFrame::List` variant carries a title and row labels only, behind a version gate (`supports_list`, 1.2.0). The publisher keeps one record per sharing terminal and a per-subscriber set of terminal ids that need a resend (`dirty`); the subscriber's writer thread sends from the record, never from a queued copy. The watcher checks every received list itself and hands the newest per terminal to the UI thread, which stores it in the existing `ListHub` under the local id of the remote terminal, display-only and marked `remote`; the pane is built without a close button.

**Tech Stack:** Rust 1.98.1; crates `noriba-messaging` (wire), `noriba-gallery` (list pane, showcase), `noriba-gui` (publisher, watcher, state, widget tree); postcard wire encoding; `noriba_viewer::list` for the text checks.

**Spec:** [`docs/superpowers/specs/2027-01-01-noriba-issue474-remote-sidebar-list-design.md`](../specs/2027-01-01-noriba-issue474-remote-sidebar-list-design.md)

**Security Review:** Required (Areas: P2P mirror protocol, what is shared with a passcode holder, input from an untrusted peer). Audit criteria (spec section 4):
1. No list is sent for a `--no-screen` terminal, a terminal that has not joined, or a terminal the subscriber does not want.
2. The frame type has no field for a row's target (`open`) or inserted text (`insert`).
3. The viewing side checks every received list itself: more than 200 rows, a label over 200 characters, a title over 60, or a control / hidden format character anywhere drops the whole list.
4. The viewing side shows a list only for a terminal the peer listed and that shares its screen.
5. A remote list never causes a PTY write, a file or page open, or anything sent to the other PC.
6. No list content reaches a log (only the frame kind).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon. No per-OS branch is expected in this work.
- Single-line English commit messages and English comments. End every commit message with `(#474)`.
- Source file size limit: ~1,000 lines (#77). `messaging/mirror_publish.rs` is 763 lines and `widget_tree/build.rs` 770: put the publisher's list record and the receiver's check in the new `messaging/mirror_lists.rs`; put new tests in new files, not in `app/tests/remote_input_panel.rs` (1,217 lines) or `app/tests/remote_sync.rs` (over 900).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings, and `cargo fmt --all --check`.
- Branch: `feature/issue-474-remote-sidebar-list` (holds the spec and this plan; not pushed before Task 1). Fetch and integrate before every push; never force-push.
- Stage files by explicit path and read `git status --short` before each commit.
- Tests are hermetic: no real profile, no network outside the test's own loopback, no `sleep` as a proof (poll with a deadline, as `TestMirrorClient::wait_for` and `wait_until` do).
- Do not run binaries straight from `target/`; use `cargo run` / `cargo test`. Never touch a running `noriba.exe`.
- Never weaken an invariant or silence a warning (`#[allow(dead_code)]`); keep existing comments and docstrings unless the text is now wrong, then correct it.
- The version `1.2.0` is the number of the release this lands in. It appears in `LIST_MIN_VERSION`, the crate versions, the guides and the QA items (`introduced = "v1.2.0"`); if the release number changes, all change together.
- Words: "host PC" = the PC the terminal runs on (the publisher); "viewing PC" = the PC that selected the remote terminal (the watcher).
- Pixel baselines live outside the repository and are blessed per OS at Gate 1 (`cargo xtask qa bless`); this plan changes the gallery's Widgets page, so Gate 1 needs a bless on both OSes. Do not run `qa bless --help` (it blesses).

---

## Phase 1: Wire and Gallery

### Task 1: Version 1.2.0, the `List` frame and its version gate

**Files:**
- Modify: `crates/noriba-gui/Cargo.toml`, `crates/noriba-messaging/Cargo.toml`, `crates/noriba-viewer/Cargo.toml`, `Cargo.lock` (version 1.1.0 -> 1.2.0, exactly the files of commit `7d3f6128`)
- Modify: `crates/noriba-messaging/src/mirror/wire.rs` (struct, variant, constant, `supports_list`, `kind_name`, tests)
- Modify: `crates/noriba-gui/src/messaging/mirror_watch_client.rs` (the exhaustive `match frame` in `read_loop` needs an arm: for this task `MirrorFrame::List { .. } => {}` with a comment that Task 6 fills it)

**Interfaces:**
- Produces:
  ```rust
  /// A terminal's sidebar list as a viewer sees it: the title and each row's shown text. Never a row's target or inserted text.
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  pub struct WireList { pub title: Option<String>, pub labels: Vec<String> }

  /// First app version that understands `List` (#474).
  pub const LIST_MIN_VERSION: (u64, u64, u64) = (1, 2, 0);
  pub fn supports_list(app_version: &str) -> bool;

  // The last variant of MirrorFrame (postcard tag 10). `None`: the terminal has no list.
  List { terminal: TerminalUuid, list: Option<WireList> },
  ```

- [x] **Step 1: Bump the version** in the three `Cargo.toml` files and refresh `Cargo.lock` with `cargo check -p noriba-messaging` (no other lock change may appear: check with `git diff --stat Cargo.lock`). Commit alone: `chore(release): bump version to 1.2.0 (#474)`.
- [x] **Step 2: Write failing tests** in `wire.rs`:
  - `list_round_trips_and_is_the_last_variant`: `List` with a title and two labels, with `title: None`, and with `list: None` round-trip; `encode()[0] == 10`.
  - `a_list_with_no_list_pins_its_bytes`: `List { terminal: [5; 16], list: None }.encode()` is `[10]`, sixteen `5`s, `[0]`.
  - `supports_list_accepts_1_2_0_and_up`: yes for `"1.2.0"`, `"1.2.1"`, `"1.3.0"`, `"2.0.0"`, `"1.2.0-rc1"`; no for `"1.1.0"`, `"1.1.9"`, `"0.14.0"`, `"test"`, `""`, `"1.2"`.
  - Extend `existing_variants_keep_their_v0_5_16_bytes` with nothing; it must still pass unchanged (it is the proof that older variants did not move).
- [x] **Step 3: Run** `cargo test -p noriba-messaging mirror::wire` and see the three new tests fail to compile.
- [x] **Step 4: Implement** the struct, the variant (last), the constant, `supports_list` (through `version_at_least`), the `kind_name` arm `"List"`, and the placeholder arm in `mirror_watch_client.rs`. `wire.rs` is re-exported by `mirror/mod.rs` (`pub use wire::*`), so nothing else is needed.
- [x] **Step 5: Verify**: `cargo test -p noriba-messaging`, `cargo test -p noriba-gui --lib messaging::mirror`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 6: Commit and create the Draft PR**
  Commit: `feat(messaging): add the List mirror frame and its 1.2.0 version gate (#474)`
  Push: `git push -u origin feature/issue-474-remote-sidebar-list`
  Draft PR: `gh pr create --draft --title "Show a remote terminal's sidebar list, view-only (#474)" --body "Closes #474 ..."` (English; link the spec and this plan; say it is a draft under SDD).

### Task 2: A list pane without a close button (gallery)

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/sidebar_list_pane.rs` (field, builder, `close_rect`, heading width in `draw`)
- Test: `crates/noriba-gallery/src/widgets/sidebar_list_pane_tests.rs`
- Modify: `crates/noriba-gallery/src/viewer/sidebar_v0516_section.rs` (a fourth list sample; grow the section's width / height constants as the three existing samples need)

**Interfaces:**
- Produces:
  ```rust
  pub struct SidebarListPane { /* ... */ pub closable: bool }   // `unplaced` sets true
  /// `false`: no close button (a remote terminal's list, #474); the heading text takes its width.
  pub fn with_closable(mut self, on: bool) -> Self;
  ```
  `close_rect()` returns a rect of width 0 at the heading's right edge when `!closable`.

- [x] **Step 1: Write failing tests**:
  - `a_pane_that_is_not_closable_has_no_close_button`: `close_rect().width == 0.0`; `hit_test` at the point where the close button's centre would be (take it from the same pane built closable) is not `Some(SidebarListHit::Close)`.
  - `a_closable_pane_is_unchanged`: the default pane's `close_rect()` equals the one computed before this change (width `BUTTON_PX` at the usual width).
  - `display_only_and_not_closable_has_no_button_hit_at_all`: with `with_display_only(true).with_closable(false)`, sweeping the pane's rect on a 4 px grid never returns `Insert(_)` or `Close`.
- [x] **Step 2: Run** `cargo test -p noriba-gallery sidebar_list_pane` and see them fail.
- [x] **Step 3: Implement.** In `draw`, the heading text's width is `h.width - close_rect().width` (today it subtracts `BUTTON_PX` always); the `IconButton` is already skipped for width 0. `hit_test` needs no change once `close_rect` is empty (`contains` of a zero-width rect is false; assert that in the test rather than assume it).
- [x] **Step 4: Gallery sample.** Add "Remote list (no close button)": `SidebarListPane::unplaced("SDD PROGRESS · 4", rows).with_display_only(true).with_closable(false)`, next to the display-only sample, with a one-line caption. Run `cargo run -p noriba-gallery` is NOT part of this step for the worker (no window in SDD); the look is Task 10 and Gate 1's bless.
- [x] **Step 5: Verify**: `cargo test -p noriba-gallery`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 6: Commit, push, post the review verdict to the PR**
  Commit: `feat(gallery): let a sidebar list pane have no close button (#474)`

---

## Phase 2: Host PC (publisher)

### Task 3: The publisher's list record and the resend marks

**Files:**
- Create: `crates/noriba-gui/src/messaging/mirror_lists.rs` (declared in `messaging/mod.rs` next to `mirror_publish`)
- Modify: `crates/noriba-gui/src/messaging/mirror_publish.rs` (`Shared` fields, `PublishCmd::Lists`, `MirrorPublishers.lists`, `set_sharing`, `publish_gone`, `farewell_all`, `publish_list`, `list_rev`)
- Modify: `crates/noriba-gui/src/messaging/host_mirror.rs` (wrappers `publish_list`, `mirror_list_rev`)
- Test: create `crates/noriba-gui/src/messaging/mirror_publish_lists_tests.rs` (`#[cfg(test)] #[path] mod lists_tests;` at the end of `mirror_publish.rs`)

**Interfaces:**
- Produces (in `mirror_lists.rs`):
  ```rust
  /// The publisher's only copy of each sharing terminal's list: what is sent is always read from here.
  #[derive(Default)]
  pub(crate) struct ListRecords { by_terminal: HashMap<TerminalUuid, (u64, WireList)> }
  impl ListRecords {
      pub(crate) fn rev(&self, id: &TerminalUuid) -> Option<u64>;
      pub(crate) fn get(&self, id: &TerminalUuid) -> Option<WireList>;
      /// `None` removes the record. Returns whether anything changed.
      pub(crate) fn put(&mut self, id: TerminalUuid, list: Option<(u64, WireList)>) -> bool;
      pub(crate) fn clear(&mut self);
  }
  ```
- Produces (in `mirror_publish.rs`):
  ```rust
  // Shared (per subscriber)
  /// Whether the peer's `Hello` says it reads `List` (`supports_list`); set before the commit.
  lists_ok: AtomicBool,
  /// Terminals whose list this subscriber must be sent again. The content is never queued: the writer reads the record.
  dirty: Mutex<HashSet<TerminalUuid>>,
  /// A `PublishCmd::Lists` is in the queue (at most one at a time).
  lists_queued: AtomicBool,
  impl Shared {
      /// Marks `id` for a resend and wakes the writer; nothing for a peer that does not read `List`.
      fn mark_list(&self, id: TerminalUuid);
  }
  PublishCmd::Lists,   // "look at `dirty`": carries nothing

  impl MirrorPublishers {
      /// The revision of the list last handed over for `id` (`None`: none, or the terminal does not share).
      pub(crate) fn list_rev(&self, id: &TerminalUuid) -> Option<u64>;
      /// Replaces the record of `id` (`None`: no list) and marks it for every subscriber. Dropped for a terminal that does not share its screen.
      pub(crate) fn publish_list(&self, id: TerminalUuid, list: Option<(u64, WireList)>);
  }
  ```
- Rules this task fixes:
  - `mark_list` inserts into `dirty` only when `lists_ok`; then, if `lists_queued` was false (compare-exchange), `try_send(PublishCmd::Lists)`; on a failed send it clears `lists_queued` again. It never calls `queue_control` and never closes the subscriber: a full queue only delays (the writer also looks at `dirty` every turn, Task 4).
  - `set_sharing(id, false)` removes the record and calls `mark_list(id)` on every subscriber; `set_sharing(id, true)` changes no record.
  - `publish_gone(id)` removes the record and removes `id` from every subscriber's `dirty`.
  - `farewell_all` clears the records.
  - Lock order: never hold `inner` (the table) while locking a subscriber's `dirty` or sending; clone the targets first as `targets()` does. `lists` and `sharing` are never held together with `inner`.

- [x] **Step 1: Write failing tests** (`mirror_publish_lists_tests.rs`; build `MirrorPublishers::new(Arc::new(|| {}))` directly, no socket):
  - `a_list_of_a_terminal_that_does_not_share_is_dropped`: `publish_list` without `set_sharing(id, true)` leaves `list_rev(&id) == None`.
  - `publish_list_keeps_the_newest_and_none_removes_it`: rev 3 then rev 5 gives `Some(5)`; `publish_list(id, None)` gives `None`.
  - `a_terminal_that_stops_sharing_loses_its_record`: after `set_sharing(id, false)`, `list_rev` is `None`; sharing again does not bring it back.
  - `publish_gone_removes_the_record`.
  - `farewell_all_clears_the_records`.
  - Unit tests of `ListRecords` itself in `mirror_lists.rs` (`put` reports a change only when the rev or the presence changed).
- [x] **Step 2: Run** `cargo test -p noriba-gui --lib messaging::mirror_publish::lists_tests` and see them fail.
- [x] **Step 3: Implement** as above. `PublishCmd::Lists` needs an arm in `write_loop`'s `match cmd` (for this task: clear `lists_queued` and yield no frame) so the crate compiles; Task 4 gives it its behaviour. `Shared` is built in `serve_subscriber` and in test helpers: grep `Shared {` across `crates/noriba-gui/src/messaging` and add the three fields everywhere.
- [x] **Step 4: Verify**: the new tests, `cargo test -p noriba-gui --lib messaging::mirror_publish`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): keep one list record per sharing terminal in the mirror publisher (#474)`

### Task 4: The subscriber's threads send lists from the record

**Files:**
- Modify: `crates/noriba-gui/src/messaging/mirror_publish_serve.rs` (`HelloInfo`, `read_loop`'s `Wants`, `write_loop`)
- Modify: `crates/noriba-gui/src/messaging/mirror_lists.rs` (the pure decision function below, so it is tested without a socket)
- Test: `crates/noriba-gui/src/messaging/mirror_publish_lists_tests.rs` (end to end with `TestMirrorClient`; model the host setup on `mirror_publish_slots_tests.rs` / `mirror_publish_serve_tests.rs`)

**Interfaces:**
- Consumes: Task 1 (`MirrorFrame::List`, `supports_list`), Task 3 (`Shared::{lists_ok, dirty, lists_queued, mark_list}`, `ListRecords`, `PublishCmd::Lists`).
- Produces (in `mirror_lists.rs`):
  ```rust
  /// What the writer does with one dirty terminal.
  pub(crate) enum ListTurn { /// Not wanted: forget the mark (a later `Wants` marks it again).
      Forget, /// Not sharing yet, or not in the list this subscriber was last sent: keep the mark, send nothing now.
      Later, Send }
  pub(crate) fn list_turn(wanted: bool, sharing: bool, listed: bool) -> ListTurn;
  ```
- Behaviour:
  - `HelloInfo` gains `lists: bool` (`supports_list(&app_version)`); the writer stores it in `shared.lists_ok` where it stores `wait_kinds`, before the first list is framed.
  - The writer keeps `listed: HashSet<TerminalUuid>`: the ids of the last `Terminals` / `TerminalsV2` it wrote, minus every `Gone` it wrote. Seed it from the FIRST list, which is written before the command loop (`publishers.list_copy()` near line 466), and replace it on every `PublishCmd::Terminals` (the list `commit` queues again is one of those). Without the seed a terminal that was already listed at connect would stay in `dirty` for ever.
  - `publish_list` and `set_sharing(false)` mark only committed subscribers (`targets()`); a connection still pending is covered because its first `Wants` marks every id it adds. Prove it with the reconnect test below.
  - After the first list and the commit, and then once per loop turn (after a batch is written, and also on the `recv_timeout` timeout before the heartbeat check), the writer runs `flush_lists`: take a snapshot of `dirty`; for each id decide with `list_turn(wants.contains, publishers.is_sharing, listed.contains)`; for `Send`, remove the id from `dirty` FIRST, then read the record, then write `MirrorFrame::List { terminal, list }` (`None` when there is no record). Removing before reading is what makes a racing `publish_list` safe: it either changed the record before the read or marks the id again.
  - `PublishCmd::Lists` in a batch clears `lists_queued` and writes nothing by itself (the flush after the batch does the work).
  - `read_loop`, on `Wants`: every id in `added` gets `shared.mark_list(id)` (after the screen replay, before the wake). A terminal that was wanted, dropped and wanted again is therefore sent again, which also corrects a stale list on the viewing PC.
  - On host shutdown (`shutdown` raised) the writer does not flush lists: it only drains the farewell.
  - A peer whose `Hello` fails `supports_list` is never sent a `List` (its `dirty` stays empty because `mark_list` refuses).

- [x] **Step 1: Write failing tests.** Unit: the eight input combinations of `list_turn`. End to end (the client announces `"1.2.0"` through `connect_with_version`; plain `connect` announces `"test"`, which fails `supports_list`; each test waits with `wait_for`, never sleeps):
  - `a_terminal_listed_at_connect_gets_its_list` (the terminal and its list exist before the client connects).

  - `a_wanted_terminal_gets_its_list_and_a_later_replacement`.
  - `a_terminal_without_a_list_gets_none_when_it_is_first_wanted`.
  - `a_subscriber_that_does_not_want_the_terminal_gets_no_list` (then sends `Wants` and gets the current one).
  - `a_subscriber_older_than_1_2_0_gets_no_list_frame` (`connect_with_version(.., "1.1.0")`; after a screen arrives, no `List` was seen; the connection is still open).
  - `a_terminal_that_does_not_share_gets_no_list` (`set_sharing` never called / called with `false`).
  - `a_reconnected_subscriber_gets_the_current_list`.
  - `many_updates_while_the_reader_is_paused_keep_the_connection_and_end_with_the_last_list` (`pause_reading(true)`, 500 `publish_list` calls, resume: `!is_closed()` and the last `List` received has the last labels). Assert through a test seam that `lists_queued` never let more than one `Lists` sit in the queue (for example count `try_send(PublishCmd::Lists)` successes minus takes in a `#[cfg(test)]` counter on `Shared`).
  - `leaving_and_joining_again_sends_the_list_after_the_terminal_list` (`publish_gone`, then `set_sharing(true)` + `publish_list` + `publish_terminals`: the `List` frame comes after the `Terminals*` frame that names the id).
  - `sharing_again_after_no_screen_sends_the_list_again`, and `a_list_removed_while_not_sharing_arrives_as_none_once_sharing_is_back`.
- [x] **Step 2: Run** and see them fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify**: the new tests ten times in a row (`for i in 1..10`) to catch a race, `cargo test -p noriba-gui --lib messaging::`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): send a sharing terminal's list to the subscribers that want it (#474)`

### Task 5: The UI thread hands lists to the publisher

**Files:**
- Modify: `crates/noriba-gui/src/app/mirror_publish.rs` (`sync_mirror_publish`)
- Test: create `crates/noriba-gui/src/app/tests/mirror_publish_lists.rs` (register it where `mirror_publish.rs` is registered in `app/tests/mod.rs`; reuse that file's fixture helpers, making them `pub(super)` if needed)

**Interfaces:**
- Consumes: `MessagingHost::{publish_list, mirror_list_rev}` (Task 3), `AppState.lists` (`ListHub`).
- Behaviour: in `sync_mirror_publish`, for every `(tid, share)` of `joined` with `share == true` (viewers or not): `let have = self.state.lists.get(tid).filter(|l| !l.rows.is_empty()).map(|l| l.rev);` if `have != host.mirror_list_rev(uuid_of(tid))`, call `host.publish_list(id, ...)` with `Some((rev, WireList { title, labels }))` built from `list.title` and each `row.label` only, or `None`. No "last published" copy is kept in `App`: the comparison is against the publisher's own record, so a host rebuild or a rejoin with / without `--no-screen` hands the list over again by itself. `ListRow.open` and `ListRow.insert` are never read here.

- [x] **Step 1: Write failing tests**:
  - `a_list_set_on_a_sharing_terminal_reaches_a_viewer` (set through `app.state_mut().lists.replace(..)`, `sync_mirror_publish`, the `TestMirrorClient` that wants the terminal receives `List` with the title and the labels; assert the frame's debug text holds neither the row's `insert` text nor its URL).
  - `a_cleared_list_reaches_the_viewer_as_none`.
  - `a_list_is_handed_over_once_not_every_frame` (two `sync_mirror_publish` calls, one `List` frame).
  - `a_no_screen_terminal_hands_no_list_over` (`mirror_list_rev` stays `None`, no frame).
  - `a_list_set_with_no_viewer_is_there_for_the_first_viewer`.
  - `a_hidden_window_still_publishes_a_list`: hide the window in the fixture (see how existing tests set `window_state` hidden), deliver an `IpcRequest::ListSet` the way `app/tests/list_ipc.rs` does, run one Phase A pass, and see the `List` frame arrive. This proves the spec's claim that no new wake is needed.
- [x] **Step 2: Run** and see them fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify**: the new tests, `cargo test -p noriba-gui --lib app::tests::mirror_publish`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): publish each sharing terminal's list to the mirror (#474)`

---

## Phase 3: Viewing PC (watcher and display)

### Task 6: The watcher checks a received list and keeps the newest

**Files:**
- Modify: `crates/noriba-gui/src/messaging/mirror_lists.rs` (`RemoteList`, `checked_list`)
- Modify: `crates/noriba-gui/src/messaging/mirror_watch.rs` (`RemoteInbox.lists`, `Shared::put_list`, `drop_screens` also drops lists)
- Modify: `crates/noriba-gui/src/messaging/mirror_watch_client.rs` (the `List` arm of `read_loop`)
- Test: unit tests in `mirror_lists.rs`; session tests in a new `crates/noriba-gui/src/messaging/mirror_watch_lists_tests.rs` built on `mirror_watch_fake.rs` (give the fake server a way to send extra frames after its list if it has none; keep that change inside the fake)

**Interfaces:**
- Produces:
  ```rust
  /// A peer's list that passed this side's own checks.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct RemoteList { pub title: Option<String>, pub labels: Vec<String> }
  /// `None` when the list is empty or any part fails `noriba_viewer::list::check_text` / the row cap.
  pub(crate) fn checked_list(list: WireList) -> Option<RemoteList>;

  pub struct RemoteInbox { /* events, screens */
      /// The newest list of each terminal since the last drain; `None`: it has none (or sent one that failed the checks).
      pub lists: HashMap<(PeerKey, TerminalUuid), Option<RemoteList>>,
  }
  ```
- Behaviour:
  - `checked_list`: `labels.len()` in `1..=MAX_ROWS`; every label passes `check_text(label, MAX_LABEL_CHARS)`; a title, when present, passes `check_text(title, MAX_TITLE_CHARS)`. One failure drops the whole list. Check the row count before looking at any label.
  - `read_loop`: `MirrorFrame::List { terminal, list }` is taken only when `known.contains(&terminal)` (whether this side wants the terminal is NOT checked). `let checked = list.and_then(checked_list);` when a list was sent and the check failed, log `tracing::debug!("mirror: a List frame failed the checks")` with no content, and store `None`. Then `ctx.shared.put_list(peer, terminal, checked)`, which wakes the UI.
  - `apply_terminal_list` also prunes `inbox.lists` of that peer to the new `known` (as it prunes `current`), so a peer that alternates terminal lists and `List` frames cannot grow the map past `MAX_TERMINALS_PER_PEER` entries between two drains.
  - Every place that drops a peer's screens from the inbox (`drop_screens`: `Gone`, session end, `forget_peer`) drops its lists too. Rename the function only if the worker finds the name now misleading; then keep the three call sites in step.

- [x] **Step 1: Write failing tests**:
  - `checked_list`: passes a normal list and one without a title; refuses 201 rows, a 201-character label, a 61-character title, an empty label, a label with `\u{1b}`, `\u{202e}` and `\u{200b}` (take the hidden characters from `noriba-viewer`'s own `text_is_refused_when_empty_too_long_or_hidden` test), and zero rows.
  - Session: `a_list_of_a_listed_terminal_reaches_the_inbox`; `a_list_of_a_terminal_the_peer_never_listed_is_ignored`; `a_list_that_fails_the_checks_replaces_the_older_one_with_none`; `gone_drops_the_pending_list`; `a_lost_session_drops_the_pending_lists`; `a_list_wakes_the_ui` (`rig_with_wake`); `a_new_terminal_list_drops_pending_lists_of_terminals_it_no_longer_names`.
- [x] **Step 2: Run** and see them fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify**: the new tests, `cargo test -p noriba-gui --lib messaging::mirror_watch`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): take a peer's checked list into the remote inbox (#474)`

### Task 7: The UI thread stores remote lists and stops wanting `--no-screen` terminals

**Files:**
- Modify: `crates/noriba-gui/src/state/list.rs` (`TerminalList.remote`, `ListHub::replace_remote`; correct the file's head comment)
- Modify: `crates/noriba-gui/src/app/remote.rs` (`sync_remote_terminals`, `apply_terminals`, `remote_wants`; if the file would pass ~700 lines, put the new function in a new `app/remote_lists.rs`)
- Modify: `crates/noriba-gui/src/app/list_ops.rs` (`close_list`)
- Test: unit tests in `state/list.rs`; create `crates/noriba-gui/src/app/tests/remote_lists.rs` (reuse the helpers of `app/tests/remote_sync.rs`)

**Interfaces:**
- Consumes: `RemoteInbox.lists`, `RemoteList` (Task 6).
- Produces:
  ```rust
  pub struct TerminalList { /* ... */ /// #474: mirrored from another PC: view-only, and only the mirror replaces or removes it.
      pub remote: bool }
  impl ListHub {
      /// A remote terminal's list: display-only rows with no target and no inserted text. The scroll is kept when a remote list was already shown.
      pub fn replace_remote(&mut self, tid: TerminalId, title: Option<String>, labels: Vec<String>) -> u64;
  }
  ```
  `replace` / `set` store `remote: false`. Rows of a remote list are `ListRow { label, insert: String::new(), open: None }`, `display_only: true`.
- Behaviour:
  - `sync_remote_terminals` takes `inbox.lists` in the same lock hold as `events` and `screens`, and applies them AFTER the events and the screens of that project. For each `((peer, remote), list)`: find `tid = self.state.remote.known(&peer, remote)`; drop the entry unless the terminal exists, `t.project == pid` and `t.shares_screen`. `Some(list)` -> `replace_remote`; `None` -> `lists.clear(tid)`. When anything changed for the ACTIVE terminal call `self.list_changed()` and note it in `fed` as active; a change for another terminal asks for no redraw.
  - `apply_terminals`: when a known terminal's `shares_screen` becomes `false`, `self.state.lists.forget(tid)` (and `list_changed()` if it is the active one).
  - A terminal that leaves the hub already loses its list through `forget_terminal_notifications` -> `lists.forget`; assert it, add nothing.
  - A stale link (`LinkState::Stale`) keeps the list; forgetting the peer (150 s) removes it through the path above.
  - `remote_wants`: a terminal with `shares_screen == false` is not pushed (both in the carousel loop and for the active terminal). The peer keeps its (possibly empty) entry.
  - `close_list`: return early when the list is `remote`.

- [x] **Step 1: Write failing tests**:
  - `state/list.rs`: `replace_remote_marks_the_list_and_keeps_the_scroll_across_updates`; `a_remote_list_after_a_clear_starts_at_the_top`; `set_and_replace_are_not_remote`.
  - `remote_lists.rs`: `a_list_from_the_inbox_is_stored_for_the_remote_terminal` (rows have `open: None`, empty `insert`; `display_only` and `remote` are true); `none_removes_it`; `a_list_for_an_unknown_terminal_is_dropped`; `a_list_from_a_peer_of_another_project_is_dropped`; `a_list_in_the_same_pass_as_stopped_sharing_is_not_shown` (inbox holds `Terminals` with `shares_screen: false` and a list: after one pass `lists.get(tid)` is `None`); `stopping_sharing_removes_the_shown_list`; `gone_removes_the_list`; `a_stale_peer_keeps_its_list_and_forgetting_it_removes_it`; `an_update_keeps_the_scroll`; `a_no_screen_terminal_is_not_wanted` and `wants_change_when_sharing_starts` (select a `shares_screen: false` terminal: `remote_wants()[&peer]` lacks it; a new `Terminals` with `true`: it is there, and `push_wants` hands the host a new list); `closing_a_remote_list_does_nothing` (`close_list(rev)` leaves it).
  - Update existing tests of `remote_wants` in `remote_sync.rs` only where they used a terminal with `shares_screen: false`; say in the commit body which ones and why.
- [x] **Step 2: Run** and see them fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify**: the new tests, `cargo test -p noriba-gui --lib app::tests::remote`, `cargo test -p noriba-gui --lib app::tests::list`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): keep a remote terminal's list in the list hub and want only sharing terminals (#474)`

### Task 8: The sidebar shows a remote terminal's list without buttons

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`SidebarListNode.closable`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs` (the list block near line 407; correct its comment)
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs` (`gallery_sidebar_from_node` near line 285, and its test node)
- Test: `crates/noriba-gui/src/widget_tree/build_sidebar_list_tests.rs`; create `crates/noriba-gui/src/app/tests/remote_list_pane.rs` (model on `app/tests/list_pane_input.rs`, `tooltip.rs` and `sidebar_scroll.rs`)

**Interfaces:**
- Consumes: `SidebarListPane::with_closable` (Task 2), `TerminalList.remote` (Task 7).
- Behaviour: the list block finds the active terminal with `state.find_terminal(tid)` or, failing that, `state.remote.get(tid)`. For a remote terminal: `closable = false`, `insert_enabled = false`; local terminals keep `closable = true`. Both `build.rs` and `gallery_sidebar_from_node` apply the builders in the same order, before `Sidebar::with_list`: `with_openable`, `with_display_only`, `with_closable`, `with_scroll_y`, `with_insert_enabled`. Every existing constructor of `SidebarListNode` gains `closable: true`.

- [x] **Step 1: Write failing tests**:
  - `build_sidebar_list_tests.rs`: `a_remote_terminal_with_a_list_gets_a_pane_without_a_close_button` (node has `closable: false`, `display_only: true`, `insert_enabled: false`, the heading from the title and the count); `a_remote_terminal_without_a_list_has_no_pane`; `a_local_list_is_still_closable`; `the_drawn_pane_matches_the_node` (the pane `gallery_sidebar_from_node` rebuilds has `close_rect().width == 0.0`).
  - `remote_list_pane.rs`: with a remote terminal active and a list stored, a primary click at every row's centre, at the place of the insert button and at the place of the close button changes nothing: no bytes reach any PTY, the viewer and browser state are unchanged, `state.lists.get(tid)` is equal before and after, and no remote input or `Seen` was queued for the peer; a stale `ListInsert` / `ListOpen` / `ListClose` action carrying the right `rev` (call `insert_list_row`, `open_list_row`, `close_list` directly) does nothing either; the wheel over the pane changes `scroll_y`; hovering a row gives the tooltip with the full label.
- [x] **Step 2: Run** and see them fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify**: the new tests, `cargo test -p noriba-gui --lib widget_tree`, `cargo test -p noriba-gui --lib app::tests`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): show a remote terminal's list in the sidebar, view-only (#474)`

---

## Phase 4: Documents, QA and the look

### Task 9: Rules, ADR, guides, security documents, skills and the QA manifest

**Files:**
- Create: `docs/adr/0052-mirror-sidebar-lists-view-only.md` (English, in the format of `docs/adr/README.md`; add it to the README index). Decision: a terminal's list is sent only while the terminal shares its screen, only its shown text, only to subscribers that want the terminal; alternatives B (inside the terminal list frame) and C (fetch on selection) and why they lost; it reverses the #298 spec's non-goal "send lists to the remote terminal view".
- Modify: `docs/adr/0003-*.md` ("Later changes": a viewer now also sees the list's title and row text).
- Modify: `.agents/rules/invariants.md` (section 13: the rules of Tasks 3, 4, 6 and 7 as invariants; section 19: replace "never mirrored to a peer", "No pane for ... a remote terminal" and "per local terminal" with what is now true; keep the per-bullet style).
- Modify: `docs/guide/en/list.md`, `docs/guide/ja/list.md`, `docs/guide/en/messaging.md`, `docs/guide/ja/messaging.md` (what the viewing PC shows, which text is sent, `--no-screen`, both PCs at 1.2.0 or later).
- Modify: `docs/security/threat-model.md`, `SECURITY.md`, `README.md` (a passcode holder can now read list titles and row text of a sharing terminal; a row with no tab shows its whole text, so a path or URL written there is visible).
- Modify: `skills/noriba-list/SKILL.md`, `skills/noriba-messaging/SKILL.md` (the same warning, for agents). Do NOT copy to `~/.dotfiles` (that happens at release).
- Modify: `CLAUDE.md` project overview only if it states something this change makes false.
- Modify: `docs/qa/sidebar-list.toml` (next ids after SLIST-022), `docs/qa/messaging.toml` (next ids after MSG-200): use the `noriba-qa-manifest` skill; every new test of Tasks 1-8 is named by an item; `introduced = "v1.2.0"`; the two-PC look of Task 10 is a `kind = "manual"` item on both OSes.

- [x] **Step 1:** Write the ADR and the ADR 0003 note.
- [x] **Step 2:** Update the invariants, the code comments that are now wrong (grep `never sent to another machine`, `never mirrored`, `never has one`), the guides (both languages say the same), the security documents and the skills.
- [x] **Step 3:** Add the QA items and run `cargo xtask qa lint` until it passes.
- [x] **Step 4: Verify**: `cargo xtask qa run --gates lint,build,test,link` (nothing else running WebView tests at the same time); read its exit status itself, not a pipe's.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commits: `docs(adr): record that sidebar lists are mirrored view-only (#474)`, `docs: describe the view-only list of a remote terminal (#474)`, `chore(qa): register the remote sidebar list behaviours (#474)`

### Task 10: Look at it in the app (two PCs)

Run by the controller with 洋一郎さん, not by a worker. Each PC runs the branch build with its own throwaway profile, so the user's config, data and passcodes are untouched: `NORIBA_DEV_PROFILE=<absolute folder> cargo run -p noriba-gui`. Give both profiles the same project name and passcode.

- [x] Gallery: `cargo run -p noriba-gallery`, Widgets page, sidebar section: the "Remote list (no close button)" sample has no close button and no insert buttons, and its heading uses the freed width.
- [x] On the host PC, in a joined terminal: `noriba-cli demo sdd` (or `printf 'a\nb\n' | noriba-cli list set --title Demo --display-only`). On the viewing PC, select that remote terminal: the list appears under the panel with the same title and rows, no buttons.
- [x] Replace the list on the host PC several times: the viewing PC follows within about a second and keeps its scroll position.
- [x] Minimize the host PC's window (on macOS also hide it with Cmd+H) and replace the list: the viewing PC still follows.
- [x] `noriba-cli list clear` on the host PC: the pane disappears on the viewing PC.
- [x] A normal list with targets (`label<TAB>https://example.com/`): the viewing PC shows only the labels; clicking a row, and the places where the buttons would be, does nothing; the tooltip shows the full label and no target.
- [x] Join with `--no-screen` on the host PC: no list on the viewing PC. While that terminal stays selected on the viewing PC, join again without `--no-screen`: the screen and the list both appear without selecting again.
- [ ] Do the same with the roles of the two PCs swapped (Windows hosts, macOS views; then macOS hosts, Windows views). (Deferred: on 2027-01-02 the look ran on Windows only, with two instances on one PC; the macOS side is MSG-210 at the release gate.)

---

## Review Focus
- **Wire compatibility:** `List` is the last variant (tag 10) and older variants' bytes are unchanged. A 1.1.x viewer closes its connection on an unknown tag (`ReadFail::Invalid`), so a `List` must never be written to a peer that fails `supports_list`; look for any path that writes one without going through `mark_list` / `flush_lists`.
- **Sharing is enforced in the publisher**, not only by the caller: `publish_list`, `flush_lists` and the `Wants` filter each check it.
- **No queued content:** only terminal ids wait; the writer removes the id from `dirty` before it reads the record. A full queue never closes a subscriber because of lists.
- **Who gets a list:** every subscriber whose `Wants` names the terminal. A viewing PC wants every remote terminal of the active project while its preview cards are shown, not only the selected one, so a list reaches such a viewer before it selects the terminal (the same reach as the screen).
- **Order on the wire:** a `List` for an id is written only after a terminal list naming that id (`listed`), and the viewing side applies lists after events in one inbox drain.
- **Untrusted input:** `checked_list` runs on the watcher thread before anything is stored; the UI thread shows a list only for a known, same-project, sharing terminal; nothing of a list is logged.
- **View-only:** a remote list's rows have no target and no inserted text; `insert_list_row`, `open_list_row` and `close_list` each refuse it on their own.
- **Integration tests beyond the listed files:** every constructor of `Shared`, `SidebarListNode`, `TerminalList` and `RemoteInbox` across the workspace (grep them), the exhaustive matches on `MirrorFrame` and `PublishCmd`, and `crates/noriba-gui/tests/` for anything that builds these by hand.
- **File sizes** after the change: `mirror_publish.rs`, `mirror_publish_serve.rs`, `mirror_watch_client.rs`, `app/remote.rs`, `widget_tree/build.rs` stay under ~1,000 lines.
