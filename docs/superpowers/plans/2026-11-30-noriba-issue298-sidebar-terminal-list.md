# Per-terminal sidebar list Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `noriba-cli list set` fills a per-terminal list shown in the lower part of the sidebar panel; a row click opens its target in that terminal's viewer and the row's button inserts the target text into the terminal's input without Enter.

**Architecture:** The row types and their checks live in the pure crate `noriba-viewer` (`list` module) so the CLI and the GUI validate with the same code. The CLI reads tab-separated rows from stdin and sends one `IpcRequest::ListSet`; the GUI keeps the rows in `AppState.lists` (`ListHub`, keyed by terminal, never saved). A new gallery widget `SidebarListPane` owns the pane geometry; the `Sidebar` card splits the panel slot between `SidebarPanel` (unchanged inside) and the pane. A row click goes through the existing link probe (`spawn_link_probe` -> `finish_link_job`) or `route_web_link`; the insert button uses `sanitize_content` + `paste_into(tid, text, false)`.

**Tech Stack:** Rust; crates `noriba-viewer` (serde), `noriba-gallery`, `noriba-gui` (app + `noriba-cli` bin). No new dependency, no OS-specific code, no `unsafe`.

**Spec:** [`docs/superpowers/specs/2026-11-30-noriba-issue298-sidebar-terminal-list-design.md`](../specs/2026-11-30-noriba-issue298-sidebar-terminal-list-design.md)

**Security Review:** Required (Areas: IPC, PTY input, path resolution, in-app browser). Audit criteria (spec §4), each owned by a task below:

1. Text inserted from a list never holds ESC, C0, DEL, C1 or the bracketed-paste close sequence (Task 1 refuses, Task 7 sanitizes again).
2. A target with a line break is refused; the button never runs a command on a terminal without bracketed paste (Task 1, Task 7).
3. A row click opens only the canonical path the probe returned; UNC, device paths, packages and missing paths end as a terminal link does (Task 7).
4. Only `http` / `https` URLs are accepted; an IDN host always confirms (Task 1, Task 7).
5. No request can set another terminal's list (Task 2, Task 4).
6. A request over a limit changes nothing (Task 1, Task 2, Task 4).

