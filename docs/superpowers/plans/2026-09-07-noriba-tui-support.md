# noriba TUI アプリ対応 実装プラン (v0.2.0 Feature 3)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Claude Code (Ink 製) / vim / less を noriba 上で問題なく使えるようにする — Alt Screen buffer (`?1049`)、Mouse Tracking (`?1000` / `?1002` / `?1006`)、Synchronized Output (`?2026`) の 5 DEC private modes を実装し、Shift+ドラッグでの選択オーバーライドを両立させる。

**Architecture:** `noriba-terminal` に `Screen` struct を抽出して primary/alternate を並列に持ち、mode 状態も Terminal に集約。`noriba-input` に SGR mouse encoding を pure function として追加。`noriba-gui` (App) に UX policy 分岐 (Shift override + tracking active) と skip-paint sync gate を実装。3 crate 横断だが state と encoding と routing の責務が明確に分かれている。

**Tech Stack:** Rust 1.80.0 / `windows-rs =0.58.0` / Direct2D / ConPTY / `portable-pty` / `tracing`

**Spec:** `docs/superpowers/specs/2026-09-07-noriba-tui-support-design.md` (2026-09-07 版)

## Global Constraints

- Rust edition 2021、rustc 1.80 (rust-toolchain.toml で pin)
- `windows-rs = "=0.58.0"` に固定
- `noriba-terminal` / `noriba-input` は OS 非依存を維持 (`windows` クレート依存を持ち込まない)
- Feature 全体を `feature/tui-support` ブランチで開発、完了時に main へ fast-forward マージ
- 各タスク末尾で以下 3 コマンドがすべて緑:
  - `cargo test --workspace`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace -- -D warnings`
- clippy warnings は CI で errors 扱い (`-D warnings`) — 常にゼロを維持
- ロジック追加はまず OS 非依存 crate (`noriba-terminal` / `noriba-input`) に、Windows API 依存は `noriba-gui` に限定
- コミットメッセージは英語 1 行、Conventional Commits スタイル (`feat(scope):`, `refactor(scope):`, `docs:`, `test:`) を踏襲
- コード内コメントは英語で記述
- **Non-goal:** `?1003` / `?47`/`?1047`/`?1048` / `?1004` / `?2031` / `?9001` / X10 mouse encoding / config schema 変更 — spec §2 参照

---

## Task 実行順序と全体像

9 タスクで完結。前半 (Task 1〜4) は `noriba-terminal` の pure Rust 部分、Task 5 は `noriba-input`、後半 (Task 6〜8) は `noriba-gui` の統合、Task 9 は docs 更新。

| # | タスク | 触る crate |
|---|---|---|
| 1 | `Screen` struct 抽出 (behavior-preserving refactor) | noriba-terminal |
| 2 | `?1049` alternate screen switch 実装 | noriba-terminal |
| 3 | `?1000` / `?1002` / `?1006` mouse tracking state 追加 | noriba-terminal |
| 4 | `?2026` synchronized output state 追加 | noriba-terminal |
| 5 | SGR mouse encoding を `noriba-input` に追加 | noriba-input |
| 6 | `DispatchOp::Wheel` / `MouseMove` に coord + modifier propagate | noriba-gui |
| 7 | `App::handle_mouse_*` に分岐ロジック実装 + Runner 配線 | noriba-gui |
| 8 | `App::render` に sync paint gate + 150ms watchdog | noriba-gui |
| 9 | 手動 QA + plan doc の status 更新 | docs |

---

## Task 1: `Screen` struct 抽出 (behavior-preserving refactor)

**Files:**
- Create: `crates/noriba-terminal/src/screen.rs`
- Modify: `crates/noriba-terminal/src/lib.rs`
- Modify: `crates/noriba-terminal/src/terminal.rs`

**Interfaces:**
- Produces: `pub struct Screen` — buffer + cursor + viewport + scrollback を 1 まとまりに保持
- Produces: `Screen::new(cols: u16, viewport_rows: u16, scrollback_capacity: usize) -> Self`
- Produces: `Screen::buffer()`, `Screen::buffer_mut()`, `Screen::cursor_row()`, `Screen::cursor_row_mut()`, `Screen::cursor_col()`, `Screen::cursor_col_mut()`, `Screen::viewport_top()`, `Screen::viewport_top_mut()`, `Screen::follow_live()`, `Screen::set_follow_live(bool)`, `Screen::scrollback_capacity() -> usize`
- Preserves: すべての既存 Terminal public API シグネチャと挙動

このタスクは **behavior-preserving refactor** — 新規挙動は追加しない。既存の unit test が全部そのまま緑になることが完了条件。

- [ ] **Step 1: Create `screen.rs` with the Screen struct**

`crates/noriba-terminal/src/screen.rs`:

```rust
//! Per-screen state — the buffer, cursor, viewport, and scrollback that a
//! DEC "screen" (`?1049`'s primary/alternate distinction) owns. Kept as
//! its own struct so `Terminal` can hold both a `primary` and an
//! `alternate` and route grid mutations through
//! `Terminal::active_screen_mut()` without duplicating every buffer op.

use std::collections::VecDeque;

use crate::grid::Row;

pub struct Screen {
    /// Circular row buffer. Front rows are the oldest scrollback; the last
    /// `viewport_rows` are what the viewer sees when `follow_live` is on.
    pub(crate) buffer: VecDeque<Row>,
    /// Cursor row measured against `buffer`'s newest row (i.e. relative to
    /// the bottom of the live region), 0-based.
    pub(crate) cursor_row: usize,
    /// Cursor column, 0-based.
    pub(crate) cursor_col: u16,
    /// Offset from the top of `buffer` to the top of the currently rendered
    /// viewport. Adjusted by `scroll_by`; snapped back on live output when
    /// `follow_live` is on.
    pub(crate) viewport_top: usize,
    /// When true, new output snaps the viewport back to the live region;
    /// when false, the user is browsing scrollback.
    pub(crate) follow_live: bool,
    /// Maximum number of scrollback rows retained. `0` disables scrollback
    /// entirely — used for the alternate screen, whose contents are
    /// meant to be transient (xterm convention).
    pub(crate) scrollback_capacity: usize,
}

