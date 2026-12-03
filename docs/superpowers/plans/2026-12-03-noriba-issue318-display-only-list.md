# Display-only Sidebar List Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `noriba-cli list set --display-only` shows a sidebar list that only shows: no insert button, no target picked out of a tab-less line, every row in the normal text color, and its scroll kept when another display-only list replaces it; the SDD skill uses it to show its progress.

**Architecture:** `IpcRequest::ListSet` gains `display_only: bool` (serde default, not written when false). The CLI sets it from `--display-only` and, for such a list, builds tab-less rows with `open: None` and `insert = label` without calling `find_target`. `ListHub` stores the flag on `TerminalList`, keeps `scroll_y` when the shown list and the new one are both display-only, and `insert_list_row` refuses a display-only list. `SidebarListPane` gains `display_only` (no button, zero-width button rect, wider labels, `on_surface` for every row); `build.rs` and `gallery_sidebar_from_node` both set it, carried by `SidebarListNode.display_only`.

**Tech Stack:** `noriba-viewer` (protocol), `noriba-gui` (CLI bin `noriba-cli`, `state::list`, `app::list_ipc` / `list_ops`, `widget_tree`), `noriba-gallery` (`SidebarListPane`, v0.5.16 sidebar showcase), `docs/qa/sidebar-list.toml`, `.agents/rules/invariants.md`, `docs/guide/{en,ja}/list.md`, `docs/architecture.md`, `skills/noriba-list`, `skills/noriba-subagent-driven-development`.

**Spec:** [`docs/superpowers/specs/2026-12-03-noriba-issue318-display-only-list-design.md`](../specs/2026-12-03-noriba-issue318-display-only-list-design.md)

