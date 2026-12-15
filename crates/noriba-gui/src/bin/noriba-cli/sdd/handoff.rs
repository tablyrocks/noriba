//! `handoffs.tsv`: where a handoff file stood when its message was sent (#382).
//!
//! One `<file>\t<length>\t<hash>\t<unix-time>` row per handoff file, replaced
//! each time the baseline is recorded. A file that does not exist yet has
//! length `0` and an empty hash. The hash is FNV-1a 64 (16 hex digits), which
//! only has to tell two file contents apart, not resist anyone, so no crate
//! is needed. `sdd wait` (a later task) judges what is new in the file against
//! this row.

use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::sdd::state::SddDir;

/// The baselines live here, inside `--dir`.
pub(super) const FILE: &str = "handoffs.tsv";

/// One stored row.
pub(super) struct Baseline {
    pub file: String,
    pub len: u64,
    /// 16 hex digits, or empty for a file that did not exist.
    pub hash: String,
    pub time: u64,
}

/// FNV-1a, 64 bit.
pub(super) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The hash text a baseline stores: `fnv1a` as 16 hex digits.
pub(super) fn hash_hex(bytes: &[u8]) -> String {
    format!("{:016x}", fnv1a(bytes))
}

impl Baseline {
    /// Whether `bytes` starts with the content this baseline recorded (same
    /// length, same hash), that is, the file was only appended to since. An
    /// empty baseline has nothing to skip and is a prefix of nothing. Kept
    /// here, beside `record_baseline`, so the writer and the reader of the
    /// hash cannot drift apart.
    pub(super) fn is_prefix_of(&self, bytes: &[u8]) -> bool {
        let len = usize::try_from(self.len).unwrap_or(usize::MAX);
        len > 0 && len <= bytes.len() && hash_hex(&bytes[..len]) == self.hash
    }
}

fn to_tsv(rows: &[Baseline]) -> String {
    rows.iter()
        .map(|r| format!("{}\t{}\t{}\t{}\n", r.file, r.len, r.hash, r.time))
        .collect()
}

pub(super) fn parse(text: &str) -> Result<Vec<Baseline>, String> {
    let corrupt = |n: usize| format!("{FILE} line {n} is not a baseline row");
    text.lines()
        .enumerate()
        .map(|(i, line)| {
            let cols: Vec<&str> = line.split('\t').collect();
            let [file, len, hash, time] = cols.as_slice() else {
                return Err(corrupt(i + 1));
            };
            Ok(Baseline {
                file: file.to_string(),
                len: len.parse().map_err(|_| corrupt(i + 1))?,
                hash: hash.to_string(),
                time: time.parse().map_err(|_| corrupt(i + 1))?,
            })
        })
        .collect()
}

/// Store the current length and hash of `file` as its baseline, replacing its
/// row. The read, the change and the write back run under the folder's lock.
/// An existing store that is not readable as rows is reported, not replaced.
pub(super) fn record_baseline(dir: &SddDir, file: &Path) -> io::Result<()> {
    let key = file.to_str().ok_or_else(|| {
        io::Error::other(format!("a path is not valid Unicode: {}", file.display()))
    })?;
    if key.contains(['\t', '\n', '\r']) {
        return Err(io::Error::other(format!(
            "the handoff path has a tab or line break: {key:?}"
        )));
    }
    let (len, hash) = match std::fs::read(file) {
        Ok(bytes) => (bytes.len() as u64, hash_hex(&bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (0, String::new()),
        Err(e) => return Err(e),
    };
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let _lock = dir.lock()?;
    let mut rows = match dir.read(FILE)? {
        Some(text) => parse(&text).map_err(io::Error::other)?,
        None => Vec::new(),
    };
    rows.retain(|r| r.file != key);
    rows.push(Baseline {
        file: key.to_string(),
        len,
        hash,
        time,
    });
    dir.replace(FILE, &to_tsv(&rows))
}

#[cfg(test)]
#[path = "handoff_tests.rs"]
mod tests;