impl Screen {
    /// Create a blank screen `cols` wide × `viewport_rows` tall. The
    /// buffer is prefilled with exactly `viewport_rows` blank rows so the
    /// viewer sees an empty grid at start rather than empty deque.
    pub fn new(cols: u16, viewport_rows: u16, scrollback_capacity: usize) -> Self {
        let cols = cols.max(1);
        let viewport_rows = viewport_rows.max(1);
        let mut buffer = VecDeque::with_capacity(scrollback_capacity + viewport_rows as usize);
        for _ in 0..viewport_rows {
            buffer.push_back(Row::blank(cols));
        }
        Self {
            buffer,
            cursor_row: 0,
            cursor_col: 0,
            viewport_top: 0,
            follow_live: true,
            scrollback_capacity,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_prefills_viewport_rows_of_blank_rows() {
        let s = Screen::new(80, 24, 1000);
        assert_eq!(s.buffer.len(), 24);
        assert!(s.follow_live);
        assert_eq!(s.cursor_row, 0);
        assert_eq!(s.cursor_col, 0);
        assert_eq!(s.viewport_top, 0);
        assert_eq!(s.scrollback_capacity, 1000);
    }

    #[test]
    fn zero_scrollback_still_holds_viewport_rows() {
        let s = Screen::new(80, 24, 0);
        assert_eq!(s.buffer.len(), 24);
        assert_eq!(s.scrollback_capacity, 0);
    }
}
```

- [ ] **Step 2: Register the module and re-export from lib.rs**

`crates/noriba-terminal/src/lib.rs`, add near existing `mod grid;` etc:

```rust
mod screen;
pub use screen::Screen;
```

- [ ] **Step 3: Refactor Terminal to embed a primary `Screen`**

`crates/noriba-terminal/src/terminal.rs`:

Replace the fields `buffer`, `cursor_row`, `cursor_col`, `viewport_top`, `follow_live`, `scrollback_capacity` with a single `primary: Screen`. Every existing method that touches those fields is rewritten to route through `self.primary.<field>` (still directly for now; a helper accessor lands in Task 2 where routing between primary/alternate begins to matter).

Struct change:

```rust
pub struct Terminal {
    // REPLACED: buffer, cursor_row, cursor_col, viewport_top, follow_live,
    //           scrollback_capacity are now inside `primary`.
    primary: Screen,

    // UNCHANGED fields below (kept in place for readability of the diff):
    cols: u16,
    viewport_rows: u16,
    current_attrs: Attributes,
    current_fg: Color,
    current_bg: Color,
    parser: Parser,
    utf8_buf: Vec<u8>,
    bracketed_paste: bool,
    title: Option<String>,
    bell_count: u64,
    cursor_style: CursorStyle,
    cursor_blinking: bool,
    cursor_visible: bool,
    selection: Option<Selection>,
}
```

`with_defaults` constructor:

```rust
pub fn with_defaults(cols: u16, viewport_rows: u16, defaults: TerminalDefaults) -> Self {
    let cols = cols.max(1);
    let viewport_rows = viewport_rows.max(1);
    Self {
        primary: Screen::new(cols, viewport_rows, defaults.scrollback_lines),
        cols,
        viewport_rows,
        current_attrs: Attributes::default(),
        current_fg: Color::Default,
        current_bg: Color::Default,
        parser: Parser::new(),
        utf8_buf: Vec::with_capacity(4),
        bracketed_paste: false,
        title: None,
        bell_count: 0,
        cursor_style: defaults.cursor_style,
        cursor_blinking: defaults.cursor_blinking,
        cursor_visible: true,
        selection: None,
    }
}
```

Every existing reference to `self.buffer` / `self.cursor_row` / `self.cursor_col` / `self.viewport_top` / `self.follow_live` / `self.scrollback_capacity` in `terminal.rs` becomes `self.primary.buffer` / `self.primary.cursor_row` / etc. The `pub(crate)` field visibility on `Screen` fields is what lets `terminal.rs` reach in directly during this refactor.

**Mechanical rename shortcut** (Windows shell):

```powershell
$file = "crates/noriba-terminal/src/terminal.rs"
$src = Get-Content $file -Raw
$src = $src `
  -replace '\bself\.buffer\b', 'self.primary.buffer' `
  -replace '\bself\.cursor_row\b', 'self.primary.cursor_row' `
  -replace '\bself\.cursor_col\b', 'self.primary.cursor_col' `
  -replace '\bself\.viewport_top\b', 'self.primary.viewport_top' `
  -replace '\bself\.follow_live\b', 'self.primary.follow_live' `
  -replace '\bself\.scrollback_capacity\b', 'self.primary.scrollback_capacity'
Set-Content -Path $file -Value $src -NoNewline
```

After the mechanical rename, hand-verify: search for `.buffer[`, `.cursor_row +`, etc. edge cases where the regex misses (e.g. field access on borrowed refs). Compile errors surface any misses.

- [ ] **Step 4: Run the full workspace tests to confirm behavior preservation**

```powershell
cargo test --workspace
```

Expected: **PASS** for every existing test (including all `terminal::tests::*` and `parser::tests::*`). This is the whole point of the refactor — no test should change behavior.

If tests fail, this is a bug introduced by the refactor. Do NOT modify tests to make them pass; instead fix the routing in `terminal.rs`.

- [ ] **Step 5: Run fmt + clippy**

```powershell
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green.

- [ ] **Step 6: Commit**

```powershell
git add crates/noriba-terminal/src/screen.rs crates/noriba-terminal/src/lib.rs crates/noriba-terminal/src/terminal.rs
git commit -m "refactor(terminal): extract Screen struct as primary/alternate container"
```

---

## Task 2: `?1049` alternate screen switch 実装

**Files:**
- Modify: `crates/noriba-terminal/src/screen.rs`
- Modify: `crates/noriba-terminal/src/terminal.rs`
- Modify: `crates/noriba-terminal/src/lib.rs`

**Interfaces:**
- Consumes: Task 1 の `Screen`
- Produces: `pub struct SavedCursor { row: usize, col: u16, attrs: Attributes, fg: Color, bg: Color }`
- Produces: `pub enum ActiveScreen { Primary, Alternate }`
- Produces: `Terminal::active_screen(&self) -> &Screen`, `Terminal::active_screen_mut(&mut self) -> &mut Screen`
- Produces: `Terminal::active(&self) -> ActiveScreen` (accessor for tests)
- Extends: `handle_private_mode` に `?1049` case を追加
- 挙動: `?1049h` → save cursor+SGR to alternate.saved_cursor slot, active = Alternate, clear alternate buffer, clear selection。`?1049l` → active = Primary, restore SavedCursor into current attrs/fg/bg + primary cursor position。

- [ ] **Step 1: Write failing tests for ?1049 semantics**

`crates/noriba-terminal/src/terminal.rs`, in the existing `mod tests`:

```rust
#[test]
fn dec_1049_sets_enter_alternate_screen_active() {
    let mut t = Terminal::new(80, 24);
    // Write a marker into primary so we can prove alternate is a clean slate
    t.feed(b"hello");
    assert_eq!(t.active(), ActiveScreen::Primary);
    // \x1b[?1049h — enter alternate screen (+ save cursor)
    t.feed(b"\x1b[?1049h");
    assert_eq!(t.active(), ActiveScreen::Alternate);
    // Alternate cursor starts at (0, 0)
    let cur = t.cursor();
    assert_eq!(cur.row, 0);
    assert_eq!(cur.col, 0);
}

#[test]
fn dec_1049_leaves_primary_buffer_untouched_on_enter() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"primary content");
    t.feed(b"\x1b[?1049h");
    // Alt is active; write into alt
    t.feed(b"alt content");
    // Go back to primary
    t.feed(b"\x1b[?1049l");
    assert_eq!(t.active(), ActiveScreen::Primary);
    // Row 0 col 0-14 should still be "primary content"
    let row0 = t.visible_row(0).unwrap();
    let text: String = (0..15).map(|c| row0.cells[c as usize].glyph).collect();
    assert_eq!(text, "primary content");
}

#[test]
fn dec_1049_restores_cursor_and_sgr_on_leave() {
    let mut t = Terminal::new(80, 24);
    // Move cursor to (2, 5) with red foreground via SGR
    t.feed(b"\x1b[3;6H\x1b[31mX");
    let before = t.cursor();
    t.feed(b"\x1b[?1049h");
    // Reset SGR + move cursor inside alt
    t.feed(b"\x1b[0m\x1b[10;20H");
    // Restore
    t.feed(b"\x1b[?1049l");
    let after = t.cursor();
    assert_eq!(before.row, after.row);
    assert_eq!(before.col, after.col);
    // (SGR restoration is verified indirectly by writing a char and
    // checking the cell colour in a later coverage-oriented test; the
    // key contract here is cursor position + being back on Primary.)
    assert_eq!(t.active(), ActiveScreen::Primary);
}

#[test]
fn dec_1049_enter_clears_alternate_buffer_between_entries() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1049h");
    t.feed(b"first entry text");
    t.feed(b"\x1b[?1049l");
    t.feed(b"\x1b[?1049h");
    // Row 0 should be blank on this second entry
    let row0 = t.visible_row(0).unwrap();
    assert_eq!(row0.cells[0].glyph, ' ');
}

#[test]
fn dec_1049_enter_clears_selection() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"selectable text");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 10);
    assert!(t.selection().is_some());
    t.feed(b"\x1b[?1049h");
    assert!(t.selection().is_none());
}
```

Add `use crate::selection::SelectionMode;` at the top of `mod tests` if not already imported.

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal terminal::tests::dec_1049
```

Expected: FAIL — `ActiveScreen` not defined, `Terminal::active()` not found.

- [ ] **Step 3: Add SavedCursor and ActiveScreen to screen.rs**

`crates/noriba-terminal/src/screen.rs`, add:

```rust
use crate::cell::{Attributes, Color};

/// Snapshot of cursor + SGR state captured on entering the alternate
/// screen (`?1049h`) and restored on leaving (`?1049l`). Kept per-screen
/// (via `Screen::saved_cursor`) rather than global so future support for
/// legacy `?1048` and DECSC/DECRC can share the same slot naturally.
#[derive(Debug, Clone, Copy)]
pub struct SavedCursor {
    pub row: usize,
    pub col: u16,
    pub attrs: Attributes,
    pub fg: Color,
    pub bg: Color,
}

/// Which of a `Terminal`'s two screens is currently receiving parser
/// output and being rendered. Flipped by `?1049h` / `?1049l`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveScreen {
    Primary,
    Alternate,
}

impl Screen {
    /// Discard all buffer content and reset cursor/viewport to a clean
    /// state. Called on `?1049h` for the alternate screen so successive
    /// entries always start from a blank slate.
    pub fn clear(&mut self) {
        let cols = self.buffer.front().map(|r| r.cells.len() as u16).unwrap_or(1);
        let viewport_rows = self.buffer.len().min(usize::MAX);
        self.buffer.clear();
        for _ in 0..viewport_rows {
            self.buffer.push_back(Row::blank(cols));
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.viewport_top = 0;
        self.follow_live = true;
    }
}

// Add saved_cursor field to Screen
```

Also add to the `Screen` struct definition (from Task 1):

```rust
pub(crate) saved_cursor: Option<SavedCursor>,
```

And initialise `saved_cursor: None` in `Screen::new`.

Add screen tests:

```rust
#[test]
fn clear_resets_content_cursor_and_viewport() {
    let mut s = Screen::new(80, 24, 1000);
    s.buffer[0].cells[0] = crate::cell::Cell { glyph: 'X', ..Default::default() };
    s.cursor_row = 5;
    s.cursor_col = 10;
    s.viewport_top = 3;
    s.follow_live = false;
    s.clear();
    assert_eq!(s.buffer[0].cells[0].glyph, ' ');
    assert_eq!(s.cursor_row, 0);
    assert_eq!(s.cursor_col, 0);
    assert_eq!(s.viewport_top, 0);
    assert!(s.follow_live);
}
```

Re-export from `lib.rs`:

```rust
pub use screen::{ActiveScreen, SavedCursor, Screen};
```

- [ ] **Step 4: Add alternate screen and active enum to Terminal**

`crates/noriba-terminal/src/terminal.rs`, extend the struct:

```rust
pub struct Terminal {
    primary: Screen,
    /// Alternate screen buffer — held even when inactive so alt-screen apps
    /// keep their contents across a `?1049h`/`?1049l` toggle cycle inside
    /// a single session. `scrollback_capacity` is `0` per xterm convention.
    alternate: Screen,
    /// Which of `primary` / `alternate` receives parser output and is
    /// rendered. Flipped by `?1049h` / `?1049l`.
    active: ActiveScreen,
    // ...unchanged fields below...
}
```

Initialise in `with_defaults`:

```rust
alternate: Screen::new(cols, viewport_rows, 0),
active: ActiveScreen::Primary,
```

Add accessors just above `handle_private_mode`:

```rust
/// Currently-active screen (Primary by default). Only mutated via
/// `?1049h` / `?1049l`; exposed for tests and diagnostics.
pub fn active(&self) -> ActiveScreen {
    self.active
}

/// Borrow the screen that parser output should write into. All grid
/// mutations must go through this or `active_screen_mut()` rather than
/// reaching into `self.primary` directly, so `?1049` toggling routes
/// output correctly.
fn active_screen(&self) -> &Screen {
    match self.active {
        ActiveScreen::Primary => &self.primary,
        ActiveScreen::Alternate => &self.alternate,
    }
}

fn active_screen_mut(&mut self) -> &mut Screen {
    match self.active {
        ActiveScreen::Primary => &mut self.primary,
        ActiveScreen::Alternate => &mut self.alternate,
    }
}
```

Route every `self.primary.<field>` reference in `terminal.rs` through `self.active_screen()` / `self.active_screen_mut()` **except** on the scrollback API (`scroll_by`, `scrollback_len`, `scrollback_row`, `scroll_to_live`, `is_live`) which stay bound to `self.primary` — the alternate screen has no scrollback and these ops become no-ops (or return zero) when `active == Alternate`:

```rust
pub fn scroll_by(&mut self, delta: i32) {
    if self.active == ActiveScreen::Alternate {
        tracing::debug!(
            "scroll_by called while alternate screen is active — ignored"
        );
        return;
    }
    // ...existing body operating on self.primary...
}
```

Apply the same guard to `scrollback_len` (return 0), `scrollback_row` (return None), and `scroll_to_live` / `is_live` (treat as live).

- [ ] **Step 5: Extend handle_private_mode with ?1049**

`crates/noriba-terminal/src/terminal.rs`:

```rust
fn handle_private_mode(&mut self, params: &[u16], final_byte: u8) {
    let enable = match final_byte {
        b'h' => true,
        b'l' => false,
        _ => return,
    };
    for &p in params {
        match p {
            25 => self.cursor_visible = enable,
            2004 => self.bracketed_paste = enable,
            1049 => self.set_alternate_screen(enable),
            _ => {}
        }
    }
}

/// Enter (`enable == true`) or leave (`enable == false`) the alternate
/// screen. On enter: save primary cursor + SGR into the alternate's
/// saved-cursor slot, switch active, clear alternate buffer, drop any
/// active selection. On leave: switch active back to primary, restore
/// SGR + cursor from the alternate's saved-cursor slot.
fn set_alternate_screen(&mut self, enable: bool) {
    if enable {
        if self.active == ActiveScreen::Alternate {
            // Already on alternate — idempotent no-op (xterm behavior).
            return;
        }
        let saved = SavedCursor {
            row: self.primary.cursor_row,
            col: self.primary.cursor_col,
            attrs: self.current_attrs,
            fg: self.current_fg,
            bg: self.current_bg,
        };
        self.alternate.saved_cursor = Some(saved);
        self.alternate.clear();
        self.active = ActiveScreen::Alternate;
        // Selection is a primary-buffer concept (absolute buffer coords);
        // dropping it prevents stale spans from lingering across the switch.
        self.selection = None;
    } else {
        if self.active == ActiveScreen::Primary {
            return;
        }
        if let Some(saved) = self.alternate.saved_cursor.take() {
            self.primary.cursor_row = saved.row;
            self.primary.cursor_col = saved.col;
            self.current_attrs = saved.attrs;
            self.current_fg = saved.fg;
            self.current_bg = saved.bg;
        }
        self.active = ActiveScreen::Primary;
    }
}
```

- [ ] **Step 6: Run the ?1049 tests to verify pass**

```powershell
cargo test -p noriba-terminal terminal::tests::dec_1049
```

Expected: PASS.

- [ ] **Step 7: Run the full workspace tests**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green. No existing test regressed.

- [ ] **Step 8: Commit**

```powershell
git add crates/noriba-terminal/src/screen.rs crates/noriba-terminal/src/terminal.rs crates/noriba-terminal/src/lib.rs
git commit -m "feat(terminal): support DEC ?1049 alternate screen with cursor save/restore"
```

---

## Task 3: Mouse tracking + encoding mode state (`?1000` / `?1002` / `?1006`)

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`
- Modify: `crates/noriba-terminal/src/lib.rs`

**Interfaces:**
- Produces: `pub enum MouseTrackingMode { Off, Normal, ButtonEvent }`
- Produces: `pub enum MouseEncoding { Default, Sgr }`
- Produces: `Terminal::mouse_tracking(&self) -> MouseTrackingMode`
- Produces: `Terminal::mouse_encoding(&self) -> MouseEncoding`
- Produces: `Terminal::is_mouse_tracking_active(&self) -> bool` (convenience: `mouse_tracking != Off`)
- Extends: `handle_private_mode` に `?1000` / `?1002` / `?1006` を追加

- [ ] **Step 1: Write failing tests for the three modes**

`crates/noriba-terminal/src/terminal.rs`, in the existing `mod tests`:

```rust
#[test]
fn mouse_tracking_starts_off() {
    let t = Terminal::new(80, 24);
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    assert!(!t.is_mouse_tracking_active());
}

#[test]
fn dec_1000_toggles_normal_tracking() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1000h");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Normal);
    assert!(t.is_mouse_tracking_active());
    t.feed(b"\x1b[?1000l");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
}

#[test]
fn dec_1002_toggles_button_event_tracking() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1002h");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
    t.feed(b"\x1b[?1002l");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
}

#[test]
fn dec_1002_supersedes_1000_when_both_set() {
    // xterm behavior: setting a mode makes it active regardless of what
    // was there. Turning off the currently-active mode drops to Off;
    // turning off a non-active mode is a no-op.
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1000h");
    t.feed(b"\x1b[?1002h");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
    // Turning off ?1000 while ButtonEvent is active does NOT drop to Off
    t.feed(b"\x1b[?1000l");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
    // Turning off ?1002 does drop to Off
    t.feed(b"\x1b[?1002l");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
}

#[test]
fn mouse_encoding_starts_default() {
    let t = Terminal::new(80, 24);
    assert_eq!(t.mouse_encoding(), MouseEncoding::Default);
}

#[test]
fn dec_1006_toggles_sgr_encoding() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1006h");
    assert_eq!(t.mouse_encoding(), MouseEncoding::Sgr);
    t.feed(b"\x1b[?1006l");
    assert_eq!(t.mouse_encoding(), MouseEncoding::Default);
}

#[test]
fn multi_param_csi_sets_multiple_modes_at_once() {
    // Realistic multi-mode single CSI: xterm docs advertise this form
    // even though Ink sends one mode per CSI in practice.
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1000;1006h");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Normal);
    assert_eq!(t.mouse_encoding(), MouseEncoding::Sgr);
}
```

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal terminal::tests::mouse_tracking_starts_off
```

Expected: FAIL — `MouseTrackingMode` not defined.

- [ ] **Step 3: Add the enums and fields**

`crates/noriba-terminal/src/terminal.rs`, near the other public enums:

```rust
/// Which kind of mouse event stream the child requested via `?1000` /
/// `?1002`. Kept exhaustive (not `#[non_exhaustive]`) because callers in
/// `noriba-gui` `match` on it to decide what to send to the PTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseTrackingMode {
    /// No mouse events forwarded to the PTY.
    Off,
    /// `?1000`: report presses and releases only.
    Normal,
    /// `?1002`: report presses, releases, and drags (motion while a
    /// button is held). Superset of `Normal`.
    ButtonEvent,
}

/// Encoding the child requested for mouse event bytes. Only `Sgr`
/// (`?1006`) is actually emitted by noriba; `Default` (X11 encoding) is
/// present so `?1006l` roundtrips cleanly, but the emitter falls back
/// to `Sgr` regardless (see spec §2 non-goals and §8.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEncoding {
    Default,
    Sgr,
}
```

Add fields to `Terminal`:

```rust
mouse_tracking: MouseTrackingMode,
mouse_encoding: MouseEncoding,
```

Initialise in `with_defaults`:

```rust
mouse_tracking: MouseTrackingMode::Off,
mouse_encoding: MouseEncoding::Default,
```

Add accessors:

```rust
pub fn mouse_tracking(&self) -> MouseTrackingMode {
    self.mouse_tracking
}

pub fn mouse_encoding(&self) -> MouseEncoding {
    self.mouse_encoding
}

pub fn is_mouse_tracking_active(&self) -> bool {
    self.mouse_tracking != MouseTrackingMode::Off
}
```

- [ ] **Step 4: Extend handle_private_mode with the three modes**

```rust
for &p in params {
    match p {
        25 => self.cursor_visible = enable,
        2004 => self.bracketed_paste = enable,
        1049 => self.set_alternate_screen(enable),
        1000 => self.set_mouse_tracking(MouseTrackingMode::Normal, enable),
        1002 => self.set_mouse_tracking(MouseTrackingMode::ButtonEvent, enable),
        1006 => {
            self.mouse_encoding = if enable {
                MouseEncoding::Sgr
            } else {
                MouseEncoding::Default
            };
        }
        _ => {}
    }
}
```

And the helper:

```rust
/// Apply a mouse tracking transition. On `h` (enable == true) the given
/// `mode` becomes the active mode. On `l` (enable == false) tracking
/// drops to `Off` only when the currently-active mode matches; turning
/// off a non-active mode is a no-op — this matches xterm behaviour and
/// keeps the transitions in `dec_1002_supersedes_1000_when_both_set`
/// working.
fn set_mouse_tracking(&mut self, mode: MouseTrackingMode, enable: bool) {
    if enable {
        self.mouse_tracking = mode;
    } else if self.mouse_tracking == mode {
        self.mouse_tracking = MouseTrackingMode::Off;
    }
}
```

- [ ] **Step 5: Re-export from lib.rs**

`crates/noriba-terminal/src/lib.rs`:

```rust
pub use terminal::{MouseEncoding, MouseTrackingMode, Terminal, TerminalDefaults};
```

- [ ] **Step 6: Run tests to verify pass**

```powershell
cargo test -p noriba-terminal terminal::tests
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green.

- [ ] **Step 7: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs crates/noriba-terminal/src/lib.rs
git commit -m "feat(terminal): track ?1000 / ?1002 / ?1006 mouse mode state"
```

---

## Task 4: `?2026` synchronized output state

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`
- Modify: `crates/noriba-terminal/src/lib.rs`

**Interfaces:**
- Produces: `pub struct SyncOutput { start: Option<Instant> }` (opaque wrapper, `is_active` accessor)
- Produces: `Terminal::sync_output(&self) -> &SyncOutput`
- Produces: `SyncOutput::is_active_at(&self, now: Instant) -> bool` — returns true iff a BSU is currently in effect AND the 150ms watchdog has NOT elapsed
- Produces: `SyncOutput::started_at(&self) -> Option<Instant>`
- Produces: pure helper `SyncOutput::watchdog_expired_at(&self, now: Instant, timeout: Duration) -> bool` for use by the App-side paint gate
- Extends: `handle_private_mode` に `?2026` を追加
- 挙動: `?2026h` sets start to `Some(now)`; `?2026l` clears it. Repeated `?2026h` keeps the *original* start (BSU idempotent on nested set).

- [ ] **Step 1: Write failing tests**

`crates/noriba-terminal/src/terminal.rs`, in the existing `mod tests`:

```rust
#[test]
fn sync_output_starts_idle() {
    let t = Terminal::new(80, 24);
    assert!(!t.sync_output().is_active_at(Instant::now()));
    assert!(t.sync_output().started_at().is_none());
}

#[test]
fn dec_2026_sets_start_time_and_flag() {
    let mut t = Terminal::new(80, 24);
    let before = Instant::now();
    t.feed(b"\x1b[?2026h");
    let after = Instant::now();
    let start = t.sync_output().started_at().expect("BSU should set start");
    assert!(start >= before && start <= after);
    assert!(t.sync_output().is_active_at(after));
}

#[test]
fn dec_2026_l_clears_sync_state() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?2026h");
    t.feed(b"\x1b[?2026l");
    assert!(t.sync_output().started_at().is_none());
    assert!(!t.sync_output().is_active_at(Instant::now()));
}

#[test]
fn dec_2026_h_when_already_active_keeps_original_start() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?2026h");
    let first = t.sync_output().started_at().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    t.feed(b"\x1b[?2026h");
    let second = t.sync_output().started_at().unwrap();
    assert_eq!(first, second, "nested BSU must not restart the clock");
}

#[test]
fn dec_2026_l_when_idle_is_noop() {
    let mut t = Terminal::new(80, 24);
    // No prior BSU; ESU alone should not panic or set anything.
    t.feed(b"\x1b[?2026l");
    assert!(t.sync_output().started_at().is_none());
}

#[test]
fn sync_output_watchdog_expires_at_deadline() {
    use std::time::Duration;
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?2026h");
    let start = t.sync_output().started_at().unwrap();
    let one_ms_before = start + Duration::from_millis(149);
    let one_ms_after = start + Duration::from_millis(151);
    assert!(!t.sync_output().watchdog_expired_at(one_ms_before, Duration::from_millis(150)));
    assert!(t.sync_output().watchdog_expired_at(one_ms_after, Duration::from_millis(150)));
    // is_active_at composes the deadline check
    assert!(t.sync_output().is_active_at(one_ms_before));
    assert!(!t.sync_output().is_active_at(one_ms_after));
}
```

Add `use std::time::Instant;` at the top of `mod tests` if not present.

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal terminal::tests::sync_output_starts_idle
```

Expected: FAIL — `sync_output` method not defined.

- [ ] **Step 3: Add the SyncOutput type and Terminal field**

`crates/noriba-terminal/src/terminal.rs`, near the top with the other imports:

```rust
use std::time::{Duration, Instant};
```

Add the type just below `MouseEncoding`:

```rust
/// Tracks a Begin Synchronized Update (`?2026h`) window. `start` is the
/// `Instant` the BSU was received; `None` means we're not in a sync
/// block. Callers consult `is_active_at(now)` in the render path to
/// decide whether to skip the frame. The 150ms deadline that
/// `is_active_at` composes is a spec-shared constant (see
/// `SYNC_OUTPUT_TIMEOUT_MS`).
#[derive(Debug, Default, Clone, Copy)]
pub struct SyncOutput {
    start: Option<Instant>,
}

/// Watchdog timeout for `?2026` synchronized updates, in milliseconds.
/// Longer than a normal frame budget but short enough that a crashed
/// child app doesn't visibly freeze the terminal.
pub const SYNC_OUTPUT_TIMEOUT_MS: u64 = 150;

impl SyncOutput {
    pub fn started_at(&self) -> Option<Instant> {
        self.start
    }

