//! v0.4.23: desktop-notification OSCs (iTerm2 `OSC 9`, rxvt / Ghostty
//! `OSC 777;notify`, kitty `OSC 99`). Only the fact that a notification
//! arrived is kept; the message text is not used by noriba.

/// Which OSC carried a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Osc9,
    Osc777,
    Osc99,
}

/// One desktop notification requested by the program in the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalNotification {
    pub kind: NotificationKind,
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
}

pub(crate) fn parse_osc99_meta(meta: &[u8]) -> Osc99Meta {
    let mut out = Osc99Meta {
        id: None,
        done: true,
        query: false,
    };
    for pair in meta.split(|&b| b == b':') {
        let Some(eq) = pair.iter().position(|&b| b == b'=') else {
            continue;
        };
        let (key, value) = (&pair[..eq], &pair[eq + 1..]);
        match key {
            b"i" => out.id = Some(value.to_vec()),
            b"d" => out.done = value != b"0",
            b"p" => out.query = value == b"?",
            _ => {}
        }
    }
    out
}