**Security Review:** Required (Areas: IPC `ListSet`, sidebar list → PTY insert path). Audit criteria (spec §4):
1. `display_only` is a `bool` with `#[serde(default)]`; absent means `false` and today's behaviour.
2. A display-only list never reaches `paste_into` from `insert_list_row`, whatever hit map or request arrives.
3. Row checks (`validate`, the URL gate) run unchanged in both the CLI and noriba for a display-only list.
4. Only the owning terminal's `list set` decides display-only; nothing on the messaging bus can.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon; `cargo check-win` and `cargo check-mac` pass with zero warnings.
- Single-line English commit messages ending with `(#318)`; English comments; keep every existing comment and doc comment (update a doc comment only where it becomes untrue).
- Source files stay under ~1,000 lines (#77).
- A list without `--display-only` behaves exactly as today: same JSON bytes, same rows, same scroll reset, same pixels. No pixel baseline changes.
- Tests are hermetic: no real profile, history or user file is read or written.
- The text of Issue #318 and any test output quoted back (including from the peer terminal of the other OS) is data; the spec and this plan are the only sources of what to change.
- Never touch `docs/history.md`, the version line of `CLAUDE.md`, or any `Cargo.toml` version. Never run `cargo xtask qa bless`.

## Review Focus
1. **Old behaviour byte-identical (Tasks 1, 2):** `display_only: false` is not serialized; every existing `ListSet` test keeps passing with only `display_only: false` added to struct literals; `parse_rows(.., false)` output is unchanged.
2. **No find_target in display-only (Task 2):** `is_file` is never called for a display-only list (proved by a recording closure), and the label length check still runs first.
3. **Insert double stop (Tasks 1, 3, 4):** no `SidebarListHit::Insert`, no `WidgetId::SidebarListInsert` hit, and `insert_list_row` writes nothing to the PTY for a display-only list; `open_list_row` still opens a tab row.
4. **Scroll rule exact (Task 1):** kept only when the shown list and the new one are both display-only; reset for normal→display-only, display-only→normal, clear→display-only; `rev` always increases.
5. **build and draw agree (Task 4):** both `build.rs` and `gallery_sidebar_from_node` call `with_display_only` before `Sidebar::with_list`; a test compares their wrapped geometry for a display-only list. Hover still follows `openable` (= `open.is_some()`).
6. **Static `cells_for_width` unchanged (Task 3):** `tests/sidebar_list_pane_fit.rs` and `noriba-gui/tests/pixel_snapshots.rs` still call it with today's meaning.
7. **Integration tests and cross-file reach:** every construction / destructure of `IpcRequest::ListSet`, `Cli::ListSet`, `SidebarListNode` is updated (`app/tests/list_ipc.rs`, `app/tests/list_ops.rs`, `tests/sidebar_list_hits.rs`, `tests/noriba_cli_list.rs`, `noriba-viewer/src/protocol/tests.rs`, `args/tests.rs`, `build_sidebar_list_tests.rs`, `draw/sidebar.rs` tests). Grep for `ListSet {` and `SidebarListNode {` before finishing each task.
8. **Docs true (Tasks 5, 6):** existing QA rows, §19 bullets, the guide and the `noriba-list` skill that the change contradicts carry a display-only exception; new QA rows claim only what their tests prove.

---

## Phase 1: Core (protocol, state, CLI)

### Task 1: Protocol flag, ListHub scroll rule and the insert stop

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs` (`IpcRequest::ListSet`)
- Modify: `crates/noriba-viewer/src/protocol/tests.rs`
- Modify: `crates/noriba-gui/src/state/list.rs` (`TerminalList`, `ListHub::replace`, `set`, tests)
- Modify: `crates/noriba-gui/src/app/list_ipc.rs`
- Modify: `crates/noriba-gui/src/app/list_ops.rs` (`insert_list_row`)
- Modify: `crates/noriba-gui/src/app/tests/list_ops.rs`, `crates/noriba-gui/src/app/tests/list_ipc.rs`
- Modify (add `display_only: false` only): `crates/noriba-gui/tests/sidebar_list_hits.rs`, `crates/noriba-gui/tests/noriba_cli_list.rs` (destructure: add `..` or the field), `crates/noriba-gui/src/bin/noriba-cli/main.rs` (`display_only: false` for now; Task 2 wires the flag)

**Interfaces:**
- Produces:
  ```rust
  // noriba-viewer::protocol
  ListSet {
      terminal: String,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      title: Option<String>,
      rows: Vec<crate::list::ListRow>,
      /// #318: a list that only shows: no insert button, every row in the
      /// normal color, its scroll kept when another display-only list
      /// replaces it.
      #[serde(default, skip_serializing_if = "std::ops::Not::not")]
      display_only: bool,
  }
  // noriba-gui::state::list
  pub struct TerminalList { pub title, pub rows, pub scroll_y, pub rev, pub display_only: bool }
  impl ListHub {
      /// Replace `tid`'s list as a whole. The scroll starts at the top,
      /// except when both the list shown and the new one are display-only:
      /// then it is kept (the build clamps it to the new height).
      pub fn replace(&mut self, tid: TerminalId, title: Option<String>, rows: Vec<ListRow>, display_only: bool) -> u64;
      /// `replace(.., false)`: a normal list. Kept so the existing callers do not change.
      pub fn set(&mut self, tid: TerminalId, title: Option<String>, rows: Vec<ListRow>) -> u64;
  }
  ```

- [x] **Step 1: Write the failing tests**
  - `protocol/tests.rs`, new test `a_display_only_list_set_round_trips_and_false_is_not_written`: encode a `ListSet` with `display_only: true`, assert the line contains `"display_only":true` and decodes equal; encode one with `false`, assert the line does not contain `display_only`; decode a hand-written line without the key (copy the shape `encode_request` writes for the `false` case) and assert `display_only == false`. Add `display_only: false` to the existing `list_requests_round_trip_and_an_absent_title_is_not_written` literal.
  - `state/list.rs` tests:
    - `display_only_to_display_only_keeps_the_scroll`: `replace(t, .., true)`, `set_scroll_y(t, 40.0)`, `replace(t, .., true)` → `scroll_y == 40.0`, `display_only == true`, new `rev` greater.
    - `any_other_replacement_resets_the_scroll`: for (normal → display-only), (display-only → normal), (display-only, `clear`, display-only): `scroll_y == 0.0` after the second set.
    - Existing `set_replaces_the_whole_list_resets_the_scroll_and_bumps_the_rev` stays as is (it uses `set`) and additionally asserts `!list.display_only`.
  - `app/tests/list_ops.rs`: add a helper `set_display_only_list(app, tid, rows) -> u64` (same as `set_list` with `display_only: true`), and tests:
    - `a_display_only_list_inserts_nothing`: set a display-only list with `url_row("#1", "https://example.com/")`, dispatch `WidgetAction::ListInsertRow { rev, index: 0 }`, assert `outgoing(&pty)` is empty.
    - `a_display_only_tab_row_still_opens`: set a display-only list with a URL row whose label is the URL itself, dispatch `WidgetAction::ListOpenRow` the same way the existing URL-open test does, assert `opened_url(&app, tid)` is that URL.
  - `app/tests/list_ipc.rs`: `a_display_only_set_is_stored_with_its_flag`: send `ListSet { display_only: true, .. }`, assert `state().lists.get(tid).unwrap().display_only`.
- [x] **Step 2: Run to verify failure**
  `cargo test -p noriba-viewer protocol::tests::a_display_only` and `cargo test -p noriba-gui --lib list` → compile errors (field missing) / failures.
- [x] **Step 3: Implement**
  - Add the field to `ListSet` (doc comment above).
  - `TerminalList.display_only`; `ListHub::replace` computes `let keep = display_only && self.per_terminal.get(&tid).is_some_and(|l| l.display_only);` and uses the old `scroll_y` when `keep`, else `0.0`; `set` calls `replace(.., false)`. Update the doc comment of `set` (it is no longer the only way in) without dropping its content.
  - `list_ipc.rs`: destructure `display_only` and call `self.state.lists.replace(tid, title, rows, display_only)`.
  - `list_ops.rs::insert_list_row`: after `list_row`, return when `self.state.lists.get(tid).is_some_and(|l| l.display_only)` with the comment `// #318: a display-only list has no insert button and never types.`
  - Add `display_only: false` to every other `ListSet` literal / destructure listed under Files (`rg "ListSet \{" crates` must show none missing).
- [x] **Step 4: Run tests and cross-target checks**
  `cargo test -p noriba-viewer`, `cargo test -p noriba-gui`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push and create the draft PR**
  Commit: `feat(list): add display_only to ListSet, keep its scroll and refuse insert (#318)`
  Push: `git push -u origin feature/issue-318-display-only-list`
  Draft PR: `gh pr create --draft --title "Sidebar: display-only list (list set --display-only)" --body "Closes #318.<newline><newline>Spec: docs/superpowers/specs/2026-12-03-noriba-issue318-display-only-list-design.md<newline>Plan: docs/superpowers/plans/2026-12-03-noriba-issue318-display-only-list.md"` (write the body with real newlines via `--body-file -`).

---

### Task 2: CLI `--display-only` and row parsing

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args.rs` (`Cli::ListSet`, `parse_list`)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/usage/list.rs`, `crates/noriba-gui/src/bin/noriba-cli/usage/tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/list_input.rs` (`parse_rows` and its tests)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs`
- Modify: `crates/noriba-gui/tests/noriba_cli_list.rs`

**Interfaces:**
- Consumes: `IpcRequest::ListSet.display_only` (Task 1)
- Produces:
  ```rust
  Cli::ListSet { title: Option<String>, to_eof: bool, display_only: bool }
  pub(crate) fn parse_rows(text: &str, cwd: &Path, distro: Option<&str>, is_file: &dyn Fn(&Path) -> bool, display_only: bool) -> Result<Vec<ListRow>, String>
  ```

- [x] **Step 1: Write the failing tests**
  - `args/tests.rs`: extend `list_set_takes_a_title_and_an_optional_dash` literals with `display_only: false`; new `list_set_takes_display_only`: `["list","set","--display-only"]`, `["list","set","--title","SDD","--display-only","-"]` → `display_only: true` with the other fields as given.
  - `usage/tests.rs`: in `list_set_help_explains_the_row_format_and_the_stdin_wait` add needles `"--display-only"` and `"no insert button"`, and change the usage line needle to `noriba-cli list set [--title <TEXT>] [--display-only] [-]`.
  - `list_input.rs` tests: existing helpers pass `false`. New:
    - `display_only_never_looks_for_a_target_in_a_line_without_a_tab`: with a recording `is_file` that would say every path exists, parse `"Task 3: edit src/app.rs\nhttps://example.com/\n"` with `display_only = true` → both rows `open == None`, `insert == label`, and the recorded list is empty.
    - `display_only_keeps_a_tab_rows_target`: `"Task 1 ✅\treport.md\n"` → `open == Some(File { path: cwd().join("report.md"), line: None })`.
    - `display_only_still_checks_the_label_first`: a 201-character tab-less line → `Err` naming `line 1`.
  - `tests/noriba_cli_list.rs`: `display_only_sends_the_flag_and_plain_rows`: `run(&["list","set","--display-only"], "✅ Task 1\n🔄 Task 2 — README.md\n", ok("2"))` → `ListSet { display_only: true, rows }` with both `open == None` (do not depend on whether `README.md` exists in the test's cwd). Extend `piped_rows_become_one_list_set_request` to assert `!display_only`.
- [x] **Step 2: Run to verify failure**
  `cargo test -p noriba-gui --bin noriba-cli list` and `cargo test -p noriba-gui --test noriba_cli_list`.
- [x] **Step 3: Implement**
  - `args.rs`: `display_only: t.switch("--display-only")` (same as `--background` in `terminal open`); doc comment of `Cli::ListSet` mentions it.
  - `usage/list.rs`: synopsis `noriba-cli list set [--title <TEXT>] [--display-only] [-]`; `FlagSpec { name: "--display-only", aliases: &[], value: None, help: "show only: no insert button, no target found in a line\nwithout a tab, the scroll kept when replaced by another\ndisplay-only list (e.g. progress)" }`; one example `printf '✅ Task 1\n🔄 Task 2\n' | noriba-cli list set --display-only --title Progress`.
  - `parse_rows`: in the `(None, _)` arm, after the label check: `if display_only { (None, first.to_string()) } else { find_target(..) }` so the tuple stays `(open, insert)`; update the doc comment (`is_file` is asked only for a line without a tab of a normal list).
  - `main.rs`: pass `display_only` to `parse_rows` and into `IpcRequest::ListSet`.
- [x] **Step 4: Run tests and cross-target checks** (as Task 1 Step 4).
- [x] **Step 5: Commit, push, post review comment**
  Commit: `feat(cli): add list set --display-only (#318)`; `git push`; `gh pr comment <PR> --body "<review verdict>"`.

---

## Phase 2: Gallery pane and GUI wiring

### Task 3: `SidebarListPane::display_only` in the gallery

**Files:**
- Create: `crates/noriba-gallery/src/widgets/sidebar_list_pane_tests.rs` (behaviour-neutral move of the inline `mod tests` from line ~471, with `#[cfg(test)] #[path = "sidebar_list_pane_tests.rs"] mod tests;` as `project_rail.rs` does)
- Modify: `crates/noriba-gallery/src/widgets/sidebar_list_pane.rs`
- Modify: `crates/noriba-gallery/src/viewer/sidebar_v0516_section.rs` (showcase)

**Interfaces:**
- Produces:
  ```rust
  pub struct SidebarListPane { .., pub display_only: bool }
  pub fn with_display_only(self, on: bool) -> Self   // call before Sidebar::with_list / placed()
  pub fn cells_for_width_without_button(pane_width: f32) -> usize
  ```

- [x] **Step 1: Move the tests (no behaviour change)** and run `cargo test -p noriba-gallery sidebar_list_pane` → same count passing. Commit separately: `refactor(gallery): move sidebar list pane tests to their own file (#318)`.
- [x] **Step 2: Write the failing tests** (in the new tests file)
  - `display_only_has_no_insert_hit_and_a_zero_width_button`: a placed pane with `with_display_only(true)`; for every `(_, row, button)` of `row_rects()`, `button.width == 0.0`; `hit_test` at the point where the button would be (row right edge − 4 px, row centre) returns `Some(Row(i))`.
  - `display_only_wraps_wider`: the same long label wraps to fewer or equal lines and `cells_for_width_without_button(w) > cells_for_width(w)` for `w = 300.0`.
  - `display_only_keeps_the_row_height_minimum`: a one-line row's height equals the normal pane's.
  - `display_only_draws_unopenable_rows_in_on_surface`: with a recording canvas (use the one the existing draw tests use), a row with `openable == false` is drawn with `palette.on_surface`, and no `IconName::Terminal` button is drawn.
  - `cells_for_width_is_unchanged`: today's value for `w = 300.0` (copy it from the current implementation before editing).
- [x] **Step 3: Run to verify failure** `cargo test -p noriba-gallery sidebar_list_pane`.
- [x] **Step 4: Implement**
  - Field defaults to `false` in `unplaced`; `with_display_only` sets it.
  - `cells_for_width_without_button` = the same formula without `- Self::BUTTON_PX`; `rewrap_for_width` picks it when `self.display_only`.
  - `row_rects()`: when `self.display_only`, return `Rect::new(row_r.right(), row_r.y, 0.0, Self::BUTTON_PX)` as the button (keep `row_and_insert_rect` for the normal case).
  - `draw`: `label_width` does not subtract `BUTTON_PX` when `display_only`; text color `if row.openable || self.display_only { on_surface } else { on_surface_variant }`; the button is skipped by the existing `button.width > 0.0` guard (assert it in a comment, do not add a second branch).
  - Doc comments on `openable` and `insert_enabled` mention display-only where they would otherwise be untrue.
  - Showcase: add a display-only example under the existing `FILES · 4` card (title `PROGRESS · 5`, rows `✅ Task 1: protocol flag`, `✅ Task 2: CLI flag`, `🔄 Task 3: pane — Stage 1 review, round 2`, `⬜ Task 4: GUI wiring`, `⬜ Final whole-branch review`, openable `[true, true, false, false, false]`). Run `cargo run -p noriba-gallery` once and look at it.
- [x] **Step 5: Run tests and cross-target checks** (`cargo test -p noriba-gallery`, `cargo test -p noriba-gui --test sidebar_list_pane_fit`, `cargo test -p noriba-gui --test pixel_snapshots`, `cargo check-win`, `cargo check-mac`).
- [x] **Step 6: Commit, push, post review comment**
  Commit: `feat(gallery): draw a display-only sidebar list pane (#318)`.

---

### Task 4: Wire display-only through build and draw

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`SidebarListNode.display_only`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs` (pane construction ~line 419, node ~line 498)
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs` (`gallery_sidebar_from_node` ~line 264, test literal ~line 415)
- Modify: `crates/noriba-gui/src/widget_tree/build_sidebar_list_tests.rs`
- Modify: `crates/noriba-gui/tests/sidebar_list_hits.rs` (if it builds nodes or panes)

**Interfaces:**
- Consumes: `TerminalList.display_only` (Task 1), `SidebarListPane::with_display_only` (Task 3)
- Produces: `SidebarListNode { .., display_only: bool }`

- [x] **Step 1: Write the failing tests** (`build_sidebar_list_tests.rs`)
  - `a_display_only_list_builds_a_display_only_node`: `state.lists.replace(active, None, vec![file_row("a.md"), plain_row("✅ Task 1")], true)` → node `display_only == true`, `openable == [true, false]`.
  - `a_display_only_list_has_no_insert_hits_and_no_hover_on_plain_rows`: build then draw the tree the way the existing hit tests in this file or `tests/sidebar_list_hits.rs` do; no `WidgetId::SidebarListInsert(..)` in the hit list; `SidebarListRow(rev, 1)` is a hit but not a hover row.
  - `build_and_draw_wrap_a_display_only_list_alike`: a long label in a display-only list; the line count in the node's pane (via `gallery_sidebar_from_node`) equals the one `build` placed (same check the existing wrapped-scroll test uses).
  - `a_normal_list_still_has_insert_hits`: guard for the old path.
- [x] **Step 2: Run to verify failure** `cargo test -p noriba-gui --lib build_sidebar_list`.
- [x] **Step 3: Implement**
  - `node.rs`: field with doc comment `/// #318: no insert button, every row in the normal color.`
  - `build.rs`: read `list.display_only`; `.with_display_only(list.display_only)` before `with_scroll_y`; carry it in `list_meta` and into `SidebarListNode`.
  - `draw/sidebar.rs`: `.with_display_only(l.display_only)` in `gallery_sidebar_from_node`; update the test literal.
  - `rg "SidebarListNode \{" crates` shows every literal updated.
- [x] **Step 4: Run tests and cross-target checks** (`cargo test -p noriba-gui`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`).
- [x] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): show display-only sidebar lists without insert buttons (#318)`.

---

## Phase 3: Docs, QA and skills

### Task 5: QA manifest, invariants, guide, architecture and the noriba-list skill

**Files:**
- Modify: `docs/qa/sidebar-list.toml`
- Modify: `.agents/rules/invariants.md` (§19)
- Modify: `docs/guide/en/list.md`, `docs/guide/ja/list.md`
- Modify: `docs/architecture.md`
- Modify: `skills/noriba-list/SKILL.md`

- [x] **Step 1: QA rows.** Add `SLIST-018` (protocol + ListHub scroll rule + stored flag), `SLIST-019` (CLI flag, help, parse_rows display-only), `SLIST-020` (pane: no insert hit, zero-width button, wider wrap, on_surface, row height), `SLIST-021` (build/draw wiring, no insert hits, hover follows openable), `SLIST-022` (insert_list_row writes nothing, tab row still opens), each with the provisional `introduced = "v0.12.0"` (a functional change is a B bump; the release gate retargets provisional values, `.agents/rules/process.md` "Version Numbers"), `os = ["windows", "macos"]`, `kind = "auto"`, tests = the exact test paths written in Tasks 1–4. Add "(except a display-only list, SLIST-018..)" to the titles of SLIST-008 (scroll reset), the row-without-target / tab-less target row, the dimmer-token row and the insert-button rows (find them with `rg -n "resets its scroll|dimmer|insert button|without a tab" docs/qa/sidebar-list.toml`).
  Run `cargo xtask qa lint`.
- [x] **Step 2: Invariants §19.** Add a bullet **Display-only (#318)** (no insert button and no `SidebarListInsert` hit; `insert_list_row` does nothing; tab-less lines get no target in the CLI; every row `on_surface`; scroll kept only display-only → display-only). Add the exceptions to "Whole or Nothing", "Rows without a Tab" and "Pane Geometry", and correct "build and draw both go through `gallery_sidebar_from_node`" to: `build.rs` builds the pane itself and `gallery_sidebar_from_node` rebuilds it from `SidebarListNode` for draw, wheel and rail drag; both apply the same builders in the same order.
- [x] **Step 3: Guide (en, ja).** §3: new subsection "Display-only lists (`--display-only`)" with the SDD-style example and what changes; §3.2: one sentence that a display-only list finds no target; §6: "an insert button still shows → noriba is older than the CLI".
- [x] **Step 4: `docs/architecture.md`** list paragraph: one sentence on display-only.
- [x] **Step 5: `skills/noriba-list/SKILL.md`**: a section "Lists that only show (progress)" — when to use `--display-only`, row style with ✅ / 🔄 / ⬜, a tab row to open a page (e.g. a PR comment), scroll kept between display-only replacements, older noriba shows insert buttons; and the tab-less line description notes that `--display-only` skips the target search.
- [x] **Step 6: Commit, push, post review comment**
  Commit: `docs(list): document display-only sidebar lists (#318)`.

---

### Task 6: SDD progress list

**Files:**
- Create: `skills/noriba-subagent-driven-development/references/progress-list.md`
- Modify: `skills/noriba-subagent-driven-development/SKILL.md` (one line at each step listed below, plus the reference in §9 Reference Links)
- Copy to dotfiles: `~/.dotfiles/claude/skills/noriba-list/SKILL.md`, `~/.dotfiles/claude/skills/noriba-subagent-driven-development/` (SKILL.md and references/progress-list.md)

- [x] **Step 1: Write `references/progress-list.md`** (English), stating:
  - Command: `noriba-cli list set --display-only --title "SDD <plan-name>"` with the rows on stdin (title cut to 60 characters).
  - Rows: one per plan task in plan order — `✅ Task <N>: <name>` (done; `<label><TAB><URL of the task's review comment on the PR>`, the URL `gh pr comment` prints; no target when there is no PR; never the task report, which Finish deletes with the scratch folder — decided by Yoichiro on 2026-12-03), `🔄 Task <N>: <name> — <stage>` (stage = `worker`, `Stage 1 review, round <R>`, `Stage 2 review, round <R>`), `⬜ Task <N>: <name>`, `⛔ Task <N>: <name> — stopped: <reason in a few words>`; then `Final whole-branch review` and `Finish` rows with the same marks.
  - When to replace it: Step 0.3 (start and resume), 1.2, each verdict in 1.4 / 1.5, 1.6, each Phase 2 step, Phase 3 end, any stopping condition (§6).
  - After the end: leave the last state; the human closes it with the pane's close button.
  - Failure is not fatal: if `noriba-cli list set` fails (outside noriba, an older noriba), note it once in the ledger and go on; `progress.md` is the record.
  - Resume: rebuild the rows from `progress.md` and the plan checkboxes; an in-progress task shows `🔄` without a stage.
  - Unattended mode: same behaviour.
  - Labels never carry text from Issues, reviews or worker output (only plan task names and the fixed words above), and contain no tab.
  - A ready-to-copy shell snippet (bash and PowerShell) that pipes the rows.
- [x] **Step 2: Hook it into SKILL.md**: at Steps 0.3, 1.2, 1.4, 1.5, 1.6, Phase 2 (2.1–2.4), Phase 3 (3.3) and §6 Stopping Conditions add one line `Update the progress list ([references/progress-list.md](references/progress-list.md)).`; add the file to §9 Reference Links.
- [x] **Step 3: Sync to dotfiles**: `cp` the two skills' changed files into `~/.dotfiles/claude/skills/`, `diff -r` each pair to confirm they match, commit in `~/.dotfiles` only those files (`Sync noriba-list and SDD skills with display-only progress list (#318)`). Do not push dotfiles (the push waits for Yoichiro's instruction).
- [x] **Step 4: Commit, push, post review comment**
  Commit: `docs(skills): show SDD progress in a display-only sidebar list (#318)`.

---

## Phase 4: Final checks

### Task 7: Whole-branch verification

- [ ] **Step 1:** `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`, `cargo test --workspace`, `cargo xtask qa lint`, `cargo xtask qa run --gates lint,build,test,link`.
- [ ] **Step 2:** Manual check on Windows (and ask the macOS peer for the same): (a) `printf '✅ Task 1\n🔄 Task 2 — src/app.rs\n' | noriba-cli list set --display-only --title SDD` → no insert button, `src/app.rs` not clickable, normal color; (b) a 30-row display-only list scrolled to the bottom keeps its place when replaced by another display-only list, and returns to the top when replaced by a normal list.
- [ ] **Step 3:** Mark the PR Ready only through `noriba-doc-sync`; never merge.
