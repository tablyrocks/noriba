# RIS (`ESC c`) Full Reset Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make RIS (`ESC c`, sent by `reset` / `tput reset`) return the terminal's display state to its power-on defaults while keeping the size, the shell's context and everything queued for the GUI.

**Architecture:** `Terminal::handle_esc` calls a new `Terminal::reset_to_initial_state` (new file `terminal/reset.rs`) that destructures `Self` exhaustively (no `..`) and resets or keeps each field explicitly, so a new field cannot be added without deciding. Screens are blanked in place by a new `Screen::reset` (`Screen::clear` plus the `?1049` slot). Two new fields remember the configured cursor shape / blink; the existing settings setters update them, so no GUI code changes.

**Tech Stack:** Rust 1.98.1, `noriba-terminal` (pure Rust), `noriba-pty` (real-PTY integration tests: one through the bundled ConPTY host on Windows, two through openpty on macOS).

**Spec:** [`docs/superpowers/specs/2026-11-27-noriba-issue5-ris-full-reset-design.md`](../specs/2026-11-27-noriba-issue5-ris-full-reset-design.md)

**Security Review:** Required (Areas: VT handling of untrusted PTY output). Audit criteria carried from spec §4:
1. RIS queues no reply bytes; replies queued before it (DSR / CPR …) are still sent.
2. RIS drops nothing on its way to the GUI (OSC 133, OSC 7501, notifications, bell count) and keeps title, cwd and home, so an `ESC c` in the output cannot suppress attention or agent-state events.
3. A flood of `ESC c` costs both screens (2 × rows × cols) per reset; the scrollback buffer is not reallocated.
4. Dropping scrollback on an `ESC c` in the output is accepted, as in xterm (ED 3 already does it).
5. After RIS bracketed paste is off, exactly as after `?2004l`; no new paste path.

