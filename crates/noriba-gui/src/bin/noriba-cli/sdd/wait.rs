//! `sdd wait`: the screen-aware watchdog (#382).
//!
//! `WaitState::step` is the whole decision, pure and given its "now": it takes
//! one reading (the handoff file, the tab's screen, `msg list`) and says
//! whether the wait is over. `wait` is the loop around it: the file every 5 s,
//! the screen every 60 s, with the clock and the sleep as seams so a test
//! needs no real time. Peeked text is data: it is printed on stdout when a
//! stall is reported and is never logged or written anywhere.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use noriba_viewer::link::is_hidden_format_char;

use super::handoff::{self, Baseline, fnv1a};
use super::open_send::Out;
use super::state::SddDir;
use crate::demo::cli_ops::{CliOutput, CliRunner, failure_text, listed_ids};
use crate::demo::clock::{Clock, SystemClock};

/// How often the handoff file is read.
const FILE_EVERY: Duration = Duration::from_secs(5);
/// How often the tab's screen is peeked at (and `msg list` read when it is not found).
const SCREEN_EVERY: Duration = Duration::from_secs(60);
/// Lines asked of `terminal peek`.
const PEEK_LINES: &str = "40";
/// Lines of the last screen printed with a stall.
const TAIL_LINES: usize = 20;
/// Consecutive "not found and not listed" checks that make a tab gone.
const GONE_AFTER: u32 = 2;

pub(super) struct Config {
    /// A line starting with this ends the wait.
    pub prefix: String,
    /// No activity for this long is a stall.
    pub idle: Duration,
    /// This long in all is a stall, activity or not.
    pub max: Option<Duration>,
}

pub(super) struct WaitState {
    cfg: Config,
    baseline: Option<Baseline>,
    started: Instant,
    last_activity: Instant,
    /// Length and mtime of the file at its last read.
    last_file: Option<(u64, Option<SystemTime>)>,
    /// Hash of the screen at its last read.
    last_screen: Option<u64>,
    /// The last screen read, for the stall report.
    last_text: Option<String>,
    /// Why the last screen reading failed; a readable screen clears it.
    last_failure: Option<String>,
    /// The last screen reading was `NotFound`: the `msg list` that follows is
    /// the second half of the same check.
    missing_pending: bool,
    gone_streak: u32,
}

