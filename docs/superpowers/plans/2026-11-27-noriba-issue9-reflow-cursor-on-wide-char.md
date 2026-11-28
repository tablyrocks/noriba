# Reflow Cursor on a Wide Character Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** After a reflow on resize, a cursor that sat on the continuation cell of a wide character is still on that cell, instead of one column to the right.

**Architecture:** Reflow remembers the cursor as "character index on a logical line"; a wide character counts as one, so the continuation cell and the position after the character collapse into one number. The fix adds the cell inside the character (`CursorInLine { line, chars, cell_in_char }`) and adds it back when the line is re-chunked. Before the fix, two behaviour-neutral moves make room: the reflow code leaves `terminal/ops.rs` (984 lines) for a new `terminal/reflow.rs`, and the tests in `terminal/tests/reflow.rs` (1,014 lines) that are not about reflow move to other test files, so no QA reference changes.

**Tech Stack:** Rust 1.98.1, `noriba-terminal` (pure Rust).

**Spec:** [`docs/superpowers/specs/2026-11-27-noriba-issue9-reflow-cursor-on-wide-char-design.md`](../specs/2026-11-27-noriba-issue9-reflow-cursor-on-wide-char-design.md)

**Security Review:** Not Required. Points for the normal Gate 2 review, from spec §4:
1. Reflow works on a buffer built from untrusted PTY output; the new arithmetic must not index out of range or panic for any content and width (randomized test, Task 3).
2. After reflow `cursor_col < cols` and the cursor row is inside the live screen (invariants §1).

**Issue:** #9 — branch `feature/issue-9-reflow-cursor-on-wide-char` (board: In Progress).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending in `(#9)`, English comments. Preserve every existing comment and doc comment; the two move tasks change no line of moved code or tests beyond what compiling at the new location needs (`use` lines, visibility, module declarations).
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` clean.
- No `#[allow(dead_code)]`, no weakened assertions.
- Byte strings and string literals in Rust sources use escape text (backslash-x-1-b, `\u{6f22}`), never a raw ESC byte (0x1B). Check every changed file at byte level before committing: `python -c "import sys;print(open(sys.argv[1],'rb').read().count(bytes([27])))" <file>` must print 0. Non-ASCII literals such as the wide character itself are written as `\u{...}` escapes in new code.
- A worker sends its "ready" status only after its commit exists (`git log -1` shows it, `git status` is clean) and its report is written.
- The names of tests referenced by `docs/qa/terminal-vt.toml` (`VT-023`, `VT-024`: 20 tests under `terminal::tests::reflow::`) must not change.
- No changes under `crates/noriba-gui/`.
- The same branch is worked on from several PCs: `git fetch origin` and integrate before every push; never force-push.
- Never stop or touch a process named exactly `noriba.exe`.

## Facts established while planning
- Baseline at `e3055db6`: `cargo test -p noriba-terminal --lib -- --list` shows **538** tests, **81** of them under `terminal::tests::reflow::`.
- The reflow items in `terminal/ops.rs` (`reflow_to_cols`, `LogicalLine`, `is_fill_blank`, `reflow_screen_to_cols`, `CollectedLines`, `collect_logical_lines`, `append_row`, `append_char_cells`, `char_count`, `char_count_up_to`, `reflow_lines`) are used nowhere outside `ops.rs` (grep over `crates/`). `resize` stays in `ops.rs` and calls `self.reflow_to_cols(cols)`.
- `tests::reflow::` is referenced only by `docs/qa/terminal-vt.toml` (20 references: `VT-023` 3, `VT-024` 17), all of them resize / reflow tests.
- Measured 2026-11-27: with `a` + U+6F22 + `b` and the cursor on the continuation cell (column 2), a resize 10 → 20 or 10 → 6 leaves the cursor on column 3, and 10 → 3 leaves it on row 1 column 0. Under the bundled console host an idle client produces no output after a resize, so the reflow result stands on Windows as well (spec §1.1).
- Tests under `terminal/tests/` are child modules of `terminal` and can read private fields (`t.primary.pending_wrap`).
- `Terminal::cursor()` is relative to the live viewport; `Terminal::cell(col, row)` reads the live screen.

---

## Phase 1: Make room (behaviour-neutral)