    pub fn watchdog_expired_at(&self, now: Instant, timeout: Duration) -> bool {
        match self.start {
            Some(s) => now.duration_since(s) > timeout,
            None => false,
        }
    }

    pub fn is_active_at(&self, now: Instant) -> bool {
        match self.start {
            Some(_) => !self.watchdog_expired_at(
                now,
                Duration::from_millis(SYNC_OUTPUT_TIMEOUT_MS),
            ),
            None => false,
        }
    }
}
```

Add to Terminal struct:

```rust
sync_output: SyncOutput,
```

Initialise in `with_defaults`:

```rust
sync_output: SyncOutput::default(),
```

Add accessor:

```rust
pub fn sync_output(&self) -> &SyncOutput {
    &self.sync_output
}
```

- [ ] **Step 4: Wire ?2026 into handle_private_mode**

```rust
for &p in params {
    match p {
        25 => self.cursor_visible = enable,
        2004 => self.bracketed_paste = enable,
        1049 => self.set_alternate_screen(enable),
        1000 => self.set_mouse_tracking(MouseTrackingMode::Normal, enable),
        1002 => self.set_mouse_tracking(MouseTrackingMode::ButtonEvent, enable),
        1006 => {
            self.mouse_encoding = if enable {
                MouseEncoding::Sgr
            } else {
                MouseEncoding::Default
            };
        }
        2026 => {
            if enable {
                if self.sync_output.start.is_none() {
                    self.sync_output.start = Some(Instant::now());
                }
            } else {
                self.sync_output.start = None;
            }
        }
        _ => {}
    }
}
```

- [ ] **Step 5: Re-export from lib.rs**

```rust
pub use terminal::{
    MouseEncoding, MouseTrackingMode, SyncOutput, SYNC_OUTPUT_TIMEOUT_MS, Terminal,
    TerminalDefaults,
};
```

- [ ] **Step 6: Run tests to verify pass**

```powershell
cargo test -p noriba-terminal terminal::tests
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green.

- [ ] **Step 7: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs crates/noriba-terminal/src/lib.rs
git commit -m "feat(terminal): support ?2026 synchronized output with 150ms watchdog"
```

---

## Task 5: SGR mouse encoding in `noriba-input`

**Files:**
- Create: `crates/noriba-input/src/mouse.rs`
- Modify: `crates/noriba-input/src/lib.rs`

**Interfaces:**
- Produces: `pub struct MouseModifiers { pub shift: bool, pub alt: bool, pub ctrl: bool }`
- Produces: `pub enum MouseButton { Left, Middle, Right, WheelUp, WheelDown }`
- Produces: `pub enum MouseAction { Press, Release, Move }`
- Produces: `pub fn encode_mouse_event(button: MouseButton, action: MouseAction, col: u16, row: u16, mods: MouseModifiers) -> Vec<u8>`
- Produces: `pub fn encode_wheel(button: MouseButton, col: u16, row: u16, mods: MouseModifiers) -> Vec<u8>` (thin wrapper over encode_mouse_event with `MouseAction::Press`)
- Contract: `col`, `row` are **1-based** cell coordinates. SGR output form: `\x1b[<Cb;Cx;CyM` for press/move, `\x1b[<Cb;Cx;Cym` (lowercase `m`) for release.
- Wire encoding (button code):
  - Left = 0, Middle = 1, Right = 2
  - WheelUp = 64, WheelDown = 65
  - Motion-while-button-held ORs with 32 (used by `MouseAction::Move`)
  - Shift = +4, Alt = +8, Ctrl = +16 (bit OR into the button code)

- [ ] **Step 1: Create the mouse module with the types and failing tests**

`crates/noriba-input/src/mouse.rs`:

```rust
//! SGR mouse encoding (`?1006` mode). Pure Rust, no OS dependencies —
//! the GUI hands us cell coordinates + modifier state and gets back the
//! raw bytes to write into the PTY. Only SGR encoding is implemented;
//! X10/UTF-8 encodings are non-goals (see spec §2).

/// Modifier state at the time of the mouse event. Booleans keep the
/// call site self-documenting (a caller reading
/// `MouseModifiers { shift: true, .. }` doesn't need to remember which
/// bit is which).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseModifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// Which button (or wheel direction) fired the event. `WheelUp` /
/// `WheelDown` are folded into the same enum as the physical buttons
/// because SGR encodes them into the same button-code slot with
/// numbers 64/65.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

/// What happened to the button. `Move` is only meaningful when a
/// physical button is held (xterm's ButtonEvent tracking mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Move,
}

/// Encode a mouse event as SGR (`?1006`) bytes for the PTY. `col` and
/// `row` are **1-based** cell coordinates (leftmost column is `1`,
/// topmost row is `1`) — the wire protocol demands 1-based even though
/// noriba's internal grid coordinates are 0-based.
///
/// Output shape: `\x1b[<Cb;Cx;CyM` for a press/move, `\x1b[<Cb;Cx;Cym`
/// for a release (note the lowercase `m`). The button code `Cb` is
/// composed as `base + modifier_bits + motion_bit` where:
///
///  - `base` is 0/1/2 for Left/Middle/Right and 64/65 for wheel
///  - `modifier_bits` is `4 * shift + 8 * alt + 16 * ctrl`
///  - `motion_bit` is 32 when `action == Move` (drag-in-progress)
pub fn encode_mouse_event(
    button: MouseButton,
    action: MouseAction,
    col: u16,
    row: u16,
    mods: MouseModifiers,
) -> Vec<u8> {
    let base: u16 = match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::WheelUp => 64,
        MouseButton::WheelDown => 65,
    };
    let mod_bits = (mods.shift as u16) * 4 + (mods.alt as u16) * 8 + (mods.ctrl as u16) * 16;
    let motion_bit = if matches!(action, MouseAction::Move) { 32 } else { 0 };
    let cb = base + mod_bits + motion_bit;
    let terminator = if matches!(action, MouseAction::Release) { 'm' } else { 'M' };
    // 1-based coordinates clamp to a minimum of 1 to guard against off-by-one
    // callers; the terminal grid clamps the maximum already.
    let cx = col.max(1);
    let cy = row.max(1);
    format!("\x1b[<{cb};{cx};{cy}{terminator}").into_bytes()
}

/// Convenience for wheel-notch events. Wheel is modelled as a `Press`
/// (release is not meaningful for a wheel notch in the SGR encoding).
pub fn encode_wheel(button: MouseButton, col: u16, row: u16, mods: MouseModifiers) -> Vec<u8> {
    debug_assert!(
        matches!(button, MouseButton::WheelUp | MouseButton::WheelDown),
        "encode_wheel called with non-wheel button {button:?}",
    );
    encode_mouse_event(button, MouseAction::Press, col, row, mods)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(v: &[u8]) -> &str {
        std::str::from_utf8(v).unwrap()
    }

    #[test]
    fn left_press_at_col3_row2_no_mods_produces_sgr_press() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Press,
            3, 2,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&out), "\x1b[<0;3;2M");
    }

    #[test]
    fn left_release_uses_lowercase_m_terminator() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Release,
            3, 2,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&out), "\x1b[<0;3;2m");
    }

    #[test]
    fn shift_ctrl_alt_bits_or_into_button_code() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Press,
            1, 1,
            MouseModifiers { shift: true, alt: true, ctrl: true },
        );
        // 0 + 4 (shift) + 8 (alt) + 16 (ctrl) = 28
        assert_eq!(bytes(&out), "\x1b[<28;1;1M");
    }

    #[test]
    fn motion_ors_bit_32_into_button_code() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Move,
            5, 4,
            MouseModifiers::default(),
        );
        // 0 + 32 (motion) = 32
        assert_eq!(bytes(&out), "\x1b[<32;5;4M");
    }

    #[test]
    fn wheel_up_encodes_button_64() {
        let out = encode_wheel(MouseButton::WheelUp, 10, 5, MouseModifiers::default());
        assert_eq!(bytes(&out), "\x1b[<64;10;5M");
    }

    #[test]
    fn wheel_down_encodes_button_65() {
        let out = encode_wheel(MouseButton::WheelDown, 10, 5, MouseModifiers::default());
        assert_eq!(bytes(&out), "\x1b[<65;10;5M");
    }

    #[test]
    fn zero_col_row_clamped_to_one_based_min() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Press,
            0, 0,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&out), "\x1b[<0;1;1M");
    }

    #[test]
    fn middle_and_right_button_codes() {
        let m = encode_mouse_event(
            MouseButton::Middle,
            MouseAction::Press,
            1, 1,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&m), "\x1b[<1;1;1M");
        let r = encode_mouse_event(
            MouseButton::Right,
            MouseAction::Press,
            1, 1,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&r), "\x1b[<2;1;1M");
    }
}
```

- [ ] **Step 2: Register the module and re-export**

`crates/noriba-input/src/lib.rs`:

```rust
//! Keyboard input model and encoder.
//! Converts KeyEvent values into VT/xterm-compatible escape byte sequences.
//! OS-independent pure Rust.