/// One reading of the world.
pub(super) enum Probe {
    File {
        /// The raw bytes of the file; `None` when it could not be read.
        content: Option<Vec<u8>>,
        len: u64,
        mtime: Option<SystemTime>,
    },
    Screen(ScreenRead),
    /// `msg list`: whether the tab is listed, or why it could not be read.
    List(Result<bool, String>),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ScreenRead {
    /// The cleaned text of the screen.
    Text(String),
    NotFound,
    /// The tab does not share its screen or has none.
    NoScreen,
    Failed(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Done(String),
    Gone,
    Stalled {
        reason: String,
        last_lines: Option<String>,
        /// With no readable screen: why the last peek failed (noriba-cli's
        /// own error text, for example "update noriba"), when it did.
        screen_failure: Option<String>,
    },
    Continue,
}

/// The last line starting with `prefix` that was written after `baseline`.
///
/// When `content` starts with the baselined bytes (same length, same hash)
/// only what follows is searched (the file was appended to); otherwise, and
/// without a baseline, the whole file is (it was replaced). Text glued onto
/// an unterminated last line of the baseline continues that line, so it is
/// never a line start. A line is matched by its start, as written.
pub(super) fn new_status_line(
    baseline: Option<&Baseline>,
    content: impl AsRef<[u8]>,
    prefix: &str,
) -> Option<String> {
    let bytes = content.as_ref();
    let mut from = 0;
    let mut skip_partial = false;
    if let Some(b) = baseline.filter(|b| b.is_prefix_of(bytes)) {
        from = usize::try_from(b.len).unwrap_or(usize::MAX);
        skip_partial = bytes[from - 1] != b'\n';
    }
    let tail = String::from_utf8_lossy(&bytes[from..]);
    let mut lines = tail.lines();
    if skip_partial {
        // The rest of the baseline's last line, up to its line break.
        if !tail.contains('\n') {
            return None;
        }
        lines.next();
    }
    lines.rfind(|l| l.starts_with(prefix)).map(str::to_string)
}

impl WaitState {
    pub(super) fn new(cfg: Config, baseline: Option<Baseline>, now: Instant) -> WaitState {
        WaitState {
            cfg,
            baseline,
            started: now,
            last_activity: now,
            last_file: None,
            last_screen: None,
            last_text: None,
            last_failure: None,
            missing_pending: false,
            gone_streak: 0,
        }
    }

    /// Take one reading at `now` and say whether the wait is over.
    ///
    /// Done wins over everything. A tab is gone after `GONE_AFTER` checks in
    /// a row in which the peek found no tab and `msg list` did not list it;
    /// a listed tab or a readable screen resets the count, a refused or
    /// failed peek and a failed `msg list` are no information and change
    /// nothing. Activity is a change of the file's length or mtime, or of the
    /// screen; the first reading of each only sets the point of comparison.
    pub(super) fn step(&mut self, now: Instant, probe: Probe) -> Verdict {
        match probe {
            Probe::File {
                content,
                len,
                mtime,
            } => {
                if let Some(c) = content
                    && let Some(line) = new_status_line(self.baseline.as_ref(), c, &self.cfg.prefix)
                {
                    return Verdict::Done(line);
                }
                let key = (len, mtime);
                if self.last_file.is_some_and(|k| k != key) {
                    self.last_activity = now;
                }
                self.last_file = Some(key);
            }
            Probe::Screen(read) => {
                self.missing_pending = false;
                match read {
                    ScreenRead::Text(text) => {
                        self.gone_streak = 0;
                        let hash = fnv1a(text.as_bytes());
                        if self.last_screen.is_some_and(|h| h != hash) {
                            self.last_activity = now;
                        }
                        self.last_screen = Some(hash);
                        self.last_text = Some(text);
                        self.last_failure = None;
                    }
                    ScreenRead::NotFound => {
                        self.missing_pending = true;
                        self.last_failure = None;
                    }
                    ScreenRead::NoScreen => {
                        self.gone_streak = 0;
                        self.last_failure = None;
                    }
                    ScreenRead::Failed(why) => self.last_failure = Some(why),
                }
            }
            Probe::List(listed) => {
                if std::mem::take(&mut self.missing_pending) {
                    match listed {
                        Ok(false) => self.gone_streak += 1,
                        Ok(true) => self.gone_streak = 0,
                        Err(_) => {}
                    }
                }
            }
        }
        if self.gone_streak >= GONE_AFTER {
            return Verdict::Gone;
        }
        if let Some(max) = self.cfg.max
            && now.saturating_duration_since(self.started) >= max
        {
            return self.stalled(format!(
                "--max-minutes reached ({} minutes in all)",
                max.as_secs() / 60
            ));
        }
        if now.saturating_duration_since(self.last_activity) >= self.cfg.idle {
            let m = self.cfg.idle.as_secs() / 60;
            let unit = if m == 1 { "minute" } else { "minutes" };
            return self.stalled(format!("no activity for {m} {unit}"));
        }
        Verdict::Continue
    }

    fn stalled(&self, reason: String) -> Verdict {
        Verdict::Stalled {
            reason,
            last_lines: self.last_text.as_deref().and_then(tail_lines),
            screen_failure: self.last_failure.clone(),
        }
    }
}

/// The last `TAIL_LINES` lines of `text`, trailing blank lines dropped;
/// `None` when nothing is left.
fn tail_lines(text: &str) -> Option<String> {
    let mut lines: Vec<&str> = text.lines().collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return None;
    }
    let from = lines.len().saturating_sub(TAIL_LINES);
    Some(lines[from..].join("\n"))
}

/// Peeked text as data: only `\n` and `\t` stay of the control characters
/// (an escape sequence in it must not drive this terminal), and the bidi and
/// invisible format characters go too (#42). noriba already cleans a row
/// before it answers; an older or other noriba may not.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| matches!(c, '\n' | '\t') || !(c.is_control() || is_hidden_format_char(*c)))
        .collect()
}

/// Read the answer of `terminal peek`: the screen, or why there is none.
/// Anything that is not a clear "not found" or "no screen" is `Failed`,
/// which is never taken as the tab being gone.
pub(super) fn classify_peek(o: &CliOutput) -> ScreenRead {
    if o.code == 0 {
        return ScreenRead::Text(clean(&o.stdout));
    }
    if o.stderr.contains("terminal not found") {
        ScreenRead::NotFound
    } else if o.stderr.contains("does not share its screen") || o.stderr.contains("has no screen") {
        ScreenRead::NoScreen
    } else {
        ScreenRead::Failed(failure_text(o))
    }
}

pub(super) struct Req<'a> {
    pub dir: &'a SddDir,
    pub file: &'a Path,
    pub status: &'a str,
    pub tid: &'a str,
    /// Minutes; `None` reads `environment.md`.
    pub idle: Option<u32>,
    pub max_minutes: Option<u32>,
}

/// What the loop needs from the outside: the child-process runner, the clock
/// and the pause between two file reads.
pub(super) struct Seams<'a> {
    pub runner: &'a dyn CliRunner,
    pub clock: &'a dyn Clock,
    pub sleep: &'a dyn Fn(Duration),
}

fn fail(why: String) -> Out {
    Out {
        code: 1,
        stdout: String::new(),
        stderr: format!("noriba-cli: sdd wait: {why}\n"),
    }
}

