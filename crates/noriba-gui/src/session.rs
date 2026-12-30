//! One live shell session: a PTY plus the terminal buffer it drives.
//!
//! `Session` is the seam between the OS-facing PTY (which may be a real
//! `NativePty` in production or a `FakePty` in tests) and the pure-Rust
//! terminal state. Keeping it Win32-free is what let `App` grow from a
//! single startup session into a `HashMap<TerminalId, Session>` — one
//! entry per terminal, spread across as many projects as the user has
//! open — without this module itself changing at all, and lets us
//! unit-test the read/write/resize plumbing without spawning a real shell.
//!
//! ## Viewport
//!
//! Viewport bookkeeping moved into `Terminal` when the buffer + viewport
//! model landed for Feature 5: what used to be a `viewport_offset` on
//! `Session` is now the offset between the user's `viewport_top` and the
//! shell's live top inside `Terminal`. This module just forwards the
//! scroll / resize / visibility API to the terminal.
//!
//! The renderer intentionally lives outside `Session` (one window = one
//! renderer, shared across future tabs), and the `WakeFn` that nudges the
//! Win32 message loop is constructed by `App` and injected into the PTY
//! before it is handed here — `Session` itself never touches Win32.

use crate::attention::{Attention, AttentionChange, AttentionTracker, Observation};
use crate::state::session_status::{CommandRecord, RunBy, SessionStatus};
use generation::ContentGeneration;
pub(crate) use input_ledger::HOLD_TIMEOUT;
use input_ledger::InputLedger;
use noriba_pty::{ProcessExitStatus, Pty, PtyError};
use noriba_terminal::{
    CursorStyle, FedChange, ProgramState, ProgramStatusEvent, Row, SelectionMode, Terminal,
    TerminalDefaults,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Cap on `Session::command_history` (spec: ring buffer of the most
/// recent completed commands).
const COMMAND_HISTORY_CAPACITY: usize = 100;

// A child module (not a sibling) so its `impl Session` reaches the private
// `terminal` / `generation` fields.
#[path = "session_generation.rs"]
mod generation;

#[path = "session_input_ledger.rs"]
mod input_ledger;

/// Cap on `Session::output_tail` (v0.4.8: crash diagnostics opt-in raw
/// output tail, `settings.crash_diagnostics.include_pty_output`).
const OUTPUT_TAIL_CAPACITY: usize = 50;

/// Reads of up to 8 KiB each that one [`Session::pump`] call makes, so a
/// chatty shell cannot starve the event loop (64 KiB per frame).
const PUMP_READS_PER_CALL: usize = 8;

/// What one [`Session::pump`] drained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PumpOutcome {
    /// Bytes fed into the terminal.
    pub bytes_fed: usize,
    /// Every read of the budget returned data, so more may be queued.
    pub hit_budget: bool,
    /// v0.5.10: what the fed bytes changed (`Terminal::take_fed_change`).
    pub change: FedChange,
}

pub struct Session {
    pty: Box<dyn Pty>,
    terminal: Terminal,
    cols: u16,
    rows: u16,
    last_synced_title: Option<String>,
    /// Underlying shell integration state derived from OSC 133 events.
    shell_status: SessionStatus,
    /// Effective session state (v0.4.6 / OSC 7501 override).
    status: SessionStatus,
    /// Whether OSC 7501 program status is active.
    osc7501_active: bool,
    /// Current OSC 7501 program state.
    osc7501_state: Option<ProgramState>,
    /// Instant when current OSC 7501 Working state started.
    osc7501_working_start: Option<Instant>,
    /// Whether OSC 7501 was active at any point during this command.
    osc7501_seen_in_command: bool,
    /// Queued OSC 7501 events awaiting attention observation.
    pending_program_status_events: Vec<ProgramStatusEvent>,
    /// v0.4.6: per-session ring buffer of the most recent 100 completed
    /// commands. In-memory only; NOT persisted to workspace.toml.
    command_history: VecDeque<CommandRecord>,
    /// v0.4.23: whether this session waits for the user (spec §2.5).
    attention: AttentionTracker,
    /// v0.5.2: the last notification text `observe_attention` drained.
    notification_text: Option<crate::os_notify::NotificationText>,
    /// v0.4.23: the last focus report sent (`ESC[I` = true), `None` until
    /// one is sent or after the program stops asking (DECSET 1004).
    focus_sent: Option<bool>,
    /// v0.4.8: opt-in ring buffer of the most recent 50 lines of raw PTY
    /// output, kept only when `settings.crash_diagnostics.include_pty_output`
    /// was true at spawn time (`App::spawn_terminal`). `None` means the
    /// feature is off for this session — checked once at spawn, not
    /// retroactively enabled by a later settings change (spec limitation).
    /// `Arc<Mutex<..>>` so a future crash-report snapshot (Task 20) can read
    /// it without borrowing `Session` mutably.
    pub output_tail: Option<Arc<Mutex<VecDeque<String>>>>,
    /// v0.5.10: what a preview card shows may have changed.
    generation: ContentGeneration,
    /// #438: whether unfinished input may sit on the program's input line.
    ledger: InputLedger,
}

impl Session {
    /// Convenience constructor using `TerminalDefaults::default()`. Kept for
    /// tests and callers that don't have a config to hand.
    #[allow(dead_code)] // convenience constructor; production path uses with_defaults
    pub fn new(pty: Box<dyn Pty>, cols: u16, rows: u16) -> Self {
        Self::with_defaults(pty, cols, rows, TerminalDefaults::default())
    }

    /// Construct with an explicit set of terminal defaults so the GUI can
    /// steer cursor style / scrollback size from `config.toml`.
    pub fn with_defaults(
        pty: Box<dyn Pty>,
        cols: u16,
        rows: u16,
        defaults: TerminalDefaults,
    ) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            pty,
            terminal: Terminal::with_defaults(cols, rows, defaults),
            cols,
            rows,
            last_synced_title: None,
            shell_status: SessionStatus::Unknown,
            status: SessionStatus::Unknown,
            osc7501_active: false,
            osc7501_state: None,
            osc7501_working_start: None,
            osc7501_seen_in_command: false,
            pending_program_status_events: Vec::new(),
            command_history: VecDeque::with_capacity(COMMAND_HISTORY_CAPACITY),
            attention: AttentionTracker::new(),
            focus_sent: None,
            output_tail: None,
            notification_text: None,
            generation: ContentGeneration::default(),
            ledger: InputLedger::default(),
        }
    }

    /// Opt into the output tail buffer (v0.4.8) — called by `spawn_session`
    /// when `settings.crash_diagnostics.include_pty_output` was true at
    /// spawn time. A no-op call site leaves `output_tail` at `None`, so the
    /// feature stays zero-cost when disabled (the default).
    pub fn enable_output_tail(&mut self) {
        self.output_tail = Some(Arc::new(Mutex::new(VecDeque::with_capacity(
            OUTPUT_TAIL_CAPACITY,
        ))));
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// Whether the underlying PTY — and therefore the shell process — is
    /// still alive. `false` once the reader thread has observed EOF or a
    /// read error. `App::render`'s pump loop polls this every frame to
    /// reap exited terminals (spec §5.5): the same `WakeFn` that nudges a
    /// repaint on fresh output also fires once more on EOF (see
    /// `noriba_pty::NativePty::spawn_with_wake`), so the next `WM_PAINT`
    /// after a shell exits is guaranteed to observe this go `false`.
    pub fn is_alive(&self) -> bool {
        self.pty.is_alive()
    }

    /// Borrow the underlying terminal — used by `App::render` to snapshot
    /// visible rows and the cursor position for the renderer.
    pub fn terminal(&self) -> &Terminal {
        &self.terminal
    }

    /// Mutable borrow of the underlying terminal — used by
    /// `App::sync_shell_integration_events` to drain OSC 133 events.
    pub fn terminal_mut(&mut self) -> &mut Terminal {
        &mut self.terminal
    }

    /// Whether the shell has opted into xterm bracketed-paste mode. Callers
    /// pasting from the clipboard should wrap the payload with `ESC[200~` /
    /// `ESC[201~` iff this returns true.
    pub fn bracketed_paste_active(&self) -> bool {
        self.terminal.bracketed_paste_active()
    }

    /// Latest window title requested by the shell via OSC 0 / 2.
    pub fn title(&self) -> Option<&str> {
        self.terminal.title()
    }

    /// Same as `title`, named for the per-frame observation loop that
    /// copies it into the owning `TerminalSpec.name` (`App::sync_terminal_names`).
    pub fn observed_title(&self) -> Option<&str> {
        self.title()
    }

    /// Latest working directory requested by the shell via OSC 7.
    pub fn cwd(&self) -> Option<&str> {
        self.terminal.cwd()
    }

    /// Same as `cwd`, named for the per-frame observation loop that copies
    /// it into the owning `TerminalSpec.cwd` (`App::sync_terminal_cwds`).
    pub fn observed_cwd(&self) -> Option<&str> {
        self.cwd()
    }

    /// Home directory announced by the shell via OSC 133 P (issue #93).
    pub fn home(&self) -> Option<&str> {
        self.terminal.home()
    }

    /// Same as `home`, named for the per-frame observation loop that copies
    /// it into the owning `TerminalSpec.home` (`sync_terminal_cwds`).
    pub fn observed_home(&self) -> Option<&str> {
        self.home()
    }

    /// The last title value copied into the owning `TerminalSpec.name` by
    /// `App::sync_terminal_names`. Used to skip repeat emissions of the
    /// same fixed prompt title, so a cwd-derived name is not clobbered by
    /// the shell re-sending its unchanged `OSC 0` on every prompt redraw.
    pub fn last_synced_title(&self) -> Option<&str> {
        self.last_synced_title.as_deref()
    }

    pub fn set_last_synced_title(&mut self, title: Option<String>) {
        self.last_synced_title = title;
    }

    /// Consume and return any newly-received OSC 0 / 2 title since the last call.
    pub fn take_title_update(&mut self) -> Option<String> {
        self.terminal.take_title_update()
    }

    /// Number of BEL bytes received since the last call; consuming.
    pub fn take_bell_events(&mut self) -> u64 {
        self.terminal.take_bell_events()
    }

    /// Cursor shape the terminal is currently requesting.
    pub fn cursor_style(&self) -> CursorStyle {
        self.terminal.cursor_style()
    }

    /// Whether the current cursor style is blinking.
    pub fn cursor_blinking(&self) -> bool {
        self.terminal.cursor_blinking()
    }

    /// Push a new cursor shape into the underlying terminal — used when
    /// the user changes Terminal Settings and expects live application.
    /// A shell-issued DECSCUSR still overrides afterwards, same as
    /// before.
    pub fn set_cursor_style(&mut self, style: CursorStyle) {
        self.terminal.set_cursor_style(style);
    }

    /// Push a new cursor blink flag into the underlying terminal; see
    /// `set_cursor_style`.
    pub fn set_cursor_blinking(&mut self, blinking: bool) {
        self.terminal.set_cursor_blinking(blinking);
    }

    /// Whether the cursor should be drawn (DECTCEM `?25`). Apps hide the
    /// cursor with `\x1b[?25l` (e.g. progress spinners, pagers) and
    /// restore it with `\x1b[?25h`.
    pub fn cursor_visible(&self) -> bool {
        self.terminal.cursor_visible()
    }

    /// Encode-ready bytes → PTY.
    pub fn send(&mut self, bytes: &[u8]) -> Result<(), PtyError> {
        self.pty.write(bytes)
    }

    /// `send`, and the bytes are recorded as input of a person (or of a
    /// delivery) at `now`.
    pub fn send_input(&mut self, bytes: &[u8], now: Instant) -> Result<(), PtyError> {
        let working = self.is_program_working();
        self.send(bytes)?;
        self.ledger.note_written(bytes, now, working);
        Ok(())
    }

    /// `send_input` for a key of the remote viewer `viewer`.
    pub fn send_viewer_input(
        &mut self,
        bytes: &[u8],
        now: Instant,
        viewer: u64,
    ) -> Result<(), PtyError> {
        let working = self.is_program_working();
        self.send(bytes)?;
        self.ledger.note_viewer_written(bytes, now, working, viewer);
        Ok(())
    }

    /// Stop holding for input that is nothing but `viewer`'s own keys: a text
    /// reply of that viewer is about to be delivered (#438).
    pub fn forget_viewer_input(&mut self, viewer: u64) {
        if self.ledger.is_only_from(viewer) {
            self.ledger.reset();
        }
    }

    fn is_program_working(&self) -> bool {
        matches!(self.osc7501_state, Some(ProgramState::Working))
    }

    /// Until when deliveries wait for unfinished input: `None` unless
    /// OSC 7501 is active.
    pub fn input_hold_until(&self) -> Option<Instant> {
        if !self.osc7501_active {
            return None;
        }
        self.ledger.hold_until()
    }

    /// Drain any response bytes the terminal has queued for the host
    /// (DSR/CPR replies, later DA/DECRQM). Delegates to
    /// `Terminal::drain_out`; the caller writes the result back into the
    /// PTY on the very next event-loop tick so shell readline sees replies
    /// with near-zero latency.
    pub fn drain_terminal_out(&mut self) -> Vec<u8> {
        self.terminal.drain_out()
    }

    /// Drain whatever the PTY reader thread has queued into the terminal
    /// buffer. Cap the number of read iterations so a chatty shell can't
    /// starve the message loop.
    ///
    /// In the buffer + viewport model the terminal itself keeps
    /// `viewport_top` pinned when the user is scrolled back — new output
    /// simply extends the buffer without dragging the viewport forward —
    /// so this loop is just about draining bytes into the parser.
    ///
    /// Returns what was drained: `App::render` forces a full frame when
    /// bytes were fed, and re-requests a frame when the budget ran out
    /// with more possibly queued (v0.5.0-mac.5b final review C1).
    pub fn pump(&mut self) -> PumpOutcome {
        let mut buf = [0u8; 8192];
        let mut outcome = PumpOutcome {
            bytes_fed: 0,
            hit_budget: true,
            change: FedChange::Nothing,
        };
        for _ in 0..PUMP_READS_PER_CALL {
            match self.pty.read(&mut buf) {
                Ok(n) if n > 0 => {
                    self.terminal.feed(&buf[..n]);
                    self.push_output_tail(&buf[..n]);
                    outcome.bytes_fed += n;
                }
                _ => {
                    outcome.hit_budget = false;
                    break;
                }
            }
        }
        if outcome.bytes_fed > 0 {
            self.generation.bump();
        }
        outcome.change = self.terminal.take_fed_change();
        outcome
    }

    /// Append `chunk` to `output_tail` split on newlines, capping at
    /// `OUTPUT_TAIL_CAPACITY` lines. No-op when the tail isn't enabled
    /// (v0.4.8 opt-in). Lossy UTF-8 decode; ANSI escapes and `\r` are kept
    /// verbatim since this is a raw diagnostic dump, not a display buffer.
    fn push_output_tail(&mut self, chunk: &[u8]) {
        let Some(tail) = &self.output_tail else {
            return;
        };
        let text = String::from_utf8_lossy(chunk);
        let mut lines: Vec<&str> = text.split('\n').collect();
        // `split('\n')` on a "...\n"-terminated chunk always yields a
        // trailing "" structural artifact (real PTY output is almost
        // always newline-terminated) — drop only that one, not real
        // interior blank lines (e.g. "\n\n" is `["", "", ""]`, where the
        // first two are legitimate blank lines).
        if text.ends_with('\n') {
            lines.pop();
        }
        let mut tail = tail.lock().unwrap();
        for line in lines {
            tail.push_back(line.to_string());
            while tail.len() > OUTPUT_TAIL_CAPACITY {
                tail.pop_front();
            }
        }
    }

    /// Resize both the PTY and the terminal. In the buffer + viewport
    /// model, only a *cols* change reflows the buffer; changing rows
    /// slides the viewport over the (unchanged) buffer. Either way, we
    /// snap the user's viewport back to live because they'll want to see
    /// whatever the shell redraws in response. Called every frame from
    /// `App::resize_all_project_sessions_to_layout`; the early return
    /// above when dimensions are unchanged is what keeps that per-frame
    /// call cheap.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if (cols, rows) == (self.cols, self.rows) {
            return Ok(());
        }
        self.pty.resize(cols, rows)?;
        self.terminal.resize(cols, rows);
        self.cols = cols;
        self.rows = rows;
        self.terminal.scroll_to_live();
        self.generation.bump();
        Ok(())
    }

    // ---------- viewport / scrollback UI ----------
    // (scroll_by / scroll_to_live / prepare_for_typing live in
    // `session_generation.rs` next to the generation they bump.)

    /// Whether the viewport is showing history (not the live tail).
    /// Callers use this to hide the cursor and skip a few live-only
    /// affordances while the user is browsing back.
    pub fn is_scrolled(&self) -> bool {
        !self.terminal.is_live()
    }

    /// The `self.rows` rows the renderer should draw this frame,
    /// top-to-bottom. When the terminal is in a healthy state this is
    /// exactly `self.rows` entries; degenerate transitions may briefly
    /// yield fewer, in which case the renderer just draws a shorter
    /// stripe.
    pub fn visible_rows(&self) -> Vec<&Row> {
        (0..self.rows)
            .filter_map(|r| self.terminal.visible_row(r))
            .collect()
    }

    // ---------- selection (delegated to Terminal) ----------

    /// Begin a mouse selection at `(screen_row, col)` — coordinates are
    /// the *user's viewport* (top row = 0), so what the user sees on
    /// screen maps directly.
    pub fn begin_selection(&mut self, screen_row: u16, col: u16, mode: SelectionMode) {
        self.terminal.begin_selection(screen_row, col, mode);
    }

    /// Advance the selection's active endpoint as the drag proceeds.
    pub fn update_selection(&mut self, screen_row: u16, col: u16) {
        self.terminal.update_selection(screen_row, col);
    }

    /// Drop the current selection.
    pub fn clear_selection(&mut self) {
        self.terminal.clear_selection();
    }

    /// Materialise the selection as clipboard-ready text, if any.
    pub fn selected_text(&self) -> Option<String> {
        self.terminal.selected_text()
    }

    /// Process exit status captured when the shell process terminated, if observed.
    pub fn exit_status(&self) -> Option<ProcessExitStatus> {
        self.pty.exit_status()
    }

    /// v0.4.23: the focus report to send now, if the program asked for
    /// them (DECSET 1004) and `focused` differs from the last one sent.
    /// The first report after the request is always sent.
    pub fn focus_report_if_changed(&mut self, focused: bool) -> Option<&'static [u8]> {
        if !self.terminal.focus_reporting() {
            self.focus_sent = None;
            return None;
        }
        if self.focus_sent == Some(focused) {
            return None;
        }
        self.focus_sent = Some(focused);
        Some(Terminal::focus_report_bytes(focused))
    }

    /// Replace the underlying PTY with a newly spawned one and write the
    /// reconnection banner to the terminal buffer.
    pub fn reconnect(&mut self, new_pty: Box<dyn Pty>) {
        self.pty = new_pty;
        let banner = b"\r\n\x1b[90m--- [Session Reconnected] ---\x1b[0m\r\n";
        self.terminal.feed(banner);
        self.generation.bump();
        // v0.4.23: the old program's title, notifications and focus
        // request survive in `terminal`; do not let them act on the new one.
        self.attention = AttentionTracker::with_seen_title(self.terminal.title());
        let _ = self.terminal.take_notifications();
        self.notification_text = None;
        self.terminal.reset_focus_reporting();
        self.focus_sent = None;
        self.clear_osc7501();
        let _ = self.terminal.take_program_status_events();
        self.pending_program_status_events.clear();
    }

    /// Replace the underlying PTY with a new one without writing the reconnection banner.
    #[doc(hidden)]
    pub fn replace_pty(&mut self, new_pty: Box<dyn Pty>) {
        self.pty = new_pty;
    }

    /// Recompute effective `self.status` based on `shell_status`, `osc7501_active`, and `osc7501_state`.
    fn recompute_status(&mut self) {
        if self.osc7501_active {
            if matches!(self.osc7501_state, Some(ProgramState::Working)) {
                if let SessionStatus::Running { command, start, .. } = &self.shell_status {
                    self.status = SessionStatus::Running {
                        command: command.clone(),
                        start: *start,
                        by: RunBy::Agent,
                    };
                } else {
                    self.status = SessionStatus::Running {
                        command: None,
                        start: self.osc7501_working_start.unwrap_or_else(Instant::now),
                        by: RunBy::Agent,
                    };
                }
            } else {
                self.status = SessionStatus::Idle;
            }
        } else {
            self.status = self.shell_status.clone();
        }
    }

    /// Current shell integration state (v0.4.6), derived from the OSC 133
    /// event stream by `App::sync_shell_integration_events`, overridden
    /// by OSC 7501 when active (D1).
    pub fn status(&self) -> &SessionStatus {
        &self.status
    }

    /// Underlying shell integration state before OSC 7501 override.
    pub fn shell_status(&self) -> &SessionStatus {
        &self.shell_status
    }

    /// Overwrite the shell integration state.
    pub fn set_status(&mut self, s: SessionStatus) {
        self.shell_status = s;
        self.recompute_status();
    }

    /// Whether OSC 7501 is currently active for this session.
    pub fn is_osc7501_active(&self) -> bool {
        self.osc7501_active
    }

    /// Whether an agent reporting via OSC 7501 is currently connected and in standby (#177).
    ///
    /// An agent is in standby when OSC 7501 is active, it is not actively working,
    /// and it has no unread attention/waiting state.
    pub fn is_osc7501_idle(&self) -> bool {
        self.osc7501_active
            && !matches!(self.osc7501_state, Some(ProgramState::Working))
            && !self.attention.state().is_waiting()
    }

    /// Current OSC 7501 program state, if active.
    pub fn osc7501_state(&self) -> Option<&ProgramState> {
        self.osc7501_state.as_ref()
    }

    /// Whether OSC 7501 was observed during the current command.
    pub fn osc7501_seen_in_command(&self) -> bool {
        self.osc7501_seen_in_command
    }

    /// Apply a ProgramStatusEvent to update OSC 7501 tracking and effective status.
    pub fn apply_program_status_event(&mut self, event: &ProgramStatusEvent) {
        // What was typed before the program announced itself usually went to another
        // one (the shell line that started it). Before the match, so that a first
        // `working` finds nothing to clear (#438).
        if !self.osc7501_active && !matches!(event.state, ProgramState::Clear) {
            self.ledger.reset();
        }
        match event.state {
            ProgramState::Clear => {
                self.osc7501_active = false;
                self.osc7501_state = None;
                self.osc7501_working_start = None;
                self.ledger.reset();
            }
            ProgramState::Working => {
                self.ledger.note_working(Instant::now());
                self.osc7501_active = true;
                self.osc7501_seen_in_command = true;
                self.osc7501_state = Some(ProgramState::Working);
                if self.osc7501_working_start.is_none() {
                    self.osc7501_working_start = Some(Instant::now());
                }
            }
            ref other => {
                self.osc7501_active = true;
                self.osc7501_seen_in_command = true;
                self.osc7501_state = Some(other.clone());
                self.osc7501_working_start = None;
            }
        }
        self.recompute_status();
    }

    /// Reset OSC 7501 state (e.g. on shell prompt return or state=clear).
    pub fn clear_osc7501(&mut self) {
        self.osc7501_active = false;
        self.osc7501_state = None;
        self.osc7501_working_start = None;
        self.osc7501_seen_in_command = false;
        self.ledger.reset();
        self.recompute_status();
    }

    /// #213: the shell died, so nothing runs or stands by any more. A shell
    /// that dies mid-command never sends its OSC 133 D, and a dead terminal
    /// keeps its session, so without this its last `Running` would linger.
    pub fn settle_dead(&mut self) {
        self.shell_status = SessionStatus::Idle;
        self.clear_osc7501();
    }

    /// Sync and drain pending OSC 7501 events from the terminal buffer into Session state.
    pub fn sync_program_status(&mut self) {
        let events = self.terminal.take_program_status_events();
        for ev in &events {
            self.apply_program_status_event(ev);
        }
        self.pending_program_status_events.extend(events);
    }

    /// Ring buffer of the most recent completed commands (v0.4.6), newest last.
    pub fn command_history(&self) -> &VecDeque<CommandRecord> {
        &self.command_history
    }

    /// Push a completed command; drops the oldest entry when the buffer
    /// is already at `COMMAND_HISTORY_CAPACITY` entries. Pops before
    /// pushing so `len` never exceeds the initial capacity, avoiding a
    /// `VecDeque` reallocation (which would otherwise double capacity
    /// permanently on the first overflow).
    pub fn push_command_record(&mut self, record: CommandRecord) {
        if self.command_history.len() >= COMMAND_HISTORY_CAPACITY {
            self.command_history.pop_front();
        }
        self.command_history.push_back(record);
    }

    /// v0.4.23: feed this frame's cues to the attention tracker. Drains
    /// the terminal's desktop notifications.
    pub fn observe_attention(
        &mut self,
        bells: u64,
        shell_command_finished: bool,
        now: Instant,
    ) -> Option<AttentionChange> {
        let notes = self.terminal.take_notifications();
        let notifications = notes.len();
        if let Some(last) = notes.into_iter().next_back() {
            self.notification_text = Some(crate::os_notify::NotificationText {
                title: last.title,
                body: last.body,
            });
        }
        self.sync_program_status();
        let events = std::mem::take(&mut self.pending_program_status_events);
        // #129: only the frame's last OSC 7501 event names the text (never an earlier msg=), after OSC 9 / 777 / 99 so it wins.
        if let Some(ev) = events.last().filter(|ev| {
            matches!(
                ev.state,
                ProgramState::Blocked | ProgramState::Done | ProgramState::Error
            ) && ev.message.is_some()
        }) {
            self.notification_text = Some(crate::os_notify::NotificationText {
                title: ev.title.clone(),
                body: ev.message.clone(),
            });
        }
        let obs = Observation {
            title: self.terminal.title(),
            notifications,
            bells,
            shell_command_finished,
            now,
            program_status_events: &events,
        };
        let change = self.attention.observe(&obs);
        if shell_command_finished {
            self.clear_osc7501();
        }
        change
    }

    /// v0.4.23: drop queued desktop notifications without using them
    /// (a Dead session).
    pub fn discard_notifications(&mut self) {
        let _ = self.terminal.take_notifications();
        self.notification_text = None;
    }

    /// v0.5.2: the last notification text `observe_attention` drained since
    /// the previous call (for OS notifications).
    pub fn take_notification_text(&mut self) -> Option<crate::os_notify::NotificationText> {
        self.notification_text.take()
    }

    /// v0.4.23: the user sent input to this session.
    pub fn note_user_input(&mut self) -> Option<AttentionChange> {
        let change = self.attention.user_input();
        if self.osc7501_active
            && matches!(
                self.osc7501_state,
                Some(ProgramState::Done | ProgramState::Error | ProgramState::Blocked)
            )
        {
            self.osc7501_state = Some(ProgramState::Idle);
        }
        change
    }

    /// The user looked at this session (see `AttentionTracker::acknowledge`).
    pub fn acknowledge_attention(&mut self) -> Option<AttentionChange> {
        let change = self.attention.acknowledge();
        if self.osc7501_active
            && matches!(
                self.osc7501_state,
                Some(ProgramState::Done | ProgramState::Error | ProgramState::Blocked)
            )
        {
            self.osc7501_state = Some(ProgramState::Idle);
        }
        change
    }

    pub fn attention_state(&self) -> Attention {
        self.attention.state()
    }
}