mod char_decoder;
mod encoder;
mod event;
mod mouse;

pub use char_decoder::CharDecoder;
pub use encoder::encode;
pub use event::{KeyCode, KeyEvent, Modifiers};
pub use mouse::{encode_mouse_event, encode_wheel, MouseAction, MouseButton, MouseModifiers};
```

- [ ] **Step 3: Run tests to verify pass**

```powershell
cargo test -p noriba-input
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green.

- [ ] **Step 4: Commit**

```powershell
git add crates/noriba-input/src/mouse.rs crates/noriba-input/src/lib.rs
git commit -m "feat(input): add SGR mouse encoding (encode_mouse_event, encode_wheel)"
```

---

## Task 6: DispatchOp / WindowHandler の座標 + modifier 拡張

**Files:**
- Modify: `crates/noriba-gui/src/window.rs`
- Modify: `crates/noriba-gui/src/main.rs`

**Interfaces:**
- Extends: `DispatchOp::Wheel(i32)` → `DispatchOp::Wheel { notches: i32, x: i32, y: i32, mods: u32 }` (struct variant for named fields)
- Extends: `DispatchOp::MouseMove(x, y, buttons)` → `DispatchOp::MouseMove { x: i32, y: i32, buttons: u32, mods: u32 }`
- Extends: `WindowHandler::on_wheel(&mut self, notches: i32)` → `on_wheel(&mut self, notches: i32, x: i32, y: i32, mods: u32)`
- Extends: `WindowHandler::on_mouse_move(&mut self, x, y, buttons)` → `on_mouse_move(&mut self, x, y, buttons, mods)`
- Wire: `WM_MOUSEWHEEL` handler must extract screen coords from `lparam` and convert via `ScreenToClient`; extract `MK_SHIFT` / `MK_CONTROL` from `wparam` (low word)
- Wire: `WM_MOUSEMOVE` handler extracts modifiers alongside buttons from the same `wparam`

