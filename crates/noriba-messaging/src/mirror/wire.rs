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
    /// An AI agent reports work (OSC 7501); appended last to keep postcard indices.
    AgentWorking,
    /// An AI agent is in standby / awaiting user input (#177).
    AgentIdle,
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

/// Longest reply text, in bytes.
pub const MAX_INPUT_TEXT: usize = 4096;

/// First app version whose host accepts `Input` frames.
pub const INPUT_MIN_VERSION: (u64, u64, u64) = (0, 5, 17);

/// First app version that understands `TerminalsV2` (the wait kinds frame).
pub const WAIT_KIND_MIN_VERSION: (u64, u64, u64) = (0, 5, 25);

/// First app version whose host accepts `Seen` frames (#155).
pub const SEEN_MIN_VERSION: (u64, u64, u64) = (0, 5, 31);

/// First app version whose host accepts scroll input keys (#174).
pub const SCROLL_INPUT_MIN_VERSION: (u64, u64, u64) = (0, 5, 35);

/// First app version whose host accepts the edit keys (Backspace, Delete, Home, End; #452).
pub const EDIT_KEYS_MIN_VERSION: (u64, u64, u64) = (1, 1, 0);

/// First app version that understands `List` (#474).
pub const LIST_MIN_VERSION: (u64, u64, u64) = (1, 2, 0);

/// First app version that understands `Fit` (#479).
pub const FIT_MIN_VERSION: (u64, u64, u64) = (1, 2, 0);

/// The terminal a viewer is using and the grid its main area shows unscaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FitTarget {
    pub terminal: TerminalUuid,
    pub cols: u16,
    pub lines: u16,
}

/// A terminal's sidebar list as a viewer sees it: the title and each row's shown text. Never a row's target or inserted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireList {
    pub title: Option<String>,
    #[serde(deserialize_with = "first_labels")]
    pub labels: Vec<String>,
}

/// Most labels kept of a received list; the rest are read and dropped. Above the row cap of a list, so the viewer still sees that there were too many.
pub const MAX_KEPT_LABELS: usize = 1024;

/// Keeps the first `MAX_KEPT_LABELS` labels and reads the rest without allocating for them, so a hostile frame cannot
/// make the decoder build millions of strings.
fn first_labels<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    struct Labels;
    impl<'de> serde::de::Visitor<'de> for Labels {
        type Value = Vec<String>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list of labels")
        }

        fn visit_seq<S: serde::de::SeqAccess<'de>>(
            self,
            mut seq: S,
        ) -> Result<Self::Value, S::Error> {
            let mut kept = Vec::new();
            while let Some(label) = seq.next_element::<&'de str>()? {
                if kept.len() < MAX_KEPT_LABELS {
                    kept.push(label.to_owned());
                }
            }
            Ok(kept)
        }
    }
    d.deserialize_seq(Labels)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputAction {
    Text(String),
    Key(InputKey),
}

/// The reply keys in wire order (append only); the panel's layout places the buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Tab,
    CtrlC,
    PageUp,
    PageDown,
    ScrollUp,
    ScrollDown,
    Backspace,
    Delete,
    Home,
    End,
}

impl InputKey {
    pub const ALL: [InputKey; 16] = [
        InputKey::Up,
        InputKey::Down,
        InputKey::Left,
        InputKey::Right,
        InputKey::Enter,
        InputKey::Escape,
        InputKey::Tab,
        InputKey::CtrlC,
        InputKey::PageUp,
        InputKey::PageDown,
        InputKey::ScrollUp,
        InputKey::ScrollDown,
        InputKey::Backspace,
        InputKey::Delete,
        InputKey::Home,
        InputKey::End,
    ];

