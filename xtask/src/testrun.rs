//! Parses one libtest executable's run output (spec §3.4).

use crate::exec::Exit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Ok,
    Failed,
    Ignored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinaryStatus {
    Completed,
    Crashed(Option<i32>),
    TimedOut,
    ParserError(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryRun {
    pub results: BTreeMap<String, Outcome>,
    pub summary: Option<Summary>,
    pub status: BinaryStatus,
}

/// Windows NTSTATUS error codes (0xC0000000 and above, e.g. 0xC0000005
/// access violation) mean the process crashed.
pub fn is_crash_code(code: i32) -> bool {
    (code as u32) >= 0xC000_0000
}

fn parse_summary(s: &str) -> Option<Summary> {
    // "ok. 129 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s"
    let (_, counts) = s.split_once(". ")?;
    let mut sum = Summary::default();
    let mut seen = 0;
    for part in counts.split("; ") {
        let Some((n, what)) = part.split_once(' ') else {
            continue;
        };
        let Ok(n) = n.parse::<usize>() else { continue };
        match what {
            "passed" => sum.passed = n,
            "failed" => sum.failed = n,
            "ignored" => sum.ignored = n,
            _ => continue,
        }
        seen += 1;
    }
    (seen == 3).then_some(sum)
}

fn lines(out: &str) -> impl Iterator<Item = &str> {
    out.lines().map(|l| l.trim_end_matches('\r'))
}

pub fn parse_run(out: &str, exit: &Exit) -> BinaryRun {
    let mut results = BTreeMap::new();
    let mut summary = None;
    for line in lines(out) {
        if let Some(s) = line.strip_prefix("test result: ") {
            summary = parse_summary(s);
            continue;
        }
        let Some(rest) = line.strip_prefix("test ") else {
            continue;
        };
        let Some((name, status)) = rest.split_once(" ... ") else {
            continue;
        };
        let name = name.strip_suffix(" - should panic").unwrap_or(name);
        let outcome = match status {
            "ok" => Outcome::Ok,
            "FAILED" => Outcome::Failed,
            s if s == "ignored" || s.starts_with("ignored, ") => Outcome::Ignored,
            _ => continue,
        };
        results.insert(name.to_string(), outcome);
    }
    classify(results, summary, exit)
}

fn classify(
    results: BTreeMap<String, Outcome>,
    summary: Option<Summary>,
    exit: &Exit,
) -> BinaryRun {
    let count = |o: Outcome| results.values().filter(|v| **v == o).count();
    let status = match (&summary, exit) {
        (Some(s), _) => {
            let seen = Summary {
                passed: count(Outcome::Ok),
                failed: count(Outcome::Failed),
                ignored: count(Outcome::Ignored),
            };
            if seen == *s {
                BinaryStatus::Completed
            } else {
                BinaryStatus::ParserError(format!("parsed {seen:?} but the summary says {s:?}"))
            }
        }
        (None, Exit::TimedOut) => BinaryStatus::TimedOut,
        (None, Exit::Abnormal(sig)) => BinaryStatus::Crashed(*sig),
        (None, Exit::Code(c)) if is_crash_code(*c) => BinaryStatus::Crashed(Some(*c)),
        (None, Exit::Code(c)) => {
            BinaryStatus::ParserError(format!("no `test result:` line (exit code {c})"))
        }
    };
    BinaryRun {
        results,
        summary,
        status,
    }
}

/// Parses libtest's `--logfile` (`ok <name>`, `failed <name>`,
/// `ignored <name>` or `ignored: <reason> <name>`). Test names contain no
/// spaces, so the name is the last token.
pub fn parse_logfile(text: &str) -> BTreeMap<String, Outcome> {
    let mut results = BTreeMap::new();
    for line in lines(text) {
        let mut tokens = line.split_whitespace();
        let Some(first) = tokens.next() else { continue };
        // A line with a single token has no name.
        let Some(name) = tokens.last() else { continue };
        let outcome = match first.trim_end_matches(':') {
            "ok" => Outcome::Ok,
            "failed" => Outcome::Failed,
            "ignored" => Outcome::Ignored,
            _ => continue,
        };
        results.insert(name.to_string(), outcome);
    }
    results
}

/// Like `parse_run`, but per-test outcomes come from the libtest logfile
/// (immune to stray stdout); the stdout summary stays the cross-check.
/// With no logfile this is exactly `parse_run`.
pub fn parse_run_with_log(out: &str, log: Option<&str>, exit: &Exit) -> BinaryRun {
    let Some(log) = log else {
        return parse_run(out, exit);
    };
    let summary = lines(out)
        .filter_map(|l| l.strip_prefix("test result: "))
        .filter_map(parse_summary)
        .last();
    classify(parse_logfile(log), summary, exit)
}

/// Adds up every `test result:` line (used for `cargo test --doc`).
pub fn sum_summaries(out: &str) -> Summary {
    let mut total = Summary::default();
    for s in lines(out)
        .filter_map(|l| l.strip_prefix("test result: "))
        .filter_map(parse_summary)
    {
        total.passed += s.passed;
        total.failed += s.failed;
        total.ignored += s.ignored;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::Exit;

    const MIXED: &str = include_str!("../tests/fixtures/run_mixed.txt");

    #[test]
    fn mixed_output_parses_every_outcome() {
        let run = parse_run(MIXED, &Exit::Code(101));
        assert_eq!(run.status, BinaryStatus::Completed);
        assert_eq!(run.results.get("a::passes"), Some(&Outcome::Ok));
        assert_eq!(run.results.get("a::panics"), Some(&Outcome::Ok));
        assert_eq!(run.results.get("a::skipped"), Some(&Outcome::Ignored));
        assert_eq!(run.results.get("a::fails"), Some(&Outcome::Failed));
        assert_eq!(run.results.get("a::slow"), Some(&Outcome::Ok));
        assert_eq!(run.results.len(), 5);
        assert_eq!(
            run.summary,
            Some(Summary {
                passed: 3,
                failed: 1,
                ignored: 1
            })
        );
    }

    #[test]
    fn crlf_output_parses() {
        let run = parse_run(&MIXED.replace('\n', "\r\n"), &Exit::Code(101));
        assert_eq!(run.status, BinaryStatus::Completed);
        assert_eq!(run.results.len(), 5);
    }

    #[test]
    fn count_mismatch_is_a_parser_error() {
        let broken = MIXED.replace("test a::passes ... ok\n", "");
        assert!(matches!(
            parse_run(&broken, &Exit::Code(101)).status,
            BinaryStatus::ParserError(_)
        ));
    }

    #[test]
    fn missing_summary_is_classified_by_exit() {
        let partial = "\nrunning 2 tests\ntest a::passes ... ok\n";
        assert_eq!(
            parse_run(partial, &Exit::TimedOut).status,
            BinaryStatus::TimedOut
        );
        assert_eq!(
            parse_run(partial, &Exit::Abnormal(Some(11))).status,
            BinaryStatus::Crashed(Some(11))
        );
        let av = 0xC000_0005_u32 as i32;
        assert_eq!(
            parse_run(partial, &Exit::Code(av)).status,
            BinaryStatus::Crashed(Some(av))
        );
        assert!(matches!(
            parse_run(partial, &Exit::Code(1)).status,
            BinaryStatus::ParserError(_)
        ));
    }

    const INTERLEAVED: &str = concat!(
        "running 3 tests\n",
        "test a::one ... ok\n",
        "test a::two ... Crash reports in C:\\Tmp\\x:\n",
        "(none)\n",
        "test a::three ... ok\n",
        "\n",
        "test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.1s\n",
    );
    const CLEAN_LOG: &str = "ok a::one\nok a::two\nignored a::three\n";

    #[test]
    fn logfile_parses_every_outcome() {
        let log = "ok a::one\r\nfailed a::two\n\nignored a::three\nignored: benchmark; run in release ascii_lines\nbogus line\nok\n";
        let m = parse_logfile(log);
        assert_eq!(m.get("a::one"), Some(&Outcome::Ok));
        assert_eq!(m.get("a::two"), Some(&Outcome::Failed));
        assert_eq!(m.get("a::three"), Some(&Outcome::Ignored));
        assert_eq!(m.get("ascii_lines"), Some(&Outcome::Ignored));
        assert_eq!(m.len(), 4);
    }

    #[test]
    fn interleaved_stdout_does_not_break_logfile_results() {
        let run = parse_run_with_log(INTERLEAVED, Some(CLEAN_LOG), &Exit::Code(0));
        assert_eq!(run.status, BinaryStatus::Completed);
        assert_eq!(run.results.len(), 3);
        assert_eq!(run.results.get("a::two"), Some(&Outcome::Ok));
        // The stdout parser alone is fooled by the same output.
        assert!(matches!(
            parse_run(INTERLEAVED, &Exit::Code(0)).status,
            BinaryStatus::ParserError(_)
        ));
    }

    #[test]
    fn logfile_summary_mismatch_is_a_parser_error() {
        let log = "ok a::one\nignored a::three\n";
        assert!(matches!(
            parse_run_with_log(INTERLEAVED, Some(log), &Exit::Code(0)).status,
            BinaryStatus::ParserError(_)
        ));
    }

    #[test]
    fn missing_logfile_falls_back_to_stdout() {
        let a = parse_run_with_log(MIXED, None, &Exit::Code(101));
        let b = parse_run(MIXED, &Exit::Code(101));
        assert_eq!(a, b);
    }

    #[test]
    fn logfile_without_summary_is_classified_by_exit() {
        let partial = "running 2 tests\n";
        let log = "ok a::one\n";
        assert_eq!(
            parse_run_with_log(partial, Some(log), &Exit::TimedOut).status,
            BinaryStatus::TimedOut
        );
        assert_eq!(
            parse_run_with_log(partial, Some(log), &Exit::Abnormal(Some(11))).status,
            BinaryStatus::Crashed(Some(11))
        );
        let av = 0xC000_0005_u32 as i32;
        assert_eq!(
            parse_run_with_log(partial, Some(log), &Exit::Code(av)).status,
            BinaryStatus::Crashed(Some(av))
        );
        assert!(matches!(
            parse_run_with_log(partial, Some(log), &Exit::Code(1)).status,
            BinaryStatus::ParserError(_)
        ));
    }

    #[test]
    fn sums_every_summary_line() {
        let doc = "   Doc-tests a\n\nrunning 1 test\ntest src/lib.rs - f (line 3) ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s\n   Doc-tests b\n\ntest result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.1s\n";
        assert_eq!(
            sum_summaries(doc),
            Summary {
                passed: 3,
                failed: 0,
                ignored: 1
            }
        );
    }

    #[test]
    fn main_thread_runner_output_parses_like_libtest() {
        let out = include_str!("../tests/fixtures/macos_events_run.txt");
        let log = include_str!("../tests/fixtures/macos_events_log.txt");
        let run = parse_run_with_log(out, Some(log), &Exit::Code(0));
        assert_eq!(
            run.results.get("smoke::runner_runs_on_the_main_thread"),
            Some(&Outcome::Ok)
        );
        let s = run.summary.expect("summary");
        assert_eq!((s.passed, s.failed, s.ignored), (1, 0, 0));
    }
}