### Task 1: Move the reflow code to `terminal/reflow.rs`

**Files:**
- Create: `crates/noriba-terminal/src/terminal/reflow.rs`
- Modify: `crates/noriba-terminal/src/terminal/ops.rs` (remove the moved items, trim `use` lines)
- Modify: `crates/noriba-terminal/src/terminal/mod.rs` (`mod reflow;` among the `mod` lines, alphabetical)

**Interfaces:**
- Produces: the same items at `crate::terminal::reflow`, with the visibility each needs to compile (`reflow_to_cols` callable from `ops.rs`). No public API change.

- [x] **Step 1: Record the baseline**

Run: `cargo test -p noriba-terminal --lib -- --list 2>/dev/null | grep -c ": test$"` → 538. Run `cargo test -p noriba-terminal` and keep the `test result:` lines.

- [x] **Step 2: Move**

Cut from `ops.rs` and paste into `reflow.rs`, unchanged and in the same order: the `reflow_to_cols` method (as its own `impl Terminal` block, with its doc comment), the "Reflow helpers" section comment, `LogicalLine`, `is_fill_blank`, `reflow_screen_to_cols`, `CollectedLines`, `collect_logical_lines`, `append_row`, `append_char_cells`, `char_count`, `char_count_up_to`, `reflow_lines`. Start the file with a `//!` line: "Reflow on resize: rebuilding a screen's rows at a new column count (moved out of `ops.rs`, #9)." Add the `use` lines the code needs; remove from `ops.rs` the imports it no longer uses. If something else in `ops.rs` uses a moved item, or a moved function uses something private to `ops.rs` (for example `is_blank_row`), widen that one item to `pub(super)` / `pub(in crate::terminal)` rather than duplicating it, and list it in the report.

- [x] **Step 3: Prove nothing changed**

- `cargo test -p noriba-terminal` → the same `test result:` lines as Step 1, 538 lib tests.
- The moved text is identical: `git show HEAD:crates/noriba-terminal/src/terminal/ops.rs` minus the remaining `ops.rs` equals `reflow.rs` apart from the header, the `use` lines, the `impl Terminal {` wrapper and visibility keywords. Show how you checked it in the report (for example a diff of the sorted non-blank lines of old `ops.rs` against new `ops.rs` + `reflow.rs`, listing every differing line).
- `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` → clean. `wc -l` of `ops.rs` (about 620) and `reflow.rs` (about 375).

- [x] **Step 4: Commit and create the draft PR**

```bash
git add crates/noriba-terminal/src/terminal
git commit -m "refactor(terminal): move the reflow code out of ops.rs into reflow.rs (#9)"
git fetch origin && git push -u origin feature/issue-9-reflow-cursor-on-wide-char
gh pr create --draft --title "Terminal: keep the cursor on a wide character's continuation cell across reflow" --body-file <scratchpad>/pr-body.md
```

PR body (English) starts with `Closes #9.`.

### Task 2: Move the tests that are not about reflow out of `tests/reflow.rs`

**Files:**
- Create: `crates/noriba-terminal/src/terminal/tests/clusters.rs`, `crates/noriba-terminal/src/terminal/tests/scrollback.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/reflow.rs`, `tests/wrap.rs`, `tests/mod.rs`

**Interfaces:**
- Produces: the same tests under new module paths. Every test listed in `docs/qa/terminal-vt.toml` keeps its path.

- [x] **Step 1: Record the baseline**

`cargo test -p noriba-terminal --lib -- --list 2>/dev/null | grep ": test$" | sed 's/.*:://' | sort > <scratchpad>/tests-before.txt` (538 names; if two tests in different modules share a name the count still matters, so also keep the unsorted full list).

- [x] **Step 2: Move by section**

Sections of `tests/reflow.rs` (by their `// ----------` headers) and where they go, text unchanged:

| Section | Destination |
|---|---|
| Wide-char / UTF-8 | `tests/clusters.rs` |
| LF at bottom scrolls into scrollback | `tests/scrollback.rs` |
| Row wrapped flag | `tests/wrap.rs` (append) |
| resize / reflow (cols path), with its note and `row_chars` | stays |
| resize / viewport_rows path | stays |
| Scrollback / viewport UI | `tests/scrollback.rs` |
| Grapheme cluster helpers, print_cluster, extract_row_slice cluster preservation | `tests/clusters.rs` |
| the two #139 tests after them, Line-fill trimming (#79), Row::fill_bg hint invalidation, End-to-end VT sequences + reflow | stay |