    /// Backspace, Delete, Home or End: sent only to a peer that passes `supports_edit_keys`.
    pub const fn is_edit(self) -> bool {
        matches!(
            self,
            InputKey::Backspace | InputKey::Delete | InputKey::Home | InputKey::End
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputOutcome {
    Delivered,
    NotJoined,
    NotRunning,
    Refused,
}

/// True when `app_version` is at least `INPUT_MIN_VERSION`; only the leading
/// numbers are compared ("0.5.17-rc1" counts, "test" and "0.5" do not).
pub fn supports_input(app_version: &str) -> bool {
    version_at_least(app_version, INPUT_MIN_VERSION)
}

/// True when `app_version` is at least `WAIT_KIND_MIN_VERSION`; same rules as `supports_input`.
pub fn supports_wait_kind(app_version: &str) -> bool {
    version_at_least(app_version, WAIT_KIND_MIN_VERSION)
}

/// True when `app_version` is at least `SEEN_MIN_VERSION`; same rules as `supports_input`.
pub fn supports_seen(app_version: &str) -> bool {
    version_at_least(app_version, SEEN_MIN_VERSION)
}

/// True when `app_version` is at least `SCROLL_INPUT_MIN_VERSION`; same rules as `supports_input`.
pub fn supports_scroll_input(app_version: &str) -> bool {
    version_at_least(app_version, SCROLL_INPUT_MIN_VERSION)
}

/// True when `app_version` is at least `EDIT_KEYS_MIN_VERSION`; same rules as `supports_input`.
pub fn supports_edit_keys(app_version: &str) -> bool {
    version_at_least(app_version, EDIT_KEYS_MIN_VERSION)
}

/// True when `app_version` is at least `LIST_MIN_VERSION`; same rules as `supports_input`.
pub fn supports_list(app_version: &str) -> bool {
    version_at_least(app_version, LIST_MIN_VERSION)
}

/// True when `app_version` is at least `FIT_MIN_VERSION`; same rules as `supports_input`.
pub fn supports_fit(app_version: &str) -> bool {
    version_at_least(app_version, FIT_MIN_VERSION)
}

fn version_at_least(app_version: &str, min: (u64, u64, u64)) -> bool {
    let mut parts = app_version.splitn(3, '.');
    let mut next = |last: bool| -> Option<u64> {
        let part = parts.next()?;
        let digits: &str = if last {
            let end = part
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(part.len());
            &part[..end]
        } else {
            part
        };
        digits.parse().ok()
    };
    match (next(false), next(false), next(true)) {
        (Some(a), Some(b), Some(c)) => (a, b, c) >= min,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MirrorFrame {
    Hello {
        v: u16,
        instance: [u8; 16],
        host: String,
        os: HostOs,
        app_version: String,
        /// The sender's own messaging listener port, 0 when it has none (NRB2, ADR 0038). Last, so the other fields keep their offsets.
        listen_port: u16,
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
    /// A reply typed on the viewing machine for one of the host's terminals.
    Input {
        seq: u64,
        terminal: TerminalUuid,
        action: InputAction,
    },
    /// The host's answer to the `Input` with the same `seq`.
    InputResult {
        seq: u64,
        outcome: InputOutcome,
    },
    /// `Terminals` plus the kind of each wait; only sent to viewers that pass `supports_wait_kind`.
    TerminalsV2 {
        all: Vec<TerminalState>,
        kinds: WaitKinds,
    },
    /// #155: the viewer looked at `terminal` while its wait had `epoch`; only sent to hosts that pass `supports_seen`.
    Seen {
        terminal: TerminalUuid,
        epoch: u64,
    },
    /// #474: the sidebar list of `terminal` (`None`: it has no list); only sent to viewers that pass `supports_list`.
    List {
        terminal: TerminalUuid,
        list: Option<WireList>,
    },
    /// #479: the terminal the viewer is using and the size it can show (`None`: it uses none); only sent to hosts that pass `supports_fit`.
    /// `operated`: a person's action, not a reconnect or a layout change.
    Fit {
        target: Option<FitTarget>,
        operated: bool,
    },
}

/// The kind of an OSC 7501 wait, as carried on the mirror wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireWaitKind {
    Permission,
    Question,
    Auth,
    Done,
    Error,
}

/// The wait kind of each waiting terminal; terminals not listed have none.
pub type WaitKinds = Vec<(TerminalUuid, WireWaitKind)>;

impl MirrorFrame {
    pub fn encode(&self) -> Vec<u8> {
        postcard::to_allocvec(self).expect("serialising a MirrorFrame into a Vec cannot fail")
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
    }

    /// The name of a frame, the only thing that is logged of an unexpected one (spec 5.3).
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Hello { .. } => "Hello",
            Self::Wants { .. } => "Wants",
            Self::Terminals { .. } => "Terminals",
            Self::TerminalsV2 { .. } => "TerminalsV2",
            Self::Gone { .. } => "Gone",
            Self::Screen { .. } => "Screen",
            Self::Heartbeat => "Heartbeat",
            Self::Input { .. } => "Input",
            Self::InputResult { .. } => "InputResult",
            Self::Seen { .. } => "Seen",
            Self::List { .. } => "List",
            Self::Fit { .. } => "Fit",
        }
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
    fn agent_working_round_trips() {
        let mut s = state(1);
        s.status = WireStatus::AgentWorking;
        let frame = MirrorFrame::Terminals { all: vec![s] };
        assert_eq!(MirrorFrame::decode(&frame.encode()).unwrap(), frame);
    }

    #[test]
    fn agent_idle_round_trips() {
        let mut s = state(1);
        s.status = WireStatus::AgentIdle;
        let frame = MirrorFrame::Terminals { all: vec![s] };
        assert_eq!(MirrorFrame::decode(&frame.encode()).unwrap(), frame);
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
                listen_port: 4660,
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

    #[test]
    fn input_frames_round_trip() {
        let mut frames = vec![MirrorFrame::Input {
            seq: 1,
            terminal: [3; 16],
            action: InputAction::Text("プッシュしてください".into()),
        }];
        for k in InputKey::ALL {
            frames.push(MirrorFrame::Input {
                seq: 2,
                terminal: [3; 16],
                action: InputAction::Key(k),
            });
        }
        for outcome in [
            InputOutcome::Delivered,
            InputOutcome::NotJoined,
            InputOutcome::NotRunning,
            InputOutcome::Refused,
        ] {
            frames.push(MirrorFrame::InputResult { seq: 9, outcome });
        }
        for f in frames {
            assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
        }
    }

    #[test]
    fn hello_pins_its_whole_nrb2_payload_with_the_listen_port_last() {
        let hello = |listen_port| MirrorFrame::Hello {
            v: MIRROR_VERSION,
            instance: [1; 16],
            host: "h".into(),
            os: HostOs::MacOs,
            app_version: "0.5.16".into(),
            listen_port,
        };
        let mut expected = vec![0, 1];
        expected.extend_from_slice(&[1; 16]);
        expected.extend_from_slice(&[1, b'h']);
        expected.push(HostOs::MacOs as u8);
        expected.push(6);
        expected.extend_from_slice(b"0.5.16");
        let mut with_port = expected.clone();
        with_port.extend_from_slice(&[0xB4, 0x24]);
        assert_eq!(hello(4660).encode(), with_port);
        expected.push(0);
        assert_eq!(hello(0).encode(), expected);
        match MirrorFrame::decode(&with_port).unwrap() {
            MirrorFrame::Hello { listen_port, .. } => assert_eq!(listen_port, 4660),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn existing_variants_keep_their_v0_5_16_bytes() {
        assert_eq!(MirrorFrame::Heartbeat.encode(), vec![5]);
        let first = |f: MirrorFrame| f.encode()[0];
        assert_eq!(
            first(MirrorFrame::Hello {
                v: MIRROR_VERSION,
                instance: [1; 16],
                host: "h".into(),
                os: HostOs::MacOs,
                app_version: "0.5.16".into(),
                listen_port: 0,
            }),
            0
        );
        assert_eq!(
            first(MirrorFrame::Wants {
                terminals: vec![[1; 16]]
            }),
            1
        );
        assert_eq!(first(MirrorFrame::Terminals { all: vec![] }), 2);
        // The whole payload is pinned, not just the tag: an empty list is [2, 0].
        assert_eq!(MirrorFrame::Terminals { all: vec![] }.encode(), vec![2, 0]);
        assert_eq!(first(MirrorFrame::Gone { terminal: [9; 16] }), 3);
        assert_eq!(
            first(MirrorFrame::Screen {
                terminal: [4; 16],
                generation: 1,
                cols: 1,
                lines: 1,
                full: true,
                rows: vec![],
                cursor: WireCursor {
                    col: 0,
                    row: 0,
                    visible: true,
                    style: 0,
                },
            }),
            4
        );
        assert_eq!(
            first(MirrorFrame::Input {
                seq: 1,
                terminal: [3; 16],
                action: InputAction::Key(InputKey::Up),
            }),
            6
        );
        assert_eq!(
            first(MirrorFrame::InputResult {
                seq: 1,
                outcome: InputOutcome::Delivered,
            }),
            7
        );
    }

    #[test]
    fn supports_input_compares_numbers_only() {
        for yes in ["0.5.17", "0.6.0", "0.5.17-rc1", "1.0.0"] {
            assert!(supports_input(yes), "{yes}");
        }
        for no in ["0.5.16", "test", "", "0.5"] {
            assert!(!supports_input(no), "{no}");
        }
    }

    #[test]
    fn input_keys_all_sixteen_round_trip() {
        assert_eq!(InputKey::ALL.len(), 16);
        for key in InputKey::ALL {
            let encoded = postcard::to_allocvec(&key).unwrap();
            let decoded: InputKey = postcard::from_bytes(&encoded).unwrap();
            assert_eq!(decoded, key);
        }
    }

    #[test]
    fn the_first_twelve_input_keys_keep_their_wire_bytes() {
        // Older peers decode these by position: appending must not move them.
        for (i, key) in InputKey::ALL[..12].iter().enumerate() {
            assert_eq!(
                postcard::to_allocvec(key).unwrap(),
                vec![i as u8],
                "{key:?}"
            );
        }
        let edit = [
            InputKey::Backspace,
            InputKey::Delete,
            InputKey::Home,
            InputKey::End,
        ];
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

    #[test]
    fn supports_scroll_input_compares_numbers_only() {
        for yes in ["0.5.35", "0.5.36", "0.6.0", "0.5.35-rc1", "1.0.0"] {
            assert!(supports_scroll_input(yes), "{yes}");
        }
        for no in ["0.5.34", "0.5.0", "test", "", "0.5"] {
            assert!(!supports_scroll_input(no), "{no}");
        }
    }

    #[test]
    fn terminals_v2_round_trips() {
        let f = MirrorFrame::TerminalsV2 {
            all: vec![state(10)],
            kinds: vec![
                ([7; 16], WireWaitKind::Done),
                ([8; 16], WireWaitKind::Question),
            ],
        };
        assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
        assert_eq!(f.encode()[0], 8);
        for k in [
            WireWaitKind::Permission,
            WireWaitKind::Question,
            WireWaitKind::Auth,
            WireWaitKind::Done,
            WireWaitKind::Error,
        ] {
            let f = MirrorFrame::TerminalsV2 {
                all: vec![],
                kinds: vec![([1; 16], k)],
            };
            assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
        }
    }

    #[test]
    fn supports_wait_kind_accepts_0_5_25_and_up() {
        for yes in ["0.5.25", "0.6.0", "0.5.25-rc1", "1.0.0"] {
            assert!(supports_wait_kind(yes), "{yes}");
        }
        for no in ["0.5.24", "0.5.17", "test", "", "0.5"] {
            assert!(!supports_wait_kind(no), "{no}");
        }
    }

    #[test]
    fn seen_round_trips() {
        let f = MirrorFrame::Seen {
            terminal: [5; 16],
            epoch: 12,
        };
        assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
        assert_eq!(f.encode()[0], 9);
    }

    #[test]
    fn supports_seen_accepts_0_5_31_and_up() {
        for yes in ["0.5.31", "0.6.0", "0.5.31-rc1", "1.0.0"] {
            assert!(supports_seen(yes), "{yes}");
        }
        for no in ["0.5.30", "test", "", "0.5"] {
            assert!(!supports_seen(no), "{no}");
        }
    }

    #[test]
    fn list_round_trips_and_is_the_last_variant() {
        let title = WireList {
            title: Some("SDD PROGRESS".into()),
            labels: vec!["Task 1".into(), "Task 2".into()],
        };
        let untitled = WireList {
            title: None,
            ..title.clone()
        };
        for list in [Some(title), Some(untitled), None] {
            let f = MirrorFrame::List {
                terminal: [5; 16],
                list,
            };
            assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
            assert_eq!(f.encode()[0], 10);
        }
    }

    #[test]
    fn a_list_with_no_list_pins_its_bytes() {
        let f = MirrorFrame::List {
            terminal: [5; 16],
            list: None,
        };
        let mut expected = vec![10];
        expected.extend_from_slice(&[5; 16]);
        expected.push(0);
        assert_eq!(f.encode(), expected);
    }

    #[test]
    fn a_list_with_a_title_and_a_label_pins_its_bytes() {
        let f = MirrorFrame::List {
            terminal: [5; 16],
            list: Some(WireList {
                title: Some("T".into()),
                labels: vec!["a".into()],
            }),
        };
        let mut expected = vec![10];
        expected.extend_from_slice(&[5; 16]);
        expected.extend_from_slice(&[1, 1, 1, b'T', 1, 1, b'a']);
        assert_eq!(f.encode(), expected);
    }

    fn list_frame(labels: Vec<String>) -> MirrorFrame {
        MirrorFrame::List {
            terminal: [5; 16],
            list: Some(WireList {
                title: Some("T".into()),
                labels,
            }),
        }
    }

    fn numbered(n: usize) -> Vec<String> {
        (0..n).map(|i| i.to_string()).collect()
    }

    fn decoded_labels(bytes: &[u8]) -> Vec<String> {
        match MirrorFrame::decode(bytes).unwrap() {
            MirrorFrame::List {
                list: Some(list), ..
            } => list.labels,
            other => panic!("{}", other.kind_name()),
        }
    }

    #[test]
    fn a_decoded_list_keeps_at_most_the_first_1024_labels() {
        for n in [1024, 1025, 5000] {
            let labels = decoded_labels(&list_frame(numbered(n)).encode());
            assert_eq!(labels.len(), 1024, "{n} sent");
            assert_eq!(labels, numbered(1024), "{n} sent");
        }
    }

    #[test]
    fn the_label_cap_leaves_200_and_201_labels_as_sent() {
        for n in [200, 201] {
            let f = list_frame(numbered(n));
            assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
        }
    }

    #[test]
    fn a_label_that_is_not_utf8_is_a_decode_error_also_past_the_cap() {
        for n in [1, 5000] {
            let mut bytes = list_frame(numbered(n)).encode();
            *bytes.last_mut().unwrap() = 0xff;
            assert!(MirrorFrame::decode(&bytes).is_err(), "{n} sent");
        }
    }

    #[test]
    fn a_truncated_list_is_a_decode_error_also_past_the_cap() {
        for n in [1, 5000] {
            let bytes = list_frame(numbered(n)).encode();
            assert!(
                MirrorFrame::decode(&bytes[..bytes.len() - 1]).is_err(),
                "{n} sent"
            );
        }
    }

    #[test]
    fn supports_list_accepts_1_2_0_and_up() {
        for yes in ["1.2.0", "1.2.1", "1.3.0", "2.0.0", "1.2.0-rc1"] {
            assert!(supports_list(yes), "{yes}");
        }
        for no in ["1.1.0", "1.1.9", "0.14.0", "test", "", "1.2"] {
            assert!(!supports_list(no), "{no}");
        }
    }

    #[test]
    fn fit_round_trips_and_is_the_last_variant() {
        let target = FitTarget {
            terminal: [5; 16],
            cols: 160,
            lines: 45,
        };
        for target in [Some(target), None] {
            for operated in [true, false] {
                let f = MirrorFrame::Fit { target, operated };
                assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
                assert_eq!(f.encode()[0], 11);
            }
        }
    }

    #[test]
    fn a_fit_without_a_target_pins_its_bytes() {
        let f = MirrorFrame::Fit {
            target: None,
            operated: false,
        };
        assert_eq!(f.encode(), vec![11, 0, 0]);
    }

    #[test]
    fn a_fit_with_a_target_pins_its_bytes() {
        let f = MirrorFrame::Fit {
            target: Some(FitTarget {
                terminal: [5; 16],
                cols: 160,
                lines: 45,
            }),
            operated: true,
        };
        let mut expected = vec![11, 1];
        expected.extend_from_slice(&[5; 16]);
        expected.extend_from_slice(&[0xa0, 0x01, 45, 1]);
        assert_eq!(f.encode(), expected);
    }

    #[test]
    fn supports_fit_accepts_1_2_0_and_up() {
        for yes in ["1.2.0", "1.2.1", "1.3.0", "2.0.0", "1.2.0-rc1"] {
            assert!(supports_fit(yes), "{yes}");
        }
        for no in ["1.1.0", "1.1.9", "0.14.0", "test", "", "1.2"] {
            assert!(!supports_fit(no), "{no}");
        }
    }
}