Runner (`main.rs`) は既存の `_mods: u32` 引数を実際に使えるようにするが、routing 実装本体は Task 7 で入る。Task 6 では signature を新形式に合わせて、既存挙動を維持するのみ。

- [ ] **Step 1: Add ScreenToClient import and MK_SHIFT / MK_CONTROL usage**

`crates/noriba-gui/src/window.rs`, extend imports:

```rust
use windows::Win32::System::SystemServices::{
    MK_CONTROL, MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MK_SHIFT,
};
use windows::Win32::Graphics::Gdi::ScreenToClient;
```

Add a helper (near `buttons_from_mk` at the bottom of `window.rs`):

```rust
/// Extract our `MOD_*` bitfield from an MK_ wParam. `WM_MOUSEMOVE` and
/// `WM_MOUSEWHEEL` both encode Shift and Control in the low word of the
/// wParam alongside the button flags, so this + `buttons_from_mk` share
/// the same source value. Alt is NOT part of MK_; a caller that needs
/// it must consult `GetKeyState(VK_MENU)` or fall back to `modifiers()`.
fn mods_from_mk(mk: u32) -> u32 {
    let mut m = 0;
    if mk & MK_SHIFT.0 as u32 != 0 {
        m |= MOD_SHIFT;
    }
    if mk & MK_CONTROL.0 as u32 != 0 {
        m |= MOD_CTRL;
    }
    m
}
```

- [ ] **Step 2: Change the DispatchOp variants**

`crates/noriba-gui/src/window.rs`, edit the enum:

```rust
enum DispatchOp {
    Paint,
    KeyDown(u32, u32),
    Char(u16),
    Resize(u32, u32),
    Close,
    ImeQueryPos,
    BlinkTick,
    Wheel { notches: i32, x: i32, y: i32, mods: u32 },
    MouseDown(MouseButton, i32, i32, u32),
    MouseMove { x: i32, y: i32, buttons: u32, mods: u32 },
    MouseUp(MouseButton, i32, i32),
    DpiChanged(f32, (i32, i32, i32, i32)),
}
```

Update the `dispatch<H>` match to route the new struct variants:

```rust
DispatchOp::Wheel { notches, x, y, mods } => {
    h.on_wheel(notches, x, y, mods);
    None
}
DispatchOp::MouseMove { x, y, buttons, mods } => {
    h.on_mouse_move(x, y, buttons, mods);
    None
}
```

- [ ] **Step 3: Update the WindowHandler trait signatures**

`crates/noriba-gui/src/window.rs`, edit the trait definitions:

```rust
/// Mouse-wheel spin at client-area pixel `(x, y)` with `mods`.
/// `notches` is the wheel delta in `WHEEL_DELTA` units — positive
/// when the wheel is rolled *away* from the user. `mods` uses the
/// same `MOD_*` bitfield as `on_key_down`.
fn on_wheel(&mut self, _notches: i32, _x: i32, _y: i32, _mods: u32) {}

/// The cursor moved to client-area pixel `(x, y)`. `buttons` is a
/// `MB_LEFT | MB_RIGHT | MB_MIDDLE` bitmask; `mods` is the same
/// `MOD_*` bitfield as `on_key_down`.
fn on_mouse_move(&mut self, _x: i32, _y: i32, _buttons: u32, _mods: u32) {}
```

- [ ] **Step 4: Update WM_MOUSEWHEEL and WM_MOUSEMOVE handlers**

`crates/noriba-gui/src/window.rs`, edit the two match arms in `wnd_proc`:

```rust
WM_MOUSEWHEEL => {
    // Wheel delta lives in the high word of wParam as a signed
    // 16-bit value; each `WHEEL_DELTA` (120) step is one notch.
    let raw = ((wparam.0 >> 16) as u16) as i16;
    let notches = raw as i32 / WHEEL_DELTA as i32;
    // The low word carries the MK_ flags including MK_SHIFT / MK_CONTROL.
    let mk = wparam.0 as u32 & 0xFFFF;
    let mods = mods_from_mk(mk);
    // WM_MOUSEWHEEL delivers *screen* coordinates in lparam; convert
    // to client so the caller can reuse pixel_to_cell_math directly.
    let mut pt = POINT {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    };
    let _ = ScreenToClient(hwnd, &mut pt);
    if notches != 0 {
        call_handler(DispatchOp::Wheel {
            notches,
            x: pt.x,
            y: pt.y,
            mods,
        });
    }
    LRESULT(0)
}
WM_MOUSEMOVE => {
    let (x, y) = client_xy(lparam);
    let mk = wparam.0 as u32;
    let buttons = buttons_from_mk(mk);
    let mods = mods_from_mk(mk);
    call_handler(DispatchOp::MouseMove { x, y, buttons, mods });
    LRESULT(0)
}
```

- [ ] **Step 5: Update the Runner's on_wheel and on_mouse_move signatures**

`crates/noriba-gui/src/main.rs`:

```rust
fn on_wheel(&mut self, notches: i32, _x: i32, _y: i32, _mods: u32) {
    // Task 7 will consult _mods and terminal.is_mouse_tracking_active()
    // to route to PTY vs local. For this task we preserve the existing
    // behavior so no regression sneaks in during the signature roll.
    self.app.scroll_by(notches * WHEEL_LINES_PER_NOTCH);
    self.invalidate();
}

fn on_mouse_move(&mut self, x: i32, y: i32, buttons: u32, _mods: u32) {
    // Existing selection body — unchanged. _mods usage lands in Task 7.
    // ...existing body...
}
```

- [ ] **Step 6: Run the workspace to confirm nothing regressed**

```powershell
cargo build --workspace
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green. Behavior at runtime is unchanged (wheel still scrolls local scrollback, mouse move still extends the drag selection).

- [ ] **Step 7: Commit**

```powershell
git add crates/noriba-gui/src/window.rs crates/noriba-gui/src/main.rs
git commit -m "refactor(gui): propagate coords and modifiers through Wheel and MouseMove dispatch"
```

---

## Task 7: `App::handle_mouse_*` with routing branch + Runner wiring

**Files:**
- Modify: `crates/noriba-gui/src/app.rs`
- Modify: `crates/noriba-gui/src/main.rs`

**Interfaces:**
- Consumes: Task 3 の `Terminal::is_mouse_tracking_active`, `Terminal::mouse_tracking`; Task 5 の `noriba_input::{encode_mouse_event, encode_wheel, MouseAction, MouseButton, MouseModifiers}`
- Produces: `App::handle_wheel(&mut self, notches: i32, x: i32, y: i32, mods: u32) -> bool` — returns `true` iff bytes were written to the PTY (Runner can skip an `invalidate()` in that case since the child will drive the next repaint via WM_NORIBA_WAKE)
- Produces: `App::handle_mouse_click(&mut self, button: MouseButton, x: i32, y: i32, mods: u32) -> ClickRoute` (`ClickRoute::Selection` or `ClickRoute::Pty`)
- Produces: `App::handle_mouse_drag(&mut self, x: i32, y: i32, buttons: u32, mods: u32) -> ClickRoute`
- Produces: `App::handle_mouse_release(&mut self, button: MouseButton, x: i32, y: i32, mods: u32) -> ClickRoute`
- Produces: pure helper `App::route_mouse(&self, mods: u32) -> ClickRoute` for testability
- Contract: **Shift** (`mods & MOD_SHIFT`) forces `Selection` route even when mouse tracking is active — the xterm/WT/WezTerm escape hatch.
- Contract: For wheel, Shift ALSO forces local scroll (spec §7.2 rule).
- Preserves: 現行の click/drag/release による選択 UI (`begin_selection` / `update_selection` / `clear_selection` の呼び出し) は Runner ではなく App 側 handler の "Selection" 分岐で行う。

**Note:** 現状 Runner が持っている `dragging`, `click_count`, `last_click_at`, `last_click_xy` などの選択 UI 状態は「double-click 判定」だけを目的にしている。この状態は Runner に残し、App の Selection 分岐は「マウス座標を渡して選択を伸ばす」までの薄い委譲に留める。

- [ ] **Step 1: Write failing tests for route_mouse pure logic**

`crates/noriba-gui/src/app.rs`, in an existing `mod tests`:

```rust
#[cfg(test)]
mod mouse_route_tests {
    use super::{ClickRoute, route_mouse_pure};
    use noriba_terminal::MouseTrackingMode;

    // Shift alone with tracking off → selection
    #[test]
    fn tracking_off_always_selection() {
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Off, 0),
            ClickRoute::Selection,
        );
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Off, /* MOD_SHIFT */ 4),
            ClickRoute::Selection,
        );
    }

    #[test]
    fn tracking_on_no_shift_goes_to_pty() {
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Normal, 0),
            ClickRoute::Pty,
        );
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::ButtonEvent, 0),
            ClickRoute::Pty,
        );
    }

    #[test]
    fn shift_forces_selection_even_when_tracking_active() {
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::Normal, /* MOD_SHIFT */ 4),
            ClickRoute::Selection,
        );
        assert_eq!(
            route_mouse_pure(MouseTrackingMode::ButtonEvent, /* MOD_SHIFT */ 4),
            ClickRoute::Selection,
        );
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-gui --lib mouse_route_tests
```

Expected: FAIL — `ClickRoute` / `route_mouse_pure` not defined.

- [ ] **Step 3: Add ClickRoute + pure helper + App methods**

`crates/noriba-gui/src/app.rs`, at the top-level (outside `impl App`):

```rust
use noriba_input::{
    encode_mouse_event, encode_wheel, MouseAction as InputMouseAction,
    MouseButton as InputMouseButton, MouseModifiers,
};
use noriba_terminal::MouseTrackingMode;

use crate::window::{MouseButton as GuiMouseButton, MOD_ALT, MOD_CTRL, MOD_SHIFT};

/// What `App::handle_mouse_*` decided to do with an incoming event.
/// The Runner uses this to know whether it should still drive its
/// selection-UI state machine (click count, drag flag) — `Pty` events
/// bypass the selection entirely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickRoute {
    Selection,
    Pty,
}

/// Pure decision function for click routing. Extracted so `mouse_route_tests`
/// can exercise the matrix without an `App` / `Terminal` / `Session`.
pub(crate) fn route_mouse_pure(tracking: MouseTrackingMode, mods: u32) -> ClickRoute {
    let shift = mods & MOD_SHIFT != 0;
    if tracking == MouseTrackingMode::Off || shift {
        ClickRoute::Selection
    } else {
        ClickRoute::Pty
    }
}

/// Translate our GUI-side modifier bitfield into `noriba-input`'s
/// `MouseModifiers` struct. Keeps the encoding call sites terse and
/// makes it obvious which bits map where.
fn mods_to_input(mods: u32) -> MouseModifiers {
    MouseModifiers {
        shift: mods & MOD_SHIFT != 0,
        alt: mods & MOD_ALT != 0,
        ctrl: mods & MOD_CTRL != 0,
    }
}

/// Translate GUI-side `MouseButton` (Left/Middle/Right only for click)
/// into `noriba-input`'s enum. Wheel gets its own callers.
fn gui_button_to_input(b: GuiMouseButton) -> InputMouseButton {
    match b {
        GuiMouseButton::Left => InputMouseButton::Left,
        GuiMouseButton::Middle => InputMouseButton::Middle,
        GuiMouseButton::Right => InputMouseButton::Right,
    }
}
```

Then add methods on `App`:

```rust
impl App {
    pub fn route_mouse(&self, mods: u32) -> ClickRoute {
        route_mouse_pure(self.session.terminal().mouse_tracking(), mods)
    }

