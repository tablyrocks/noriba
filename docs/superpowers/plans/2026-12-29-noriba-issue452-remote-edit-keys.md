# Reply Panel Edit Keys (Backspace / Delete / Home / End) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The reply panel of a remote terminal sends Backspace, Delete, Home and End, and its sixteen key buttons are arranged anew in two rows (panel of 520 px or wider) or three rows (narrower).

**Architecture:** `InputKey` gains four appended variants behind a version gate (`supports_edit_keys`, 1.1.0); the publisher encodes them through the existing `key_event_for` and applies them with the existing checks. `RemoteInputPanelLayout` (noriba-gallery) places the keys from two tables of column weights and cells; `keys` stays indexed in `InputKey::ALL` order, so hit testing and dispatch are untouched. The viewing side refuses the four keys for an older peer, greys their buttons and says so in the status line.

**Tech Stack:** Rust 1.98.1; crates `noriba-messaging` (wire), `noriba-gallery` (layout, popover, showcase), `noriba-gui` (send gate, panel view, publisher apply); postcard wire encoding; Canvas drawing shared by Direct2D and Metal.

**Spec:** [`docs/superpowers/specs/2026-12-29-noriba-issue452-remote-edit-keys-design.md`](../specs/2026-12-29-noriba-issue452-remote-edit-keys-design.md)