**Issue:** #5 — branch `feature/issue-5-ris-full-reset` (board: In Progress).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending in `(#5)`, English comments. Preserve all existing comments and doc comments unless a step rewrites one explicitly.
- Source file size limit: ~1,000 lines (#77). Do not add to `terminal/ops.rs` (984 lines).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` clean.
- No `#[allow(dead_code)]`; no `..` in the destructuring pattern of `reset_to_initial_state`.
- No changes under `crates/noriba-gui/`.
- Hermetic tests only. The real-shell tests (Task 4) run `powershell.exe -NoLogo -NoProfile -NonInteractive -Command …` on Windows (like `conpty_bce.rs`) and `/bin/sh -c …` on macOS (like `native_smoke_unix.rs`; `sh -c` reads no profile and writes no history).
- Each OS's real-PTY test must actually be executed on that OS before its review comment is posted (2026-11-27: 洋一郎さん asked for macOS to be verified as well, not only compiled). The Windows host cannot run the unix test: ask the Mac terminal through `noriba-messaging`, or 洋一郎さん if no Mac terminal has joined.
- The same branch is worked on from several PCs: `git fetch origin` and integrate before every push; never force-push.

## Facts established while planning
- Tests under `terminal/tests/` are child modules of `terminal` (`use super::super::*;`), so they can read private fields such as `t.alternate` and `t.primary`.
- `Terminal::restore_cursor` with an empty DECSC slot homes the cursor and resets the pen (`terminal/decsc.rs:34`).
- `Charset::from_scs_final` maps every final except `0` to `Ascii`, so `ESC ( c` designates ASCII into G0.
- `feed` classifies every ESC event as `FedChange::Content` (`terminal/fed_change.rs`), so RIS needs no extra repaint signal.
- The GUI's blink timer follows `App::cursor_blinking` (the setting), not the terminal's flag (`app/lifecycle/window_state.rs:33`), so the terminal-side blink reset needs no GUI wake-up (this settles spec §5.5's open check).
- Measured 2026-11-27: under the bundled console host a client's `ESC c` arrives as `… MARK1 ESC c ESC[?1004h ESC[?9001h AFTER` (spec §1.1).

---

## Phase 1: Core

### Task 1: `Screen::reset`

**Files:**
- Modify: `crates/noriba-terminal/src/screen.rs` (new method after `clear`, one unit test in `mod tests`)

**Interfaces:**
- Produces: `pub(crate) fn reset(&mut self, viewport_rows: u16)` on `Screen`.

- [x] **Step 1: Write the failing unit test**

Append to `mod tests` in `screen.rs`, after `clear_resets_content_cursor_and_viewport`:

```rust
    #[test]
    fn reset_also_drops_both_saved_cursor_slots_and_keeps_the_capacity() {
        let mut s = Screen::new(80, 24, 1000);
        let saved = SavedCursor {
            row: 3,
            col: 4,
            attrs: Attributes::default(),
            fg: Color::Default,
            bg: Color::Default,
            charsets: [Charset::Ascii; 2],
            gl: 0,
            origin_mode: false,
            pending_wrap: false,
        };
        s.saved_cursor = Some(saved);
        s.decsc = Some(saved);
        s.buffer.push_back(Row::blank(80));
        s.cursor_row = 5;
        s.reset(24);
        assert!(s.saved_cursor.is_none());
        assert!(s.decsc.is_none());
        assert_eq!(s.buffer.len(), 24);
        assert_eq!(s.cursor_row, 0);
        assert_eq!(s.scrollback_capacity, 1000);
    }
```

If `SavedCursor` is not `Copy`, build it twice with a small closure instead. Add whatever `use` lines `mod tests` lacks (`SavedCursor`, `Attributes`, `Color`, `Charset`, `Row` are all already imported at the top of `screen.rs`; `use super::*;` covers them).

- [x] **Step 2: Run the test to verify failure**

Run: `cargo test -p noriba-terminal --lib screen::tests::reset_also` → compile error: no method named `reset`.

- [x] **Step 3: Implement**

Add right after `Screen::clear`:

```rust
    /// RIS (`ESC c`): `clear` plus the `?1049` slot, so nothing saved before
    /// the reset can be restored after it. The buffer is emptied in place
    /// and `scrollback_capacity` is kept, so scrollback grows again later.
    pub(crate) fn reset(&mut self, viewport_rows: u16) {
        self.clear(viewport_rows);
        self.saved_cursor = None;
    }
```

- [x] **Step 4: Run the test and the cross-target checks**

Run: `cargo test -p noriba-terminal --lib screen::tests` → all pass.
`reset` has no caller yet, so `cargo check-win` / `cargo check-mac` would fail on dead code: run them at the end of Task 2 instead, and do not commit Task 1 on its own.

- [x] **Step 5: Leave the change staged for Task 2's commit**

`git add crates/noriba-terminal/src/screen.rs` (no commit: the method is unused until Task 2).

### Task 2: `Terminal::reset_to_initial_state`

**Files:**
- Create: `crates/noriba-terminal/src/terminal/reset.rs`
- Create: `crates/noriba-terminal/src/terminal/tests/reset.rs`
- Modify: `crates/noriba-terminal/src/terminal/mod.rs` (`mod reset;` beside the other `mod` lines)
- Modify: `crates/noriba-terminal/src/terminal/tests/mod.rs` (`mod reset; // #5`)
- Modify: `crates/noriba-terminal/src/terminal/vt/esc.rs` (the `ESC c` arm and the doc comment)

**Interfaces:**
- Consumes: `Screen::reset` (Task 1).
- Produces: `pub(in crate::terminal) fn reset_to_initial_state(&mut self)` on `Terminal`. Public API unchanged.

- [x] **Step 1: Write the failing tests**

Create `terminal/tests/reset.rs`:

```rust
//! #5: RIS (`ESC c`) returns the terminal to its initial state.
use super::super::*;

const RIS: &[u8] = b"\x1bc";

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols()).map(|c| t.cell(c, row).ch).collect()
}

#[test]
fn ris_returns_every_mode_to_its_default() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[?7l\x1b[?6h\x1b[?1h\x1b[?25l\x1b[?2004h\x1b[?1004h");
    t.feed(b"\x1b[?1002h\x1b[?1006h\x1b[?2026h");
    t.feed(RIS);
    assert!(t.cursor_visible());
    assert!(!t.cursor_key_app_mode());
    assert!(!t.bracketed_paste_active());
    assert!(!t.focus_reporting());
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    assert_eq!(t.mouse_encoding(), MouseEncoding::Default);
    assert!(t.sync_output().started_at().is_none());
    // DECAWM is back on: the eleventh glyph wraps to the next row.
    t.feed(b"0123456789X");
    assert_eq!(t.cell(0, 1).ch, 'X');
    // DECOM is back off: CUP 1;1 inside a 2..4 region lands on the screen's
    // top row, not on the region's top margin.
    t.feed(b"\x1b[2;4r\x1b[1;1H");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
}

#[test]
fn text_after_ris_starts_at_home_with_a_default_pen() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[1;3;4;7;31;44m\x1b]8;;https://a.example/\x1b\\\x1b[3;5Hold");
    t.feed(RIS);
    t.feed(b"N");
    let c = t.cell(0, 0);
    assert_eq!(c.ch, 'N');
    assert_eq!(c.attrs, Attributes::default());
    assert_eq!(c.fg, Color::Default);
    assert_eq!(c.bg, Color::Default);
    assert!(c.link.is_none());
    assert_eq!(row_text(&t, 2).trim(), "");
    assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
}

#[test]
fn ris_returns_both_charsets_and_gl_to_ascii() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b(0\x1b)0\x0e");
    t.feed(RIS);
    t.feed(b"q\x0eq");
    assert_eq!(t.cell(0, 0).ch, 'q');
    assert_eq!(t.cell(1, 0).ch, 'q');
}

#[test]
fn ris_on_the_alternate_screen_returns_to_a_blank_primary() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"primary\x1b[?1049halt");
    t.feed(RIS);
    assert_eq!(t.active(), ActiveScreen::Primary);
    for row in 0..3 {
        assert_eq!(row_text(&t, row).trim(), "", "row {row}");
    }
    assert!(t.alternate.buffer.iter().all(|r| r.cells.iter().all(|c| c.ch == ' ')));
    assert!(t.alternate.saved_cursor.is_none());
    // Nothing is left to restore: leaving the alternate screen is a no-op.
    t.feed(b"ab\x1b[?1049l");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
}

#[test]
fn ris_drops_the_scrollback_and_it_grows_again_afterwards() {
    let mut t = Terminal::new(10, 3);
    for i in 0..10 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    assert!(t.scrollback_len() > 0);
    t.feed(RIS);
    assert_eq!(t.scrollback_len(), 0);
    t.scroll_by(5);
    assert!(t.is_live());
    assert_eq!(t.viewport_top(), 0);
    for i in 0..10 {
        t.feed(format!("more{i}\r\n").as_bytes());
    }
    assert!(t.scrollback_len() > 0);
}

#[test]
fn ris_while_browsing_history_snaps_back_to_live() {
    let mut t = Terminal::new(10, 3);
    for i in 0..10 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    t.scroll_by(4);
    assert!(!t.is_live());
    t.feed(RIS);
    assert!(t.is_live());
    assert_eq!(t.viewport_cursor(), Some((0, 0)));
}

#[test]
fn ris_drops_the_selection() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"hello");
    t.begin_selection(0, 0, SelectionMode::Character);
    t.update_selection(0, 3);
    assert!(t.selection().is_some());
    t.feed(RIS);
    assert!(t.selection().is_none());
}

#[test]
fn ris_returns_the_scroll_region_to_the_whole_screen() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[1;2r");
    t.feed(RIS);
    // A whole-screen region scrolls into scrollback; a partial one never does.
    t.feed(b"a\r\nb\r\nc\r\nd");
    assert_eq!(t.scrollback_len(), 1);
}

#[test]
fn ris_empties_the_decsc_slot() {
    let mut t = Terminal::new(10, 5);
    t.feed(b"\x1b[1;31m\x1b[3;5H\x1b7");
    t.feed(RIS);
    t.feed(b"\x1b[2;2H\x1b8X");
    let c = t.cell(0, 0);
    assert_eq!(c.ch, 'X');
    assert!(!c.attrs.bold);
    assert_eq!(c.fg, Color::Default);
}

#[test]
fn ris_keeps_the_shell_context_and_everything_queued_for_the_gui() {
    let mut t = Terminal::new(20, 3);
    t.feed(b"\x1b]0;my title\x07");
    t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
    t.feed(b"\x1b]133;P;home=/home/yoichiro\x07");
    t.feed(b"\x1b]133;A\x07");
    t.feed(b"\x1b]9;Agent turn complete\x07");
    t.feed(b"\x1b]7501;state=working\x07");
    t.feed(b"\x07");
    t.feed(RIS);
    assert_eq!(t.title(), Some("my title"));
    assert_eq!(t.take_title_update().as_deref(), Some("my title"));
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
    assert_eq!(t.home(), Some("/home/yoichiro"));
    assert!(!t.take_shell_events().is_empty());
    assert_eq!(t.take_notifications().len(), 1);
    assert_eq!(t.take_program_status_events().len(), 1);
    assert_eq!(t.take_bell_events(), 1);
}

#[test]
fn ris_keeps_replies_queued_before_it_and_adds_none() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[6n\x1bc");
    assert_eq!(t.drain_out(), b"\x1b[1;1R".to_vec());
    t.feed(RIS);
    assert!(t.drain_out().is_empty());
}

#[test]
fn ris_keeps_the_size() {
    let mut t = Terminal::new(10, 3);
    t.resize(17, 6);
    t.feed(RIS);
    assert_eq!(t.dims(), (17, 6));
    assert_eq!(t.live_rows().count(), 6);
    assert!(t.live_rows().all(|r| r.cells.len() == 17));
}

#[test]
fn ris_split_across_feeds_still_resets() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"\x1b[?1000hold\x1b");
    t.feed(b"c");
    assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    assert_eq!(row_text(&t, 0).trim(), "");
}

#[test]
fn esc_with_an_intermediate_and_final_c_is_not_ris() {
    let mut t = Terminal::new(10, 3);
    t.feed(b"ab\x1b(cX");
    assert_eq!(row_text(&t, 0).trim(), "abX");
}

#[test]
fn ris_alone_is_a_content_change() {
    let mut t = Terminal::new(10, 3);
    t.take_fed_change();
    t.feed(RIS);
    assert_eq!(t.take_fed_change(), FedChange::Content);
}
```

Before running, confirm each asserted pre-existing behaviour against the neighbouring tests and adjust literals only (never the intent): the CPR reply shape (`tests/csi.rs`, `\x1b[6n`), the cwd value for `file://host/home/yoichiro` (`tests/osc.rs:73`), the OSC 9 / OSC 7501 payloads (`tests/notify.rs:12`, `tests/osc.rs:292`), and whether `take_title_update` still returns the title after an earlier drain.

Register it in `terminal/tests/mod.rs`, keeping the list alphabetical (between `reflow` and `rep`):

```rust
mod reset; // #5
```

- [x] **Step 2: Run the tests to verify failure**

Run: `cargo test -p noriba-terminal --lib terminal::tests::reset` → most tests fail (RIS only clears the link today); `esc_with_an_intermediate_and_final_c_is_not_ris`, `ris_keeps_the_shell_context_…`, `ris_keeps_replies_…`, `ris_keeps_the_size` and `ris_alone_is_a_content_change` already pass. Record which fail.

- [x] **Step 3: Implement**

Create `terminal/reset.rs`:

```rust
//! #5: RIS (`ESC c`), the full reset sent by `reset` / `tput reset`.

use super::Terminal;
use super::types::{Charset, MouseEncoding, MouseTrackingMode, SyncOutput};
use crate::screen::ActiveScreen;
use crate::{Attributes, Color};

impl Terminal {
    /// RIS: return the display state (both screens, scrollback, selection,
    /// pen, charsets, modes, scroll regions, saved cursors) to its power-on
    /// defaults. The size, the parser, the shell's context (title, cwd,
    /// home), everything queued for the GUI and replies queued for the PTY
    /// are kept.
    ///
    /// The pattern lists every field and has no `..` on purpose: a new field
    /// does not compile until it is reset or kept here.
    pub(in crate::terminal) fn reset_to_initial_state(&mut self) {
        let Self {
            primary,
            alternate,
            active,
            // The window decides the size, not the program.
            cols: _,
            viewport_rows,
            current_attrs,
            current_fg,
            current_bg,
            current_link,
            charsets,
            gl,
            // Already back in the ground state when the event is dispatched.
            parser: _,
            utf8_buf,
            last_leader,
            last_printed,
            bracketed_paste,
            focus_reporting,
            // Shell context: the sidebar and new terminals read these.
            title: _,
            title_updated: _,
            cwd: _,
            home: _,
            // On their way to the GUI: a reset must not swallow them.
            bell_count: _,
            fed_change: _,
            shell_events: _,
            notifications: _,
            program_status_events: _,
            // Notification / OSC 133 streams in progress.
            last_osc99_id: _,
            osc99_pending: _,
            pending_command_line: _,
            cursor_style: _,
            cursor_blinking: _,
            cursor_visible,
            cursor_key_app_mode,
            autowrap,
            origin_mode,
            selection,
            mouse_tracking,
            mouse_encoding,
            sync_output,
            // Replies queued before the reset are still owed to the program.
            out_buffer: _,
        } = self;

        primary.reset(*viewport_rows);
        alternate.reset(*viewport_rows);
        *active = ActiveScreen::Primary;
        *selection = None;

        *current_attrs = Attributes::default();
        *current_fg = Color::Default;
        *current_bg = Color::Default;
        *current_link = None;
        *charsets = [Charset::Ascii; 2];
        *gl = 0;

        utf8_buf.clear();
        *last_leader = None;
        *last_printed = None;

        *bracketed_paste = false;
        *focus_reporting = false;
        *cursor_visible = true;
        *cursor_key_app_mode = false;
        *autowrap = true;
        *origin_mode = false;
        *mouse_tracking = MouseTrackingMode::Off;
        *mouse_encoding = MouseEncoding::Default;
        *sync_output = SyncOutput::default();
    }
}
```

Field order must follow the struct's declaration order in `terminal/mod.rs` exactly as it stands when you implement (read lines 104–237 first); the listing above mirrors it today. `cursor_style` / `cursor_blinking` are kept here and handled in Task 3. Fix `use` paths to what compiles (`mod.rs:33-44` shows where each type comes from).

Add `mod reset; // #5` to `terminal/mod.rs` among the `mod` lines (alphabetical, after `mod print;`).

In `terminal/vt/esc.rs`, replace the arm and the doc comment sentence:

```rust
            (b"", b'c') => self.reset_to_initial_state(),
```

```rust
    /// Handle a non-CSI/OSC escape sequence: SCS for G0 / G1
    /// (`ESC ( F` / `ESC ) F`), IND (`ESC D`), NEL (`ESC E`) and RI
    /// (`ESC M`), DECSC (`ESC 7`) and DECRC (`ESC 8`), and RIS (`ESC c`,
    /// the full reset, #5; it also ends an open OSC 8 hyperlink, #3).
    /// Everything else (DECKPAM, DECALN, G2/G3 designation, …) is consumed
    /// silently.
```

- [x] **Step 4: Run tests and cross-target checks**

Run: `cargo test -p noriba-terminal` → all pass, including the untouched `terminal::tests::osc::ris_ends_an_open_osc8_link` and the `vt_golden` integration tests.
Run: `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` → clean.

- [x] **Step 5: Commit and create the draft PR**

```bash
git add crates/noriba-terminal/src/screen.rs crates/noriba-terminal/src/terminal/reset.rs crates/noriba-terminal/src/terminal/tests/reset.rs crates/noriba-terminal/src/terminal/mod.rs crates/noriba-terminal/src/terminal/tests/mod.rs crates/noriba-terminal/src/terminal/vt/esc.rs
git commit -m "feat(terminal): reset the display state on RIS (#5)"
git fetch origin && git push -u origin feature/issue-5-ris-full-reset
gh pr create --draft --title "Terminal: implement RIS (ESC c) full reset" --body-file <scratchpad>/pr-body.md
```

PR body (English) starts with `Closes #5.`, then a short summary, the spec / plan links and the security review status.

### Task 3: Cursor shape returns to the configured one

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/mod.rs` (two fields, `with_defaults`, two setters and their doc comments)
- Modify: `crates/noriba-terminal/src/terminal/reset.rs` (pattern + two assignments)
- Modify: `crates/noriba-terminal/src/terminal/tests/reset.rs` (two tests)

**Interfaces:**
- Consumes: `reset_to_initial_state` (Task 2).
- Produces: private fields `default_cursor_style: CursorStyle`, `default_cursor_blinking: bool`. `set_cursor_style` / `set_cursor_blinking` keep their signatures and additionally update the defaults.

- [x] **Step 1: Write the failing tests**

Append to `terminal/tests/reset.rs`:

```rust
#[test]
fn ris_returns_the_cursor_shape_to_the_configured_default() {
    let defaults = TerminalDefaults {
        cursor_style: CursorStyle::Bar,
        cursor_blinking: false,
        ..TerminalDefaults::default()
    };
    let mut t = Terminal::with_defaults(10, 3, defaults);
    t.feed(b"\x1b[1 q");
    assert_eq!((t.cursor_style(), t.cursor_blinking()), (CursorStyle::Block, true));
    t.feed(RIS);
    assert_eq!((t.cursor_style(), t.cursor_blinking()), (CursorStyle::Bar, false));
}

#[test]
fn ris_follows_a_cursor_setting_changed_after_start() {
    let mut t = Terminal::new(10, 3);
    t.set_cursor_style(CursorStyle::Underscore);
    t.set_cursor_blinking(false);
    t.feed(b"\x1b[5 q");
    assert_eq!((t.cursor_style(), t.cursor_blinking()), (CursorStyle::Bar, true));
    t.feed(RIS);
    assert_eq!(
        (t.cursor_style(), t.cursor_blinking()),
        (CursorStyle::Underscore, false)
    );
}
```

- [x] **Step 2: Run the tests to verify failure**

Run: `cargo test -p noriba-terminal --lib terminal::tests::reset::ris_returns_the_cursor terminal::tests::reset::ris_follows` → both fail (the shape stays what DECSCUSR set).

- [x] **Step 3: Implement**

In `terminal/mod.rs`, add after the `cursor_blinking` field:

```rust
    /// The configured cursor shape and blink flag: what RIS (`ESC c`)
    /// returns `cursor_style` / `cursor_blinking` to. Set at construction
    /// and by `set_cursor_style` / `set_cursor_blinking`; DECSCUSR never
    /// touches them.
    default_cursor_style: CursorStyle,
    default_cursor_blinking: bool,
```

In `with_defaults`, after `cursor_blinking: defaults.cursor_blinking,`:

```rust
            default_cursor_style: defaults.cursor_style,
            default_cursor_blinking: defaults.cursor_blinking,
```

Setters (keep the existing doc comments and append one sentence to each):

```rust
    /// … A subsequent DECSCUSR from the shell still wins as
    /// before. Also becomes the shape RIS (`ESC c`) returns to.
    pub fn set_cursor_style(&mut self, style: CursorStyle) {
        self.cursor_style = style;
        self.default_cursor_style = style;
    }

    /// Override the cursor blink flag; see `set_cursor_style`.
    pub fn set_cursor_blinking(&mut self, blinking: bool) {
        self.cursor_blinking = blinking;
        self.default_cursor_blinking = blinking;
    }
```

The crate now fails to compile in `reset.rs` (two unlisted fields): that is the guard working. In the pattern, replace `cursor_style: _, cursor_blinking: _,` with:

```rust
            cursor_style,
            cursor_blinking,
            default_cursor_style,
            default_cursor_blinking,
```

and add to the body:

```rust
        *cursor_style = *default_cursor_style;
        *cursor_blinking = *default_cursor_blinking;
```

- [x] **Step 4: Run tests and cross-target checks**

Run: `cargo test -p noriba-terminal` → all pass.
Run: `cargo test -p noriba-gui` → no failures (the setters' callers in `session.rs` / `modal_ops.rs` are unchanged).
Run: `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` → clean.

- [x] **Step 5: Commit, push and post review comment**

```bash
git add crates/noriba-terminal/src/terminal/mod.rs crates/noriba-terminal/src/terminal/reset.rs crates/noriba-terminal/src/terminal/tests/reset.rs
git commit -m "feat(terminal): return the cursor shape to the configured one on RIS (#5)"
git fetch origin && git push origin feature/issue-5-ris-full-reset
gh pr comment <PR> --body-file <scratchpad>/task3-review.md
```

---

## Phase 2: Platform proof, QA and rules

### Task 4: RIS through a real PTY on both OSes

**Files:**
- Create: `crates/noriba-pty/tests/conpty_ris.rs` (Windows)
- Create: `crates/noriba-pty/tests/native_ris_unix.rs` (macOS)

**Interfaces:**
- Consumes: `Terminal` RIS behaviour (Tasks 2–3), `noriba_pty::conpty::ensure_for_tests`, `NativePty`.

- [x] **Step 1: Write the Windows test**

Model the file on `crates/noriba-pty/tests/conpty_bce.rs` (same `#![cfg(target_os = "windows")]`, same `capture()` read loop with the 15 s deadline and the 500 ms drain after exit, 80 × 24). Header comment: what is pinned, and "measured 2026-11-27 (#5)". Script (no double quotes; it travels as one argument):

```rust
const SCRIPT: &str = concat!(
    "$e=[char]27;",
    "[Console]::Out.Write('BEFORE'+$e+'[?1000h'+$e+'[31m'+'RED');",
    "[Console]::Out.Flush();Start-Sleep -Milliseconds 700;",
    "[Console]::Out.Write($e+'c'+'AFTER');",
    "[Console]::Out.Flush();Start-Sleep -Milliseconds 1500",
);
```

Test `ris_from_a_client_reaches_the_terminal_and_resets_it`:

```rust
    let bytes = capture();
    assert!(
        bytes.windows(2).any(|w| w == b"\x1bc"),
        "the host did not forward RIS: {}",
        bytes.escape_ascii()
    );
    let mut term = Terminal::new(COLS, ROWS);
    term.feed(&bytes);
    let screen: String = term
        .live_rows()
        .map(|r| r.cells.iter().map(|c| c.ch).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(screen.contains("AFTER"), "{screen:?}");
    assert!(!screen.contains("BEFORE") && !screen.contains("RED"), "{screen:?}");
    assert_eq!(term.mouse_tracking(), noriba_terminal::MouseTrackingMode::Off);
    // The host asks for focus reports again right after the reset.
    assert!(term.focus_reporting());
```

- [x] **Step 2: Write the macOS tests**

Create `crates/noriba-pty/tests/native_ris_unix.rs` with `#![cfg(unix)]`, modelled on `native_smoke_unix.rs` (copy its `collect_until_exit` helper; 80 × 24; `env: Vec::new()` unless a test sets `TERM`). A shared helper feeds the collected bytes to a `Terminal` and returns it with the joined live rows, as in Step 1.

Test `ris_from_a_client_reaches_the_terminal_and_resets_it` (deterministic; octal escapes work in every `sh` `printf`):

```rust
    let spec = PtySpec {
        exe: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            r"printf 'BEFORE\033[?1000h\033[?2004h\033[31mRED'; sleep 0.3; printf '\033cAFTER'".into(),
        ],
        cols: 80,
        rows: 24,
        cwd: None,
        env: Vec::new(),
    };
```

Assert: the bytes contain `ESC c`; the screen contains `AFTER` and neither `BEFORE` nor `RED`; `mouse_tracking()` is `Off`; `bracketed_paste_active()` is false; the `A` of `AFTER` sits at column 0 of row 0 with a `Color::Default` foreground.

Test `tput_reset_clears_a_leftover_mouse_mode_and_the_screen` (the command Issue #5 names, with the system's own terminfo):

```rust
        args: vec![
            "-c".into(),
            r"printf 'BEFORE\033[?1000h\033[31mRED'; sleep 0.3; tput reset; printf 'AFTER'".into(),
        ],
        env: vec![("TERM".into(), "xterm-256color".into())],
```

Match `env`'s element type to `PtySpec` (the `native_pty_applies_spec_env_on_top_of_inherited_env` test in `native_smoke_unix.rs` shows it). Assert on the terminal state only, not on the byte shape (`tput reset` also emits tab-stop and DECSTR sequences that differ between ncurses versions): the screen contains `AFTER` and neither `BEFORE` nor `RED`; `mouse_tracking()` is `Off`. On failure print the escaped bytes (`bytes.escape_ascii()`).

- [x] **Step 3: Run on Windows**

Run: `cargo test -p noriba-pty --test conpty_ris` → passes, 3 runs in a row (flake check). To see it fail for the right reason once, temporarily restore the old `ESC c` arm locally, confirm `BEFORE` stays on screen, then revert; do not commit that.
If the focus-report assertion proves host-version dependent, keep the assertion and record the observed bytes in the PR comment rather than weakening it silently; ask before dropping it.
Run: `cargo check-win`, `cargo check-mac` (compiles `native_ris_unix.rs` for macOS), `cargo fmt --all --check` → clean.

- [x] **Step 4: Commit and push, then run on macOS**

```bash
git add crates/noriba-pty/tests/conpty_ris.rs crates/noriba-pty/tests/native_ris_unix.rs
git commit -m "test(pty): pin RIS through a real PTY on Windows and macOS (#5)"
git fetch origin && git push origin feature/issue-5-ris-full-reset
```

On the Mac (ask its terminal through `noriba-messaging`; give it the branch name and these exact commands, and ask for the full output back):

```bash
git fetch origin && git switch feature/issue-5-ris-full-reset && git pull --ff-only
cargo test -p noriba-terminal
cargo test -p noriba-pty --test native_ris_unix -- --nocapture
```

Expected: no failures; `native_ris_unix` passes 3 runs in a row. If `tput_reset_…` fails, do not weaken it: record the escaped bytes it printed, work out whether the terminal or the expectation is wrong, and report to 洋一郎さん before changing the test. Fixes are made on one machine only and pushed; the other pulls.

- [x] **Step 5: Post review comment**

`gh pr comment <PR> --body-file <scratchpad>/task4-review.md`, stating which OS ran which test, with the pass counts from each.

### Task 5: Invariants and QA manifest

**Files:**
- Modify: `.agents/rules/invariants.md` (§1: one edited bullet, one new bullet)
- Modify: `docs/qa/terminal-vt.toml` (append `VT-027`, `VT-028`, `VT-029`)

**Interfaces:**
- Consumes: test names from Tasks 1–4.

- [x] **Step 1: Update the invariants**

In `## 1. Terminal / VT`, edit the "Selection Clearing Rules" bullet so the parenthesis reads `(only `?1049l`, ED 2/3 touching the live screen, RIS, or evicting an endpoint row do)`.

Append after the "String Sequences" bullet:

```markdown
- **RIS (`ESC c`)**: `Terminal::reset_to_initial_state` (`terminal/reset.rs`) destructures `Self` with no `..`; a new `Terminal` field must be listed there as reset or kept (#5). Kept: the size, the parser, the shell's context (title, cwd, home), everything queued for the GUI (bell count, OSC 133 / OSC 7501 / notification events, `fed_change`), replies queued for the PTY, and the configured cursor defaults. Everything else, scrollback included, returns to its power-on value; the cursor shape returns to the configured one, which `set_cursor_style` / `set_cursor_blinking` update.
```

- [x] **Step 2: Add the QA items**

Append to `docs/qa/terminal-vt.toml` (`introduced` = the next release; confirm the version with the release owner, default `v0.11.0`):

```toml
[[item]]
id = "VT-027"
title = "RIS (ESC c, sent by reset / tput reset) returns the terminal to its initial state: both screens blank on the primary screen, scrollback and selection dropped, pen, charsets, modes, scroll region and saved cursors back to defaults, the cursor shape back to the configured one; the size, title, cwd, pending events and replies are kept"
introduced = "v0.11.0"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-terminal[lib]::terminal::tests::reset::ris_returns_every_mode_to_its_default",
  "noriba-terminal[lib]::terminal::tests::reset::text_after_ris_starts_at_home_with_a_default_pen",
  "noriba-terminal[lib]::terminal::tests::reset::ris_returns_both_charsets_and_gl_to_ascii",
  "noriba-terminal[lib]::terminal::tests::reset::ris_on_the_alternate_screen_returns_to_a_blank_primary",
  "noriba-terminal[lib]::terminal::tests::reset::ris_drops_the_scrollback_and_it_grows_again_afterwards",
  "noriba-terminal[lib]::terminal::tests::reset::ris_while_browsing_history_snaps_back_to_live",
  "noriba-terminal[lib]::terminal::tests::reset::ris_drops_the_selection",
  "noriba-terminal[lib]::terminal::tests::reset::ris_returns_the_scroll_region_to_the_whole_screen",
  "noriba-terminal[lib]::terminal::tests::reset::ris_empties_the_decsc_slot",
  "noriba-terminal[lib]::terminal::tests::reset::ris_keeps_the_shell_context_and_everything_queued_for_the_gui",
  "noriba-terminal[lib]::terminal::tests::reset::ris_keeps_replies_queued_before_it_and_adds_none",
  "noriba-terminal[lib]::terminal::tests::reset::ris_keeps_the_size",
  "noriba-terminal[lib]::terminal::tests::reset::ris_split_across_feeds_still_resets",
  "noriba-terminal[lib]::terminal::tests::reset::esc_with_an_intermediate_and_final_c_is_not_ris",
  "noriba-terminal[lib]::terminal::tests::reset::ris_alone_is_a_content_change",
  "noriba-terminal[lib]::terminal::tests::reset::ris_returns_the_cursor_shape_to_the_configured_default",
  "noriba-terminal[lib]::terminal::tests::reset::ris_follows_a_cursor_setting_changed_after_start",
  "noriba-terminal[lib]::screen::tests::reset_also_drops_both_saved_cursor_slots_and_keeps_the_capacity",
]

[[item]]
id = "VT-028"
title = "Windows: RIS written by a client under the bundled console host reaches the terminal, which then shows only the text written after it; the host re-enables focus reporting right after"
introduced = "v0.11.0"
os = ["windows"]
kind = "auto"
tests = ["noriba-pty[test:conpty_ris]::ris_from_a_client_reaches_the_terminal_and_resets_it"]

[[item]]
id = "VT-029"
title = "macOS: RIS written by a client on a real PTY reaches the terminal and resets it, and tput reset clears a leftover mouse mode and the screen"
introduced = "v0.11.0"
os = ["macos"]
kind = "auto"
tests = [
  "noriba-pty[test:native_ris_unix]::ris_from_a_client_reaches_the_terminal_and_resets_it",
  "noriba-pty[test:native_ris_unix]::tput_reset_clears_a_leftover_mouse_mode_and_the_screen",
]
```

- [x] **Step 3: Validate**

Run: `cargo xtask qa lint` → no errors (every test reference resolves).
Run: `cargo test --workspace` → no failures (aggregate the `test result:` lines; do not trust a piped exit code).

- [x] **Step 4: Commit, push and post review comment**

```bash
git add .agents/rules/invariants.md docs/qa/terminal-vt.toml
git commit -m "docs: record the RIS invariant and QA items VT-027 to VT-029 (#5)"
git fetch origin && git push origin feature/issue-5-ris-full-reset
gh pr comment <PR> --body-file <scratchpad>/task5-review.md
```

---

## Review Focus (Whole-Branch Review)

- Security audit criteria 1–5 above.
- `reset_to_initial_state`: the pattern has no `..`; every `field: _` carries a reason; the reset values equal `Terminal::with_defaults` (compare the two listings line by line).
- `Screen::reset` reuses the buffer (no `Screen::new` in the RIS path) and clears both saved-cursor slots on both screens.
- Selection invariant: RIS replaces every row, so `selection` must be `None` afterwards (invariants §1, "Selection Buffer Rows").
- Cursor defaults: `set_cursor_style` / `set_cursor_blinking` are the only writers of the defaults besides `with_defaults`; DECSCUSR does not touch them; `grep -rn "set_cursor_style\|set_cursor_blinking" crates/` shows only the settings path (`session.rs`, `app/modal_ops.rs`) and tests.
- Cross-file ripple and integration tests: `crates/noriba-terminal/tests/*.rs` (`vt_golden`, `vt_osc`, `vt_osc_7501`, `csi_xtversion`, `vt_string_payloads`), `crates/noriba-gui/tests/shortcut_integration.rs` and any test that feeds `\x1bc` (`grep -rn '\\x1bc' crates/`) stay green unmodified; `terminal::tests::osc::ris_ends_an_open_osc8_link` is untouched.
- File sizes: `terminal/mod.rs` stays under ~1,000 lines; `terminal/ops.rs` is untouched.
- Both real-PTY tests were executed on their own OS (the Task 4 PR comment names the runs); the macOS one was not merely compiled by `cargo check-mac`.
- Out of scope per spec: DECSTR, DECSCUSR 0, tab stops, palette resets, title / cwd / home reset, any `noriba-gui` change.

---

## Changes made during review

The code blocks above are the plan as approved; they were not rewritten. Where the result differs, the code, `docs/qa/terminal-vt.toml` and `.agents/rules/invariants.md` are authoritative.

- `7e922998`, `c596902e`: stronger unit tests. `ris_returns_every_mode_to_its_default` compares with a fresh `Terminal` (private fields included) instead of literals, `ris_returns_gl_to_g0` was added, and the cursor is set with `ESC[6 q` so the blink flag differs from the default too.
- `2b587ba1`: `ris_keeps_the_size` also checks the alternate screen's size after resize + RIS.
- `121aee8f`: do **not** copy `collect_until_exit` from `native_smoke_unix.rs` as Task 4 Step 2 says. `is_alive()` can flip before the reader thread has queued the last chunk, so the helper in `native_ris_unix.rs` reads until `PtyError::Closed` (2 s cap). All three real-PTY tests also assert that `BEFORE` / `RED` arrived before the last `ESC c`.
- `e931176e`, `ac577798`: the final `VT-027` title and test list (19 tests) and the invariants wording (the notification / OSC 133 streams in progress are kept) are the ones in the files, not the blocks in Task 5.
- Security audit criterion 3: a reset costs both screens (2 x rows x cols), not one.