/// The baseline `sdd open` / `sdd send` stored for `file`, if any, and a note
/// when the store exists but has no row for `file` (the key is the path text,
/// so `--file` must be spelled exactly as `--handoff` was).
fn baseline_of(dir: &SddDir, file: &Path) -> Result<(Option<Baseline>, Option<String>), String> {
    let key = file
        .to_str()
        .ok_or_else(|| format!("a path is not valid Unicode: {}", file.display()))?;
    let text = dir
        .read(handoff::FILE)
        .map_err(|e| format!("cannot read {}: {e}", handoff::FILE))?;
    let Some(text) = text else {
        return Ok((None, None));
    };
    let found = handoff::parse(&text)?.into_iter().find(|r| r.file == key);
    let note = found.is_none().then(|| {
        format!(
            "note: no baseline for {key}; searching the whole file \
             (pass --file exactly as --handoff)\n"
        )
    });
    Ok((found, note))
}

fn read_file(path: &Path) -> Probe {
    let (len, mtime) = std::fs::metadata(path)
        .map(|m| (m.len(), m.modified().ok()))
        .unwrap_or((0, None));
    Probe::File {
        // Raw bytes: the baseline is compared on them, and only the part
        // that is searched is turned into text (lossily, so a stray
        // non-UTF-8 byte does not hide a status line; UTF-16 never matches).
        content: std::fs::read(path).ok(),
        len,
        mtime,
    }
}

/// The outcome of a verdict that ends the wait, `None` for `Continue`.
fn outcome(v: Verdict, tid: &str) -> Option<Out> {
    let (code, stdout) = match v {
        Verdict::Continue => return None,
        // The line is a worker's text: matched raw, printed as data.
        Verdict::Done(line) => (0, format!("{}\n", clean(&line))),
        Verdict::Gone => (
            3,
            format!(
                "gone: {tid} is not a tab any more (not found by peek and not in \
                 msg list, twice in a row)\n"
            ),
        ),
        Verdict::Stalled {
            reason,
            last_lines,
            screen_failure,
        } => {
            let mut text = format!("stalled: {reason}\n");
            if let Some(lines) = last_lines {
                text.push_str(&format!("--- last {TAIL_LINES} lines ---\n{lines}\n"));
            } else if let Some(why) = screen_failure {
                text.push_str(&format!("screen: not read ({why})\n"));
            }
            (4, text)
        }
    };
    Some(Out {
        code,
        stdout,
        stderr: String::new(),
    })
}

/// `sdd wait`: 0 done, 3 the tab is gone, 4 stalled, 1 the baseline store
/// cannot be read. Runs until one of them.
pub(super) fn wait(s: &Seams, req: &Req) -> Out {
    let (baseline, note) = match baseline_of(req.dir, req.file) {
        Ok(b) => b,
        Err(why) => return fail(why),
    };
    let idle_minutes = req.idle.unwrap_or_else(|| req.dir.idle_minutes());
    let start = s.clock.now();
    let mut state = WaitState::new(
        Config {
            prefix: req.status.to_string(),
            idle: Duration::from_secs(u64::from(idle_minutes) * 60),
            max: req
                .max_minutes
                .map(|m| Duration::from_secs(u64::from(m) * 60)),
        },
        baseline,
        start,
    );
    let mut next_screen = start;
    loop {
        let now = s.clock.now();
        // Done is decided by the file first; a due screen check then re-judges
        // gone / idle / max at the same `now`, so its verdict replaces the file's.
        let mut v = state.step(now, read_file(req.file));
        if !matches!(v, Verdict::Done(_)) && now >= next_screen {
            next_screen = now + SCREEN_EVERY;
            v = check_screen(s, req, &mut state, now);
        }
        if let Some(mut out) = outcome(v, req.tid) {
            if let Some(note) = &note {
                out.stderr.insert_str(0, note);
            }
            return out;
        }
        (s.sleep)(FILE_EVERY);
    }
}

/// One screen check: the peek, and `msg list` when the peek found no tab.
/// The verdict of its last step decides: it judged idle / max again at `now`,
/// so `Continue` means a change was just seen.
fn check_screen(s: &Seams, req: &Req, state: &mut WaitState, now: Instant) -> Verdict {
    let peek = s.runner.run(
        &[
            "terminal".to_string(),
            "peek".to_string(),
            req.tid.to_string(),
            "--lines".to_string(),
            PEEK_LINES.to_string(),
        ],
        None,
    );
    let read = classify_peek(&peek);
    let missing = read == ScreenRead::NotFound;
    let v = state.step(now, Probe::Screen(read));
    if !missing {
        return v;
    }
    let listed = listed_ids(s.runner).map(|ids| ids.iter().any(|i| i == req.tid));
    state.step(now, Probe::List(listed))
}

/// `wait` with the real clock and real sleeping.
pub(super) fn wait_real(runner: &dyn CliRunner, req: &Req) -> Out {
    wait(
        &Seams {
            runner,
            clock: &SystemClock,
            sleep: &std::thread::sleep,
        },
        req,
    )
}

#[cfg(test)]
#[path = "wait_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "wait_loop_tests.rs"]
mod loop_tests;