    /// Handle a mouse button press. Returns whether the event was
    /// consumed by the selection UI (Runner should keep driving its
    /// click-count / drag state) or forwarded to the PTY.
    pub fn handle_mouse_click(
        &mut self,
        button: GuiMouseButton,
        x: i32,
        y: i32,
        mods: u32,
    ) -> ClickRoute {
        match self.route_mouse(mods) {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    gui_button_to_input(button),
                    InputMouseAction::Press,
                    col + 1, // 0-based → 1-based
                    row + 1,
                    mods_to_input(mods),
                );
                let _ = self.session.send(&bytes);
                ClickRoute::Pty
            }
        }
    }

    pub fn handle_mouse_drag(
        &mut self,
        x: i32,
        y: i32,
        _buttons: u32,
        mods: u32,
    ) -> ClickRoute {
        // Drag events only reach the PTY when the child has requested
        // ButtonEvent tracking (?1002). Normal tracking (?1000) reports
        // press / release but not drag.
        if self.session.terminal().mouse_tracking() != MouseTrackingMode::ButtonEvent {
            return ClickRoute::Selection;
        }
        match self.route_mouse(mods) {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    InputMouseButton::Left, // Windows only wires left today
                    InputMouseAction::Move,
                    col + 1,
                    row + 1,
                    mods_to_input(mods),
                );
                let _ = self.session.send(&bytes);
                ClickRoute::Pty
            }
        }
    }

    pub fn handle_mouse_release(
        &mut self,
        button: GuiMouseButton,
        x: i32,
        y: i32,
        mods: u32,
    ) -> ClickRoute {
        match self.route_mouse(mods) {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    gui_button_to_input(button),
                    InputMouseAction::Release,
                    col + 1,
                    row + 1,
                    mods_to_input(mods),
                );
                let _ = self.session.send(&bytes);
                ClickRoute::Pty
            }
        }
    }

    /// Handle a wheel notch. Returns whether the bytes were forwarded to
    /// the PTY. Shift always bypasses tracking — Shift+wheel is the
    /// xterm-compat escape hatch for local scrollback even inside a
    /// TUI (spec §7.2). Returns `false` for the local-scroll case.
    pub fn handle_wheel(&mut self, notches: i32, x: i32, y: i32, mods: u32) -> bool {
        let shift = mods & MOD_SHIFT != 0;
        if shift || self.session.terminal().mouse_tracking() == MouseTrackingMode::Off {
            self.scroll_by(notches * WHEEL_LINES_PER_NOTCH);
            return false;
        }
        let (col, row) = self.pixel_to_cell(x, y);
        // Each notch fires one wheel event, matching xterm behaviour and
        // Ink's per-notch line-count expectation.
        let button = if notches > 0 {
            InputMouseButton::WheelUp
        } else {
            InputMouseButton::WheelDown
        };
        for _ in 0..notches.unsigned_abs() as usize {
            let bytes = encode_wheel(button, col + 1, row + 1, mods_to_input(mods));
            let _ = self.session.send(&bytes);
        }
        true
    }
}
```

**Prerequisites the implementer must handle before writing the methods above:**

1. **Move `WHEEL_LINES_PER_NOTCH` from `main.rs` to `app.rs`.** Currently `main.rs` line 33 has `const WHEEL_LINES_PER_NOTCH: i32 = 3;` (private). Move to the top of `app.rs`:

   ```rust
   pub(crate) const WHEEL_LINES_PER_NOTCH: i32 = 3;
   ```

   Then update `main.rs` to reference it as `crate::app::WHEEL_LINES_PER_NOTCH` (or add `use crate::app::WHEEL_LINES_PER_NOTCH;` at the top).

2. **Verify `App::pixel_to_cell` exists.** From v0.1.0 Feature 1 it's already at `app.rs:410` with signature `fn pixel_to_cell(&self, x: i32, y: i32) -> (u16, u16)`.

3. **Verify `Session::send` signature.** Already at `session.rs:106` as `pub fn send(&mut self, bytes: &[u8]) -> Result<(), PtyError>`.

- [ ] **Step 4: Wire Runner to delegate to App::handle_*  **

`crates/noriba-gui/src/main.rs`:

```rust
use noriba_gui::app::ClickRoute; // adjust module path per actual crate layout

fn on_wheel(&mut self, notches: i32, x: i32, y: i32, mods: u32) {
    let sent_to_pty = self.app.handle_wheel(notches, x, y, mods);
    if !sent_to_pty {
        // Local scroll happened; repaint via the normal path.
        self.invalidate();
    }
    // For the PTY-forwarded case the child will drive the next repaint
    // via WM_NORIBA_WAKE, so no invalidate here (avoids a redundant
    // paint sandwich).
}

fn on_mouse_down(&mut self, button: MouseButton, x: i32, y: i32, mods: u32) {
    let route = self.app.handle_mouse_click(button, x, y, mods);
    if route == ClickRoute::Pty {
        // Bytes sent to PTY; child will drive repaint. No selection
        // state change and no local invalidate.
        return;
    }
    if button != MouseButton::Left {
        return;
    }
    // Existing selection-state machine (click count, drag flag, begin
    // selection). Kept verbatim from the current code — the ClickRoute
    // guard above just adds an early-out for the PTY case.
    let now = Instant::now();
    let within_time = self
        .last_click_at
        .map(|t| now.duration_since(t) <= os_double_click_interval())
        .unwrap_or(false);
    let (slop_x, slop_y) = os_double_click_slop();
    let within_slop = (x - self.last_click_xy.0).abs() <= slop_x
        && (y - self.last_click_xy.1).abs() <= slop_y;
    self.click_count = if within_time && within_slop {
        self.click_count + 1
    } else {
        1
    };
    self.last_click_at = Some(now);
    self.last_click_xy = (x, y);
    self.dragging = true;
    self.app.begin_selection(x, y, mode_for_click_count(self.click_count));
    self.invalidate();
}

fn on_mouse_move(&mut self, x: i32, y: i32, buttons: u32, mods: u32) {
    let route = self.app.handle_mouse_drag(x, y, buttons, mods);
    if route == ClickRoute::Pty {
        return;
    }
    // Existing selection extension body (unchanged apart from the
    // early-out above). ...
}

fn on_mouse_up(&mut self, button: MouseButton, x: i32, y: i32) {
    // WM_LBUTTONUP does not carry modifier state in wParam. Reconstruct
    // the modifier bitfield from the live keyboard state so the
    // release-route decision matches the down-route decision. Existing
    // helper: `modifiers()` in window.rs — expose it or re-derive.
    let mods = crate::window::modifiers();
    let route = self.app.handle_mouse_release(button, x, y, mods);
    if route == ClickRoute::Pty {
        return;
    }
    // Existing release body (release capture, finalize selection). ...
}
```

Note the `on_mouse_up` signature bug in the current codebase: `on_mouse_up` does not receive `mods`. The mods reconstruction via `modifiers()` (which reads live keyboard state) is what xterm does. If you'd rather propagate `mods` explicitly, extend `DispatchOp::MouseUp` similarly to Task 6 — but that's out of scope here.

- [ ] **Step 5: Run tests + build**

```powershell
cargo test -p noriba-gui --lib
cargo build --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green.

- [ ] **Step 6: Commit**

```powershell
git add crates/noriba-gui/src/app.rs crates/noriba-gui/src/main.rs
git commit -m "feat(gui): route mouse events to PTY when tracking active (Shift bypasses)"
```

---

## Task 8: `?2026` sync paint gate + 150ms watchdog

**Files:**
- Modify: `crates/noriba-gui/src/app.rs`
- Modify: `crates/noriba-gui/src/window.rs`
- Modify: `crates/noriba-gui/src/main.rs`

**Interfaces:**
- Consumes: Task 4 の `Terminal::sync_output()`, `SYNC_OUTPUT_TIMEOUT_MS`
- Produces: pure helper `App::should_skip_paint_at(&self, now: Instant) -> bool` — returns `true` iff the terminal is in an active sync block AND the watchdog has not expired
- Modifies: `App::render(&mut self)` to skip the actual `Renderer::draw` when the helper returns true (state pump still runs)
- Wire: on the "skip" branch, arm a `SetTimer(hwnd, WM_NORIBA_SYNC_WATCHDOG, 50, None)` so the next tick reevaluates
- Wire: WM_TIMER handler invalidates the window (which drives WM_PAINT which drives the render-with-skip-check)

- [ ] **Step 1: Write a failing test for the pure skip decision**

`crates/noriba-gui/src/app.rs`, in the existing `mod tests`:

```rust
#[cfg(test)]
mod sync_gate_tests {
    use noriba_terminal::SyncOutput;
    use std::time::{Duration, Instant};

    // The pure predicate is a thin composition over SyncOutput; we
    // duplicate the shape here to keep the test independent of App
    // internals. The App wraps this in a method that reads terminal
    // state.
    fn should_skip(so: &SyncOutput, now: Instant, timeout: Duration) -> bool {
        so.started_at().is_some() && !so.watchdog_expired_at(now, timeout)
    }

    #[test]
    fn idle_never_skips() {
        let so = SyncOutput::default();
        let now = Instant::now();
        assert!(!should_skip(&so, now, Duration::from_millis(150)));
    }
    // (Deeper coverage — active/expired — is already exercised by
    // sync_output_watchdog_expires_at_deadline in noriba-terminal.)
}
```