#[cfg(test)]
impl Session {
    pub fn new_for_test() -> Self {
        Self::new(Box::new(noriba_pty::FakePty::new()), 80, 24)
    }

    pub fn push_command_record_for_test(&mut self, r: CommandRecord) {
        self.push_command_record(r);
    }
}

/// Adapter that lets a caller keep a handle on a `FakePty` after the
/// `Session` takes ownership of it as a boxed `dyn Pty`.
struct SharedFake(std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>);

impl Pty for SharedFake {
    fn write(&mut self, data: &[u8]) -> Result<(), PtyError> {
        self.0.lock().unwrap().write(data)
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, PtyError> {
        self.0.lock().unwrap().read(buf)
    }
    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
        self.0.lock().unwrap().resize(cols, rows)
    }
    fn is_alive(&self) -> bool {
        self.0.lock().unwrap().is_alive()
    }
    fn exit_status(&self) -> Option<ProcessExitStatus> {
        self.0.lock().unwrap().exit_status()
    }
}

/// Test-only (v0.4.18): a `Box<dyn Pty>` over a shared `FakePty`.
#[doc(hidden)]
pub fn fake_pty_box(fake: std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>) -> Box<dyn Pty> {
    Box::new(SharedFake(fake))
}

/// Build a `Session` backed by a `FakePty`, returning a shared handle the
/// caller can use to push bytes as if a shell had written them.
///
/// This is unconditionally `pub` (not `#[cfg(test)]`-gated) because `App`
/// (in the `noriba` bin crate) cannot be constructed inside an integration
/// test — it needs a live HWND and Direct2D device — so the only way to
/// exercise the `Session`-facing half of the OSC 7 cwd pipeline from
/// `crates/noriba-gui/tests/*.rs` is through this crate's public surface.
pub fn session_with_fake(
    cols: u16,
    rows: u16,
) -> (
    Session,
    std::sync::Arc<std::sync::Mutex<noriba_pty::FakePty>>,
) {
    let fake = std::sync::Arc::new(std::sync::Mutex::new(noriba_pty::FakePty::new()));
    let session = Session::new(Box::new(SharedFake(fake.clone())), cols, rows);
    (session, fake)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