**Issue / Branch:** #298, `feature/issue-298-sidebar-terminal-list`

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. No OS-specific code and no `unsafe` in this change.
- Single-line English commit messages and English comments. Preserve existing comments and docstrings unless a step replaces them.
- Source file size limit: ~1,000 lines (#77). Do not add code to `crates/noriba-gui/src/app/input/router.rs` (988 lines) or `crates/noriba-viewer/src/link.rs` (989 lines). `crates/noriba-gui/tests/input_router.rs` is 1,213 lines: new tests go to new files.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` must pass.
- Never `#[allow(...)]` a warning away.
- Tests are hermetic: no real shell, no user profile, no network. Every spawned `noriba-cli` child is killed when a test fails (use the kill-on-drop guard of `tests/noriba_cli_msg_stdin.rs`).
- No colour emoji in any draw path; glyphs come from `IconName` (Material Symbols).
- The page title and URL of the in-app browser never appear in the sidebar (invariants §18 "No Leaks"): the pane shows the label only, and no tooltip shows a row's URL.
- Do not touch a process named `noriba.exe`; it is the maintainer's running app.
- Run `cargo test` for one target at a time while iterating; the whole-workspace run belongs to the final check. Do not run WebView tests in parallel with `cargo xtask qa run`.

## Deviations from the spec (decided while planning; the spec is updated in Task 5's commit)

- The row button and the heading's close button are `IconButton` at `IconButtonSize::Sm` (28 DIP, the existing size), not 24 DIP; the heading band of the pane is 28 DIP so the close button fits. Rows stay 28 DIP.
- The insert button draws `IconName::Terminal`, the close button `IconName::Close`. No new icon is added.
- The pane's row and button ids carry the list revision (`SidebarListRow(rev, index)`), which is how "the action carries the index and `rev`" (spec §5.5) is done.

## Amendment 1 (2026-11-30): rows wrap to at most three lines, elided in the middle

Decided by the maintainer after looking at the Task 5 showcase: one line holds too few characters to tell rows apart. Spec §5.4 is updated. Where this section and a task below disagree, this section wins.

- **Row text**: monospace `TextStyle::LabelMd` (the family of the terminal rows), wrapped at the cell limit (a wide character is two cells; no word-boundary search; no font measurement), at most `MAX_LABEL_LINES = 3` lines. A label that needs more keeps its head and its tail around ONE `…`: line 1 is filled from the head, line 3 from the tail, line 2 is the head's continuation + `…` + the text just before line 3's tail. No per-kind rule: `ListPaneRow.truncate` and the `TruncateMode::Start` / `End` choice are removed everywhere (Task 5 and Task 6).
- **Pure function** (gallery, next to the pane): `pub fn wrap_label(label: &str, max_cells: usize) -> Vec<String>`; 1..=3 lines for a non-empty label; the cells of every line are `<= max_cells`; a label that fits in three lines is returned unchanged when the lines are concatenated; an elided label's concatenation starts with the label's first characters, ends with its last characters and holds exactly one `…`.
- **Cells per line**: from the label area's width (`inner_width - LABEL_PAD_X - BUTTON_PX`) and the monospace advance of `LabelMd` (size x (0.6 + letter spacing)), minus one cell of safety margin; at least 1.
- **Row height**: `row_height(lines) = max(BUTTON_PX, 2 * ROW_PAD_Y + lines * LabelMd line height)` with `ROW_PAD_Y = 6.0`, so one line is 28 DIP, two 44, three 60. Rows have different heights: `row_rect(i)` is cumulative, and `content_height` / `height_for` / `max_scroll` take the rows and the pane width, not a row count.
- **Insert button**: the 28 DIP square at the top right of its row (the first line's band), whatever the row's height.
- **Drawing**: each line is one `Text` with `TruncateMode::None`, inside the pane's clip.
- **Hardening from the Task 5 quality review (Round 1)**: `draw` clips everything to the pane rect and draws nothing for a zero or non-finite size; `height_for` and `Sidebar::with_list` never produce a negative or NaN height; a button rect never leaves its row / heading (`min(BUTTON_PX, width)`).
- **Task 6**: `SidebarListNode.rows` is `Vec<String>` (the labels); the gallery pane wraps them for its placed width in both the build and the draw, so the two agree. Test 1 of Task 6 Step 1 asserts labels, not truncation modes.
- **Task 8**: `LIST_WHEEL_PX = 3.0 * (SidebarListPane::row_height(1) + SidebarListPane::ROW_GAP_PX)`. The row tooltip (the full label) is what shows an elided label in full.
- **Task 9**: the pixel scene uses one short label, one that takes two lines and one long enough to be elided.

## Review Focus

- Every exhaustive `match` on `IpcRequest` compiles and routes the two new variants: `App::dispatch_ipc_request` and `App::answer_messaging_request` (`app/messaging.rs`), `App::answer_ipc_request` (`app/viewer.rs`), `IpcRequest::reply_secs`. Find them with `grep -rn "IpcRequest::" crates/noriba-gui/src crates/noriba-viewer/src`.
- Every site that builds or fully destructures `WidgetNode::Sidebar { .. }` gets the new `list` field: `widget_tree/build.rs`, `widget_tree/draw/sidebar.rs` (2 sites), `widget_tree/draw/tests.rs`, `widget_tree/build_sidebar_tests.rs`, `app/badges.rs`, `app/badges_tests.rs`, `app/sidebar.rs`, `app/tests/{browser_redaction,sidebar_elsewhere,sidebar_motion}.rs`, `tests/{attention_pipeline,bell_app_dispatch}.rs`. Find them with `grep -rn "WidgetNode::Sidebar {" crates/noriba-gui`.
- Every `match` on `LinkOrigin` handles `LinkOrigin::List`: `browser/link_route.rs`. Find them with `grep -rn "LinkOrigin::" crates/noriba-gui/src`.
- `widget_id_to_action` (`dispatch.rs`) is exhaustive over `WidgetId`: the three new ids map to actions. `tests/dispatch_matrix.rs` and `tests/sidebar_hits.rs` still pass.
- `usage/tests.rs`: `GROUPS` has four groups and `command_lookup_finds_every_row_and_nothing_else` counts `Group::List` as 2; every help line fits 80 columns; `args/help_tests.rs` (`table_and_parser_agree`) covers the two new rows.
- A sidebar without a list is pixel-identical to today: `Sidebar::panel_rect()` is the full slot, no pane node, no new hit target. The existing pixel scenes are not re-blessed.
- A collapsed sidebar builds no pane and no pane hit target; the list itself survives a collapse.
- The existing end-to-end CLI tests (`tests/noriba_cli.rs`, `tests/noriba_cli_msg_stdin.rs`, `tests/noriba_cli_terminal.rs`) pass unchanged.
- No list data is written to `workspace.toml` (`state/persist.rs` is not touched) and none is sent to remote peers (`mirror_publish.rs` is not touched).

---

## Phase 1: Row types, protocol and state

### Task 1: `noriba_viewer::list` (row types, limits, checks)

**Files:**
- Create: `crates/noriba-viewer/src/list.rs`
- Modify: `crates/noriba-viewer/src/lib.rs` (add `pub mod list;` after `pub mod link;`)

**Interfaces:**
- Produces:
  ```rust
  pub const MAX_ROWS: usize = 200;
  pub const MAX_LABEL_CHARS: usize = 200;
  pub const MAX_TITLE_CHARS: usize = 60;
  pub const MAX_INSERT_CHARS: usize = 2048;

  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  pub struct ListRow { pub label: String, pub insert: String, pub open: ListOpen }

  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(tag = "kind", rename_all = "lowercase")]
  pub enum ListOpen {
      File { path: PathBuf, #[serde(default, skip_serializing_if = "Option::is_none")] line: Option<u32> },
      Url { url: String },
  }

  pub enum TextError { Empty, TooLong(usize), Hidden }
  pub enum ListError { TooManyRows(usize), Title(TextError), Label(usize, TextError), Target(usize, TextError), RelativePath(usize), Url(usize) }
  pub fn check_text(text: &str, max_chars: usize) -> Result<(), TextError>;
  pub fn validate(title: Option<&str>, rows: &[ListRow]) -> Result<(), ListError>;
  ```
  `ListError` implements `Display`; the row number in a message is 1-based and no message echoes a label, a path or a URL.

- [x] **Step 1: Write the failing tests** at the bottom of the new `list.rs` (create the file with only the test module and `use super::*;`).

  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;

      fn abs(name: &str) -> PathBuf {
          if cfg!(windows) {
              PathBuf::from(format!(r"C:\w\{name}"))
          } else {
              PathBuf::from(format!("/w/{name}"))
          }
      }

      fn file_row(label: &str) -> ListRow {
          ListRow {
              label: label.into(),
              insert: "docs/a.md".into(),
              open: ListOpen::File { path: abs("a.md"), line: None },
          }
      }

      #[test]
      fn a_plain_list_passes() {
          let rows = vec![
              file_row("a.md"),
              ListRow {
                  label: "#12 Fix the bug".into(),
                  insert: "https://example.com/i/12".into(),
                  open: ListOpen::Url { url: "https://example.com/i/12".into() },
              },
          ];
          assert_eq!(validate(Some("Open issues"), &rows), Ok(()));
          assert_eq!(validate(None, &[]), Ok(()));
      }

      #[test]
      fn text_is_refused_when_empty_too_long_or_hidden() {
          assert_eq!(check_text("", 5), Err(TextError::Empty));
          assert_eq!(check_text("   ", 5), Err(TextError::Empty));
          assert_eq!(check_text("abcdef", 5), Err(TextError::TooLong(5)));
          assert_eq!(check_text("日本語の題", 5), Ok(()));
          for bad in ["a\x1bb", "a\nb", "a\rb", "a\tb", "a\x7fb", "a\u{9b}b", "a\u{202e}b"] {
              assert_eq!(check_text(bad, 50), Err(TextError::Hidden), "{bad:?}");
          }
      }

      #[test]
      fn each_limit_names_the_row_and_changes_nothing_else() {
          let many: Vec<ListRow> = (0..=MAX_ROWS).map(|_| file_row("x")).collect();
          assert_eq!(validate(None, &many), Err(ListError::TooManyRows(MAX_ROWS + 1)));
          let long = "x".repeat(MAX_LABEL_CHARS + 1);
          assert_eq!(
              validate(None, &[file_row("ok"), file_row(&long)]),
              Err(ListError::Label(2, TextError::TooLong(MAX_LABEL_CHARS)))
          );
          let mut row = file_row("ok");
          row.insert = "a\x1b[201~b".into();
          assert_eq!(validate(None, &[row]), Err(ListError::Target(1, TextError::Hidden)));
          assert_eq!(
              validate(Some(&"t".repeat(MAX_TITLE_CHARS + 1)), &[]),
              Err(ListError::Title(TextError::TooLong(MAX_TITLE_CHARS)))
          );
      }

      #[test]
      fn a_relative_path_and_a_bad_url_are_refused() {
          let mut row = file_row("ok");
          row.open = ListOpen::File { path: PathBuf::from("docs/a.md"), line: None };
          assert_eq!(validate(None, &[row]), Err(ListError::RelativePath(1)));
          for url in ["ftp://example.com/", "javascript:alert(1)", "https://u:p@example.com/", ""] {
              let row = ListRow {
                  label: "x".into(),
                  insert: "x".into(),
                  open: ListOpen::Url { url: url.into() },
              };
              assert_eq!(validate(None, &[row]), Err(ListError::Url(1)), "{url:?}");
          }
      }

      #[test]
      fn messages_are_one_based_and_never_echo_the_content() {
          let text = ListError::Label(3, TextError::TooLong(200)).to_string();
          assert_eq!(text, "row 3: the label is too long (200 characters at most)");
          assert_eq!(
              ListError::Target(1, TextError::Hidden).to_string(),
              "row 1: the target has a hidden or control character"
          );
          assert_eq!(
              ListError::TooManyRows(201).to_string(),
              "too many rows (201; 200 at most)"
          );
          assert_eq!(ListError::RelativePath(2).to_string(), "row 2: the file path is not absolute");
          assert_eq!(ListError::Url(2).to_string(), "row 2: the URL is not an http or https address");
          assert_eq!(ListError::Title(TextError::Empty).to_string(), "the title is empty");
      }

      #[test]
      fn a_row_round_trips_through_json() {
          let row = ListRow {
              label: "a".into(),
              insert: "a.md:3".into(),
              open: ListOpen::File { path: abs("a.md"), line: Some(3) },
          };
          let json = serde_json::to_string(&row).unwrap();
          assert!(json.contains(r#""kind":"file""#), "{json}");
          assert_eq!(serde_json::from_str::<ListRow>(&json).unwrap(), row);
          let no_line = serde_json::to_string(&file_row("a")).unwrap();
          assert!(!no_line.contains("line"), "{no_line}");
      }
  }
  ```

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-viewer list::`
  Expected: does not compile (`ListRow`, `validate` not found).

- [x] **Step 3: Implement** above the test module.

  ```rust
  //! #298: the rows of a terminal's sidebar list. `noriba-cli list set` builds
  //! them and noriba checks them again with the same code, so a request that
  //! did not come from the CLI is held to the same limits.

  use std::fmt;
  use std::path::PathBuf;

  use serde::{Deserialize, Serialize};

  use crate::link::has_hidden_format_char;
  use crate::web::WebUrl;

  /// Most rows of one list.
  pub const MAX_ROWS: usize = 200;
  /// Most characters of a row's label.
  pub const MAX_LABEL_CHARS: usize = 200;
  /// Most characters of the list's title.
  pub const MAX_TITLE_CHARS: usize = 60;
  /// Most characters of the text a row's button inserts.
  pub const MAX_INSERT_CHARS: usize = 2048;

  /// One row: what is shown, what the button types, and what a click opens.
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  pub struct ListRow {
      pub label: String,
      /// The target as the feeder wrote it; what the insert button types.
      pub insert: String,
      pub open: ListOpen,
  }

  /// What a click on a row opens.
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(tag = "kind", rename_all = "lowercase")]
  pub enum ListOpen {
      /// An absolute path, and the line to show when one was given.
      File {
          path: PathBuf,
          #[serde(default, skip_serializing_if = "Option::is_none")]
          line: Option<u32>,
      },
      Url { url: String },
  }

  /// Why one text was refused.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum TextError {
      Empty,
      /// Longer than this many characters.
      TooLong(usize),
      /// A control character or a hidden format character (bidi and the like).
      Hidden,
  }

  /// Why a list was refused. Row numbers are 1-based. No variant carries the
  /// content: a label, path or URL may hold a secret.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum ListError {
      TooManyRows(usize),
      Title(TextError),
      Label(usize, TextError),
      Target(usize, TextError),
      RelativePath(usize),
      Url(usize),
  }

  fn text_reason(what: &str, e: TextError) -> String {
      match e {
          TextError::Empty => format!("the {what} is empty"),
          TextError::TooLong(max) => format!("the {what} is too long ({max} characters at most)"),
          TextError::Hidden => format!("the {what} has a hidden or control character"),
      }
  }

  impl fmt::Display for ListError {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          match *self {
              ListError::TooManyRows(n) => write!(f, "too many rows ({n}; {MAX_ROWS} at most)"),
              ListError::Title(e) => f.write_str(&text_reason("title", e)),
              ListError::Label(row, e) => write!(f, "row {row}: {}", text_reason("label", e)),
              ListError::Target(row, e) => write!(f, "row {row}: {}", text_reason("target", e)),
              ListError::RelativePath(row) => write!(f, "row {row}: the file path is not absolute"),
              ListError::Url(row) => {
                  write!(f, "row {row}: the URL is not an http or https address")
              }
          }
      }
  }

  /// A text shown in the sidebar or typed into a terminal: not blank, at most
  /// `max_chars` characters, and free of control characters (TAB, CR and LF
  /// included: a row is one line) and hidden format characters.
  pub fn check_text(text: &str, max_chars: usize) -> Result<(), TextError> {
      if text.trim().is_empty() {
          return Err(TextError::Empty);
      }
      if text.chars().count() > max_chars {
          return Err(TextError::TooLong(max_chars));
      }
      if text.chars().any(char::is_control) || has_hidden_format_char(text) {
          return Err(TextError::Hidden);
      }
      Ok(())
  }

  /// Check a whole list. Nothing is trimmed or repaired: a list is taken as
  /// it is or refused as a whole.
  pub fn validate(title: Option<&str>, rows: &[ListRow]) -> Result<(), ListError> {
      if rows.len() > MAX_ROWS {
          return Err(ListError::TooManyRows(rows.len()));
      }
      if let Some(title) = title {
          check_text(title, MAX_TITLE_CHARS).map_err(ListError::Title)?;
      }
      for (i, row) in rows.iter().enumerate() {
          let n = i + 1;
          check_text(&row.label, MAX_LABEL_CHARS).map_err(|e| ListError::Label(n, e))?;
          check_text(&row.insert, MAX_INSERT_CHARS).map_err(|e| ListError::Target(n, e))?;
          match &row.open {
              ListOpen::File { path, .. } => {
                  if !path.is_absolute() {
                      return Err(ListError::RelativePath(n));
                  }
              }
              ListOpen::Url { url } => {
                  if WebUrl::parse(url).is_err() {
                      return Err(ListError::Url(n));
                  }
              }
          }
      }
      Ok(())
  }
  ```

  If `has_hidden_format_char` already covers control characters the `char::is_control` half is redundant but harmless; keep both so the rule does not depend on the other module's set.

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-viewer list::` — Expected: 6 passed.
  Run: `cargo check-win` and `cargo check-mac` — Expected: no warnings.

- [x] **Step 5: Commit and create the Draft PR**

  Commit: `feat(viewer): add the sidebar list row types and their checks (#298)`
  Push: `git push origin feature/issue-298-sidebar-terminal-list`
  Create the draft PR: `gh pr create --draft --title "Sidebar: per-terminal list in the lower part of the panel, filled from noriba-cli (#298)" --body "Closes #298. Spec: docs/superpowers/specs/2026-11-30-noriba-issue298-sidebar-terminal-list-design.md. Plan: docs/superpowers/plans/2026-11-30-noriba-issue298-sidebar-terminal-list.md. Security Review: Required (IPC, PTY input, path resolution, in-app browser)."`

---

### Task 2: `ListSet` / `ListClear` requests, `ListHub` state and the GUI handler

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs` (two variants at the end of `IpcRequest`)
- Create: `crates/noriba-gui/src/state/list.rs`
- Modify: `crates/noriba-gui/src/state/mod.rs` (declare `pub mod list;`), `crates/noriba-gui/src/state/app_state.rs` (field `pub lists: ListHub` next to `viewer`, initialised wherever `viewer` is; `forget_terminal_notifications` calls `self.lists.forget(tid)`)
- Create: `crates/noriba-gui/src/app/list_ipc.rs`
- Modify: `crates/noriba-gui/src/app/mod.rs` (`mod list_ipc;` after `mod links;`), `crates/noriba-gui/src/app/messaging.rs` (`dispatch_ipc_request`, `answer_messaging_request`), `crates/noriba-gui/src/app/viewer.rs` (`answer_ipc_request`)
- Create: `crates/noriba-gui/src/app/tests/list_ipc.rs`; Modify: `crates/noriba-gui/src/app/tests/mod.rs` (`mod list_ipc;`)

**Interfaces:**
- Consumes: `noriba_viewer::list::{ListRow, validate}` (Task 1).
- Produces:
  ```rust
  // noriba-viewer/src/protocol.rs
  /// #298: replace the calling terminal's sidebar list.
  ListSet {
      terminal: String,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      title: Option<String>,
      rows: Vec<crate::list::ListRow>,
  },
  /// #298: remove the calling terminal's sidebar list.
  ListClear { terminal: String },

  // noriba-gui/src/state/list.rs
  pub struct TerminalList { pub title: Option<String>, pub rows: Vec<ListRow>, pub scroll_y: f32, pub rev: u64 }
  #[derive(Debug, Default)]
  pub struct ListHub { /* private */ }
  impl ListHub {
      pub fn set(&mut self, tid: TerminalId, title: Option<String>, rows: Vec<ListRow>) -> u64; // the new rev
      pub fn clear(&mut self, tid: TerminalId) -> bool;   // true when a list was there
      pub fn forget(&mut self, tid: TerminalId);
      pub fn get(&self, tid: TerminalId) -> Option<&TerminalList>;
      pub fn set_scroll_y(&mut self, tid: TerminalId, y: f32);
  }

  // noriba-gui/src/app/list_ipc.rs
  impl App { pub(super) fn answer_list_request(&mut self, req: IpcRequest) -> IpcResponse; }
  ```
  Reply of `ListSet`: `ok_with_data("<row count>")`; of `ListClear`: `ok()`.

- [x] **Step 1: Write the failing tests**

  In `state/list.rs` (unit tests of the hub):

  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;
      use noriba_viewer::list::ListOpen;

      fn row(label: &str) -> ListRow {
          ListRow {
              label: label.into(),
              insert: label.into(),
              open: ListOpen::Url { url: "https://example.com/".into() },
          }
      }

      #[test]
      fn set_replaces_the_whole_list_resets_the_scroll_and_bumps_the_rev() {
          let mut hub = ListHub::default();
          let t = TerminalId::new();
          let first = hub.set(t, Some("A".into()), vec![row("a"), row("b")]);
          hub.set_scroll_y(t, 40.0);
          let second = hub.set(t, None, vec![row("c")]);
          assert!(second > first);
          let list = hub.get(t).unwrap();
          assert_eq!(list.rows, vec![row("c")]);
          assert_eq!(list.title, None);
          assert_eq!(list.scroll_y, 0.0);
          assert_eq!(list.rev, second);
      }

      #[test]
      fn a_rev_is_never_reused_after_a_clear() {
          let mut hub = ListHub::default();
          let t = TerminalId::new();
          let first = hub.set(t, None, vec![row("a")]);
          assert!(hub.clear(t));
          assert!(!hub.clear(t));
          assert!(hub.get(t).is_none());
          assert!(hub.set(t, None, vec![row("a")]) > first);
      }

      #[test]
      fn lists_are_per_terminal_and_forget_drops_one() {
          let mut hub = ListHub::default();
          let (a, b) = (TerminalId::new(), TerminalId::new());
          hub.set(a, None, vec![row("a")]);
          hub.set(b, None, vec![row("b")]);
          hub.forget(a);
          assert!(hub.get(a).is_none());
          assert_eq!(hub.get(b).unwrap().rows, vec![row("b")]);
          hub.set_scroll_y(a, 10.0); // a missing terminal: nothing happens
      }
  }
  ```

  In `app/tests/list_ipc.rs` (through `App::handle_ipc_request`, as `app/tests/viewer_requests.rs` does):

  ```rust
  use noriba_viewer::list::{ListOpen, ListRow, MAX_ROWS};
  use noriba_viewer::protocol::IpcRequest;

  use crate::app::App;
  use crate::state::shell_choice::available_picker_shells;

  fn url_row(label: &str) -> ListRow {
      ListRow {
          label: label.into(),
          insert: "https://example.com/i/1".into(),
          open: ListOpen::Url { url: "https://example.com/i/1".into() },
      }
  }

  fn set(app: &mut App, terminal: String, rows: Vec<ListRow>) -> noriba_viewer::protocol::IpcResponse {
      app.handle_ipc_request(IpcRequest::ListSet { terminal, title: Some("Issues".into()), rows })
  }

  #[test]
  fn set_stores_the_rows_for_the_calling_terminal_only() {
      let mut app = App::new_test_app().unwrap();
      app.enable_fake_spawn_for_test();
      let a = app.test_seed_active_terminal();
      let b = app.spawn_terminal(available_picker_shells()[0].shell).expect("second terminal");
      let resp = set(&mut app, b.into_uuid().to_string(), vec![url_row("#1"), url_row("#2")]);
      assert!(resp.ok, "{resp:?}");
      assert_eq!(resp.data.as_deref(), Some("2"));
      assert!(app.state().lists.get(a).is_none());
      let list = app.state().lists.get(b).unwrap();
      assert_eq!(list.title.as_deref(), Some("Issues"));
      assert_eq!(list.rows.len(), 2);
  }

  #[test]
  fn a_refused_list_leaves_the_previous_one_untouched() {
      let mut app = App::new_test_app().unwrap();
      let t = app.test_seed_active_terminal();
      let id = t.into_uuid().to_string();
      assert!(set(&mut app, id.clone(), vec![url_row("keep")]).ok);
      let rev = app.state().lists.get(t).unwrap().rev;

      let mut bad = url_row("x");
      bad.insert = "rm -rf ~\n".into();
      let resp = set(&mut app, id.clone(), vec![bad]);
      assert_eq!(resp.error.as_deref(), Some("list set: row 1: the target has a hidden or control character"));

      let many = (0..=MAX_ROWS).map(|_| url_row("x")).collect();
      assert!(set(&mut app, id.clone(), many).error.unwrap().starts_with("list set: too many rows"));

      let relative = ListRow {
          label: "a".into(),
          insert: "a.md".into(),
          open: ListOpen::File { path: "a.md".into(), line: None },
      };
      assert!(set(&mut app, id, vec![relative]).error.unwrap().contains("not absolute"));

      let list = app.state().lists.get(t).unwrap();
      assert_eq!((list.rev, list.rows[0].label.as_str()), (rev, "keep"));
  }

  #[test]
  fn clear_an_empty_set_and_closing_the_terminal_all_drop_the_list() {
      let mut app = App::new_test_app().unwrap();
      app.enable_fake_spawn_for_test();
      let t = app.test_seed_active_terminal();
      let id = t.into_uuid().to_string();
      assert!(set(&mut app, id.clone(), vec![url_row("a")]).ok);
      assert!(app.handle_ipc_request(IpcRequest::ListClear { terminal: id.clone() }).ok);
      assert!(app.state().lists.get(t).is_none());
      // Clearing a terminal without a list is not an error.
      assert!(app.handle_ipc_request(IpcRequest::ListClear { terminal: id.clone() }).ok);

      assert!(set(&mut app, id.clone(), vec![url_row("a")]).ok);
      let empty = set(&mut app, id.clone(), Vec::new());
      assert_eq!(empty.data.as_deref(), Some("0"));
      assert!(app.state().lists.get(t).is_none());

      assert!(set(&mut app, id, vec![url_row("a")]).ok);
      app.test_state_mut().close_terminal(t);
      assert!(app.state().lists.get(t).is_none());
  }

  #[test]
  fn an_unknown_terminal_is_refused() {
      let mut app = App::new_test_app().unwrap();
      app.test_seed_active_terminal();
      let other = uuid::Uuid::new_v4().to_string();
      assert_eq!(set(&mut app, other.clone(), vec![url_row("a")]).error.as_deref(), Some("unknown terminal"));
      let resp = app.handle_ipc_request(IpcRequest::ListClear { terminal: other });
      assert_eq!(resp.error.as_deref(), Some("unknown terminal"));
  }
  ```

  In `noriba-viewer/src/protocol.rs` tests (next to the existing request round-trip tests):

  ```rust
  #[test]
  fn list_requests_round_trip_and_an_absent_title_is_not_written() {
      use crate::list::{ListOpen, ListRow};
      let set = IpcRequest::ListSet {
          terminal: "t".into(),
          title: None,
          rows: vec![ListRow {
              label: "a".into(),
              insert: "https://example.com/".into(),
              open: ListOpen::Url { url: "https://example.com/".into() },
          }],
      };
      let line = encode_request(&set).unwrap();
      assert!(line.contains(r#""op":"listset""#), "{line}");
      assert!(!line.contains("title"), "{line}");
      assert_eq!(decode_request(line.trim_end()).unwrap(), set);
      let clear = IpcRequest::ListClear { terminal: "t".into() };
      assert_eq!(decode_request(encode_request(&clear).unwrap().trim_end()).unwrap(), clear);
  }
  ```

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-viewer protocol::` and `cargo test -p noriba-gui --lib list`
  Expected: neither compiles (`IpcRequest::ListSet`, `ListHub` not found).

- [x] **Step 3: Implement**

  `protocol.rs`: append the two variants from **Interfaces** to `IpcRequest` (after `TerminalClose`). `reply_secs` needs no change (the `_` arm covers them).

  `state/list.rs`:

  ```rust
  //! #298: each terminal's sidebar list, as `noriba-cli list set` filled it.
  //! Runtime only: never saved, never sent to another machine.

  use std::collections::HashMap;

  use noriba_viewer::list::ListRow;

  use crate::state::ids::TerminalId;

  /// One terminal's list.
  #[derive(Debug, Clone, PartialEq)]
  pub struct TerminalList {
      pub title: Option<String>,
      pub rows: Vec<ListRow>,
      /// The pane's row scroll; the build clamps it every frame.
      pub scroll_y: f32,
      /// Changes with every `set`: a click names the list it was aimed at.
      pub rev: u64,
  }

  #[derive(Debug, Default)]
  pub struct ListHub {
      per_terminal: HashMap<TerminalId, TerminalList>,
      /// The last revision handed out, across all terminals and clears.
      last_rev: u64,
  }

  impl ListHub {
      /// Replace `tid`'s list as a whole; the scroll starts at the top.
      pub fn set(&mut self, tid: TerminalId, title: Option<String>, rows: Vec<ListRow>) -> u64 {
          self.last_rev += 1;
          let rev = self.last_rev;
          self.per_terminal.insert(tid, TerminalList { title, rows, scroll_y: 0.0, rev });
          rev
      }

      /// `true` when a list was there.
      pub fn clear(&mut self, tid: TerminalId) -> bool {
          self.per_terminal.remove(&tid).is_some()
      }

      /// The terminal is going away.
      pub fn forget(&mut self, tid: TerminalId) {
          self.per_terminal.remove(&tid);
      }

      pub fn get(&self, tid: TerminalId) -> Option<&TerminalList> {
          self.per_terminal.get(&tid)
      }

      pub fn set_scroll_y(&mut self, tid: TerminalId, y: f32) {
          if let Some(list) = self.per_terminal.get_mut(&tid) {
              list.scroll_y = y;
          }
      }
  }
  ```

  `app_state.rs`: add `pub lists: crate::state::list::ListHub,` next to `viewer`, initialise it with `Default::default()` at every construction site of `AppState` (`grep -rn "viewer: ViewerHub\|ViewerHub::default\|ViewerHub::new" crates/noriba-gui/src`), and add `self.lists.forget(tid);` after `self.pane_front.remove(&tid);` in `forget_terminal_notifications`.

  `app/list_ipc.rs`:

  ```rust
  //! #298: the two `noriba-cli list` requests. A list belongs to the terminal
  //! that asked; nothing here can name another terminal's list.

  use noriba_viewer::protocol::{IpcRequest, IpcResponse};

  use super::App;
  use super::viewer::tid_of;

  impl App {
      /// Answer `ListSet` / `ListClear`. The rows are checked again here: the
      /// CLI is not the only program that can write to the endpoint.
      pub(super) fn answer_list_request(&mut self, req: IpcRequest) -> IpcResponse {
          match req {
              IpcRequest::ListSet { terminal, title, rows } => {
                  let Some(tid) = tid_of(&terminal, &self.state) else {
                      return IpcResponse::err("unknown terminal");
                  };
                  if let Err(e) = noriba_viewer::list::validate(title.as_deref(), &rows) {
                      return IpcResponse::err(format!("list set: {e}"));
                  }
                  let count = rows.len();
                  if rows.is_empty() {
                      self.state.lists.clear(tid);
                  } else {
                      self.state.lists.set(tid, title, rows);
                  }
                  self.list_changed();
                  IpcResponse::ok_with_data(count.to_string())
              }
              IpcRequest::ListClear { terminal } => {
                  let Some(tid) = tid_of(&terminal, &self.state) else {
                      return IpcResponse::err("unknown terminal");
                  };
                  if self.state.lists.clear(tid) {
                      self.list_changed();
                  }
                  IpcResponse::ok()
              }
              _ => unreachable!("only list requests are answered by answer_list_request"),
          }
      }

      /// The pane appeared, changed or went away: a full frame (a macOS
      /// partial frame would leave part of the old pane).
      pub(super) fn list_changed(&mut self) {
          self.frame_policy.note_external_change();
          self.invalidate();
      }
  }
  ```

  `tid_of` is `pub(super)` in `app/viewer.rs`, which `app/messaging.rs` already imports the same way.

  `app/messaging.rs`:
  - in `dispatch_ipc_request`, before the `other =>` arm:
    ```rust
    IpcRequest::ListSet { .. } | IpcRequest::ListClear { .. } => {
        IpcStep::Reply(self.answer_list_request(req))
    }
    ```
  - in `answer_messaging_request`, next to the other `unreachable!` arms:
    ```rust
    IpcRequest::ListSet { .. } | IpcRequest::ListClear { .. } => {
        unreachable!("list requests are answered by answer_list_request")
    }
    ```

  `app/viewer.rs` `answer_ipc_request`: next to the `TerminalOpen | TerminalClose` arm add
  ```rust
  IpcRequest::ListSet { .. } | IpcRequest::ListClear { .. } => self.answer_list_request(req),
  ```

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-viewer protocol::`, `cargo test -p noriba-gui --lib list` — Expected: all pass (3 hub tests, 4 IPC tests, 1 protocol test).
  Run: `cargo test -p noriba-gui --test viewer_ipc` — Expected: unchanged, passes.
  Run: `cargo check-win` and `cargo check-mac`.

- [x] **Step 5: Commit, push, and post the review verdict to the PR**

  Commit: `feat(gui): keep a per-terminal sidebar list set over IPC (#298)`
  Push, then `gh pr comment <PR> --body "Task 2 review: <verdict>"`.

---

## Phase 2: CLI

### Task 3: Read the rows from text (`list_input`)

**Files:**
- Create: `crates/noriba-gui/src/bin/noriba-cli/list_input.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs` (`mod list_input;`, module doc list), `crates/noriba-gui/src/bin/noriba-cli/web.rs` (make `reason` `pub(crate)`)

**Interfaces:**
- Consumes: `noriba_viewer::list::{ListOpen, ListRow}`, `noriba_viewer::location::{Location, split_quote}`, `crate::paths::resolve_path`, `crate::web::{is_url_arg, reason}`.
- Produces:
  ```rust
  /// Rows from the text piped to `list set`. `Err` is the stderr text
  /// without the `noriba-cli list set: ` prefix and the newline.
  pub(crate) fn parse_rows(text: &str, cwd: &Path, distro: Option<&str>) -> Result<Vec<ListRow>, String>;
  ```
  Line numbers in errors count every input line (blank ones included), 1-based.

- [x] **Step 1: Write the failing tests** in `list_input.rs`.

  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;

      fn cwd() -> &'static Path {
          if cfg!(windows) { Path::new(r"C:\w\proj") } else { Path::new("/w/proj") }
      }

      fn rows(text: &str) -> Vec<ListRow> {
          parse_rows(text, cwd(), None).unwrap()
      }

      #[test]
      fn a_line_without_a_tab_is_both_the_label_and_the_target() {
          let got = rows("docs/a.md\n");
          assert_eq!(got.len(), 1);
          assert_eq!(got[0].label, "docs/a.md");
          assert_eq!(got[0].insert, "docs/a.md");
          assert_eq!(
              got[0].open,
              ListOpen::File { path: cwd().join("docs").join("a.md"), line: None }
          );
      }

      #[test]
      fn a_tab_splits_the_label_from_the_target_and_a_url_is_normalized() {
          let got = rows("#12 Fix the bug\tHTTPS://Example.com/i/12\r\n");
          assert_eq!(got[0].label, "#12 Fix the bug");
          assert_eq!(got[0].insert, "HTTPS://Example.com/i/12");
          assert_eq!(got[0].open, ListOpen::Url { url: "https://example.com/i/12".into() });
      }

      #[test]
      fn a_line_number_is_kept_for_the_viewer_and_in_the_inserted_text() {
          let got = rows("main\tsrc/main.rs:42\n");
          assert_eq!(got[0].insert, "src/main.rs:42");
          assert_eq!(
              got[0].open,
              ListOpen::File { path: cwd().join("src").join("main.rs"), line: Some(42) }
          );
      }

      #[test]
      fn blank_lines_are_skipped_and_edges_are_trimmed() {
          let got = rows("\n  a.md  \n\n \t \n  b \t b.md \n");
          assert_eq!(got.len(), 2);
          assert_eq!((got[0].label.as_str(), got[0].insert.as_str()), ("a.md", "a.md"));
          assert_eq!((got[1].label.as_str(), got[1].insert.as_str()), ("b", "b.md"));
          assert!(rows("").is_empty());
          assert!(rows("\n\n").is_empty());
      }

      #[test]
      fn errors_name_the_input_line() {
          let e = |text: &str| parse_rows(text, cwd(), None).unwrap_err();
          assert_eq!(e("a\tb\tc\n"), "line 1: more than one tab (expected <label><TAB><target>)");
          assert_eq!(e("ok.md\n\tb.md\n"), "line 2: the label is empty");
          assert_eq!(e("a\t\n"), "line 1: the target is empty");
          assert_eq!(
              e("x\tsrc/a.rs:3-9\n"),
              "line 1: only <file> or <file>:<line> is accepted (no range or page)"
          );
          assert_eq!(e("\n\nx\thttps://u:p@example.com/\n"),
              "line 3: the URL has userinfo (user:password@), which is not allowed");
      }
  }
  ```

  The blank-line test's fourth input line is `" \t "`: both sides are blank after trimming, so the whole line counts as blank and is skipped. Only a line with exactly one empty side is an error.

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --bin noriba-cli list_input::`
  Expected: does not compile (`parse_rows` not found).

- [x] **Step 3: Implement**

  ```rust
  //! #298: the rows piped to `list set`, one per line as `<label><TAB><target>`
  //! (a line without a tab is both). A target is a web URL or a file with an
  //! optional `:<line>`; a file is made absolute here, like `view open`.

  use std::ffi::{OsStr, OsString};
  use std::path::Path;

  use noriba_viewer::list::{ListOpen, ListRow};
  use noriba_viewer::location::{Location, split_quote};
  use noriba_viewer::web::WebUrl;

  use crate::paths::resolve_path;
  use crate::web::{is_url_arg, reason};

  fn open_of(target: &str, cwd: &Path, distro: Option<&str>) -> Result<ListOpen, String> {
      if is_url_arg(OsStr::new(target)) {
          return match WebUrl::parse(target) {
              Ok(url) => Ok(ListOpen::Url { url: url.as_str().to_string() }),
              Err(e) => Err(reason(&e).to_string()),
          };
      }
      let (path, at) = split_quote(target);
      let line = match at {
          None => None,
          Some(Location::Lines { first, last }) if first == last => Some(first),
          Some(_) => {
              return Err("only <file> or <file>:<line> is accepted (no range or page)".into());
          }
      };
      Ok(ListOpen::File {
          path: resolve_path(&OsString::from(path), cwd, distro),
          line,
      })
  }

  /// Rows from the text piped to `list set`. `Err` is the stderr text
  /// without the `noriba-cli list set: ` prefix and the newline.
  pub(crate) fn parse_rows(
      text: &str,
      cwd: &Path,
      distro: Option<&str>,
  ) -> Result<Vec<ListRow>, String> {
      let mut rows = Vec::new();
      for (i, raw) in text.lines().enumerate() {
          let n = i + 1;
          if raw.trim().is_empty() {
              continue;
          }
          let mut parts = raw.split('\t');
          let first = parts.next().unwrap_or("").trim();
          let (label, target) = match (parts.next(), parts.next()) {
              (None, _) => (first, first),
              (Some(target), None) => (first, target.trim()),
              (Some(_), Some(_)) => {
                  return Err(format!(
                      "line {n}: more than one tab (expected <label><TAB><target>)"
                  ));
              }
          };
          if label.is_empty() {
              return Err(format!("line {n}: the label is empty"));
          }
          if target.is_empty() {
              return Err(format!("line {n}: the target is empty"));
          }
          let open = open_of(target, cwd, distro).map_err(|e| format!("line {n}: {e}"))?;
          rows.push(ListRow {
              label: label.to_string(),
              insert: target.to_string(),
              open,
          });
      }
      Ok(rows)
  }
  ```

  In `web.rs` change `fn reason` to `pub(crate) fn reason` (its doc comment stays).

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-gui --bin noriba-cli list_input::` — Expected: 5 passed.
  Run: `cargo test -p noriba-gui --bin noriba-cli web::` — Expected: unchanged.
  Run: `cargo check-win` and `cargo check-mac` (the new function is unused until Task 4: if the build warns `dead_code`, do Task 4 in the same working session and commit the two together as two commits only once both are green; do not silence the warning).

- [x] **Step 5: Commit, push, post the review verdict**

  Commit: `feat(cli): read sidebar list rows from tab-separated text (#298)`

---

### Task 4: `noriba-cli list set` / `list clear`

**Files:**
- Create: `crates/noriba-gui/src/bin/noriba-cli/usage/list.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/usage/mod.rs` (`mod list;`, `Group::List`, `table()`, `render_usage`), `usage/tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args.rs` (`Cli::ListSet`, `Cli::ListClear`, `parse_list`, `parse_words`), `args/tests.rs`, `args/help_tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs`
- Create: `crates/noriba-gui/tests/noriba_cli_list.rs`

**Interfaces:**
- Consumes: `list_input::parse_rows` (Task 3), `noriba_viewer::list::validate` (Task 1), `IpcRequest::{ListSet, ListClear}` (Task 2), `stdin_message::read_all` (#294).
- Produces:
  ```rust
  // args.rs
  Cli::ListSet { title: Option<String>, to_eof: bool },   // to_eof: `-` was given
  Cli::ListClear,
  ```
  Command lines: `noriba-cli list set [--title <TEXT>] [-]`, `noriba-cli list clear`.
  Exit codes: 0 done, 1 refused or no answer, 2 usage or input error (nothing is sent on 2).

- [x] **Step 1: Write the failing tests**

  `args/tests.rs` (use the file's existing `ok` / `err` helpers):

  ```rust
  #[test]
  fn list_set_takes_a_title_and_an_optional_dash() {
      assert_eq!(ok(&["list", "set"]), Cli::ListSet { title: None, to_eof: false });
      assert_eq!(
          ok(&["list", "set", "--title", "Open issues"]),
          Cli::ListSet { title: Some("Open issues".into()), to_eof: false }
      );
      assert_eq!(
          ok(&["list", "set", "--title=PRs", "-"]),
          Cli::ListSet { title: Some("PRs".into()), to_eof: true }
      );
      assert_eq!(ok(&["list", "clear"]), Cli::ListClear);
  }

  #[test]
  fn list_refuses_extra_words_and_unknown_children() {
      assert!(err(&["list", "set", "rows.txt"]).contains("list set: unexpected argument \"rows.txt\""));
      assert!(err(&["list", "set", "-", "-"]).contains("list set: unexpected argument \"-\""));
      assert!(err(&["list", "clear", "x"]).contains("list clear: unexpected argument \"x\""));
      assert!(err(&["list", "show"]).contains("list: unknown subcommand \"show\" (set, clear)"));
  }
  ```

  If the helpers in that file have other names, use them; the assertions stay. Add to `args/help_tests.rs` the `list` rows wherever the file enumerates groups (`table_and_parser_agree`), plus:

  ```rust
  #[test]
  fn list_help_forms_resolve() {
      assert_eq!(parse_args(&os(&["list", "--help"])), Ok(Cli::Help(HelpTopic::Group(Group::List))));
      assert_eq!(
          parse_args(&os(&["list", "set", "--help"])),
          Ok(Cli::Help(HelpTopic::Command(Group::List, "set")))
      );
  }
  ```

  `usage/tests.rs`: change `GROUPS` to `[Group; 4]` with `Group::List` last; in `command_lookup_finds_every_row_and_nothing_else` add `assert_eq!(commands(Group::List).count(), 2);`; add:

  ```rust
  #[test]
  fn list_set_help_explains_the_row_format_and_the_stdin_wait() {
      let set = render_command(command(Group::List, "set").unwrap());
      for needle in ["<label><TAB><target>", "--title <TEXT>", "within 5 s", "200 rows", "gh issue list"] {
          assert!(set.contains(needle), "{needle}\n{set}");
      }
      let usage = render_usage();
      assert!(usage.contains("  Sidebar list:\n"), "{usage}");
      assert!(usage.contains("noriba-cli list set [--title <TEXT>] [-]"), "{usage}");
  }
  ```

  `tests/noriba_cli_list.rs`: copy the helpers `unique_server`, `cli_in`, `answer` and the kill-on-drop guard from `tests/noriba_cli_msg_stdin.rs` (same header comment style), then:

  ```rust
  /// Run `noriba-cli <args>` with `input` on stdin; the fake server answers
  /// `reply` when a request arrives. Returns (exit code, stderr, request).
  fn run(args: &[&str], input: &str, reply: IpcResponse) -> (i32, String, Option<IpcRequest>);

  #[test]
  fn piped_rows_become_one_list_set_request() {
      let (code, stderr, req) = run(
          &["list", "set", "--title", "Issues"],
          "#1 First\thttps://example.com/i/1\nREADME.md\n",
          IpcResponse::ok_with_data("2"),
      );
      assert_eq!(code, 0, "{stderr}");
      let Some(IpcRequest::ListSet { terminal, title, rows }) = req else { panic!("{req:?}") };
      assert_eq!(terminal, "tid-1");
      assert_eq!(title.as_deref(), Some("Issues"));
      assert_eq!(rows.len(), 2);
      assert_eq!(rows[0].label, "#1 First");
      assert!(matches!(&rows[1].open, noriba_viewer::list::ListOpen::File { path, .. } if path.is_absolute()));
  }

  #[test]
  fn no_rows_clears_and_list_clear_sends_clear() {
      let (code, _, req) = run(&["list", "set"], "\n\n", IpcResponse::ok());
      assert_eq!(code, 0);
      assert_eq!(req, Some(IpcRequest::ListClear { terminal: "tid-1".into() }));
      let (code, _, req) = run(&["list", "clear"], "", IpcResponse::ok());
      assert_eq!(code, 0);
      assert_eq!(req, Some(IpcRequest::ListClear { terminal: "tid-1".into() }));
  }

  #[test]
  fn a_bad_row_or_an_oversized_list_exits_2_before_any_request() {
      let (code, stderr, req) = run(&["list", "set"], "a\tb\tc\n", IpcResponse::ok());
      assert_eq!((code, req), (2, None));
      assert_eq!(stderr, "noriba-cli list set: line 1: more than one tab (expected <label><TAB><target>)\n");

      let many: String = (0..201).map(|i| format!("f{i}.md\n")).collect();
      let (code, stderr, req) = run(&["list", "set"], &many, IpcResponse::ok());
      assert_eq!((code, req), (2, None));
      assert_eq!(stderr, "noriba-cli list set: too many rows (201; 200 at most)\n");

      // 200 rows of long labels and long paths pass every per-row limit but not the request size.
      let label = "x".repeat(200);
      let big: String = (0..200).map(|i| format!("{label}\t{}/{i}.md\n", "d".repeat(300))).collect();
      let (code, stderr, req) = run(&["list", "set"], &big, IpcResponse::ok());
      assert_eq!((code, req), (2, None));
      assert!(stderr.starts_with("noriba-cli list set: the list is too large ("), "{stderr}");
  }

  #[test]
  fn input_that_is_not_utf8_is_refused() {
      // `run` takes &str; write the bytes directly for this one.
      // Expected: exit 2, stderr "noriba-cli list set: the input is not valid UTF-8\n", no request.
  }

  #[test]
  fn a_refusal_from_noriba_exits_1_with_its_reason() {
      let (code, stderr, _) = run(&["list", "set"], "a.md\n", IpcResponse::err("unknown terminal"));
      assert_eq!(code, 1);
      assert_eq!(stderr, "noriba-cli: unknown terminal\n");
  }
  ```

  Write `run` and the non-UTF-8 test in full, following how `tests/noriba_cli_msg_stdin.rs` writes stdin bytes, closes the pipe and collects the output. A test whose `run` expects no request polls the server for at most 300 ms after the child has exited before concluding `None`.

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --bin noriba-cli` and `cargo test -p noriba-gui --test noriba_cli_list`
  Expected: do not compile (`Group::List`, `Cli::ListSet` not found).

- [x] **Step 3: Implement**

  `usage/mod.rs`: `mod list;`; add `List` to `Group`; `word` -> `"list"`; `summary` -> `"set or clear this terminal's sidebar list"`; `table()` chains `.chain(list::COMMANDS)` last; fix the doc comment "The three command groups" to "The command groups"; in `render_usage`, after the messaging section and before the "A flag takes its value" lines:

  ```rust
  push_section(&mut out, "Sidebar list", Group::List, &[]);
  ```

  `usage/list.rs`:

  ```rust
  //! Table rows of `noriba-cli list` (#298).

  use super::{ArgSpec, CommandSpec, EXIT, FlagSpec, Group};

  pub(super) static COMMANDS: &[CommandSpec] = &[
      CommandSpec {
          group: Group::List,
          name: "set",
          summary: "set this terminal's sidebar list from stdin",
          synopsis: &["noriba-cli list set [--title <TEXT>] [-]"],
          args: &[ArgSpec {
              name: "-",
              help: "wait for stdin to end, however long it takes\n(without it: give up when nothing arrives within 5 s)",
          }],
          flags: &[FlagSpec {
              name: "--title",
              aliases: &[],
              value: Some("<TEXT>"),
              help: "the heading of the list (default: LIST)",
          }],
          notes: &[
              "One row per line on stdin: <label><TAB><target>. A line without",
              "a tab is both. A target is an http(s) URL, or <file> or",
              "<file>:<line>. Blank lines are skipped; no rows clears the list.",
              "Clicking a row opens its target in this terminal's viewer; the",
              "row's button types the target into this terminal (no Enter).",
              "The whole list is replaced. At most 200 rows.",
          ],
          usage_notes: &[],
          examples: &[
              "ls docs/*.md | noriba-cli list set --title Docs",
              "gh issue list --json number,title,url --jq \\",
              "  '.[] | \"#\\(.number) \\(.title)\\t\\(.url)\"' \\",
              "  | noriba-cli list set --title Issues -",
          ],
          exit: EXIT,
      },
      CommandSpec {
          group: Group::List,
          name: "clear",
          summary: "remove this terminal's sidebar list",
          synopsis: &["noriba-cli list clear"],
          args: &[],
          flags: &[],
          notes: &[],
          usage_notes: &[],
          examples: &["noriba-cli list clear"],
          exit: EXIT,
      },
  ];
  ```

  Keep every rendered line within 80 columns (`help_lines_fit_in_80_columns`); re-wrap by hand if a line is over. If `every_command_help_names_its_args_flags_and_examples` expects each `ArgSpec.name` in the synopsis, `-` is there as `[-]`.

  `args.rs`: add to `Cli`:

  ```rust
      /// #298: `list set`; `to_eof` when `-` asks for stdin with no bound.
      ListSet {
          title: Option<String>,
          to_eof: bool,
      },
      ListClear,
  ```

  add after `parse_terminal`:

  ```rust
  fn parse_list(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
      match sub {
          "set" => {
              let t = tokenize(spec(Group::List, sub), rest)?;
              let to_eof = match t.positionals.as_slice() {
                  [] => false,
                  [dash] if dash == "-" => true,
                  [dash, extra, ..] if dash == "-" => {
                      return Err(stop_err(format!("list set: unexpected argument {extra:?}")));
                  }
                  [extra, ..] => {
                      return Err(stop_err(format!("list set: unexpected argument {extra:?}")));
                  }
              };
              Ok(Cli::ListSet {
                  title: t.value("--title").map(|s| s.trim().to_string()),
                  to_eof,
              })
          }
          "clear" => {
              let t = tokenize(spec(Group::List, sub), rest)?;
              no_positionals("list", sub, &t)?;
              Ok(Cli::ListClear)
          }
          other => Err(unknown_sub(Group::List, other)),
      }
  }
  ```

  and in `parse_words`, next to the matching `msg` arms:

  ```rust
          [Some("list"), Some("--help" | "-h"), ..] => group_help(Group::List),
          [Some("list"), Some(sub), rest @ ..] => parse_list(sub, &utf8_words(rest, Group::List)?),
          [Some("list")] => bare_group(Group::List),
  ```

  (the `--help` arm goes with the other group-help arms, above the `Some(sub)` arms).

  `main.rs`:
  - `mod list_input;` and the module doc line (`list_input` (the rows of `list set`, #298)).
  - next to `view_sub` / `terminal_sub`:
    ```rust
    let list_sub = match &cli {
        Cli::ListSet { .. } => Some("set"),
        Cli::ListClear => Some("clear"),
        _ => None,
    };
    ```
    and in the error match add, before the `_` arm, an arm for `list_sub` with the text ``noriba-cli: this noriba does not support `list {sub}` (update noriba)`` (turn the matched tuple into a three-tuple, keeping the two existing arms' behaviour).
  - in the request match:
    ```rust
    Cli::ListClear => IpcRequest::ListClear { terminal },
    Cli::ListSet { title, to_eof } => {
        let raw = if to_eof {
            // `-` asks for stdin however long it takes, a TTY included.
            read_all(std::io::stdin(), None).unwrap_or_default()
        } else if atty_stdin() {
            err("noriba-cli list set: pipe the rows on stdin, one per line: <label><TAB><target>\n");
            return ExitCode::from(2);
        } else {
            // #294: a pipe nobody writes to and nobody closes must not
            // hold the command forever.
            match read_all(std::io::stdin(), Some(STDIN_FIRST_WAIT)) {
                Ok(raw) => raw,
                Err(NoInput) => {
                    err(&format!(
                        "noriba-cli list set: no rows arrived on stdin within {} s\n\
                         pass - to wait for stdin to end\n",
                        STDIN_FIRST_WAIT.as_secs()
                    ));
                    return ExitCode::from(2);
                }
            }
        };
        let Ok(text) = String::from_utf8(raw) else {
            err("noriba-cli list set: the input is not valid UTF-8\n");
            return ExitCode::from(2);
        };
        let cwd = std::env::current_dir().unwrap_or_default();
        let distro = std::env::var("WSL_DISTRO_NAME").ok();
        let rows = match list_input::parse_rows(&text, &cwd, distro.as_deref()) {
            Ok(rows) => rows,
            Err(reason) => {
                err(&format!("noriba-cli list set: {reason}\n"));
                return ExitCode::from(2);
            }
        };
        if let Err(e) = noriba_viewer::list::validate(title.as_deref(), &rows) {
            err(&format!("noriba-cli list set: {e}\n"));
            return ExitCode::from(2);
        }
        if rows.is_empty() {
            IpcRequest::ListClear { terminal }
        } else {
            IpcRequest::ListSet { terminal, title, rows }
        }
    }
    ```
  - after `encode_request` succeeds and before the round trip:
    ```rust
    // #298: noriba reads at most this much; say so here instead of
    // letting it answer "request too large".
    if matches!(request, IpcRequest::ListSet { .. }) && line.len() > MAX_REQUEST_BYTES {
        err(&format!(
            "noriba-cli list set: the list is too large ({} bytes; {MAX_REQUEST_BYTES} at most)\n",
            line.len()
        ));
        return ExitCode::from(2);
    }
    ```
    (`use noriba_viewer::protocol::MAX_REQUEST_BYTES`.)
  - Update the comment on `STDIN_FIRST_WAIT` to name `list set` as its second user.

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-gui --bin noriba-cli` — Expected: all pass, the new ones included.
  Run: `cargo test -p noriba-gui --test noriba_cli_list` — Expected: 5 passed.
  Run: `cargo test -p noriba-gui --test noriba_cli --test noriba_cli_msg_stdin --test noriba_cli_terminal` — Expected: unchanged.
  Run: `cargo check-win` and `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict**

  Commit: `feat(cli): add noriba-cli list set and list clear (#298)`

---

## Phase 3: Gallery widget

### Task 5: `SidebarListPane` and the split of the `Sidebar` card

**Files:**
- Create: `crates/noriba-gallery/src/widgets/sidebar_list_pane.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` (`pub mod sidebar_list_pane;` and `pub use sidebar_list_pane::{ListPaneRow, SidebarListHit, SidebarListPane};`)
- Modify: `crates/noriba-gallery/src/widgets/sidebar.rs` (`list` field, `with_list`, `list_rect`, `SidebarHit::List`, `hit_test`, `draw`, module doc)
- Modify: `crates/noriba-gallery/src/viewer/sidebar_v0516_section.rs` (showcase: one card with a 3-row list, one whose list is capped at half the panel)
- Modify: `docs/superpowers/specs/2026-11-30-noriba-issue298-sidebar-terminal-list-design.md` §5.4 (28 DIP heading and buttons, the two icons; see "Deviations")

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq)]
  pub struct ListPaneRow { pub label: String, pub truncate: TruncateMode }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum SidebarListHit { Row(usize), Insert(usize), Close }

  #[derive(Debug, Clone)]
  pub struct SidebarListPane {
      pub rect: Rect,
      pub heading: String,
      pub rows: Vec<ListPaneRow>,
      pub scroll_y: f32,
      pub insert_enabled: bool,
  }
  impl SidebarListPane {
      pub const DIVIDER_PX: f32 = 1.0;
      pub const PAD_PX: f32 = 8.0;
      pub const HEADING_PX: f32 = 28.0;
      pub const ROW_PX: f32 = 28.0;
      pub const ROW_GAP_PX: f32 = 2.0;
      pub const BUTTON_PX: f32 = 28.0;
      pub const LABEL_PAD_X: f32 = 12.0;
      pub const INSERT_LABEL: &'static str = "Insert into terminal";
      pub const CLOSE_LABEL: &'static str = "Close list";
      pub fn new(rect: Rect, heading: impl Into<String>, rows: Vec<ListPaneRow>) -> Self;
      pub fn with_scroll_y(self, y: f32) -> Self;          // clamps; NaN -> 0
      pub fn with_insert_enabled(self, on: bool) -> Self;
      pub fn content_height(rows: usize) -> f32;
      pub fn height_for(rows: usize, panel_height: f32) -> f32;
      pub fn divider_rect(&self) -> Rect;
      pub fn heading_rect(&self) -> Rect;
      pub fn close_rect(&self) -> Rect;
      pub fn rows_view(&self) -> Rect;
      pub fn max_scroll(&self) -> f32;
      pub fn row_rect(&self, index: usize) -> Option<Rect>;
      pub fn insert_rect(&self, index: usize) -> Option<Rect>;
      pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarListHit>;
      pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette);
  }

  // sidebar.rs
  pub enum SidebarHit { Rail(ProjectRailHit), Panel(SidebarPanelHit), List(SidebarListHit) }
  pub struct Sidebar { pub rect: Rect, pub rail: ProjectRail, pub panel: Option<SidebarPanel>, pub list: Option<SidebarListPane> }
  impl Sidebar {
      pub fn with_list(self, pane: SidebarListPane) -> Self;   // ignored while collapsed or with no rows
      pub fn list_rect(&self) -> Option<Rect>;
  }
  ```
  Geometry (all DIP, `r` = the pane rect):
  - divider: `(r.x, r.y, r.width, 1)`
  - heading band: `(r.x + 8, r.y + 1 + 8, r.width - 16, 28)`; the close button is the 28 square at its right end
  - rows view: from the heading band's bottom to `r.bottom()`, full pane width
  - row `i`: `(r.x + 8, view.y + i * 30 - scroll_y, r.width - 16, 28)`; its insert button is the 28 square at its right end
  - `content_height(n) = 1 + 8 + 28 + n * 28 + (n - 1) * 2 + 8` (for `n >= 1`)
  - `height_for(n, h) = min(content_height(n), floor(h / 2))`, never negative
  - `max_scroll = max(0, n * 28 + (n - 1) * 2 + 8 - view.height)`

- [x] **Step 1: Write the failing tests**

  In `sidebar_list_pane.rs`:

  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;

      fn rows(n: usize) -> Vec<ListPaneRow> {
          (0..n)
              .map(|i| ListPaneRow { label: format!("row {i}"), truncate: TruncateMode::End })
              .collect()
      }

      fn pane(n: usize, height: f32) -> SidebarListPane {
          SidebarListPane::new(Rect::new(49.0, 300.0, 239.0, height), "LIST · 3", rows(n))
      }

      #[test]
      fn the_height_follows_the_rows_up_to_half_the_panel() {
          assert_eq!(SidebarListPane::content_height(3), 1.0 + 8.0 + 28.0 + 28.0 * 3.0 + 2.0 * 2.0 + 8.0);
          assert_eq!(SidebarListPane::height_for(3, 600.0), 133.0);
          assert_eq!(SidebarListPane::height_for(50, 600.0), 300.0);
          assert_eq!(SidebarListPane::height_for(50, 601.0), 300.0);
          assert_eq!(SidebarListPane::height_for(3, -4.0), 0.0);
      }

      #[test]
      fn the_heading_the_close_button_and_the_rows_have_fixed_places() {
          let p = pane(3, 133.0);
          assert_eq!(p.divider_rect(), Rect::new(49.0, 300.0, 239.0, 1.0));
          assert_eq!(p.heading_rect(), Rect::new(57.0, 309.0, 223.0, 28.0));
          assert_eq!(p.close_rect(), Rect::new(57.0 + 223.0 - 28.0, 309.0, 28.0, 28.0));
          assert_eq!(p.rows_view(), Rect::new(49.0, 337.0, 239.0, 96.0));
          assert_eq!(p.row_rect(0), Some(Rect::new(57.0, 337.0, 223.0, 28.0)));
          assert_eq!(p.row_rect(1).unwrap().y, 367.0);
          assert_eq!(p.insert_rect(2), Some(Rect::new(252.0, 397.0, 28.0, 28.0)));
          assert_eq!(p.row_rect(3), None);
          assert_eq!(p.max_scroll(), 0.0);
      }

      #[test]
      fn a_capped_pane_scrolls_its_rows_and_clamps() {
          let p = pane(50, 300.0);
          let view = p.rows_view().height;
          assert_eq!(p.max_scroll(), 50.0 * 28.0 + 49.0 * 2.0 + 8.0 - view);
          assert_eq!(p.clone().with_scroll_y(1e9).scroll_y, p.max_scroll());
          assert_eq!(p.clone().with_scroll_y(f32::NAN).scroll_y, 0.0);
          assert_eq!(p.clone().with_scroll_y(-3.0).scroll_y, 0.0);
          let scrolled = p.with_scroll_y(60.0);
          assert_eq!(scrolled.row_rect(2).unwrap().y, scrolled.rows_view().y);
          // The heading does not move with the rows.
          assert_eq!(scrolled.heading_rect().y, 309.0);
      }

      #[test]
      fn hit_test_tells_the_button_from_the_row_and_misses_what_is_scrolled_out() {
          let p = pane(50, 300.0).with_scroll_y(60.0);
          let centre = |r: Rect| (r.x + r.width / 2.0, r.y + r.height / 2.0);
          assert_eq!(p.hit_test(centre(p.insert_rect(3).unwrap())), Some(SidebarListHit::Insert(3)));
          let row = p.row_rect(3).unwrap();
          assert_eq!(p.hit_test((row.x + 10.0, row.y + 14.0)), Some(SidebarListHit::Row(3)));
          assert_eq!(p.hit_test(centre(p.close_rect())), Some(SidebarListHit::Close));
          // Row 0 is scrolled above the view, behind the heading: not a hit.
          let hidden = p.row_rect(0).unwrap();
          assert!(hidden.bottom() <= p.rows_view().y);
          assert_eq!(p.hit_test((hidden.x + 10.0, hidden.y + 14.0)), None);
          // The heading text, the gap between rows and outside the pane miss.
          let h = p.heading_rect();
          assert_eq!(p.hit_test((h.x + 10.0, h.y + 14.0)), None);
          assert_eq!(p.hit_test((row.x + 10.0, row.bottom() + 1.0)), None);
          assert_eq!(p.hit_test((10.0, 10.0)), None);
      }
  }
  ```

  In `sidebar.rs` tests:

  ```rust
  #[test]
  fn a_list_takes_the_lower_part_of_the_panel_slot() {
      use crate::primitives::TruncateMode;
      use crate::widgets::{ListPaneRow, SidebarListHit, SidebarListPane};
      let rows = |n: usize| -> Vec<ListPaneRow> {
          (0..n).map(|i| ListPaneRow { label: format!("r{i}"), truncate: TruncateMode::End }).collect()
      };
      let plain = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false);
      assert_eq!(plain.list_rect(), None);
      assert_eq!(plain.panel_rect(), Some(Rect::new(49.0, 0.0, 239.0, 600.0)));

      let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
          .with_list(SidebarListPane::new(Rect::default(), "LIST · 3", rows(3)));
      assert_eq!(s.panel_rect(), Some(Rect::new(49.0, 0.0, 239.0, 467.0)));
      assert_eq!(s.list_rect(), Some(Rect::new(49.0, 467.0, 239.0, 133.0)));

      let capped = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
          .with_list(SidebarListPane::new(Rect::default(), "LIST · 50", rows(50)).with_scroll_y(1e9));
      assert_eq!(capped.list_rect(), Some(Rect::new(49.0, 300.0, 239.0, 300.0)));
      let pane = capped.list.as_ref().unwrap();
      assert_eq!(pane.scroll_y, pane.max_scroll());
      let hit = pane.row_rect(49).unwrap();
      assert_eq!(
          capped.hit_test((hit.x + 10.0, hit.y + 14.0)),
          Some(SidebarHit::List(SidebarListHit::Row(49)))
      );
  }

  #[test]
  fn with_panel_after_with_list_keeps_the_shrunk_slot_and_reclamps_the_scroll() {
      use crate::primitives::TruncateMode;
      use crate::widgets::{ListPaneRow, SidebarListPane};
      let items = (0..30).map(|i| TerminalListItem::new(Rect::default(), format!("t{i}"))).collect();
      let panel = SidebarPanel::new(Rect::default())
          .with_current(PanelSection { heading: "X · 30".into(), items })
          .with_scroll_y(5_000.0);
      let pane = SidebarListPane::new(
          Rect::default(),
          "LIST · 1",
          vec![ListPaneRow { label: "a".into(), truncate: TruncateMode::End }],
      );
      let a = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
          .with_list(pane.clone())
          .with_panel(panel.clone());
      let b = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
          .with_panel(panel)
          .with_list(pane);
      for s in [&a, &b] {
          let p = s.panel.as_ref().unwrap();
          assert_eq!(p.rect.height, 600.0 - SidebarListPane::content_height(1));
          assert_eq!(p.scroll_y, p.max_scroll());
      }
  }

  #[test]
  fn a_list_given_to_a_collapsed_card_or_without_rows_is_ignored() {
      use crate::widgets::SidebarListPane;
      let collapsed = Sidebar::new(Rect::new(0.0, 0.0, 48.0, 600.0), true)
          .with_list(SidebarListPane::new(Rect::default(), "LIST · 0", Vec::new()));
      assert!(collapsed.list.is_none());
      let empty = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0), false)
          .with_list(SidebarListPane::new(Rect::default(), "LIST · 0", Vec::new()));
      assert!(empty.list.is_none());
      assert_eq!(empty.panel_rect(), Some(Rect::new(49.0, 0.0, 239.0, 600.0)));
  }
  ```

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gallery sidebar`
  Expected: does not compile (`SidebarListPane` not found).

- [x] **Step 3: Implement**

  `sidebar_list_pane.rs`:

  ```rust
  //! The sidebar's list pane (#298): one terminal's list under a heading, in
  //! the lower part of the panel slot, with its own vertical scroll. Each row
  //! is a label and an insert button; the heading carries a close button.
  //!
  //! The pane draws no card; the enclosing `Sidebar` does. It is the single
  //! source of truth for the geometry of its heading, rows and buttons.

  use crate::primitives::{
      IconName, InteractionState, Radius, Rect, RoundedRect, Text, TruncateMode,
  };
  use crate::tokens::{Palette, TextStyle};
  use crate::ui_fonts::UiFonts;
  use crate::widgets::{IconButton, IconButtonSize};
  use noriba_render::{Bounds, Canvas, ClipShape};

  /// One row as the pane shows it.
  #[derive(Debug, Clone, PartialEq)]
  pub struct ListPaneRow {
      pub label: String,
      /// `Start` keeps a path's file name; `End` keeps a title's beginning.
      pub truncate: TruncateMode,
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum SidebarListHit {
      /// The body of row `n`.
      Row(usize),
      /// The insert button of row `n`.
      Insert(usize),
      /// The heading's close button.
      Close,
  }

  #[derive(Debug, Clone)]
  pub struct SidebarListPane {
      pub rect: Rect,
      pub heading: String,
      pub rows: Vec<ListPaneRow>,
      pub scroll_y: f32,
      /// `false` draws the insert buttons disabled (the terminal has exited).
      pub insert_enabled: bool,
  }

  impl SidebarListPane {
      /// The line between the panel above and this pane.
      pub const DIVIDER_PX: f32 = 1.0;
      /// Pad above the heading, below the last row and left / right of rows.
      pub const PAD_PX: f32 = 8.0;
      pub const HEADING_PX: f32 = 28.0;
      pub const ROW_PX: f32 = 28.0;
      pub const ROW_GAP_PX: f32 = 2.0;
      /// The insert and close buttons (`IconButtonSize::Sm`).
      pub const BUTTON_PX: f32 = 28.0;
      /// Left pad of a row's label inside the row.
      pub const LABEL_PAD_X: f32 = 12.0;
      pub const INSERT_LABEL: &'static str = "Insert into terminal";
      pub const CLOSE_LABEL: &'static str = "Close list";

      pub fn new(rect: Rect, heading: impl Into<String>, rows: Vec<ListPaneRow>) -> Self {
          Self {
              rect,
              heading: heading.into(),
              rows,
              scroll_y: 0.0,
              insert_enabled: true,
          }
      }

      /// Clamps to `0..=max_scroll()`; NaN becomes 0.
      pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
          self.scroll_y = if scroll_y.is_nan() {
              0.0
          } else {
              scroll_y.clamp(0.0, self.max_scroll())
          };
          self
      }

      pub fn with_insert_enabled(mut self, on: bool) -> Self {
          self.insert_enabled = on;
          self
      }

      /// Height of a pane that shows all `rows` rows without scrolling.
      pub fn content_height(rows: usize) -> f32 {
          Self::DIVIDER_PX + Self::PAD_PX + Self::HEADING_PX + rows_height(rows) + Self::PAD_PX
      }

      /// The pane's height in a panel slot `panel_height` tall: its content,
      /// at most half the slot (#298 D7).
      pub fn height_for(rows: usize, panel_height: f32) -> f32 {
          Self::content_height(rows)
              .min((panel_height / 2.0).floor())
              .max(0.0)
      }

      pub fn divider_rect(&self) -> Rect {
          Rect::new(self.rect.x, self.rect.y, self.rect.width, Self::DIVIDER_PX)
      }

      fn inner_width(&self) -> f32 {
          (self.rect.width - Self::PAD_PX * 2.0).max(0.0)
      }

      /// The heading band; it does not scroll.
      pub fn heading_rect(&self) -> Rect {
          Rect::new(
              self.rect.x + Self::PAD_PX,
              self.rect.y + Self::DIVIDER_PX + Self::PAD_PX,
              self.inner_width(),
              Self::HEADING_PX,
          )
      }

      pub fn close_rect(&self) -> Rect {
          let h = self.heading_rect();
          Rect::new(h.right() - Self::BUTTON_PX, h.y, Self::BUTTON_PX, Self::BUTTON_PX)
      }

      /// Where rows are visible: below the heading, down to the pane's bottom.
      pub fn rows_view(&self) -> Rect {
          let top = self.heading_rect().bottom();
          Rect::new(
              self.rect.x,
              top,
              self.rect.width,
              (self.rect.bottom() - top).max(0.0),
          )
      }

      pub fn max_scroll(&self) -> f32 {
          (rows_height(self.rows.len()) + Self::PAD_PX - self.rows_view().height).max(0.0)
      }

      /// A row's rect with the scroll applied; rows outside `rows_view` are
      /// still listed and are clipped by `draw`.
      pub fn row_rect(&self, index: usize) -> Option<Rect> {
          if index >= self.rows.len() {
              return None;
          }
          Some(Rect::new(
              self.rect.x + Self::PAD_PX,
              self.rows_view().y + index as f32 * (Self::ROW_PX + Self::ROW_GAP_PX) - self.scroll_y,
              self.inner_width(),
              Self::ROW_PX,
          ))
      }

      pub fn insert_rect(&self, index: usize) -> Option<Rect> {
          let row = self.row_rect(index)?;
          Some(Rect::new(
              row.right() - Self::BUTTON_PX,
              row.y,
              Self::BUTTON_PX,
              Self::BUTTON_PX,
          ))
      }

      /// The close button, then each visible row's button before its body.
      /// The heading text, gaps and anything outside the pane miss.
      pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarListHit> {
          if !contains(self.rect, point) {
              return None;
          }
          if contains(self.close_rect(), point) {
              return Some(SidebarListHit::Close);
          }
          if !contains(self.rows_view(), point) {
              return None;
          }
          for i in 0..self.rows.len() {
              if self.insert_rect(i).is_some_and(|r| contains(r, point)) {
                  return Some(SidebarListHit::Insert(i));
              }
              if self.row_rect(i).is_some_and(|r| contains(r, point)) {
                  return Some(SidebarListHit::Row(i));
              }
          }
          None
      }

      /// Divider, heading, close button, then the rows clipped to
      /// `rows_view`. Draws no card and no hover (the caller overlays it).
      pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
          // Radius::Full on a 1px-tall rect is a plain line.
          RoundedRect {
              rect: self.divider_rect(),
              radius: Radius::Full,
              fill: Some((palette.outline_variant, 1.0)),
              stroke: None,
          }
          .draw(canvas);

          let h = self.heading_rect();
          let style = TextStyle::LabelSm;
          let lh = style.line_height_px();
          Text::new(
              Rect::new(
                  h.x,
                  h.y + (h.height - lh) / 2.0,
                  (h.width - Self::BUTTON_PX).max(0.0),
                  lh,
              ),
              self.heading.clone(),
              style,
              palette.on_surface_variant,
          )
          .with_truncate(TruncateMode::End)
          .draw(canvas, fonts);
          IconButton::new(self.close_rect(), IconName::Close)
              .with_size(IconButtonSize::Sm)
              .draw(canvas, fonts, palette);

          let view = self.rows_view();
          canvas.push_clip(ClipShape::Rect {
              bounds: Bounds::from(view),
              antialiased: true,
          });
          let style = TextStyle::BodySm;
          let lh = style.line_height_px();
          let button_state = if self.insert_enabled {
              InteractionState::Idle
          } else {
              InteractionState::Disabled
          };
          for (i, row) in self.rows.iter().enumerate() {
              let Some(rect) = self.row_rect(i) else {
                  continue;
              };
              if rect.bottom() <= view.y || rect.y >= view.bottom() {
                  continue;
              }
              let label_width =
                  (rect.width - Self::LABEL_PAD_X - Self::BUTTON_PX).max(0.0);
              Text::new(
                  Rect::new(
                      rect.x + Self::LABEL_PAD_X,
                      rect.y + (rect.height - lh) / 2.0,
                      label_width,
                      lh,
                  ),
                  row.label.clone(),
                  style,
                  palette.on_surface,
              )
              .with_truncate(row.truncate)
              .draw(canvas, fonts);
              if let Some(button) = self.insert_rect(i) {
                  IconButton::new(button, IconName::Terminal)
                      .with_size(IconButtonSize::Sm)
                      .with_state(button_state)
                      .draw(canvas, fonts, palette);
              }
          }
          canvas.pop_clip();
      }
  }

  fn contains(r: Rect, (x, y): (f32, f32)) -> bool {
      x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
  }

  /// Height of `n` stacked rows with the gaps between them; 0 for none.
  fn rows_height(n: usize) -> f32 {
      if n == 0 {
          return 0.0;
      }
      n as f32 * SidebarListPane::ROW_PX + (n - 1) as f32 * SidebarListPane::ROW_GAP_PX
  }
  ```

  Adjust the `use` paths to where `IconName`, `InteractionState`, `Radius` and `RoundedRect` are really exported (`sidebar.rs` and `icon_button.rs` in the same folder show the working imports). If `Text` has no `with_truncate`, it does (`terminal_list_item.rs` uses it). Use the row text style the terminal rows use if `BodySm` reads visibly different next to them in the showcase; say which one you chose in the review comment.

  `sidebar.rs`:
  - module doc: mention that with a list the panel slot is split and the pane takes the lower part.
  - `SidebarHit::List(SidebarListHit)`; field `pub list: Option<SidebarListPane>` (`None` in `new`).
  - add:
    ```rust
    /// Puts `pane` in the lower part of the panel slot and gives the panel
    /// the rest; the panel's scroll is clamped again for its shorter rect.
    /// Ignored while collapsed and for a pane without rows. Order against
    /// `with_panel` does not matter.
    pub fn with_list(mut self, pane: SidebarListPane) -> Self {
        let Some(panel) = self.panel.take() else {
            return self;
        };
        if pane.rows.is_empty() {
            self.panel = Some(panel);
            return self;
        }
        let slot = Self::panel_slot(self.rect);
        let height = SidebarListPane::height_for(pane.rows.len(), slot.height);
        let upper = Rect::new(slot.x, slot.y, slot.width, slot.height - height);
        let lower = Rect::new(slot.x, upper.bottom(), slot.width, height);
        let mut placed = SidebarPanel::new(upper);
        if let Some(section) = panel.current {
            placed = placed.with_current(section);
        }
        if let Some(section) = panel.elsewhere {
            placed = placed.with_elsewhere(section);
        }
        self.panel = Some(placed.with_scroll_y(panel.scroll_y));
        let scroll_y = pane.scroll_y;
        self.list = Some(SidebarListPane { rect: lower, ..pane }.with_scroll_y(scroll_y));
        self
    }

    /// `None` without a list (and always while collapsed).
    pub fn list_rect(&self) -> Option<Rect> {
        self.list.as_ref().map(|l| l.rect)
    }
    ```
    `with_panel` already places into `self.panel`'s current rect, so it keeps the shrunk slot.
  - `hit_test`: after the rail branch, `if let Some(list) = &self.list && let Some(hit) = list.hit_test(point) { return Some(SidebarHit::List(hit)); }` and, when the point is inside the list's rect but hit nothing, return `None` (never fall through to the panel).
  - `draw`: after the panel, `if let Some(list) = &self.list { list.draw(canvas, fonts, palette); }`.

  Showcase (`viewer/sidebar_v0516_section.rs`): add two cards after the existing ones, built like the existing expanded card plus `.with_list(...)`: one with 3 rows (a file path with `TruncateMode::Start`, a long issue title with `End`, a short label) and one with 40 rows scrolled a little, and one of them with `with_insert_enabled(false)`. Update the section's height constant so the cards fit, and its caption text.

  Spec §5.4: replace "見出し 1 行（24 DIP）" with 28 DIP, "右端の入力ボタン（24 DIP 四方）" with 28 DIP, and add one line naming `IconName::Terminal` / `IconName::Close`.

- [x] **Step 4: Run tests, look at the showcase, run checks**

  Run: `cargo test -p noriba-gallery sidebar` — Expected: all pass (4 pane tests, 3 new card tests, the existing ones).
  Run: `cargo run -p noriba-gallery`, open the sidebar section, and check: the divider, the heading with the count and the close button, three rows with their buttons, the capped card cutting rows cleanly at its bottom, disabled buttons dimmer. Take a screenshot for the PR comment.
  Run: `cargo check-win` and `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict (with the screenshot)**

  Commit: `feat(gallery): add the sidebar list pane and split the panel slot for it (#298)`

---

## Phase 4: GUI integration

### Task 6: The pane in the widget tree (build, draw, hit targets)

**Files:**
- Modify: `crates/noriba-gui/src/widget_id.rs` (three ids)
- Modify: `crates/noriba-gui/src/dispatch.rs` (three `WidgetAction` variants, `widget_id_to_action` arms)
- Modify: `crates/noriba-gui/src/app/widget_dispatch.rs` (three arms calling Task 7's methods; in this task they call stubs defined in the new `app/list_ops.rs`)
- Create: `crates/noriba-gui/src/app/list_ops.rs` (in this task: the three methods with empty bodies returning nothing, each with a one-line doc; Task 7 fills them); Modify `app/mod.rs` (`mod list_ops;`)
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`SidebarListNode`, field `list` on `WidgetNode::Sidebar`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs` (`build_sidebar_node`), `widget_tree/draw/sidebar.rs` (`draw_sidebar`, `gallery_sidebar_from_node`)
- Modify: every other site listed under Review Focus for `WidgetNode::Sidebar {` (add `list: None` or `..`)
- Create: `crates/noriba-gui/src/widget_tree/build_sidebar_list_tests.rs` (declared next to `build_sidebar_tests`)
- Create: `crates/noriba-gui/tests/sidebar_list_hits.rs`

**Interfaces:**
- Consumes: `ListHub` (Task 2), `SidebarListPane` / `Sidebar::with_list` (Task 5).
- Produces:
  ```rust
  // widget_id.rs
  /// #298: the body of row `index` of the list pane, for list revision `rev`.
  SidebarListRow(u64, u16),
  /// #298: the insert button of that row.
  SidebarListInsert(u64, u16),
  /// #298: the list pane's close button.
  SidebarListClose(u64),

  // dispatch.rs
  /// #298: open a list row's target; `shift` as on a link click.
  ListOpenRow { rev: u64, index: u16, shift: bool },
  /// #298: type a list row's target into its terminal.
  ListInsertRow { rev: u64, index: u16 },
  /// #298: the pane's close button.
  ListClose { rev: u64 },

  // widget_tree/node.rs
  /// #298: the active terminal's list as the pane shows it.
  #[derive(Debug, Clone, PartialEq)]
  pub struct SidebarListNode {
      pub tid: TerminalId,
      pub rev: u64,
      pub heading: String,
      pub rows: Vec<noriba_gallery::widgets::ListPaneRow>,
      /// Clamped against this frame's pane.
      pub scroll_y: f32,
      pub insert_enabled: bool,
  }
  // WidgetNode::Sidebar gains:
  /// #298: `None` while collapsed, without an active local terminal, or
  /// when that terminal has no list.
  list: Option<SidebarListNode>,

  // app/list_ops.rs
  impl App {
      pub(in crate::app) fn open_list_row(&mut self, rev: u64, index: u16, shift: bool);
      pub(in crate::app) fn insert_list_row(&mut self, rev: u64, index: u16);
      pub(in crate::app) fn close_list(&mut self, rev: u64);
  }
  ```
  Heading text: `heading_text(title.unwrap_or("LIST"), rows.len())` (the panel's existing helper, so `Open issues` shows as `OPEN ISSUES · 12`).
  Row truncation: `TruncateMode::Start` when the row opens a file and `label == insert`; `TruncateMode::End` otherwise.

- [x] **Step 1: Write the failing tests**

  `widget_tree/build_sidebar_list_tests.rs` — read `build_sidebar_tests.rs` first and reuse its way of making an `AppState` with one project and terminals and of calling the build; then:

  ```rust
  // 1. the_active_terminals_list_becomes_the_pane_node
  //    state.lists.set(active, Some("Open issues".into()), vec![file_row("docs/a.md"), url_row("#1 Title")]);
  //    node.list == Some(SidebarListNode { tid: active, rev, heading: "OPEN ISSUES · 2",
  //        rows: [ {label "docs/a.md", Start}, {label "#1 Title", End} ], scroll_y: 0.0, insert_enabled: true })
  // 2. no_list_no_active_terminal_or_a_collapsed_sidebar_builds_no_pane
  //    (a) no list set -> None; (b) list set on a background terminal only -> None;
  //    (c) list set on the active terminal + state.sidebar_collapsed = true -> None, and
  //        state.lists.get(active) is still Some.
  // 3. the_default_heading_is_list
  //    title None, 3 rows -> heading "LIST · 3"
  // 4. the_scroll_is_clamped_and_written_back
  //    50 rows, state.lists.set_scroll_y(active, 1e9) -> node.list.scroll_y == the pane's max_scroll
  //    and state.lists.get(active).scroll_y == the same value (> 0).
  // 5. the_panel_rows_are_placed_in_the_shrunk_panel
  //    with 3 list rows on a 600-high sidebar, rebuild the gallery sidebar from the node
  //    (gallery_sidebar_from_node) and assert panel_rect().height == 600 - 133 and
  //    list_rect().height == 133.
  // 6. an_exited_terminal_disables_the_insert_buttons
  //    set the active terminal's status to TerminalStatus::Dead { .. } -> insert_enabled == false.
  ```

  Write each as a real test with those assertions.

  `tests/sidebar_list_hits.rs` — read `tests/sidebar_hits.rs` first and reuse its app setup and offscreen render; then:

  ```rust
  // 1. the_pane_pushes_a_row_target_a_button_target_and_the_close_target
  //    after a ListSet of 2 rows through app.handle_ipc_request and one render:
  //    app.hit_test_at(centre of row 0 left part)  == Some(WidgetId::SidebarListRow(rev, 0))
  //    app.hit_test_at(centre of row 0's button)   == Some(WidgetId::SidebarListInsert(rev, 0))
  //    app.hit_test_at(centre of the close button) == Some(WidgetId::SidebarListClose(rev))
  //    (take the rects from gallery_sidebar_from_node on the last tree's sidebar node)
  // 2. a_row_scrolled_out_of_the_pane_has_no_target
  //    60 rows, scroll to the end, render: the point where row 0 would be, above the rows view
  //    (inside the heading band's text) hits WidgetId::Sidebar, not a row.
  // 3. without_a_list_the_hit_map_has_no_list_target_and_terminal_rows_still_hit
  //    no list: clicking where the pane would be gives WidgetId::Sidebar;
  //    the terminal row still gives WidgetId::TerminalListItem(tid).
  // 4. a_collapsed_sidebar_has_no_list_target
  ```

  In `tests/dispatch_matrix.rs` add the three ids to the matrix the file keeps (it lists every `WidgetId` against its action), with `MOD_SHIFT` in `ClickCtx::mods` giving `shift: true`.

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --lib build_sidebar_list` and `cargo test -p noriba-gui --test sidebar_list_hits --test dispatch_matrix`
  Expected: do not compile.

- [x] **Step 3: Implement**

  `widget_id.rs`: add the three variants after `TerminalListItem(TerminalId)`.

  `dispatch.rs`: add the three `WidgetAction` variants after `SelectTerminal`; in `widget_id_to_action`, after the `TerminalListItem` arm:

  ```rust
  WidgetId::SidebarListRow(rev, index) => Some(WidgetAction::ListOpenRow {
      rev,
      index,
      shift: ctx.mods & crate::window::MOD_SHIFT != 0,
  }),
  WidgetId::SidebarListInsert(rev, index) => Some(WidgetAction::ListInsertRow { rev, index }),
  WidgetId::SidebarListClose(rev) => Some(WidgetAction::ListClose { rev }),
  ```

  `app/widget_dispatch.rs`, after the `SelectTerminal` arm:

  ```rust
  WidgetAction::ListOpenRow { rev, index, shift } => {
      self.open_list_row(rev, index, shift);
      None
  }
  WidgetAction::ListInsertRow { rev, index } => {
      self.insert_list_row(rev, index);
      None
  }
  WidgetAction::ListClose { rev } => {
      self.close_list(rev);
      None
  }
  ```

  `widget_tree/node.rs`: add `SidebarListNode` above `WidgetNode` and the `list` field after `elsewhere_heading`.

  `widget_tree/build.rs`, in `build_sidebar_node`:
  - after `elsewhere_heading` is computed:
    ```rust
    // #298: the active terminal's list, shown under the panel. A remote
    // terminal is never in `find_terminal`, so it never has one.
    let list_source = (!collapsed)
        .then_some(state.active_terminal)
        .flatten()
        .and_then(|tid| {
            let spec = state.find_terminal(tid)?;
            let list = state.lists.get(tid)?;
            Some((tid, spec.status == TerminalStatus::Alive, list.clone()))
        });
    ```
    (import `TerminalStatus` as the file's other code does; if cloning the whole list per frame is a concern, clone only the labels: build the `Vec<ListPaneRow>` here instead of cloning `TerminalList`.)
  - when building `sidebar`, add the pane before the reveal block:
    ```rust
    if let Some((_, alive, list)) = &list_source {
        let rows = list
            .rows
            .iter()
            .map(|row| ListPaneRow {
                label: row.label.clone(),
                truncate: if matches!(row.open, ListOpen::File { .. }) && row.label == row.insert {
                    TruncateMode::Start
                } else {
                    TruncateMode::End
                },
            })
            .collect();
        let heading = heading_text(list.title.as_deref().unwrap_or("LIST"), list.rows.len());
        sidebar = sidebar.with_list(
            GallerySidebarListPane::new(Rect::default(), heading, rows)
                .with_scroll_y(list.scroll_y)
                .with_insert_enabled(*alive),
        );
    }
    ```
    The reveal block and the row rects below then read the shrunk panel.
  - after `state.panel_scroll_y = panel.scroll_y;` write the pane's clamped scroll back and build the node:
    ```rust
    let list = match (&list_source, &sidebar.list) {
        (Some((tid, alive, source)), Some(pane)) => {
            state.lists.set_scroll_y(*tid, pane.scroll_y);
            Some(SidebarListNode {
                tid: *tid,
                rev: source.rev,
                heading: pane.heading.clone(),
                rows: pane.rows.clone(),
                scroll_y: pane.scroll_y,
                insert_enabled: *alive,
            })
        }
        _ => None,
    };
    ```
    and put `list` into `WidgetNode::Sidebar { .. }`.

  `widget_tree/draw/sidebar.rs`:
  - `gallery_sidebar_from_node`: destructure `list` too and, after `.with_panel(...)`, apply
    ```rust
    let sidebar = match list {
        Some(l) => sidebar.with_list(
            SidebarListPane::new(Rect::default(), l.heading.clone(), l.rows.clone())
                .with_scroll_y(l.scroll_y)
                .with_insert_enabled(l.insert_enabled),
        ),
        None => sidebar,
    };
    ```
  - `draw_sidebar`: destructure `list`; after the row hits are pushed, push the pane's targets, rows first, then buttons (a later push wins the query, as the rail's buttons already rely on):
    ```rust
    let mut list_rows: Vec<(Rect, Rect, WidgetId)> = Vec::new();
    let mut list_buttons: Vec<(Rect, Rect, WidgetId)> = Vec::new();
    let mut list_close: Option<(Rect, WidgetId)> = None;
    if let (Some(node), Some(pane)) = (list, sidebar.list.as_ref()) {
        let view = pane.rows_view();
        for i in 0..pane.rows.len() {
            let Ok(index) = u16::try_from(i) else { break };
            if let Some(row) = pane.row_rect(i)
                && let Some(hit) = intersect(row, view)
            {
                list_rows.push((row, hit, WidgetId::SidebarListRow(node.rev, index)));
            }
            if let Some(button) = pane.insert_rect(i)
                && let Some(hit) = intersect(button, view)
            {
                list_buttons.push((button, hit, WidgetId::SidebarListInsert(node.rev, index)));
            }
        }
        list_close = Some((pane.close_rect(), WidgetId::SidebarListClose(node.rev)));
    }
    ```
    Push `list_rows` with `Radius::Sm`, then `list_buttons` and the close button with `Radius::Full`, after the existing pushes. After `sidebar.draw(...)`, draw hovers: `draw_clipped_hovers` for `list_rows` (radius `Radius::Sm`) and `list_buttons` (`Radius::Full`) clipped to the pane's `rows_view()`, and `draw_hover_overlay` for the close button. Verify in `hit_test.rs` (`HitTestMap::query`) which of two overlapping pushes wins and order the pushes so the button wins over its row; the hit test in Step 1 pins it.
  - Update the function's doc comment (hit targets list).

  `app/list_ops.rs` (stubs for this task):

  ```rust
  //! #298: what a click in the sidebar's list pane does.

  use super::App;

  impl App {
      /// Open row `index` of the active terminal's list in its viewer.
      pub(in crate::app) fn open_list_row(&mut self, _rev: u64, _index: u16, _shift: bool) {}

      /// Type row `index`'s target into the active terminal, without Enter.
      pub(in crate::app) fn insert_list_row(&mut self, _rev: u64, _index: u16) {}

      /// Remove the active terminal's list.
      pub(in crate::app) fn close_list(&mut self, _rev: u64) {}
  }
  ```

  Every other `WidgetNode::Sidebar { .. }` site from Review Focus: add `list: None` where the node is built, `..` or `list: _` where it is destructured in full.

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-gui --lib build_sidebar` — Expected: the 6 new tests and the existing build tests pass.
  Run: `cargo test -p noriba-gui --test sidebar_list_hits --test sidebar_hits --test dispatch_matrix --test hit_test --test widget_tree_draw_smoke` — Expected: all pass.
  Run: `cargo test -p noriba-gui --lib sidebar` — Expected: the existing sidebar app tests pass unchanged.
  Run: `cargo test -p noriba-gui --test pixel_snapshots` on the host OS — Expected: unchanged baselines pass (no list in any scene yet).
  Run: `cargo check-win` and `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict**

  Commit: `feat(gui): show the active terminal's list pane in the sidebar (#298)`

---

### Task 7: Open, insert and close (security-relevant)

**Files:**
- Modify: `crates/noriba-gui/src/app/list_ops.rs` (fill the three methods)
- Modify: `crates/noriba-gui/src/app/links.rs` (extract `queue_link_probe`)
- Modify: `crates/noriba-gui/src/browser/link_route.rs` (`LinkOrigin::List`, its arm, its rows in `route_table`)
- Create: `crates/noriba-gui/src/app/tests/list_ops.rs`; Modify `app/tests/mod.rs`

**Interfaces:**
- Consumes: `ListHub` (Task 2), the three `App` method signatures (Task 6), `App::spawn_link_probe` / `finish_link_job` (`app/links.rs`), `App::route_web_link` (`app/browser/links.rs`), `crate::viewer::url::validate_link_web`, `crate::messaging::sanitize_content`, `App::paste_into` (`app/input/dnd.rs`).
- Produces:
  ```rust
  // app/links.rs
  /// Queue a click probe for the absolute `path`; `false` when the same
  /// probe is already running for `tid` or `MAX_LINK_JOBS` are in flight.
  pub(in crate::app) fn queue_link_probe(&mut self, tid: TerminalId, path: PathBuf, line: Option<u32>) -> bool;

  // browser/link_route.rs
  /// #298: a row of a terminal's sidebar list and the label shown on it.
  LinkOrigin::List { shown: String },
  ```
  `LinkOrigin::List` routes exactly as `Osc8` does: confirm unless the label is the URL itself; an IDN host always confirms.

- [x] **Step 1: Write the failing tests**

  `browser/link_route.rs`, in `route_table` or next to it:

  ```rust
  #[test]
  fn a_list_row_confirms_unless_its_label_is_the_url() {
      let u = url("https://example.com/i/12");
      let n = OpenLinksIn::Noriba;
      let label = |s: &str| LinkOrigin::List { shown: s.into() };
      assert_eq!(link_route(&label("#12 Fix the bug"), &u, false, n), LinkRoute::Browser { confirm: true });
      assert_eq!(
          link_route(&label("https://example.com/i/12"), &u, false, n),
          LinkRoute::Browser { confirm: false }
      );
      assert_eq!(link_route(&label("#12"), &u, true, n), LinkRoute::System);
      let idn = url("https://xn--e1afmkfd.example/");
      assert_eq!(
          link_route(&label("https://xn--e1afmkfd.example/"), &idn, false, n),
          LinkRoute::Browser { confirm: true }
      );
  }
  ```

  `app/tests/list_ops.rs` — read `app/tests/links.rs` (probe results and notices), `app/tests/browser_links.rs` (the confirmation modal and `open_url_in_browser` effects) and `app/tests/messaging_inject.rs` (reading what the `FakePty` was sent, and turning bracketed paste on) first, and reuse their helpers. Tests, each written in full:

  ```rust
  // Setup helper: an app with one fake-session terminal `t` (active), and
  // `set_list(&mut app, t, rows)` through app.handle_ipc_request(IpcRequest::ListSet{..}),
  // returning the rev (app.state().lists.get(t).unwrap().rev).

  // --- insert (audit criteria 1, 2) ---
  // 1. the_button_types_the_target_as_written_and_never_enter
  //    row insert "docs/a.md:3"; app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
  //    the fake pty received exactly b"docs/a.md:3" (no \r, no \n).
  // 2. with_bracketed_paste_the_target_is_wrapped_and_still_no_enter
  //    after the shell sent ESC[?2004h: received == b"\x1b[200~docs/a.md:3\x1b[201~".
  // 3. a_row_that_slipped_past_the_checks_is_still_sanitized
  //    put a row straight into app.test_state_mut().lists.set(..) with
  //    insert "a\x1b[201~\nrm -rf ~\r" (bypassing validate): what the pty receives holds
  //    no ESC, no "\x1b[201~" inside the text, no CR and no LF, with and without bracketed paste.
  // 4. an_exited_terminal_gets_nothing
  //    mark the terminal Dead: dispatch(ListInsertRow) writes nothing and does not panic.
  // 5. a_stale_rev_or_an_index_out_of_range_does_nothing
  //    ListInsertRow { rev: rev + 1, index: 0 } and { rev, index: 9 }: nothing written.
  // 6. the_list_of_a_background_terminal_is_not_reachable
  //    list on terminal b, active terminal a: ListInsertRow { rev_of_b, 0 } writes to neither.

  // --- open (audit criteria 3, 4) ---
  // 7. a_file_row_opens_in_the_viewer_through_the_probe
  //    a temp .md file; dispatch(ListOpenRow { rev, index: 0, shift: false });
  //    drive the probe to completion the way app/tests/links.rs does (wait for the
  //    job, then app.sync_link_probes()); app.state().viewer.get(t).unwrap().path ==
  //    the canonical path of the temp file.
  // 8. a_file_row_with_a_line_opens_at_that_line
  //    ListOpen::File { line: Some(2) } on a 3-line .md: the viewer's pending location is
  //    Lines { first: 2, last: 2 } (assert as app/tests/links.rs asserts a `path:line` link).
  // 9. a_missing_file_shows_file_not_found_and_opens_nothing
  //    the notice text starts with "File not found: " and the viewer stays closed.
  // 10. a_folder_asks_before_opening_it_outside
  //    a temp dir as the target: the top modal is ModalForm::OpenExternal.
  // 11. a_url_row_with_a_title_label_asks_before_navigating
  //    label "#12 Fix", url https://example.com/i/12: the browser confirmation modal is
  //    on top and no page was opened.
  // 12. a_url_row_whose_label_is_the_url_opens_without_asking
  //    label == url: the terminal's web slot now holds that URL (assert as browser_links.rs does).
  // 13. shift_sends_a_url_row_to_the_os_browser_confirmation
  //    ListOpenRow { shift: true } with open_links_in = Noriba: ModalForm::OpenExternal.
  // 14. a_second_click_while_the_probe_runs_adds_no_second_job
  //    two dispatches back to back: app.link_probes.len() == 1.

  // --- close ---
  // 15. the_close_button_removes_the_list_and_a_stale_rev_does_not
  //    ListClose { rev: rev + 1 } keeps it; ListClose { rev } removes it.
  ```

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --lib list_ops` and `cargo test -p noriba-gui --lib link_route`
  Expected: `link_route` does not compile (`LinkOrigin::List`); after adding only the variant, the `list_ops` tests fail (stubs do nothing).

- [x] **Step 3: Implement**

  `browser/link_route.rs`: add the variant after `Osc8` and the arm

  ```rust
  LinkOrigin::Osc8 { shown } | LinkOrigin::List { shown } => shown_matches(shown, url),
  ```

  `app/links.rs`: extract the queueing part of `activate_link_hit`'s `Path` branch, behaviour unchanged:

  ```rust
  /// Queue a click probe for the absolute `path`; `false` when the same
  /// probe is already running for `tid` or `MAX_LINK_JOBS` are in flight.
  pub(in crate::app) fn queue_link_probe(
      &mut self,
      tid: TerminalId,
      path: PathBuf,
      line: Option<u32>,
  ) -> bool {
      let pending = self
          .link_probes
          .iter()
          .any(|j| j.tid == tid && j.path == path);
      if pending || self.link_probes.len() >= MAX_LINK_JOBS {
          return false;
      }
      let rx = self.spawn_link_probe(path.clone());
      self.link_probes.push(LinkProbeJob { tid, line, path, rx });
      true
  }
  ```

  and the branch becomes

  ```rust
  LinkTarget::Path { text, line } => {
      let Some(path) = self.resolve_link_target_path(tid, &text) else {
          return;
      };
      self.queue_link_probe(tid, path, line);
  }
  ```

  `app/list_ops.rs`:

  ```rust
  //! #298: what a click in the sidebar's list pane does. Every action names
  //! the list revision it was aimed at (the hit map is one frame old): a list
  //! replaced since then is left alone. Only the active terminal's list can
  //! be clicked, and only through the GUI.

  use noriba_viewer::list::{ListOpen, ListRow};

  use super::App;
  use crate::browser::link_route::LinkOrigin;
  use crate::state::ids::TerminalId;

  impl App {
      /// The active terminal and row `index` of its list, when the list is
      /// still revision `rev`.
      fn list_row(&self, rev: u64, index: u16) -> Option<(TerminalId, ListRow)> {
          let tid = self.state.active_terminal?;
          let list = self.state.lists.get(tid).filter(|l| l.rev == rev)?;
          Some((tid, list.rows.get(usize::from(index))?.clone()))
      }

      /// Open row `index` of the active terminal's list in its viewer. A
      /// file goes through the same probe as a clicked terminal link (the
      /// viewer, the confirmation and "File not found" all use the canonical
      /// path the probe returns); a URL through `route_web_link`, where a
      /// label that is not the URL itself asks first.
      pub(in crate::app) fn open_list_row(&mut self, rev: u64, index: u16, shift: bool) {
          let Some((tid, row)) = self.list_row(rev, index) else {
              return;
          };
          match row.open {
              ListOpen::File { path, line } => {
                  self.queue_link_probe(tid, path, line);
              }
              ListOpen::Url { url } => {
                  let Some(url) = crate::viewer::url::validate_link_web(&url) else {
                      return;
                  };
                  self.route_web_link(tid, url, LinkOrigin::List { shown: row.label }, shift);
              }
          }
      }

      /// Type row `index`'s target into the active terminal as a paste and
      /// never send Enter. The text was checked when the list was set; it is
      /// sanitized again here so nothing but printable text reaches the PTY,
      /// and `paste_into(.., false)` turns any line break into a space on a
      /// terminal without bracketed paste.
      pub(in crate::app) fn insert_list_row(&mut self, rev: u64, index: u16) {
          let Some((tid, row)) = self.list_row(rev, index) else {
              return;
          };
          let text: String = crate::messaging::sanitize_content(&row.insert)
              .chars()
              .filter(|c| !c.is_control())
              .collect();
          if text.is_empty() {
              return;
          }
          if self.paste_into(tid, &text, false) {
              self.focus_terminal_after_list_insert();
          }
      }

      /// Remove the active terminal's list (the pane's close button).
      pub(in crate::app) fn close_list(&mut self, rev: u64) {
          let Some(tid) = self.state.active_terminal else {
              return;
          };
          if self.state.lists.get(tid).is_some_and(|l| l.rev == rev) && self.state.lists.clear(tid) {
              self.list_changed();
          }
      }
  }
  ```

  The `.filter(|c| !c.is_control())` after `sanitize_content` drops the TAB / CR / LF that `sanitize_content` keeps for messages: a list target is one line.

  `focus_terminal_after_list_insert`: the keyboard must end up on the terminal so the user can go on typing (spec §5.5). Find how a click on the terminal body takes the keyboard back from the viewer and the in-app browser (`set_viewer_focused(false)` and the browser's focus hand-back around `browser_focus_body` / `focus_settled`, invariants §18 and #264) and call that same path; write it as a private method in `list_ops.rs` with a doc comment naming what it calls. Add a test `inserting_takes_the_keyboard_back_from_the_viewer` (open a viewer, focus it, press the button, assert `viewer_focused` is false). Do not invent a second focus mechanism; if no shared function exists, extract one from the terminal-body click path and use it from both.

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-gui --lib list_ops` — Expected: 16 passed.
  Run: `cargo test -p noriba-gui --lib link` — Expected: the link tests and `route_table` pass unchanged plus the new one.
  Run: `cargo test -p noriba-gui --test link_click_router` — Expected: unchanged.
  Run: `cargo check-win` and `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict**

  Commit: `feat(gui): open and insert sidebar list rows through the link probe and paste (#298)`
  The review comment states, per audit criterion 1-4, which test proves it.

---

### Task 8: Wheel, tooltips and the click path end to end

**Files:**
- Modify: `crates/noriba-gui/src/app/sidebar.rs` (`wheel_over_sidebar`, `LIST_WHEEL_PX`)
- Modify: `crates/noriba-gui/src/app/input/tooltip.rs` (`tooltip_target`)
- Modify: `crates/noriba-gui/src/app/tests/sidebar_scroll.rs` and `app/tests/tooltip.rs` (new tests; if either file would pass ~1,000 lines, put them in `app/tests/list_pane_input.rs`)
- Create: `crates/noriba-gui/src/app/tests/list_pane_input.rs` (the click-through tests)

**Interfaces:**
- Consumes: Tasks 6 and 7.
- Produces: `App::LIST_WHEEL_PX: f32 = 3.0 * (SidebarListPane::ROW_PX + SidebarListPane::ROW_GAP_PX)`.

- [x] **Step 1: Write the failing tests**

  ```rust
  // sidebar_scroll (wheel)
  // 1. a_wheel_over_the_list_pane_scrolls_the_list_and_not_the_panel
  //    60 list rows, many terminals; wheel_over_sidebar(-1, x in pane, y in pane) ==
  //    Some(WheelOutcome::LocalScrolled); lists.get(t).scroll_y == App::LIST_WHEEL_PX;
  //    state.panel_scroll_y unchanged.
  // 2. a_wheel_over_the_panel_above_the_pane_still_scrolls_the_panel
  // 3. a_wheel_up_at_the_top_of_the_list_is_a_noop
  //    Some(WheelOutcome::NoOp), scroll_y stays 0.
  // 4. the_next_frame_clamps_a_list_scrolled_past_its_end
  //    ten notches down on a 6-row capped list, render: scroll_y == the pane's max_scroll.

  // tooltip
  // 5. a_list_row_shows_its_full_label
  //    hover WidgetId::SidebarListRow(rev, 0): tooltip text == the row's label, even when
  //    the row opens a URL (the text never contains "https://").
  // 6. the_buttons_name_what_they_do
  //    SidebarListInsert -> "Insert into terminal"; SidebarListClose -> "Close list".
  // 7. a_stale_row_id_has_no_tooltip
  //    hover SidebarListRow(rev + 1, 0) -> None.

  // list_pane_input (through InputRouter::on_mouse_down, helpers as in
  // app/tests/remote_input_panel.rs: `click`, `hit_centre`)
  // 8. a_left_click_on_the_button_types_into_the_terminal
  // 9. a_left_click_on_the_row_body_starts_the_probe  (link_probes.len() == 1)
  // 10. a_shift_click_on_a_url_row_asks_for_the_os_browser
  // 11. a_right_or_middle_click_on_a_row_does_nothing
  //     (invariants §4: a non-left button acts only on the terminal body)
  // 12. a_click_on_the_close_button_removes_the_pane_on_the_next_frame
  //     after the click and a render, the sidebar node's `list` is None and the panel is
  //     back to the full slot height.
  // 13. a_click_after_the_list_was_replaced_hits_nothing_stale
  //     render, then ListSet again (new rev) WITHOUT rendering, then click where the old
  //     button was: nothing is written to the pty.
  ```

  Write each in full with the named helpers.

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --lib sidebar_scroll tooltip list_pane_input` (one filter at a time)
  Expected: tests 1, 3, 4, 5, 6, 7 fail; 8-13 pass or fail depending on Tasks 6-7 (they pin the behaviour end to end either way).

- [x] **Step 3: Implement**

  `app/sidebar.rs`:

  ```rust
  /// One wheel notch scrolls the list pane by three rows.
  pub const LIST_WHEEL_PX: f32 = 3.0 * (SidebarListPane::ROW_PX + SidebarListPane::ROW_GAP_PX);
  ```

  and in `wheel_over_sidebar`, after the rect test and before `on_rail`:

  ```rust
  // #298: the list pane scrolls on its own; the next build clamps the top.
  let pane = self
      .last_sidebar_node()
      .and_then(|node| crate::widget_tree::draw::gallery_sidebar_from_node(node, None, None))
      .and_then(|s| s.list_rect());
  if let Some(pane) = pane
      && dip_x >= pane.x
      && dip_y >= pane.y
      && dip_y < pane.y + pane.height
      && let Some(tid) = self.state.active_terminal
      && let Some(list) = self.state.lists.get(tid)
  {
      let next = (list.scroll_y - notches as f32 * Self::LIST_WHEEL_PX).max(0.0);
      if next == list.scroll_y {
          return Some(WheelOutcome::NoOp);
      }
      self.state.lists.set_scroll_y(tid, next);
      self.window().invalidate();
      return Some(WheelOutcome::LocalScrolled);
  }
  ```

  (use the path `gallery_sidebar_from_node` is really exported at; `app/input/rail_drag.rs` already calls it.)

  `app/input/tooltip.rs`, in `tooltip_target` before the `_ => return None` arm:

  ```rust
  // #298: the full label only; a row's target (a path or a URL) is
  // never shown (invariants §18 "No Leaks").
  WidgetId::SidebarListRow(rev, index) => {
      let tid = self.state.active_terminal?;
      let list = self.state.lists.get(tid).filter(|l| l.rev == *rev)?;
      (list.rows.get(usize::from(*index))?.label.clone(), TooltipSide::Right)
  }
  WidgetId::SidebarListInsert(..) => {
      (SidebarListPane::INSERT_LABEL.to_string(), TooltipSide::Right)
  }
  WidgetId::SidebarListClose(_) => {
      (SidebarListPane::CLOSE_LABEL.to_string(), TooltipSide::Right)
  }
  ```

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-gui --lib sidebar_scroll`, `... tooltip`, `... list_pane_input` — Expected: all pass.
  Run: `cargo test -p noriba-gui --test input_router --test mouse_clipboard_router` — Expected: unchanged.
  Run: `cargo check-win` and `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict**

  Commit: `feat(gui): scroll the sidebar list pane and give its rows and buttons tooltips (#298)`

---

## Phase 5: Pixel scene and whole-branch checks

### Task 9: Pixel scene and final verification

**Files:**
- Modify: `crates/noriba-gui/tests/pixel_snapshots.rs` (scene `sidebar-list`)
- Create: the scene's baselines (blessed per OS)

- [x] **Step 1: Add the scene**

  ```rust
  /// #298: the expanded sidebar with the active terminal's list in the lower
  /// part of the panel: a path row (elided from the left), a long title row
  /// (elided at the end) and a short one, under `OPEN ISSUES · 3`.
  fn scene_sidebar_list(app: &mut App) {
      scene_base(app);
      let tid = app.test_state_mut().active_terminal.expect("active terminal");
      // Build three rows and call app.test_state_mut().lists.set(tid, Some("Open issues".into()), rows).
  }
  ```

  Register it as `("sidebar-list", scene_sidebar_list, None)` next to `sidebar-expanded`. Use fixed absolute paths in the rows (they are never opened): pick them per OS with `cfg!(windows)` so `validate`-shaped data stays honest, and labels that do not depend on the OS.

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --test pixel_snapshots sidebar_list`
  Expected: FAIL, no baseline for `sidebar-list`.

- [x] **Step 3: Bless and look**

  Run: `cargo xtask qa bless`, then open the new baseline image and check it against the gallery showcase of Task 5 (divider, heading, three rows, buttons, no clipped glyphs). Confirm with `git status` that **only** the `sidebar-list` baselines changed; any other changed baseline is a regression to fix, not to bless.

- [x] **Step 4: Whole-branch verification** (each command's real output goes into the PR comment)

  - `cargo fmt --all --check`
  - `cargo check-win` and `cargo check-mac`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace 2>&1 | grep -E "^test result:" | awk '{p+=$4; f+=$6; i+=$8} END {print p, f, i}'` — Expected: failed = 0 (trust the per-line results, not the pipe's exit code).
  - `wc -l` on every file this branch touched — none over ~1,000 lines that was under it before.
  - `grep -rn "allow(" $(git diff --name-only main...HEAD -- '*.rs')` shows no new `#[allow]`.
  - Manual smoke in a dev build (`cargo run -p noriba-gui`), from a terminal inside it:
    - `ls | noriba-cli list set --title Files` shows the pane; a click on a `.md` row opens the viewer; the button types the name with no Enter.
    - `printf '#1 Example\thttps://example.com/\n' | noriba-cli list set` then a row click asks before opening; the button types the URL.
    - `noriba-cli list clear` and the close button both remove the pane; a second terminal shows no pane; switching back shows it again.
  - Clean up: stop every subagent and stray test process (never a process named `noriba.exe`).

- [x] **Step 5: Commit, push, post the review verdict**

  Commit: `test(gui): add the sidebar list pixel scene (#298)`
  The macOS baselines are blessed on the Mac during Gate 1 of the release (or by the Mac terminal when asked through `noriba-cli msg`); say so in the PR comment.

---

## Amendment 2 (2026-12-01): a line without a tab finds its target inside the line

Decided by the maintainer after trying the branch: PowerShell's `ls` reaches a native command as table text, so every row became a path that does not exist ("File not found"). Spec §5.5a holds the rule; where it and a task above disagree, §5.5a wins.

### Task 10: target detection for lines without a tab, and rows without a target (security-relevant: the CLI now checks that a file exists)

**Files:** `crates/noriba-terminal/src/terminal/{links.rs,mod.rs}`, `crates/noriba-terminal/src/lib.rs` (export `find_links`), `crates/noriba-viewer/src/list.rs` (`open: Option<ListOpen>`), `crates/noriba-gui/src/bin/noriba-cli/{list_input.rs,main.rs}`, the GUI call sites of `ListRow.open` (`app/list_ops.rs`, `app/list_ipc.rs`, tests), `crates/noriba-gui/tests/noriba_cli_list.rs`.

- [x] Step 1: failing tests (the four-step rule of §5.5a, PowerShell table text, shape check before the existence check, a row without a target on the wire and in `open_list_row`)
- [x] Step 2: implement; `cargo check-win`, `cargo check-mac`
- [x] Step 3: commit `feat(cli): find a list row's target inside a line without a tab (#298)`

### Task 11: rows without a target look and behave as plain text

**Files:** `crates/noriba-gallery/src/widgets/sidebar_list_pane.rs`, `crates/noriba-gallery/src/viewer/sidebar_v0516_section.rs`, `crates/noriba-gui/src/widget_tree/{node.rs,build.rs,draw/sidebar.rs}`, tests, `crates/noriba-gui/tests/pixel_snapshots.rs` (the `sidebar-list` scene gains one such row).

- [ ] Step 1: failing tests (no hover highlight, the dimmer existing token, the insert button and the tooltip unchanged)
- [ ] Step 2: implement; showcase card; scene row
- [ ] Step 3: commit `feat(gui): draw sidebar list rows without a target as plain text (#298)`

---

## After the tasks (separate skills, not part of this plan's task list)

1. **`noriba-qa-manifest`**: new `docs/qa/sidebar-list.toml` (prefix `SLIST-`) with one entry per spec §2 goal and per audit criterion 1-6, each pointing at the test that proves it; `cargo xtask qa lint`.
2. **`noriba-doc-sync`**: user guides (en / ja), `README` command list, `.agents/rules/invariants.md` (new section "Sidebar list": rev-tagged ids, GUI-only insert, no target in the sidebar or tooltips, never saved, never mirrored; §4 and §10 cross-references), `CLAUDE.md` (section count), a new skill `skills/noriba-list/SKILL.md` (with the `gh issue list` / `gh pr list` recipes) synced to `~/.dotfiles/claude/skills/`.
3. **`noriba-release-gate`** when the maintainer decides to release.