Each new file starts with a `//!` line and `use super::super::*;` like its neighbours. Keep the section header comments with their tests. A moved test that uses a helper defined in `reflow.rs` (such as `row_chars`) gets a copy of that helper in its new file; a helper left unused in `reflow.rs` is removed there. Add `mod clusters;` and `mod scrollback;` to `tests/mod.rs` (alphabetical, with `// #9` comments like the neighbours' version notes).

Before moving, grep each test name you are about to move in `docs/` and `.agents/`: none may be referenced by a QA manifest. If one is, leave it in `reflow.rs` and say so in the report.

- [x] **Step 3: Prove nothing changed**

- The list of test function names is the same multiset as before (538), and `cargo test -p noriba-terminal` passes.
- `cargo xtask qa lint` → `709 items in 28 files, ok` (every `VT-023` / `VT-024` reference still resolves).
- `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` → clean. Report `wc -l` of the four test files (`reflow.rs` about 480).

- [x] **Step 4: Commit, push and post review comment**

```bash
git add crates/noriba-terminal/src/terminal/tests
git commit -m "test(terminal): move the cluster, scrollback and wrap tests out of tests/reflow.rs (#9)"
git fetch origin && git push origin feature/issue-9-reflow-cursor-on-wide-char
gh pr comment <PR> --body-file <scratchpad>/task2-review.md
```

---

## Phase 2: The fix

### Task 3: Keep the cell inside the wide character across reflow

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/reflow.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/reflow.rs` (new section at the end)

**Interfaces:**
- Consumes: the moved code (Task 1).
- Produces: private `struct CursorInLine { line: usize, chars: u16, cell_in_char: u16 }`; `char_count_up_to` returns `(u16, u16)`; `collect_logical_lines`, `append_row` and `reflow_lines` carry `Option<CursorInLine>` instead of `Option<(usize, u16)>`. No public API change.

- [x] **Step 1: Write the failing tests**

Append to `tests/reflow.rs`:

```rust
// ---------- Cursor on a wide character's continuation cell (#9) ----------

/// `a`, a wide character on columns 1-2, `b`; the cursor on column `col` (1-based CUP).
fn wide_line_with_cursor_at(cols: u16, cup_col: u16) -> Terminal {
    let mut t = Terminal::new(cols, 3);
    t.feed("a\u{6f22}b".as_bytes());
    t.feed(format!("\x1b[1;{cup_col}H").as_bytes());
    t
}

#[test]
fn cursor_on_a_continuation_cell_stays_there_when_widened() {
    let mut t = wide_line_with_cursor_at(10, 3);
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
    t.resize(20, 3);
    assert_eq!(t.cell(1, 0).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn cursor_on_a_continuation_cell_stays_there_when_narrowed() {
    let mut t = wide_line_with_cursor_at(10, 3);
    t.resize(6, 3);
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
    let mut t = wide_line_with_cursor_at(10, 3);
    t.resize(3, 3);
    // The wide character still ends row 0; the cursor must not move on to `b` on row 1.
    assert_eq!(t.cell(1, 0).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn cursor_follows_a_wide_character_pushed_to_the_next_row_and_back() {
    let mut t = Terminal::new(10, 3);
    t.feed("abc\u{6f22}d".as_bytes());
    t.feed(b"\x1b[1;5H");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
    t.resize(4, 3);
    assert_eq!(t.cell(0, 1).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 1, row: 1 });
    t.resize(10, 3);
    assert_eq!(t.cell(3, 0).ch, '\u{6f22}');
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
}

#[test]
fn cursor_on_a_continuation_cell_inside_a_wrapped_line_keeps_its_character() {
    let mut t = Terminal::new(6, 4);
    // Row 0 `abcdef` wraps; row 1 is `g`, the wide character on columns 1-2, `h`.
    t.feed("abcdefg\u{6f22}h".as_bytes());
    t.feed(b"\x1b[2;3H");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
    for cols in [4u16, 12, 5, 6] {
        t.resize(cols, 4);
        let c = t.cursor();
        assert!(c.col >= 1, "cols {cols}: {c:?}");
        assert_eq!(t.cell(c.col - 1, c.row).ch, '\u{6f22}', "cols {cols}: {c:?}");
    }
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
}

#[test]
fn cursor_on_a_wide_leader_or_after_the_character_is_not_moved() {
    let mut t = wide_line_with_cursor_at(10, 2);
    t.resize(20, 3);
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
    let mut t = wide_line_with_cursor_at(10, 4);
    t.resize(20, 3);
    assert_eq!(t.cursor(), Cursor { col: 3, row: 0 });
}

#[test]
fn pending_wrap_after_a_wide_character_still_lands_after_it() {
    let mut t = Terminal::new(4, 3);
    t.feed("ab\u{6f22}".as_bytes());
    t.resize(10, 3);
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
}

#[test]
fn cursor_on_a_continuation_cell_stays_there_on_the_alternate_screen() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?1049h");
    t.feed("a\u{6f22}b".as_bytes());
    t.feed(b"\x1b[1;3H");
    t.resize(20, 3);
    assert_eq!(t.active(), ActiveScreen::Alternate);
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn narrowing_to_one_column_keeps_the_cursor_on_screen_without_a_pending_wrap() {
    let mut t = wide_line_with_cursor_at(10, 3);
    t.resize(1, 3);
    assert_eq!(t.cursor().col, 0);
    assert!(!t.primary.pending_wrap);
}

#[test]
fn random_resizes_with_wide_characters_keep_the_cursor_in_bounds() {
    // xorshift64, fixed seed: the same sequence on every run and on every OS.
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    for _ in 0..200 {
        let mut cols = 1 + next(40) as u16;
        let rows = 1 + next(6) as u16;
        let mut t = Terminal::new(cols, rows);
        for _ in 0..(1 + next(60)) {
            match next(6) {
                0 => t.feed("\u{6f22}".as_bytes()),
                1 => t.feed("\u{3042}\u{3044}".as_bytes()),
                2 => t.feed(b"\r\n"),
                3 => t.feed(format!("\x1b[{};{}H", 1 + next(rows as u64), 1 + next(cols as u64)).as_bytes()),
                _ => t.feed(&[b'a' + next(26) as u8]),
            }
        }
        for _ in 0..8 {
            cols = 1 + next(40) as u16;
            t.resize(cols, rows);
            let c = t.cursor();
            assert!(c.col < cols, "col {} at {cols} cols", c.col);
            assert!(c.row < rows, "row {} at {rows} rows", c.row);
            assert_eq!(t.live_rows().count(), rows as usize);
            assert!(t.live_rows().all(|r| r.cells.len() == cols as usize));
        }
    }
}
```

Adjust only what does not compile (imports, the closure's borrow); never the intent. If an expected literal is wrong for a reason unrelated to this fix (for example how a row wraps), work out the right value by hand, explain it in the report, and do not weaken the assertion.

- [x] **Step 2: Run the tests to verify failure**

Run: `cargo test -p noriba-terminal --lib terminal::tests::reflow::cursor_ terminal::tests::reflow::narrowing_ terminal::tests::reflow::pending_ terminal::tests::reflow::random_`. Expected before the fix: the four `cursor_on_a_continuation_…` / `cursor_follows_…` tests fail (cursor one column right, or on the next row); `cursor_on_a_wide_leader_or_after…`, `pending_wrap_after…`, `random_resizes…` pass; `narrowing_to_one_column…` — record what it does. Record every result.

- [x] **Step 3: Implement**

In `terminal/reflow.rs`:

```rust
/// Where the cursor is inside the logical lines, so reflow can put it back
/// on the same character at a new width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CursorInLine {
    /// Index of the logical line.
    line: usize,
    /// Characters before the cursor on that line (a wide character counts as one).
    chars: u16,
    /// 1 when the cursor sits on the continuation cell of the wide character
    /// at `chars`, otherwise 0.
    cell_in_char: u16,
}
```

```rust
/// Number of logical characters in `cells[0..end]`, treating a width-2
/// character (and its blank continuation) as one unit, and the cell inside
/// the character at that count: 1 when `end` is the continuation cell of a
/// wide character (which is then not counted), otherwise 0.
fn char_count_up_to(cells: &[Cell], end: u16) -> (u16, u16) {
    let end = (end as usize).min(cells.len());
    let mut count = 0u16;
    let mut i = 0usize;
    while i < end {
        let wide = char_cell_width(cells[i].ch) == 2;
        if wide && i + 1 == end && end < cells.len() {
            return (count, 1);
        }
        count += 1;
        i += if wide { 2 } else { 1 };
    }
    (count, 0)
}
```

(`end < cells.len()`: a position at the row's width is the pending-wrap position past the last cell, never a continuation cell.)

- `append_row`: build `CursorInLine { line: idx, chars: base_len + n, cell_in_char }` (wrapped row) or `{ line: idx, chars: n, cell_in_char }` from the tuple.
- `CollectedLines` and `collect_logical_lines`: carry `Option<CursorInLine>`; update the doc comment (the offset counts characters, plus the cell inside a wide character).
- `reflow_screen_to_cols` step 3 (clamp): when `chars` is clamped to the line length, or equals it, set `cell_in_char` to 0; an empty line keeps the caller's column as today.
- `reflow_lines`: take `Option<CursorInLine>`; the chunk test uses `chars` exactly as it used `off`; the column becomes the summed width before the character plus `cell_in_char`, and when `cell_in_char > 0` it is capped at `cols - 1` (a one-column screen cannot hold the wide character; without the cap step 7 would mistake the cursor for a pending wrap). The empty-line branch is unchanged.
- Update the doc comments of the functions you touch so they describe the new shape.

- [x] **Step 4: Run tests, prove the fix bites, cross-target checks**

- `cargo test -p noriba-terminal` → all pass (538 + the 9 new tests = 547 lib tests; state the real number).
- Mutation: remove the `+ cell_in_char` in `reflow_lines` (confirm the edit really changed the file), see the continuation tests fail, restore; then make `char_count_up_to` always return `(count, 0)` after counting the wide character as before, see them fail, restore. Record both.
- `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` → clean. `wc -l` of `reflow.rs` and `tests/reflow.rs`.

- [x] **Step 5: Commit, push, run on macOS, post review comment**

```bash
git add crates/noriba-terminal/src/terminal
git commit -m "fix(terminal): keep the cursor on a wide character's continuation cell across reflow (#9)"
git fetch origin && git push origin feature/issue-9-reflow-cursor-on-wide-char
```

On the Mac (through `noriba-messaging`; tree must be clean, no commits, full output back):

```bash
git fetch origin && git switch feature/issue-9-reflow-cursor-on-wide-char && git pull --ff-only
cargo test -p noriba-terminal 2>&1 | grep -E "^test result|FAILED|panicked"
cargo test -p noriba-terminal --lib terminal::tests::reflow -- --nocapture 2>&1 | tail -5
```

Then `gh pr comment <PR> --body-file <scratchpad>/task3-review.md`, naming the macOS run.

---

## Phase 3: QA and rules

### Task 4: Invariants and QA manifest

**Files:**
- Modify: `.agents/rules/invariants.md` (§1)
- Modify: `docs/qa/terminal-vt.toml` (one item, next free id after `VT-032`)

**Interfaces:**
- Consumes: test names from Task 3.

- [x] **Step 1: Add the invariant**

Append to `## 1. Terminal / VT`, checked statement by statement against `terminal/reflow.rs`:

```markdown
- **Reflow Cursor Position**: Reflow (`terminal/reflow.rs`) remembers the cursor as the logical line, the number of characters before it (a wide character counts as one) and the cell inside the character (`CursorInLine`), so a cursor on a wide character's continuation cell is on that cell again at the new width, on whichever row the character lands (#9). A pending wrap is the position after the last cell, never a continuation cell.
```

- [x] **Step 2: Add the QA item**

One `[[item]]` in the existing format (`kind = "auto"`, `os = ["windows", "macos"]`, `introduced = "v0.11.0"` as the next release), with a title that claims only what the listed tests prove (Rule of Proof, `.agents/rules/process.md`): start from "Reflow on resize keeps a cursor that sits on the continuation cell of a wide character on that cell: when the grid is widened or narrowed, when the character moves to the next row and when the width is restored, inside a wrapped line and on the alternate screen", and name the proving test for each clause in the report. List the tests of Task 3 that prove it; the two "is not moved" / "pending wrap" tests may be listed as guards.

- [x] **Step 3: Validate**

Run: `cargo xtask qa lint` → no errors (710 items expected).
Run: `cargo fmt --all --check`.

- [x] **Step 4: Commit, push and post review comment**

```bash
git add .agents/rules/invariants.md docs/qa/terminal-vt.toml
git commit -m "docs: record the reflow cursor invariant and its QA item (#9)"
git fetch origin && git push origin feature/issue-9-reflow-cursor-on-wide-char
gh pr comment <PR> --body-file <scratchpad>/task4-review.md
```

---

## Review Focus (Whole-Branch Review)

- The two move commits are behaviour-neutral: for Task 1, old `ops.rs` equals new `ops.rs` + `reflow.rs` apart from `use` lines, the header, the `impl` wrapper and visibility; for Task 2, the multiset of test names is unchanged (538 before Task 3) and no test body changed (`git diff -M --stat`, then read the non-move hunks).
- No QA reference changed: `git diff <base>..HEAD -- docs/qa/terminal-vt.toml` only adds the new item; `cargo xtask qa lint` passes.
- Spec §4 points 1–2: no out-of-range index in `reflow_lines` (`line[chunk_start..chars]`), the one-column cap, `cursor_col < cols` after every resize (the randomized test).
- The pending-wrap position is never treated as a continuation cell (`end < cells.len()`), and behaviour for cursors on leaders, on narrow characters, at line ends and on empty lines is unchanged (existing reflow tests green unmodified, in particular `reflow_cursor_after_badge_stays_put`).
- Cross-file ripple and integration tests: `crates/noriba-terminal/tests/*.rs` (`vt_golden` and others), `crates/noriba-gui` tests that resize terminals (`grep -rn "\.resize(" crates/noriba-gui/src crates/noriba-gui/tests | head`), `crates/noriba-gui/tests/shortcut_integration.rs` stay green.
- File sizes: `ops.rs`, `reflow.rs`, `tests/reflow.rs`, `tests/clusters.rs`, `tests/scrollback.rs`, `tests/wrap.rs` all under ~1,000 lines.
- No raw ESC byte (0x1B) in any changed file (byte-level check over `git diff --name-only`).
- The macOS run of `cargo test -p noriba-terminal` is recorded (Task 3 PR comment).
- Out of scope per spec: snapping to the leader, showing a wide character on a one-column screen, other reflow behaviour, the selection, `noriba-gui`, other files of #77.

---

## Changes made during review

The steps above are the plan as approved; they were not rewritten. Where the result differs, the code, `docs/qa/terminal-vt.toml` and the rule files are authoritative.

- Task 2: the move dropped one blank separator line in `tests/reflow.rs`; restored. A comparison of non-blank lines cannot see that; the files were then compared byte for byte with the slices of the old file.
- Task 3, expected values: a wide character pushed to the next row leaves a gap cell that stays as a space after widening (pre-existing, reproduced at `9529b2b6`; spec section 1.2). So in `cursor_follows_a_wide_character_pushed_to_the_next_row_and_back` the character is on columns 4-5 after the round trip and the cursor on column 5, and in `cursor_on_a_continuation_cell_inside_a_wrapped_line_keeps_its_character` the final position is column 3, not the values written in Step 1. The spec's goal 3 was corrected: the cursor is on the same character's continuation cell, not necessarily at its original column.
- Task 3, tests: `pending_wrap_after_a_wide_character_in_a_one_column_row_is_not_a_continuation_cell` was added (10 new tests, 548 lib tests), because no test failed when the `end < cells.len()` guard was removed; the one-column test also pins the cursor's row.
- Task 4: the QA item is `VT-033`. Its title and the invariant say the `cols - 1` cap is for a continuation-cell cursor only and sets no pending wrap, and the guard clause says "when the grid is widened". `.agents/rules/architecture.md` got a pointer to `terminal/reflow.rs` and the new cursor coordinates; two stale comments were updated (`Terminal::resize` in `ops.rs`, `crates/noriba-gui/tests/partial_redraw_macos.rs`).
- Found and left for follow-up Issues (both pre-existing): the leftover spill gap above, and reflow counting characters in `u16` (a logical line longer than 65,535 characters overflows).
