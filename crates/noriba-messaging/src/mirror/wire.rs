//! Mirror wire types, serialised with postcard. All serde derives live here so that
//! `noriba-terminal` stays free of serde.

use serde::{Deserialize, Serialize};

pub const MIRROR_VERSION: u16 = 1;

pub type TerminalUuid = [u8; 16];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostOs {
    Windows,
    MacOs,
    Linux,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireStatus {
    Unknown,
    Idle,
    Running,
    Finished,
    Dead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wait {
    pub epoch: u64,
    pub age_ms: u64,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalState {
    pub id: TerminalUuid,
    pub name: String,
    pub role: String,
    pub cols: u16,
    pub lines: u16,
    pub status: WireStatus,
    pub waiting: Option<Wait>,
    pub shares_screen: bool,
}

impl TerminalState {
    /// Equality that ignores `waiting.age_ms`, which grows on its own.
    pub fn same_except_age(&self, other: &Self) -> bool {
        let wait_same = match (&self.waiting, &other.waiting) {
            (None, None) => true,
            (Some(a), Some(b)) => a.epoch == b.epoch && a.text == b.text,
            _ => false,
        };
        wait_same
            && self.id == other.id
            && self.name == other.name
            && self.role == other.role
            && self.cols == other.cols
            && self.lines == other.lines
            && self.status == other.status
            && self.shares_screen == other.shares_screen
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireColor {
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// `attrs` bits: 0 bold, 1 italic, 2 underline, 3 reverse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireCell {
    pub text: String,
    pub fg: WireColor,
    pub bg: WireColor,
    pub attrs: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRow {
    pub cells: Vec<WireCell>,
    pub wrapped: bool,
}

/// `style`: 0 Block, 1 Underscore, 2 Bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireCursor {
    pub col: u16,
    pub row: u16,
    pub visible: bool,
    pub style: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MirrorFrame {
    Hello {
        v: u16,
        instance: [u8; 16],
        host: String,
        os: HostOs,
        app_version: String,
    },
    Wants {
        terminals: Vec<TerminalUuid>,
    },
    Terminals {
        all: Vec<TerminalState>,
    },
    Gone {
        terminal: TerminalUuid,
    },
    Screen {
        terminal: TerminalUuid,
        generation: u64,
        cols: u16,
        lines: u16,
        full: bool,
        rows: Vec<(u16, WireRow)>,
        cursor: WireCursor,
    },
    Heartbeat,
}

impl MirrorFrame {
    pub fn encode(&self) -> Vec<u8> {
        postcard::to_allocvec(self).expect("serialising a MirrorFrame into a Vec cannot fail")
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::rows::wire_row;
    use noriba_terminal::Row;

    fn state(age: u64) -> TerminalState {
        TerminalState {
            id: [7; 16],
            name: "build".into(),
            role: "builder".into(),
            cols: 80,
            lines: 24,
            status: WireStatus::Running,
            waiting: Some(Wait {
                epoch: 3,
                age_ms: age,
                text: Some("Proceed? [y/n]".into()),
            }),
            shares_screen: true,
        }
    }

    #[test]
    fn every_frame_variant_round_trips_through_postcard() {
        let frames = vec![
            MirrorFrame::Hello {
                v: MIRROR_VERSION,
                instance: [1; 16],
                host: "akichi".into(),
                os: HostOs::MacOs,
                app_version: "0.5.14".into(),
            },
            MirrorFrame::Wants {
                terminals: vec![[1; 16], [2; 16]],
            },
            MirrorFrame::Terminals {
                all: vec![state(10), state(20)],
            },
            MirrorFrame::Gone { terminal: [9; 16] },
            MirrorFrame::Screen {
                terminal: [4; 16],
                generation: 42,
                cols: 3,
                lines: 2,
                full: true,
                rows: vec![(1, wire_row(&Row::blank(3)))],
                cursor: WireCursor {
                    col: 1,
                    row: 0,
                    visible: true,
                    style: 2,
                },
            },
            MirrorFrame::Heartbeat,
        ];
        for f in frames {
            assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
        }
    }

    #[test]
    fn a_frame_from_a_newer_version_with_an_unknown_variant_is_an_error_not_a_panic() {
        let mut bytes = MirrorFrame::Heartbeat.encode();
        bytes[0] = 99;
        assert!(MirrorFrame::decode(&bytes).is_err());
        assert!(MirrorFrame::decode(&[]).is_err());
    }

    #[test]
    fn same_except_age_ignores_only_the_wait_age() {
        assert!(state(1).same_except_age(&state(999)));
        let mut other = state(1);
        other.waiting.as_mut().unwrap().epoch = 4;
        assert!(!state(1).same_except_age(&other));
        other = state(1);
        other.waiting = None;
        assert!(!state(1).same_except_age(&other));
        other = state(1);
        other.name = "x".into();
        assert!(!state(1).same_except_age(&other));
    }
}
