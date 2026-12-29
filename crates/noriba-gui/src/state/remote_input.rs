//! v0.5.17: the viewing side's reply panel (spec 2.5). Opened by the header's
//! reply button on a shared remote terminal, it holds the text field and the
//! sends still waiting for an `InputResult`. Driven only from `App`
//! (`app/remote_input_panel.rs`); nothing here is persisted.

use std::time::{Duration, Instant};

use noriba_gallery::primitives::{Rect, TextField};
use noriba_messaging::mirror::InputOutcome;

use crate::state::ids::TerminalId;
use crate::state::remote::{LinkState, RemoteHub};

/// How long a sent reply may stay unanswered before it shows as unknown. Applies
/// to every pending seq: the inbox may drop an `InputResult` on overflow.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

/// How the last settled reply ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyStatus {
    Delivered,
    Failed(ReplyFailure),
    /// No answer within `REPLY_TIMEOUT`: it may or may not have arrived.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyFailure {
    NotJoined,
    NotRunning,
    Refused,
    /// The text is over `MAX_INPUT_TEXT` bytes: the panel kept it unsent.
    TooLong,
    /// The connection dropped the input before it was answered (`InputDropped`).
    Disconnected,
    /// The connection would not take it (none, old peer or full queue).
    NoConnection,
}

impl From<InputOutcome> for ReplyStatus {
    fn from(outcome: InputOutcome) -> Self {
        match outcome {
            InputOutcome::Delivered => ReplyStatus::Delivered,
            InputOutcome::NotJoined => ReplyStatus::Failed(ReplyFailure::NotJoined),
            InputOutcome::NotRunning => ReplyStatus::Failed(ReplyFailure::NotRunning),
            InputOutcome::Refused => ReplyStatus::Failed(ReplyFailure::Refused),
        }
    }
}

/// Why sending is not possible right now (the panel says so instead).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyBlocked {
    /// The peer runs a noriba older than 0.5.17.
    OldPeer,
    /// The link is stale: nothing would be heard back.
    Stale,
}

/// Why `panel` cannot send right now, if it cannot: the peer's noriba is too
/// old, or its link is stale (the answer could never arrive).
pub fn reply_blocked(remote: &RemoteHub, panel: &RemoteInputPanel) -> Option<ReplyBlocked> {
    let terminal = remote.get(panel.tid)?;
    let peer = remote.peer(&terminal.peer)?;
    if !peer.accepts_input() {
        Some(ReplyBlocked::OldPeer)
    } else if peer.link == LinkState::Stale {
        Some(ReplyBlocked::Stale)
    } else {
        None
    }
}

/// Whether the panel's peer takes Backspace, Delete, Home and End (v1.1.0+).
pub fn edit_keys_supported(remote: &RemoteHub, panel: &RemoteInputPanel) -> bool {
    remote
        .get(panel.tid)
        .and_then(|t| remote.peer(&t.peer))
        .is_some_and(|p| noriba_messaging::mirror::supports_edit_keys(&p.app_version))
}

#[derive(Clone, Debug)]
pub struct RemoteInputPanel {
    pub tid: TerminalId,
    pub field: TextField,
    /// Sends handed to the connection and not answered yet: `(seq, sent at,
    /// the sent text)`. The text (`None` for a key) comes back into an empty
    /// field when the send fails, so a reply that never arrived is not lost.
    pub in_flight: Vec<(u64, Instant, Option<String>)>,
    /// The last reply that settled (answered, dropped, refused or timed out).
    pub last_result: Option<ReplyStatus>,
}

impl RemoteInputPanel {
    /// A closed-over-`tid` panel. The field's rect is a placeholder: the
    /// widget tree's layout overwrites it every frame.
    pub fn new(tid: TerminalId) -> Self {
        let mut field = TextField::new(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            "",
        );
        // The wire limit is in bytes, which the field's char limit cannot say:
        // `App::send_remote_input_text` enforces it.
        field.max_len = None;
        field.focused = true;
        Self {
            tid,
            field,
            in_flight: Vec::new(),
            last_result: None,
        }
    }

    /// Put `text` back into the field after a failed send, but only when the
    /// field is still empty: whatever the user typed since is never replaced.
    pub fn restore_text(&mut self, text: String) {
        if self.field.text.is_empty() {
            self.field.cursor_pos = text.len();
            self.field.text = text;
            self.field.selection = None;
            self.field.scroll_offset_dip = 0.0;
        }
    }
}
