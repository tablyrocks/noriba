//! #446 PROTOTYPE (throwaway): pins, copies of text the person must not lose.
//!
//! A pin stands on its own: it keeps the text and where it came from, never a
//! reference to a screen or a session. Pins live in `pins.json` beside
//! `workspace.toml` and are written on the UI thread (small file; the real
//! version should use a save thread). Pinned text is never logged.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Marks a sidebar list revision as the pins pane's. `ListHub` counts up from
/// 0, so its revisions never carry this bit.
const PIN_REV_BIT: u64 = 1 << 63;
pub const MAX_TEXT_CHARS: usize = 4_000;
pub const MAX_OPEN: usize = 200;
/// Characters of the text shown in a row before the origin.
const ROW_TEXT_CHARS: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub id: u64,
    pub text: String,
    pub project: String,
    pub terminal_name: String,
    pub terminal_id: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    pub created_unix: u64,
    /// Added through `noriba-cli pin add`, not by the person.
    #[serde(default)]
    pub from_cli: bool,
    #[serde(default)]
    pub done_unix: Option<u64>,
}

/// Where a new pin comes from.
#[derive(Debug, Clone, Default)]
pub struct PinOrigin {
    pub project: String,
    pub terminal_name: String,
    pub terminal_id: String,
    pub cwd: Option<PathBuf>,
    pub from_cli: bool,
}

#[derive(Debug, Default)]
pub struct PinHub {
    /// `None` keeps the pins in memory only (tests, or an unreadable file that
    /// must not be overwritten).
    path: Option<PathBuf>,
    pins: Vec<Pin>,
    seq: u64,
    /// Only the heading with the count is shown.
    pub collapsed: bool,
    pub scroll_y: f32,
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl PinHub {
    pub fn load(path: PathBuf) -> Self {
        let pins = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(pins) => pins,
                Err(e) => {
                    // The position only: a serde message can quote the text.
                    tracing::warn!(line = e.line(), "pins.json is broken; pins are not saved");
                    return Self::default();
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), "pins.json is unreadable; pins are not saved");
                return Self::default();
            }
        };
        Self {
            path: Some(path),
            pins,
            ..Self::default()
        }
    }

    /// Changes with every add and done, so a click aimed at an older frame
    /// does nothing.
    pub fn rev(&self) -> u64 {
        PIN_REV_BIT | self.seq
    }

    pub fn is_pin_rev(rev: u64) -> bool {
        rev & PIN_REV_BIT != 0
    }

    /// The open pins, newest first: the order of the pane's rows.
    pub fn open(&self) -> impl Iterator<Item = &Pin> {
        self.pins.iter().rev().filter(|p| p.done_unix.is_none())
    }

    pub fn open_at(&self, rev: u64, index: u16) -> Option<&Pin> {
        (rev == self.rev())
            .then(|| self.open().nth(usize::from(index)))
            .flatten()
    }

    pub fn add(&mut self, text: &str, origin: PinOrigin, now: u64) -> Result<u64, String> {
        let text: String = crate::messaging::sanitize_content(text)
            .trim()
            .chars()
            .take(MAX_TEXT_CHARS)
            .collect();
        if text.is_empty() {
            return Err("the text is empty".into());
        }
        if self.open().count() >= MAX_OPEN {
            return Err(format!("there are already {MAX_OPEN} open pins"));
        }
        let id = self.pins.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.pins.push(Pin {
            id,
            text,
            project: origin.project,
            terminal_name: origin.terminal_name,
            terminal_id: origin.terminal_id,
            cwd: origin.cwd,
            created_unix: now,
            from_cli: origin.from_cli,
            done_unix: None,
        });
        if let Err(e) = self.save() {
            self.pins.pop();
            return Err(format!("could not save the pin ({:?})", e.kind()));
        }
        self.seq += 1;
        self.scroll_y = 0.0;
        Ok(id)
    }

    /// Mark a pin done. It stays in the file. `false` when nothing changed.
    pub fn mark_done(&mut self, rev: u64, index: u16, now: u64) -> bool {
        let Some(id) = self.open_at(rev, index).map(|p| p.id) else {
            return false;
        };
        let Some(i) = self.pins.iter().position(|p| p.id == id) else {
            return false;
        };
        self.pins[i].done_unix = Some(now);
        if let Err(e) = self.save() {
            tracing::warn!(kind = ?e.kind(), "a done pin could not be saved");
            self.pins[i].done_unix = None;
            return false;
        }
        self.seq += 1;
        true
    }

    fn save(&self) -> io::Result<()> {
        match &self.path {
            Some(path) => write_private(path, &serde_json::to_vec_pretty(&self.pins)?),
            None => Ok(()),
        }
    }
}

/// Write beside `path`, then rename over it; readable by the user only.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)
}

/// `now`, `5m`, `3h` or `2d`.
pub fn age(created: u64, now: u64) -> String {
    match now.saturating_sub(created) {
        s if s < 60 => "now".into(),
        s if s < 3_600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3_600),
        s => format!("{}d", s / 86_400),
    }
}

/// One row: the text on one line, then the project, the terminal and the age.
/// The pane elides in the middle, so the origin at the end stays readable.
pub fn row_label(pin: &Pin, now: u64) -> String {
    let flat = pin.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text: String = flat.chars().take(ROW_TEXT_CHARS).collect();
    if flat.chars().count() > ROW_TEXT_CHARS {
        text.push('…');
    }
    format!("{text} — {} · {}", pin.project, age(pin.created_unix, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> PinOrigin {
        PinOrigin {
            project: "P".into(),
            terminal_name: "T".into(),
            ..PinOrigin::default()
        }
    }

    #[test]
    fn pins_survive_a_reload_and_a_done_pin_does_not_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pins.json");
        let mut hub = PinHub::load(path.clone());
        hub.add("first", origin(), 10).unwrap();
        hub.add("second\nline", origin(), 20).unwrap();
        let mut hub = PinHub::load(path.clone());
        let texts: Vec<_> = hub.open().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["second\nline", "first"]);
        assert!(hub.mark_done(hub.rev(), 0, 30));
        let hub = PinHub::load(path);
        assert_eq!(hub.open().map(|p| p.id).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn a_click_on_an_older_frame_marks_nothing() {
        let mut hub = PinHub::default();
        hub.add("a", origin(), 0).unwrap();
        let old = hub.rev();
        hub.add("b", origin(), 0).unwrap();
        assert!(!hub.mark_done(old, 0, 1));
        assert_eq!(hub.open().count(), 2);
    }

    #[test]
    fn a_broken_file_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pins.json");
        std::fs::write(&path, "{ broken").unwrap();
        let mut hub = PinHub::load(path.clone());
        hub.add("a", origin(), 0).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pins.json");
        let mut hub = PinHub::load(path.clone());
        hub.add("a", origin(), 0).unwrap();
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn empty_text_is_refused_and_the_label_is_one_line() {
        let mut hub = PinHub::default();
        assert!(hub.add(" \n ", origin(), 0).is_err());
        hub.add("a\n  b", origin(), 0).unwrap();
        assert_eq!(row_label(hub.open().next().unwrap(), 7_200), "a b — P · 2h");
    }
}