**Security Review:** Required (Areas: Messaging & Remote view remote input, mirror wire format). Audit criteria (spec section 4):
1. Only four named logical keys are added; no modifier and no byte string travels on the wire.
2. The publisher encodes them from its own terminal's modes (`key_event_for`).
3. The publisher's checks are unchanged: joined, sharing, alive, in the subscriber's `Wants`, `INPUT_RATE_PER_SEC`, `MAX_PENDING_INPUTS`.
4. They are sent only from the GUI panel; `noriba-cli` / IPC gain no path.
5. They are not sent to a peer that fails `supports_edit_keys`.
6. Logs keep recording only the kind (`key`) and a count.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments. End every commit message with `(#452)`.
- Source file size limit: ~1,000 lines (#77). `crates/noriba-gui/src/app/tests/remote_input_panel.rs` is already 1,217 lines: add no test to it; new tests go to `remote_input_edit_keys.rs`.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- Branch: `feature/issue-452-remote-backspace-delete` (exists, pushed; holds the spec and a temporary gallery mockup). Fetch and integrate before every push; never force-push.
- Stage files by explicit path and read `git status --short` before each commit.
- Tests are hermetic: no real profile, no network outside the test's own loopback.
- Do not run binaries straight from `target/`; use `cargo run` / `cargo test`.
- The version `1.1.0` is the tentative number of the release this lands in. It appears in `EDIT_KEYS_MIN_VERSION`, the status hint and the guides; if the release number changes, all three change together.
- Key indices used by the gallery tables (the gallery does not depend on `noriba-messaging`): `0 Up, 1 Down, 2 Left, 3 Right, 4 Enter, 5 Escape, 6 Tab, 7 CtrlC, 8 PageUp, 9 PageDown, 10 ScrollUp, 11 ScrollDown, 12 Backspace, 13 Delete, 14 Home, 15 End`.

---

## Phase 1: Wire, Publisher Encoding and Gallery

### Task 1: Four new `InputKey` variants, the version gate and the publisher's encoding

**Files:**
- Modify: `crates/noriba-messaging/src/mirror/wire.rs` (enum, `ALL`, constant, `supports_edit_keys`, `is_edit`, tests)
- Modify: `crates/noriba-messaging/src/mirror/mod.rs` (re-export `supports_edit_keys`, `EDIT_KEYS_MIN_VERSION` beside `supports_scroll_input`)
- Modify: `crates/noriba-gui/src/messaging/remote_input.rs` (`key_event_for` arms and its byte test)
- Test: `crates/noriba-gui/src/app/tests/remote_input_apply.rs` (publisher apply)

**Interfaces:**
- Produces:
  ```rust
  pub enum InputKey { /* the twelve, unchanged order */ Backspace, Delete, Home, End }
  impl InputKey {
      pub const ALL: [InputKey; 16];
      /// Backspace, Delete, Home or End: sent only to a peer that passes `supports_edit_keys`.
      pub const fn is_edit(self) -> bool;
  }
  pub const EDIT_KEYS_MIN_VERSION: (u64, u64, u64) = (1, 1, 0);
  pub fn supports_edit_keys(app_version: &str) -> bool;
  ```

- [x] **Step 1: Write failing tests (wire).** In `wire.rs` tests, rename `input_keys_all_twelve_round_trip` to `input_keys_all_sixteen_round_trip` (assert `ALL.len() == 16`) and add:
  ```rust
  #[test]
  fn the_first_twelve_input_keys_keep_their_wire_bytes() {
      // Older peers decode these by position: appending must not move them.
      for (i, key) in InputKey::ALL[..12].iter().enumerate() {
          assert_eq!(postcard::to_allocvec(key).unwrap(), vec![i as u8], "{key:?}");
      }
      let edit = [InputKey::Backspace, InputKey::Delete, InputKey::Home, InputKey::End];
      assert_eq!(InputKey::ALL[12..], edit);
      for (i, key) in edit.iter().enumerate() {
          assert_eq!(postcard::to_allocvec(key).unwrap(), vec![12 + i as u8]);
          assert!(key.is_edit());
      }
      assert!(InputKey::ALL[..12].iter().all(|k| !k.is_edit()));
  }

  #[test]
  fn supports_edit_keys_compares_numbers_only() {
      for yes in ["1.1.0", "1.1.1", "1.2.0", "2.0.0", "1.1.0-rc1"] {
          assert!(supports_edit_keys(yes), "{yes}");
      }
      for no in ["1.0.0", "1.0.9", "0.14.0", "test", "", "1.1"] {
          assert!(!supports_edit_keys(no), "{no}");
      }
  }
  ```
- [x] **Step 2: Write failing tests (publisher).** In `remote_input.rs` tests, extend the byte table (the `b(key, app_cursor)` helper) with:
  ```rust
  assert_eq!(b(InputKey::Backspace, false), vec![0x7f]);
  assert_eq!(b(InputKey::Delete, false), b"\x1b[3~");
  assert_eq!(b(InputKey::Home, false), b"\x1b[H");
  assert_eq!(b(InputKey::End, false), b"\x1b[F");
  ```
  In `app/tests/remote_input_apply.rs` add (model the wait part on `a_delivered_reply_clears_a_claude_code_wait` at line 214 and `scroll_and_page_keys_do_not_clear_wait_mark` at line 349: use the same way of raising a wait and of reading whether it is acknowledged):
  ```rust
  #[test]
  fn edit_keys_reach_the_pty_as_keys() {
      let mut f = fx();
      assert_eq!(f.send(InputAction::Key(InputKey::Backspace)), vec![0x7f]);
      assert_eq!(f.send(InputAction::Key(InputKey::Delete)), b"\x1b[3~");
      assert_eq!(f.send(InputAction::Key(InputKey::Home)), b"\x1b[H");
      assert_eq!(f.send(InputAction::Key(InputKey::End)), b"\x1b[F");
  }

  #[test]
  fn an_edit_key_acknowledges_the_wait_like_the_other_app_keys() {
      // Same set-up as a_delivered_reply_clears_a_claude_code_wait, with
      // InputAction::Key(InputKey::Backspace) in place of the text reply.
  }
  ```
  Add the four keys to the `Key` cases of `inputs_for_terminals_that_may_not_take_them_are_refused` (line 170): loop the `Key` send over `[InputKey::Enter, InputKey::Backspace, InputKey::Delete, InputKey::Home, InputKey::End]`.
- [x] **Step 3: Run tests to verify failure.** `cargo test -p noriba-messaging mirror::wire` and `cargo test -p noriba-gui --lib remote_input`: both fail to compile (`no variant named Backspace`).
- [x] **Step 4: Implement.** In `wire.rs`: append the four variants and the four `ALL` entries; add after `SCROLL_INPUT_MIN_VERSION`:
  ```rust
  /// First app version whose host accepts the edit keys (Backspace, Delete, Home, End; #452).
  pub const EDIT_KEYS_MIN_VERSION: (u64, u64, u64) = (1, 1, 0);
  ```
  add `supports_edit_keys` after `supports_scroll_input` (same body shape) and
  ```rust
  pub const fn is_edit(self) -> bool {
      matches!(self, InputKey::Backspace | InputKey::Delete | InputKey::Home | InputKey::End)
  }
  ```
  Update the `InputKey` doc comment: `/// The reply keys in wire order (append only); the panel's layout places the buttons.` In `key_event_for` add:
  ```rust
  InputKey::Backspace => KeyEvent::special(KeyCode::Backspace),
  InputKey::Delete => KeyEvent::special(KeyCode::Delete),
  InputKey::Home => KeyEvent::special(KeyCode::Home),
  InputKey::End => KeyEvent::special(KeyCode::End),
  ```
  `apply_remote_input` needs no change (the four take the generic `InputAction::Key` arm and are not in `is_scroll_or_page`). Grep `InputKey::ALL.len()\|; 12\]` across `crates/` and fix anything that hard-codes twelve outside the gallery layout (that is Task 2).
- [x] **Step 5: Run tests and cross-target checks.** `cargo test -p noriba-messaging`, `cargo test -p noriba-gui --lib remote_input`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 6: Commit, push and create the draft PR.**
  Commit: `feat(messaging): add Backspace, Delete, Home and End to the remote input keys behind a version gate (#452)`
  Push: `git push origin feature/issue-452-remote-backspace-delete`
  Draft PR: `gh pr create --draft --title "Remote terminal view: add Backspace, Delete, Home and End to the reply panel and rearrange its keys (#452)" --body-file -` with a body that starts with `Closes #452.`, links the spec and this plan, and lists the Security Review areas.

### Task 2: Table-driven key layout in two or three rows

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/remote_input_panel.rs` (labels, tables, layout, popover, tests). If the file would pass ~900 lines, move the tables and `place_keys` to a new `crates/noriba-gallery/src/widgets/remote_input_keys_layout.rs`.
- Modify: `crates/noriba-gui/src/widget_tree/draw/remote_input.rs` (pass the new popover field)

**Interfaces:**
- Consumes: the key indices of Global Constraints.
- Produces:
  ```rust
  pub const REMOTE_INPUT_KEY_LABELS: [&str; 16]; // ..., "BS", "Del", "Home", "End"
  /// Indices (wire order) of the keys an older peer cannot take.
  pub const REMOTE_INPUT_EDIT_KEYS: std::ops::Range<usize> = 12..16;
  pub struct RemoteInputPanelLayout { /* as before */ pub keys: [Rect; 16], /* ... */ pub key_rows: usize }
  impl RemoteInputPanelLayout {
      /// A panel at least this wide puts its keys in two rows; a narrower one in three.
      pub const TWO_ROW_MIN_WIDTH_PX: f32 = 520.0;
      pub const fn height_px(key_rows: usize) -> f32; // 156.0 for 2, 192.0 for 3
  }
  pub struct RemoteInputPopover<'a> { /* as before */ pub edit_keys_enabled: bool }
  ```
  `HEIGHT_PX` is removed.

- [x] **Step 1: Write failing tests.** Replace `the_twelve_key_buttons_do_not_overlap_and_sit_in_two_rows` with:
  ```rust
  fn panel(width: f32) -> RemoteInputPanelLayout {
      // A viewport whose 62 % is `width` (or the minimum when narrower).
      let viewport = Rect::new(0.0, 0.0, width / RemoteInputPanelLayout::WIDTH_RATIO, 600.0);
      layout(Rect::new(viewport.width - 100.0, 8.0, 84.0, 28.0), viewport)
  }

  fn apart(a: Rect, b: Rect) -> bool {
      a.right() <= b.x + 0.01 || b.right() <= a.x + 0.01
          || a.bottom() <= b.y + 0.01 || b.bottom() <= a.y + 0.01
  }

  #[test]
  fn the_sixteen_keys_do_not_overlap_at_any_width() {
      for width in [200.0, 360.0, 519.0, 520.0, 744.0, 1600.0] {
          let viewport = Rect::new(0.0, 0.0, width, 600.0);
          let l = layout(Rect::new(width - 100.0, 8.0, 84.0, 28.0), viewport);
          for (i, a) in l.keys.iter().enumerate() {
              assert!(a.width > 0.0 && a.height > 0.0, "key {i} at {width}");
              assert!(inside(*a, l.frame), "key {i} outside at {width}");
              for b in &l.keys[i + 1..] {
                  assert!(apart(*a, *b), "{a:?} overlaps {b:?} at {width}");
              }
              for other in [l.field, l.send, l.close, l.status] {
                  assert!(apart(*a, other), "{a:?} overlaps {other:?} at {width}");
              }
          }
      }
  }

  #[test]
  fn a_panel_of_520_px_has_two_key_rows_and_a_narrower_one_three() {
      let wide = panel(520.0);
      assert_eq!(wide.key_rows, 2);
      assert!((wide.frame.height - 156.0).abs() < 0.01);
      let narrow = panel(519.0);
      assert_eq!(narrow.key_rows, 3);
      assert!((narrow.frame.height - 192.0).abs() < 0.01);
      assert_eq!(panel(360.0).key_rows, 3);
      for l in [wide, narrow] {
          let rows: std::collections::BTreeSet<i32> = l.keys.iter().map(|k| k.y as i32).collect();
          assert_eq!(rows.len(), l.key_rows);
          let last_row = l.keys.iter().map(|k| k.y).fold(0.0, f32::max);
          assert!(l.status.y >= last_row + RemoteInputPanelLayout::KEY_HEIGHT_PX);
      }
  }

  #[test]
  fn pairs_share_a_column_and_ctrl_c_sits_on_the_bottom_row() {
      for l in [panel(744.0), panel(520.0), panel(360.0)] {
          // (upper, lower): Up/Down, PageUp/PageDown, ScrollUp/ScrollDown, Home/Left, End/Right.
          for (upper, lower) in [(0, 1), (8, 9), (10, 11), (14, 2), (15, 3)] {
              assert!((l.keys[upper].x - l.keys[lower].x).abs() < 0.01);
              assert!((l.keys[upper].width - l.keys[lower].width).abs() < 0.01);
              assert!(l.keys[upper].y < l.keys[lower].y);
          }
          let bottom = l.keys.iter().map(|k| k.y).fold(0.0, f32::max);
          assert!((l.keys[7].y - bottom).abs() < 0.01, "Ctrl+C on the bottom row");
          // Ctrl+C is the leftmost key of its row, apart from the erase keys' row.
          assert!(l.keys[7].x <= l.keys[2].x);
          assert!(l.keys[12].y < l.keys[7].y && l.keys[13].y < l.keys[7].y);
      }
  }

  #[test]
  fn every_label_has_room_from_the_minimum_width_up() {
      // Widths the labels need at LabelMd (measured on the #452 mockup).
      const NEED: [f32; 16] = [
          24.0, 24.0, 24.0, 24.0, 46.0, 32.0, 32.0, 52.0, 40.0, 40.0, 62.0, 62.0, 26.0, 32.0, 38.0, 32.0,
      ];
      for l in [panel(360.0), panel(519.0), panel(520.0), panel(744.0)] {
          for (i, key) in l.keys.iter().enumerate() {
              assert!(key.width >= NEED[i], "key {i}: {} < {} at {}", key.width, NEED[i], l.frame.width);
          }
      }
  }
  ```
  `NEED` is a starting point: before relying on it, measure each label once with `UiFonts` (or read the mockup snapshot) and correct the numbers; the test must fail for a real cut label and pass for the tables below.
- [x] **Step 2: Run tests to verify failure.** `cargo test -p noriba-gallery remote_input_panel`: compile errors (`key_rows`, sixteen keys).
- [x] **Step 3: Implement.** Labels: append `"BS", "Del", "Home", "End"`. Tables and placement:
  ```rust
  /// One key row: its column weights (a column no cell covers stays blank)
  /// and its cells as (key index in wire order, first column, columns covered).
  struct KeyRow {
      cols: &'static [f32],
      cells: &'static [(usize, usize, usize)],
  }

  /// Two rows share these columns, so the up / down pairs line up.
  const WIDE_COLS: [f32; 12] = [1.2, 1.2, 1.2, 1.2, 1.7, 0.2, 1.45, 1.0, 1.45, 0.2, 1.5, 2.4];
  const WIDE_ROWS: [KeyRow; 2] = [
      KeyRow {
          cols: &WIDE_COLS,
          // Esc Tab BS Del Enter | Home Up End | PgUp Scroll-up
          cells: &[(5, 0, 1), (6, 1, 1), (12, 2, 1), (13, 3, 1), (4, 4, 1), (14, 6, 1), (0, 7, 1), (15, 8, 1), (8, 10, 1), (10, 11, 1)],
      },
      KeyRow {
          cols: &WIDE_COLS,
          // Ctrl+C (two columns) | Left Down Right | PgDn Scroll-down
          cells: &[(7, 0, 2), (2, 6, 1), (1, 7, 1), (3, 8, 1), (9, 10, 1), (11, 11, 1)],
      },
  ];

  const NARROW_COLS: [f32; 8] = [1.9, 0.2, 1.4, 0.95, 1.4, 0.2, 1.45, 2.3];
  const NARROW_ROWS: [KeyRow; 3] = [
      KeyRow {
          cols: &[1.2, 1.2, 1.2, 1.2, 1.7],
          cells: &[(5, 0, 1), (6, 1, 1), (12, 2, 1), (13, 3, 1), (4, 4, 1)],
      },
      KeyRow {
          cols: &NARROW_COLS,
          cells: &[(14, 2, 1), (0, 3, 1), (15, 4, 1), (8, 6, 1), (10, 7, 1)],
      },
      KeyRow {
          cols: &NARROW_COLS,
          cells: &[(7, 0, 1), (2, 2, 1), (1, 3, 1), (3, 4, 1), (9, 6, 1), (11, 7, 1)],
      },
  ];

  /// The sixteen key rects in wire order for `rows`, the first row at `top`.
  fn place_keys(rows: &[KeyRow], inner_x: f32, inner_w: f32, top: f32) -> [Rect; 16] {
      // One unit for every row, so a key keeps its size from row to row.
      let unit = rows
          .iter()
          .map(|row| {
              let gaps = RemoteInputPanelLayout::KEY_GAP_PX * (row.cols.len() - 1) as f32;
              (inner_w - gaps).max(0.0) / row.cols.iter().sum::<f32>()
          })
          .fold(RemoteInputPanelLayout::KEY_UNIT_MAX_PX, f32::min);
      let mut keys = [Rect::default(); 16];
      let mut y = top;
      for row in rows {
          let mut starts = Vec::with_capacity(row.cols.len());
          let mut x = inner_x;
          for weight in row.cols {
              starts.push((x, unit * weight));
              x += unit * weight + RemoteInputPanelLayout::KEY_GAP_PX;
          }
          for &(key, first, span) in row.cells {
              let (x0, _) = starts[first];
              let (x1, w1) = starts[first + span - 1];
              keys[key] = Rect::new(x0, y, x1 + w1 - x0, RemoteInputPanelLayout::KEY_HEIGHT_PX);
          }
          y += RemoteInputPanelLayout::KEY_HEIGHT_PX + RemoteInputPanelLayout::ROW_GAP_PX;
      }
      keys
  }
  ```
  In `new`: `let key_rows = if width >= Self::TWO_ROW_MIN_WIDTH_PX { 2 } else { 3 };`, `let height = Self::height_px(key_rows).min(viewport.height).max(0.0);`, `keys = place_keys(if key_rows == 2 { &WIDE_ROWS } else { &NARROW_ROWS }, inner_x, inner_w, row2_y)`, the status row at `row2_y + (KEY_HEIGHT_PX + ROW_GAP_PX) * key_rows as f32`. Delete `ROW1_WEIGHTS` / `ROW2_WEIGHTS` and `HEIGHT_PX`; add
  ```rust
  pub const fn height_px(key_rows: usize) -> f32 {
      Self::PAD_PX * 2.0 + Self::FIELD_HEIGHT_PX + Self::ROW_GAP_PX
          + (Self::KEY_HEIGHT_PX + Self::ROW_GAP_PX) * key_rows as f32
          + Self::STATUS_HEIGHT_PX
  }
  ```
  Add a unit test that every index 0..16 appears exactly once in `WIDE_ROWS` and in `NARROW_ROWS`. Popover: add `edit_keys_enabled`; in `draw`, a key whose index is in `REMOTE_INPUT_EDIT_KEYS` uses `self.edit_keys_enabled`, the others `self.keys_enabled`. Update the module's doc comment and the label constant's comment (no "button order" claim: `keys` and the labels are in wire order; the tables place them). In `noriba-gui`'s `draw/remote_input.rs` pass `edit_keys_enabled: view.keys_enabled` for now (Task 4 replaces it with the view's own field) so the workspace builds.
- [x] **Step 4: Run tests and checks.** `cargo test -p noriba-gallery`, `cargo test -p noriba-gui --lib remote_input` (a GUI test that reads a key rect by wire index still passes; fix any that assumed a row by index), `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, post the review verdict to the PR.**
  Commit: `feat(gallery): place the reply panel's sixteen keys from tables in two or three rows (#452)`
  Review comment: `gh pr comment <PR> --body "Task 2 review: <verdict and findings>"`.

### Task 3: Gallery samples, removal of the mockup, and the look gate

**Files:**
- Modify: `crates/noriba-gallery/src/viewer/remote_input_section.rs`
- Delete: `crates/noriba-gallery/src/viewer/remote_key_layout_mockup.rs`
- Modify: `crates/noriba-gallery/src/viewer/mod.rs`, `crates/noriba-gallery/src/viewer/widget_sections.rs` (drop the mockup's `mod`, `use`, height term and draw call)

**Interfaces:**
- Consumes: `RemoteInputPanelLayout`, `RemoteInputPopover.edit_keys_enabled` (Task 2).

- [x] **Step 1: Write the failing test.** In the section's tests, replace `the_panel_fits_inside_every_sample_card` with a loop over every sample's card size that asserts the panel's frame is inside its card and that the samples include one layout with `key_rows == 2` and one with `key_rows == 3`.
- [x] **Step 2: Run it to verify failure.** `cargo test -p noriba-gallery remote_input_section`.
- [x] **Step 3: Implement.** Give each sample its own card width and height (a sample struct with `note`, `header`, `card_w`, `card_h`, `panel`): keep the four existing states on a wide card (900 x 240, panel 558 px, two rows) and add `5. narrow card: three key rows` (560 x 260, panel 360 px) and `6. peer older than v1.1.0: BS / Del / Home / End disabled` (`edit_keys_enabled: false`, status `BS / Del / Home / End need v1.1.0+`, `StatusTone::Waiting`). `OpenPanel` gains `edit_enabled: bool`. Recompute `MAX_HEIGHT` and the caption (`Remote reply panel — closed | sent | composing | old peer | three rows | no edit keys`). Remove the mockup file and its four references.
- [x] **Step 4: Run tests and checks.** `cargo test -p noriba-gallery`, `cargo check-win`, `cargo check-mac`. Render once and read the widgets page: `cargo run -p noriba-gallery -- --snapshot <scratch dir>`; no label may be cut in samples 2-6.
- [x] **Step 5: Commit, push, post the review verdict to the PR.**
  Commit: `feat(gallery): show the reply panel in two and three key rows and with disabled edit keys, drop the mockup (#452)`
- [x] **Step 6: Look gate (human).** Ask 洋一郎さん to run `cargo run -p noriba-gallery` on this branch and look at the remote reply panel samples on the Widgets page. Wait for the answer; do not start Phase 2 before it. Pixel baselines change here: they are blessed on both OSes at Gate 1 (`cargo xtask qa bless`, never `--help`), not in this task.

---

## Phase 2: GUI Integration

### Task 4: The viewing side refuses, greys and explains the edit keys for an older peer

**Files:**
- Modify: `crates/noriba-gui/src/state/remote_input.rs` (`edit_keys_supported`)
- Modify: `crates/noriba-gui/src/app/remote_input_panel.rs` (`send_remote_input_action` gate)
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`RemoteInputPanelView.edit_keys_enabled`)
- Modify: `crates/noriba-gui/src/widget_tree/remote_input.rs` (view field, `status_label` third argument and its unit test)
- Modify: `crates/noriba-gui/src/widget_tree/draw/remote_input.rs` (popover field, per-key hover)
- Modify: `crates/noriba-gui/src/app/tests/remote_input_panel.rs` (only: make `peer`, `setup`, `panel_open`, `click`, `hit_centre`, `panel_view`, `key`, `field` `pub(super)`)
- Create: `crates/noriba-gui/src/app/tests/remote_input_edit_keys.rs`; Modify: `crates/noriba-gui/src/app/tests/mod.rs` (`mod remote_input_edit_keys;`)
- Modify: `crates/noriba-gui/tests/dispatch_matrix.rs` (one more `RemoteInputKey` row)

**Interfaces:**
- Consumes: `InputKey::is_edit`, `supports_edit_keys` (Task 1); `RemoteInputPopover.edit_keys_enabled`, `REMOTE_INPUT_KEY_LABELS` (Task 2).
- Produces:
  ```rust
  /// Whether the panel's peer takes Backspace, Delete, Home and End (v1.1.0+).
  pub fn edit_keys_supported(remote: &RemoteHub, panel: &RemoteInputPanel) -> bool;
  pub fn status_label(blocked: Option<ReplyBlocked>, last: Option<ReplyStatus>, edit_keys: bool) -> Option<StatusLabel>;
  pub struct RemoteInputPanelView { /* as before */ pub edit_keys_enabled: bool }
  ```

- [x] **Step 1: Write failing tests** in `remote_input_edit_keys.rs` (helpers from `super::remote_input_panel`):
  ```rust
  const EDIT: [InputKey; 4] = [InputKey::Backspace, InputKey::Delete, InputKey::Home, InputKey::End];

  fn set_version(app: &mut App, v: &str) {
      app.state_mut().remote.peer_mut(&peer()).unwrap().app_version = v.into();
  }

  fn sent_keys(app: &App) -> Vec<InputAction> {
      app.test_remote_input_sends().into_iter().map(|s| s.3).collect()
  }

  #[test]
  fn clicking_an_edit_key_button_sends_that_key_once() {
      let (mut app, rid, _inbox) = setup();
      set_version(&mut app, "1.1.0");
      panel_open(&mut app, rid);
      for key in EDIT {
          app.render().unwrap();
          let at = hit_centre(&app, &WidgetId::RemoteInputKey(key));
          click(&mut app, at);
      }
      assert_eq!(sent_keys(&app), EDIT.map(InputAction::Key).to_vec());
  }

  #[test]
  fn an_older_peer_gets_no_edit_key_but_still_the_other_keys() {
      let (mut app, rid, _inbox) = setup();
      set_version(&mut app, "1.0.0");
      panel_open(&mut app, rid);
      app.render().unwrap();
      let view = panel_view(&app);
      assert!(view.keys_enabled && !view.edit_keys_enabled);
      assert_eq!(view.status.map(|s| s.text()).as_deref(), Some("BS / Del / Home / End need v1.1.0+"));
      for key in EDIT {
          let at = hit_centre(&app, &WidgetId::RemoteInputKey(key));
          click(&mut app, at);
          assert!(!app.send_remote_input_key(key));
      }
      assert!(sent_keys(&app).is_empty());
      // Refusing an edit key is not a failed send: the status line keeps the hint.
      assert_eq!(app.state().remote_input.as_ref().unwrap().last_result, None);
      let at = hit_centre(&app, &WidgetId::RemoteInputKey(InputKey::Down));
      click(&mut app, at);
      assert_eq!(sent_keys(&app), vec![InputAction::Key(InputKey::Down)]);
  }

  #[test]
  fn the_hint_gives_way_to_a_block_and_to_the_last_result() {
      // status_label(Some(OldPeer), None, false) -> the v0.5.17 text;
      // status_label(None, Some(Delivered), false) -> "Delivered";
      // status_label(None, None, false) -> the hint, tone Waiting;
      // status_label(None, None, true) -> None.
  }

  #[test]
  fn the_keyboards_own_edit_keys_still_edit_the_field_and_send_nothing() {
      // Regression guard (passes before the change): with the field focused and
      // "abc" typed, VK_HOME / VK_END move the caret, VK_BACK / VK_DELETE remove
      // a character, and test_remote_input_sends() stays empty.
  }

  #[test]
  fn every_key_has_a_label_and_a_hit_rect() {
      let (mut app, rid, _inbox) = setup();
      set_version(&mut app, "1.1.0");
      panel_open(&mut app, rid);
      app.render().unwrap();
      assert_eq!(REMOTE_INPUT_KEY_LABELS.len(), InputKey::ALL.len());
      let labels = ["↑", "↓", "←", "→", "Enter", "Esc", "Tab", "Ctrl+C", "PgUp", "PgDn", "Scroll ▲", "Scroll ▼", "BS", "Del", "Home", "End"];
      for (key, label) in InputKey::ALL.into_iter().zip(labels) {
          assert_eq!(REMOTE_INPUT_KEY_LABELS[InputKey::ALL.iter().position(|k| *k == key).unwrap()], label);
          assert!(app.test_widget_rect_px(&WidgetId::RemoteInputKey(key)).is_some(), "{key:?}");
      }
  }
  ```
  Write the two commented tests out in full, with the same assertions the comments name. In `dispatch_matrix.rs` add the row `(WidgetId::RemoteInputKey(InputKey::Backspace), RemoteInputAction::Key(InputKey::Backspace))` beside the `CtrlC` one (line 196).
- [x] **Step 2: Run tests to verify failure.** `cargo test -p noriba-gui --lib remote_input_edit_keys` (compile errors on `edit_keys_enabled` and the third `status_label` argument; after stubbing, the older-peer test fails because the key is sent).
- [x] **Step 3: Implement.**
  `state/remote_input.rs`:
  ```rust
  pub fn edit_keys_supported(remote: &RemoteHub, panel: &RemoteInputPanel) -> bool {
      remote
          .get(panel.tid)
          .and_then(|t| remote.peer(&t.peer))
          .is_some_and(|p| noriba_messaging::mirror::supports_edit_keys(&p.app_version))
  }
  ```
  `send_remote_input_action`, right after the `remote_input_blocked` check:
  ```rust
  // An edit key the peer would not decode is never sent (#452).
  if let InputAction::Key(key) = &action
      && key.is_edit()
      && !self
          .state
          .remote_input
          .as_ref()
          .is_some_and(|p| edit_keys_supported(&self.state.remote, p))
  {
      return false;
  }
  ```
  `widget_tree/remote_input.rs`: compute `let edit_keys = edit_keys_supported(&state.remote, state.remote_input.as_ref()?);` before the mutable borrow, set `edit_keys_enabled: keys_enabled && edit_keys`, call `status_label(blocked, panel.last_result, edit_keys)`; in `status_label` turn the `(None, None) => return None` arm into: the hint `("BS / Del / Home / End need v1.1.0+", StatusTone::Waiting)` when `!edit_keys`, else `return None`. `draw/remote_input.rs`: pass `edit_keys_enabled: view.edit_keys_enabled`; the hover overlay's `enabled` for `WidgetId::RemoteInputKey(key)` is `if key.is_edit() { view.edit_keys_enabled } else { view.keys_enabled }`. Fix the other callers of `status_label` and `RemoteInputPanelView { .. }` literals (Grep both names across `crates/`, tests included: `widget_tree/draw/tests.rs`, `tests/macos_events/remote_input.rs`, `tests/ime_modal_smoke.rs`).
- [x] **Step 4: Run tests and checks.** `cargo test -p noriba-gui --lib remote_input`, `cargo test -p noriba-gui --test dispatch_matrix`, `cargo check-win`, `cargo check-mac`, `cargo clippy --workspace --all-targets -- -D warnings`.
- [x] **Step 5: Commit, push, post the review verdict to the PR.**
  Commit: `feat(gui): send the reply panel's edit keys only to a peer that takes them and grey them otherwise (#452)`

### Task 5: Documents, ADR note and QA manifest

**Files:**
- Modify: `.agents/rules/invariants.md` ("Remote Input", "Remote Scrollback": sixteen keys, `supports_edit_keys` >= 1.1.0, the four acknowledge a wait, the buttons' places come from the layout tables, the wire order is append-only)
- Modify: `docs/guide/en/messaging.md`, `docs/guide/ja/messaging.md` (the key buttons: sixteen keys, two rows from 520 px and three under it, the four need v1.1.0+ on the other PC, one click one key, the keyboard's own keys edit the field)
- Modify: `docs/adr/0004-gui-sends-replies-to-remote-terminals.md` (one "Later changes" item dated 2026-12-29, linking the spec)
- Modify: `docs/qa/messaging.toml` (new items through the `noriba-qa-manifest` skill; version `1.1.0`, tentative)

- [x] **Step 1:** Update the three document groups. English guide first, then the Japanese one with the same content.
- [x] **Step 2:** Invoke `noriba-qa-manifest`: register the wire (append-only order, gate), the publisher (bytes, wait acknowledged, refusals unchanged), the viewing side (send once, older peer, hint, keyboard unchanged) and the layout (rows by width, pairs aligned, Ctrl+C on the bottom row, no cut label) with the tests of Tasks 1, 2 and 4 as proof.
- [x] **Step 3:** `cargo xtask qa lint` and `cargo xtask qa run --gates lint,build,test,link` (run no WebView test beside it; read the real exit code, not a pipe's).
- [x] **Step 4: Commit, push, post the review verdict to the PR.**
  Commit: `docs: describe the reply panel's sixteen keys and add their QA items (#452)`

### Task 6: Look at it in the app (two PCs)

**Files:** none.

- [ ] **Step 1:** On two PCs of one LAN (Windows and macOS when both are at hand; ask 洋一郎さん which hosts to use before touching another one), build this branch and start each with its own profile: `NORIBA_DEV_PROFILE=<absolute folder> cargo run -p noriba-gui`. Give both the same project name and passcode, and join a terminal on PC B with its screen shared (`noriba-cli msg join --role b --auto-enter`).
- [ ] **Step 2:** On PC A open B's terminal and its reply panel. Expected, one line each:
  - A wide window: two key rows, laid out as in the spec's section 5.3; no label cut.
  - Narrow the window until the terminal card is under about 840 px: three key rows, Ctrl+C at the bottom left, the panel 36 px taller and still inside the card.
  - On PC B's own keyboard type `echo hello` at the prompt and do not press Enter (the panel's Send always adds an Enter, so the text is typed on B). On PC A click `BS` three times: B shows `echo he`.
  - Click `Home`, then `Del`: the first character goes (`cho he`); click `End`: the cursor is at the end.
  - The keyboard's Backspace with the field focused edits the field only; B's prompt does not change.
  - Each click sends one key; holding the mouse button sends nothing more.
- [ ] **Step 3:** If an installed v1.0.0 is at hand as PC B: the four buttons are grey, the status line reads `BS / Del / Home / End need v1.1.0+`, and the other twelve keys work. If none is at hand, say so in the PR instead of claiming it.
- [ ] **Step 4:** Post what was seen (per OS, per item) as a PR comment, then hand over to `noriba-doc-sync` / `noriba-release-gate` (version bump before the tag; the `noriba-messaging` skill text that lists the keys a joined terminal can receive is updated and synced to the dotfiles at release).

---

## Review Focus

- Wire: the first twelve discriminants unchanged; nothing sends an edit key without `supports_edit_keys` (Grep `InputAction::Key` send sites: `remote_input_panel.rs`, `input/remote_scroll.rs`).
- Integration tests that touch the panel or `InputKey`: `tests/dispatch_matrix.rs`, `tests/macos_events/remote_input.rs`, `tests/ime_modal_smoke.rs`, `widget_tree/draw/tests.rs`, `widget_tree/build*_tests.rs` (Grep `RemoteInputPanelView`, `REMOTE_INPUT_KEY_LABELS`, `keys[`, `HEIGHT_PX`).
- macOS: `tests_macos` replaces `tests` in the QA manifests; the panel's partial-frame rule (a panel change forces a full frame) still holds with the taller three-row panel.
- File sizes after the change (`remote_input_panel.rs` in the gallery, the new test file).
