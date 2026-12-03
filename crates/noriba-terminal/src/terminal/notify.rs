//! v0.4.23: desktop-notification OSCs (iTerm2 `OSC 9`, rxvt / Ghostty
//! `OSC 777;notify`, kitty `OSC 99`). The kind plus the title and body
//! (v0.5.2, for OS notifications) are kept.

/// Which OSC carried a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Osc9,
    Osc777,
    Osc99,
}

/// One desktop notification requested by the program in the terminal.
/// v0.5.2: the title and body are kept for OS notifications (empty -> `None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalNotification {
    pub kind: NotificationKind,
    pub title: Option<String>,
    pub body: Option<String>,
}

/// Longest title or body kept, in bytes (the GUI shortens further).
pub(crate) const MAX_TEXT_BYTES: usize = 4096;

/// `params` joined back with `;` (the OSC parser splits on every `;`, but
/// a message may contain one).
pub(crate) fn join_payload(params: &[Vec<u8>]) -> Vec<u8> {
    params.join(&b';')
}

/// Lossy UTF-8, capped at `MAX_TEXT_BYTES` on a char boundary; empty -> `None`.
pub(crate) fn osc_text(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    if text.is_empty() {
        return None;
    }
    let mut end = text.len().min(MAX_TEXT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Some(text[..end].to_string())
}

/// v0.12.0 (#38): appends an OSC 99 chunk to the text collected so far
/// for its id, keeping the result within `MAX_TEXT_BYTES` on a char
/// boundary (a chunk crossing the limit is cut at a char boundary;
/// later chunks add nothing).
pub(crate) fn append_text(slot: &mut Option<String>, chunk: String) {
    let Some(text) = slot else {
        *slot = Some(chunk);
        return;
    };
    let mut end = chunk.len().min(MAX_TEXT_BYTES.saturating_sub(text.len()));
    while !chunk.is_char_boundary(end) {
        end -= 1;
    }
    text.push_str(&chunk[..end]);
}

/// `OSC 9 ; <msg>` is a notification unless `<msg>` is empty or all
/// digits: ConEmu / Windows Terminal use `9;4;…` (progress) and `9;9;…`
/// (cwd) as numeric subcommands.
pub(crate) fn osc9_is_notification(params: &[Vec<u8>]) -> bool {
    match params.get(1) {
        Some(first) if !first.is_empty() => !first.iter().all(u8::is_ascii_digit),
        _ => false,
    }
}

/// `OSC 777 ; notify ; <title> ; <body>`.
pub(crate) fn osc777_is_notification(params: &[Vec<u8>]) -> bool {
    params.get(1).is_some_and(|cmd| cmd.as_slice() == b"notify")
}

/// The parts of kitty's `OSC 99` metadata (`key=value` pairs joined by
/// `:`) that decide whether a chunk completes a notification.
pub(crate) struct Osc99Meta {
    /// `i=<id>`, if present.
    pub id: Option<Vec<u8>>,
    /// `d` is absent or not `0` (kitty: an omitted `d` means done).
    pub done: bool,
    /// `p=?`: a capability query, not a notification.
    pub query: bool,
    /// `p=`: which text the chunk's payload carries (no `p` means body).
    pub payload_kind: Osc99Payload,
    /// `e=1`: the payload is base64 (not decoded; dropped).
    pub base64: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Osc99Payload {
    Title,
    Body,
    Other,
}

pub(crate) fn parse_osc99_meta(meta: &[u8]) -> Osc99Meta {
    let mut out = Osc99Meta {
        id: None,
        done: true,
        query: false,
        payload_kind: Osc99Payload::Body,
        base64: false,
    };
    for pair in meta.split(|&b| b == b':') {
        let Some(eq) = pair.iter().position(|&b| b == b'=') else {
            continue;
        };
        let (key, value) = (&pair[..eq], &pair[eq + 1..]);
        match key {
            b"i" => out.id = Some(value.to_vec()),
            b"d" => out.done = value != b"0",
            b"p" => {
                out.query = value == b"?";
                out.payload_kind = match value {
                    b"title" => Osc99Payload::Title,
                    b"body" => Osc99Payload::Body,
                    _ => Osc99Payload::Other,
                };
            }
            b"e" => out.base64 = value == b"1",
            _ => {}
        }
    }
    out
}