- [ ] **Step 2: Add App::should_skip_paint_at**

`crates/noriba-gui/src/app.rs`:

```rust
use std::time::{Duration, Instant};
use noriba_terminal::SYNC_OUTPUT_TIMEOUT_MS;

impl App {
    pub fn should_skip_paint_at(&self, now: Instant) -> bool {
        let so = self.session.terminal().sync_output();
        so.started_at().is_some()
            && !so.watchdog_expired_at(now, Duration::from_millis(SYNC_OUTPUT_TIMEOUT_MS))
    }
}
```

- [ ] **Step 3: Modify App::render to consult the skip gate**

`crates/noriba-gui/src/app.rs`, edit `App::render`:

```rust
pub fn render(&mut self) -> Result<(), AppError> {
    // Always pump PTY bytes into Terminal state — never let the OS
    // buffer fill just because we're waiting for an ESU. State stays
    // fresh even during a skip.
    self.pump_pty();

    if self.should_skip_paint_at(Instant::now()) {
        // Ask the caller to re-invalidate after a short delay so the
        // 150ms watchdog eventually forces a flush even if ESU never
        // arrives. The Runner arms the actual OS timer (see main.rs).
        return Err(AppError::SyncPending);
    }

    // Existing renderer draw body...
    // ...
}
```

Add `AppError::SyncPending`:

```rust
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    // ...existing variants...
    /// Signals that the current frame was intentionally skipped because
    /// the child is inside a `?2026` synchronized update block. Not a
    /// true error — the caller (Runner) treats it as "arm the watchdog
    /// timer and try again shortly".
    #[error("sync output active, paint deferred")]
    SyncPending,
}
```

- [ ] **Step 4: Add a WM_NORIBA_SYNC_WATCHDOG message and timer plumbing**

`crates/noriba-gui/src/window.rs`, near `WM_NORIBA_WAKE`:

```rust
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, WM_TIMER};

pub const WM_NORIBA_WAKE: u32 = WM_APP + 1;
/// Wakeup timer id used for the `?2026` watchdog. Distinct constant so
/// the timer handler can distinguish it from any future timers.
pub const WM_NORIBA_SYNC_TIMER_ID: usize = 1;

pub fn arm_sync_watchdog(hwnd: HWND) {
    unsafe {
        // 50ms — short enough that the 150ms deadline is caught within
        // one hop, long enough that a normal ESU (which fires ~10ms
        // after BSU in Ink's typical batch) arrives first.
        let _ = SetTimer(hwnd, WM_NORIBA_SYNC_TIMER_ID, 50, None);
    }
}

pub fn cancel_sync_watchdog(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(hwnd, WM_NORIBA_SYNC_TIMER_ID);
    }
}
```

Handle the timer in `wnd_proc`:

```rust
WM_TIMER => {
    if wparam.0 == WM_NORIBA_SYNC_TIMER_ID {
        // Timer expired — kill it so it doesn't repeat, then request a
        // repaint. If the terminal is still in sync, App::render will
        // skip again and re-arm.
        let _ = KillTimer(hwnd, WM_NORIBA_SYNC_TIMER_ID);
        let _ = InvalidateRect(hwnd, None, false);
    }
    LRESULT(0)
}
```

- [ ] **Step 5: Wire Runner to arm the timer on SyncPending**

`crates/noriba-gui/src/main.rs`:

```rust
use crate::window::{arm_sync_watchdog, cancel_sync_watchdog};

fn on_paint(&mut self) {
    match self.app.render() {
        Ok(()) => {
            // Successful render — cancel any pending sync-watchdog timer.
            cancel_sync_watchdog(self.hwnd);
        }
        Err(AppError::SyncPending) => {
            // App skipped the frame — arm the watchdog so we come back
            // within 50ms and (if the watchdog has expired) actually
            // draw. AppError::SyncPending is not logged; it's expected.
            arm_sync_watchdog(self.hwnd);
        }
        Err(other) => {
            tracing::error!(error = %other, "render failed");
        }
    }
}
```

- [ ] **Step 6: Run tests + build**

```powershell
cargo test --workspace
cargo build --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green.

- [ ] **Step 7: Manual smoke — launch the app and confirm nothing regressed**

```powershell
cargo run -p noriba-gui
```

Type into PowerShell, press Enter a few times. Nothing should look different from Task 7 — the sync gate only kicks in when a child sends `?2026`.

- [ ] **Step 8: Commit**

```powershell
git add crates/noriba-gui/src/app.rs crates/noriba-gui/src/window.rs crates/noriba-gui/src/main.rs
git commit -m "feat(gui): skip paint during ?2026 sync block with 150ms watchdog"
```

---

## Task 9: 手動 QA + v0.2.0 plan status 更新

**Files:**
- Modify: `docs/manual-qa-v0.2.0.md`
- Modify: `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`

**Interfaces:**
- Adds a Feature 3 section to the manual QA checklist mirroring the 10 scenarios in spec §9.2
- Updates the v0.2.0 roadmap row for Feature 3 from "別 plan (TBD)" → checkmark + commit hash after final merge

- [ ] **Step 1: Append the Feature 3 QA section to docs/manual-qa-v0.2.0.md**

Find the existing structure of the file (Feature 1 and Feature 2 sections are already there). Append a "Feature 3: TUI アプリ対応" section using the same header pattern. Each scenario becomes a `- [ ]` checkbox row.

```markdown
## Feature 3: TUI アプリ対応 (Alt Screen + Mouse Tracking + `?2026`)

**Setup:** Windows 11 / PowerShell / Node.js 版 Claude Code (`claude` command) が
`PATH` に通っていること。vim / less も同様。

### Alt Screen (`?1049`)

- [ ] `cargo run -p noriba-gui` → `claude` を起動 → Alt Screen に切替、cursor は Ink 制御下
- [ ] Claude Code 内で `/quit` → Primary に復帰、`claude` 起動前の scrollback が見える (履歴が破壊されていない)
- [ ] `vim tmp.txt` → 数行編集 → `:q!` → Primary に復帰、`vim` 起動前の PowerShell prompt が見える
- [ ] `less <長いファイル>` → PageDown/PageUp → `q` → Primary 復帰

### Mouse Tracking (`?1000` / `?1002` / `?1006`)

- [ ] Claude Code でホイールスクロール → チャットログのみスクロール、入力プロンプトは固定
- [ ] Claude Code の input field にクリック → フォーカス移動 (Ink 側 UI 反応)
- [ ] Claude Code 内で **Shift+ドラッグ** → noriba 側の選択が発動、Ctrl+Shift+C でクリップボードコピー
- [ ] Claude Code 内で **Shift+ホイール** → noriba 側の scrollback が動く (Ink は反応しない)

### `?2026` Synchronized Output

- [ ] Claude Code で高速な再描画を伴う操作 (大きなブロックの生成など) 中に目に見えるちらつきがない

### 回帰確認

- [ ] 素の PowerShell (mouse tracking 未有効) で従来の scrollback UI がそのまま動く
- [ ] Feature 1 (`--cols/--rows/--zoom`) と組み合わせて起動 → grid 寸法が意図通り、Alt Screen 内でも保持

### Non-goal 確認 (期待されない挙動)

- [ ] btop でマウスホバーが効かない (`?1003` 未対応 — 正常)
- [ ] Windows のフォーカス変化を child が検知できない (`?1004` 未対応 — 正常)
```

- [ ] **Step 2: Update the Feature 3 row in the v0.2.0 plan roadmap**

`docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`, find:

```markdown
| **3** | TUI アプリ対応 (Alt Screen + Mouse Tracking + `?2026`) | ⏳ 別 plan (TBD、Phase 1 診断＋実測完了) → [handoff note](2026-09-07-noriba-tui-support-handoff.md) |
```

Replace with (after the merge commit hash `<HASH>` is known):

```markdown
| **3** | TUI アプリ対応 (Alt Screen + Mouse Tracking + `?2026`) | ✅ 完了 (`<HASH>`) → [plan](2026-09-07-noriba-tui-support.md) |
```

**Note:** replace `<HASH>` with the actual merge commit hash (or the last implementation commit if merged as a fast-forward series). If this task is being run before merge (during PR), skip the hash and leave `⏳ PR 中` with a link to the PR.

- [ ] **Step 3: Manual QA pass**

Actually execute every unchecked item in the QA section on a real Windows box. Any item that fails is a bug — file it against Feature 3, do NOT complete this task with unchecked items.

- [ ] **Step 4: Commit the docs update**

```powershell
git add docs/manual-qa-v0.2.0.md docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md
git commit -m "docs: mark v0.2.0 Feature 3 (TUI support) done + add manual QA rows"
```

---

## 完了後のマージフロー

1. `feature/tui-support` ブランチが緑 (`cargo test --workspace` / `fmt` / `clippy` すべて green + 手動 QA 全項目チェック済)
2. main に fast-forward マージ (rebase して conflict なしを確認)
3. マージ commit hash を Task 9 Step 2 に反映してさらに 1 commit + push
4. `docs/superpowers/specs/2026-09-05-noriba-design.md` §11 の v0.2.0 実装完了行に Feature 3 を追記 (別 commit)

これで v0.2.0 は Feature 1・2・3・5 が完了 (Feature 4 = 絵文字 cell 幅整合 が残り、これは別 plan で対応)。
