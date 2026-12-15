use super::*;
use crate::sdd::handoff;
use std::fs;

pub(super) const PREFIX: &str = "Status: DONE";
pub(super) const TID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

fn baseline_of(content: &str) -> Baseline {
    Baseline {
        file: "f".into(),
        len: content.len() as u64,
        hash: handoff::hash_hex(content.as_bytes()),
        time: 0,
    }
}

// ---- new_status_line ------------------------------------------------------

#[test]
fn appended_status_line_is_found_after_a_baseline_and_the_old_one_is_ignored() {
    let old = "Status: DONE - old\nnotes\n";
    let b = baseline_of(old);
    assert_eq!(new_status_line(Some(&b), old, PREFIX), None);
    let now = format!("{old}more\nStatus: DONE - new\n");
    assert_eq!(
        new_status_line(Some(&b), &now, PREFIX),
        Some("Status: DONE - new".to_string())
    );
}

#[test]
fn a_replaced_file_is_searched_whole() {
    let b = baseline_of("old findings\n");
    let now = "Status: DONE - fresh\nbody\n";
    assert_eq!(
        new_status_line(Some(&b), now, PREFIX),
        Some("Status: DONE - fresh".to_string())
    );
    // Same length, other content: still a replacement.
    let b = baseline_of("Status: XXXX - a\n");
    assert_eq!(
        new_status_line(Some(&b), "Status: DONE - a\n", PREFIX),
        Some("Status: DONE - a".to_string())
    );
}

#[test]
fn no_baseline_searches_the_whole_file_and_the_last_match_wins() {
    let c = "Status: DONE - first\nx\nStatus: DONE - second\n";
    assert_eq!(
        new_status_line(None, c, PREFIX),
        Some("Status: DONE - second".to_string())
    );
    assert_eq!(new_status_line(None, "", PREFIX), None);
}

#[test]
fn an_empty_baseline_means_the_whole_file() {
    let b = baseline_of("");
    assert_eq!(
        new_status_line(Some(&b), "Status: DONE - x\n", PREFIX),
        Some("Status: DONE - x".to_string())
    );
}

#[test]
fn a_prefix_in_the_middle_of_a_line_does_not_match() {
    assert_eq!(
        new_status_line(None, "see Status: DONE - x here\n  Status: DONE\n", PREFIX),
        None
    );
}

#[test]
fn text_glued_to_an_unterminated_baseline_line_is_not_a_line_start() {
    let old = "no newline at the end";
    let b = baseline_of(old);
    let glued = format!("{old}Status: DONE - x\n");
    assert_eq!(new_status_line(Some(&b), &glued, PREFIX), None);
    let next = format!("{old}\nStatus: DONE - x\n");
    assert_eq!(
        new_status_line(Some(&b), &next, PREFIX),
        Some("Status: DONE - x".to_string())
    );
}

#[test]
fn a_carriage_return_is_not_part_of_the_status_line() {
    assert_eq!(
        new_status_line(None, "Status: DONE - x\r\n", PREFIX),
        Some("Status: DONE - x".to_string())
    );
}

#[test]
fn a_baseline_is_compared_on_raw_bytes_so_a_bad_byte_does_not_revive_an_old_status_line() {
    let t = tempfile::tempdir().unwrap();
    let d = SddDir::open(t.path()).unwrap();
    let f = &t.path().join("r.md");
    let mut old = vec![0xff, b'\n'];
    old.extend_from_slice(b"Status: DONE - old\n");
    fs::write(f, &old).unwrap();
    handoff::record_baseline(&d, f).unwrap();
    let text = fs::read_to_string(t.path().join("handoffs.tsv")).unwrap();
    let b = handoff::parse(&text).unwrap().remove(0);
    // Unchanged, then a non-status line appended: no Done.
    assert_eq!(new_status_line(Some(&b), &old, PREFIX), None);
    let mut more = old.clone();
    more.extend_from_slice(b"just notes\n");
    assert_eq!(new_status_line(Some(&b), &more, PREFIX), None);
    // A new status line appended: Done with the new line, not the old one.
    more.extend_from_slice(b"Status: DONE - new\n");
    assert_eq!(
        new_status_line(Some(&b), &more, PREFIX),
        Some("Status: DONE - new".to_string())
    );
}

#[test]
fn a_non_utf8_byte_in_the_handoff_file_does_not_hide_a_status_line() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("r.md");
    let mut bytes = vec![0xff, 0xfe, b'\n'];
    bytes.extend_from_slice(b"Status: DONE - x\n");
    fs::write(&f, &bytes).unwrap();
    let Probe::File { content, .. } = read_file(&f) else {
        panic!("not a file probe");
    };
    assert_eq!(
        new_status_line(None, content.expect("read"), PREFIX),
        Some("Status: DONE - x".to_string())
    );
    // UTF-16 (a PowerShell 5 `>` file) still never matches.
    let utf16: Vec<u8> = "Status: DONE - x\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&f, utf16).unwrap();
    let Probe::File { content, .. } = read_file(&f) else {
        panic!("not a file probe");
    };
    assert_eq!(new_status_line(None, content.unwrap(), PREFIX), None);
}

// ---- the step function ----------------------------------------------------

struct T {
    t0: Instant,
}

impl T {
    fn new() -> T {
        T { t0: Instant::now() }
    }
    fn at(&self, secs: u64) -> Instant {
        self.t0 + Duration::from_secs(secs)
    }
    fn state(&self, idle_min: u64, max_min: Option<u64>, b: Option<Baseline>) -> WaitState {
        WaitState::new(
            Config {
                prefix: PREFIX.into(),
                idle: Duration::from_secs(idle_min * 60),
                max: max_min.map(|m| Duration::from_secs(m * 60)),
            },
            b,
            self.t0,
        )
    }
}

fn file(content: &str) -> Probe {
    Probe::File {
        content: Some(content.as_bytes().to_vec()),
        len: content.len() as u64,
        mtime: None,
    }
}

fn screen(text: &str) -> Probe {
    Probe::Screen(ScreenRead::Text(text.to_string()))
}

/// One peek that found no tab and the `msg list` that goes with it.
fn missing_check(s: &mut WaitState, now: Instant, listed: Result<bool, String>) -> Verdict {
    let v = s.step(now, Probe::Screen(ScreenRead::NotFound));
    assert_eq!(v, Verdict::Continue, "a peek alone never ends the wait");
    s.step(now, Probe::List(listed))
}

#[test]
fn done_when_the_status_line_is_appended_after_the_baseline() {
    let t = T::new();
    let old = "Status: DONE - old\n";
    let mut s = t.state(10, None, Some(baseline_of(old)));
    assert_eq!(s.step(t.at(5), file(old)), Verdict::Continue);
    let now = format!("{old}Status: DONE - new\n");
    assert_eq!(
        s.step(t.at(10), file(&now)),
        Verdict::Done("Status: DONE - new".into())
    );
}

#[test]
fn an_old_status_line_alone_never_finishes_the_wait() {
    let t = T::new();
    let old = "Status: DONE - old\n";
    let mut s = t.state(10, None, Some(baseline_of(old)));
    for i in 1..=5 {
        assert_eq!(s.step(t.at(i * 5), file(old)), Verdict::Continue);
    }
}

#[test]
fn a_replaced_findings_file_finishes_the_wait() {
    let t = T::new();
    let mut s = t.state(10, None, Some(baseline_of("previous round findings\n")));
    assert_eq!(
        s.step(t.at(5), file("Status: DONE - round 2\nbody\n")),
        Verdict::Done("Status: DONE - round 2".into())
    );
}

#[test]
fn a_missing_file_is_no_status_line_yet() {
    let t = T::new();
    let mut s = t.state(10, None, None);
    let p = Probe::File {
        content: None,
        len: 0,
        mtime: None,
    };
    assert_eq!(s.step(t.at(5), p), Verdict::Continue);
}

#[test]
fn idle_stall_reports_the_last_20_lines_of_the_screen() {
    let t = T::new();
    let mut s = t.state(10, None, None);
    let lines: String = (1..=30).map(|i| format!("line {i}\n")).collect();
    assert_eq!(s.step(t.at(0), screen(&lines)), Verdict::Continue);
    assert_eq!(s.step(t.at(5), file("")), Verdict::Continue);
    assert_eq!(s.step(t.at(599), screen(&lines)), Verdict::Continue);
    let Verdict::Stalled {
        reason, last_lines, ..
    } = s.step(t.at(600), screen(&lines))
    else {
        panic!("not stalled");
    };
    assert!(reason.contains("10 minutes"), "{reason}");
    let last = last_lines.expect("the screen was read");
    let got: Vec<&str> = last.lines().collect();
    assert_eq!(got.len(), 20, "{last}");
    assert_eq!(got[0], "line 11");
    assert_eq!(got[19], "line 30");
}

#[test]
fn an_idle_stall_without_a_readable_screen_has_no_last_lines() {
    let t = T::new();
    let mut s = t.state(1, None, None);
    assert_eq!(s.step(t.at(0), file("")), Verdict::Continue);
    let Verdict::Stalled { last_lines, .. } = s.step(t.at(60), file("")) else {
        panic!("not stalled");
    };
    assert_eq!(last_lines, None);
}

#[test]
fn screen_changes_keep_it_alive_past_the_idle_limit() {
    let t = T::new();
    let mut s = t.state(10, None, None);
    assert_eq!(s.step(t.at(0), screen("a\n")), Verdict::Continue);
    assert_eq!(s.step(t.at(300), screen("b\n")), Verdict::Continue);
    assert_eq!(s.step(t.at(540), screen("c\n")), Verdict::Continue);
    // 11 minutes in, but the last change was at 9: alive.
    assert_eq!(s.step(t.at(660), screen("c\n")), Verdict::Continue);
    // 10 minutes after the last change: stalled.
    assert!(matches!(
        s.step(t.at(1140), screen("c\n")),
        Verdict::Stalled { .. }
    ));
}

#[test]
fn a_file_growing_or_touched_keeps_it_alive() {
    let t = T::new();
    let mut s = t.state(10, None, None);
    let grow = |n: usize| Probe::File {
        content: Some(vec![b'x'; n]),
        len: n as u64,
        mtime: None,
    };
    assert_eq!(s.step(t.at(5), grow(1)), Verdict::Continue);
    assert_eq!(s.step(t.at(500), grow(2)), Verdict::Continue);
    assert_eq!(s.step(t.at(1000), grow(2)), Verdict::Continue);
    // Same length, new mtime.
    let touched = Probe::File {
        content: Some(b"xx".to_vec()),
        len: 2,
        mtime: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(9)),
    };
    assert_eq!(s.step(t.at(1050), touched), Verdict::Continue);
    assert_eq!(s.step(t.at(1500), grow(2)), Verdict::Continue);
}

#[test]
fn max_minutes_stalls_despite_activity() {
    let t = T::new();
    let mut s = t.state(10, Some(30), None);
    for m in 0..30 {
        let v = s.step(t.at(m * 60), screen(&format!("frame {m}\n")));
        assert_eq!(v, Verdict::Continue, "minute {m}");
    }
    let Verdict::Stalled {
        reason, last_lines, ..
    } = s.step(t.at(30 * 60), screen("frame x\n"))
    else {
        panic!("not stalled");
    };
    assert!(reason.contains("--max-minutes"), "{reason}");
    assert!(reason.contains("30"), "{reason}");
    assert!(last_lines.is_some());
}

#[test]
fn a_tab_without_a_screen_is_judged_by_the_file_alone() {
    let t = T::new();
    let mut s = t.state(2, None, None);
    let no = || Probe::Screen(ScreenRead::NoScreen);
    assert_eq!(s.step(t.at(0), file("")), Verdict::Continue);
    assert_eq!(s.step(t.at(0), no()), Verdict::Continue);
    // The file grows: activity at 60 s.
    assert_eq!(s.step(t.at(60), file("a")), Verdict::Continue);
    // Peeks that are refused never count as activity ...
    assert_eq!(s.step(t.at(150), no()), Verdict::Continue);
    // ... nor as the tab being gone: the idle rule of the file decides.
    let Verdict::Stalled { last_lines, .. } = s.step(t.at(180), no()) else {
        panic!("a refused peek must leave the file idle rule in force");
    };
    assert_eq!(last_lines, None);
}

#[test]
fn gone_after_two_not_found_and_not_listed_checks() {
    let t = T::new();
    let mut s = t.state(10, None, None);
    assert_eq!(missing_check(&mut s, t.at(0), Ok(false)), Verdict::Continue);
    assert_eq!(missing_check(&mut s, t.at(60), Ok(false)), Verdict::Gone);
}

#[test]
fn a_tab_still_listed_is_not_gone_and_resets_the_streak() {
    let t = T::new();
    let mut s = t.state(10, None, None);
    assert_eq!(missing_check(&mut s, t.at(0), Ok(false)), Verdict::Continue);
    assert_eq!(missing_check(&mut s, t.at(60), Ok(true)), Verdict::Continue);
    assert_eq!(
        missing_check(&mut s, t.at(120), Ok(false)),
        Verdict::Continue
    );
    assert_eq!(missing_check(&mut s, t.at(180), Ok(false)), Verdict::Gone);
}

#[test]
fn a_readable_screen_resets_the_gone_streak() {
    let t = T::new();
    let mut s = t.state(10, None, None);
    assert_eq!(missing_check(&mut s, t.at(0), Ok(false)), Verdict::Continue);
    assert_eq!(s.step(t.at(60), screen("back\n")), Verdict::Continue);
    assert_eq!(
        missing_check(&mut s, t.at(120), Ok(false)),
        Verdict::Continue
    );
}

#[test]
fn a_msg_list_failure_is_no_information_and_resets_nothing() {
    let t = T::new();
    let mut s = t.state(100, None, None);
    for i in 0..6 {
        let v = missing_check(&mut s, t.at(i * 60), Err("no messaging".into()));
        assert_eq!(v, Verdict::Continue, "check {i}");
    }
    // The failures neither counted nor reset: one clean check, then another.
    let mut s = t.state(100, None, None);
    assert_eq!(missing_check(&mut s, t.at(0), Ok(false)), Verdict::Continue);
    assert_eq!(
        missing_check(&mut s, t.at(60), Err("down".into())),
        Verdict::Continue
    );
    assert_eq!(missing_check(&mut s, t.at(120), Ok(false)), Verdict::Gone);
}

#[test]
fn a_failed_peek_is_not_gone_and_resets_nothing() {
    let t = T::new();
    let mut s = t.state(100, None, None);
    for i in 0..6 {
        let v = s.step(
            t.at(i * 60),
            Probe::Screen(ScreenRead::Failed("ipc timeout".into())),
        );
        assert_eq!(v, Verdict::Continue);
    }
    let mut s = t.state(100, None, None);
    assert_eq!(missing_check(&mut s, t.at(0), Ok(false)), Verdict::Continue);
    let v = s.step(
        t.at(60),
        Probe::Screen(ScreenRead::Failed("ipc timeout".into())),
    );
    assert_eq!(v, Verdict::Continue);
    assert_eq!(missing_check(&mut s, t.at(120), Ok(false)), Verdict::Gone);
}

#[test]
fn done_wins_over_a_gone_tab() {
    // A worker that writes its status and exits is done, not gone.
    let t = T::new();
    let mut s = t.state(10, None, None);
    assert_eq!(missing_check(&mut s, t.at(0), Ok(false)), Verdict::Continue);
    assert_eq!(
        s.step(t.at(5), file("Status: DONE - x\n")),
        Verdict::Done("Status: DONE - x".into())
    );
}

#[test]
fn a_failed_peek_reason_is_kept_for_the_stall_and_a_readable_screen_supersedes_it() {
    let t = T::new();
    let why = "noriba-cli: this noriba does not support `terminal peek` (update noriba)";
    let mut s = t.state(1, None, None);
    s.step(t.at(0), Probe::Screen(ScreenRead::Failed(why.into())));
    let Verdict::Stalled {
        last_lines,
        screen_failure,
        ..
    } = s.step(t.at(60), file(""))
    else {
        panic!("not stalled");
    };
    assert_eq!(last_lines, None);
    assert_eq!(screen_failure.as_deref(), Some(why));
    // A later readable screen replaces the failure.
    let mut s = t.state(1, None, None);
    s.step(t.at(0), Probe::Screen(ScreenRead::Failed(why.into())));
    s.step(t.at(10), screen("hello\n"));
    let Verdict::Stalled {
        last_lines,
        screen_failure,
        ..
    } = s.step(t.at(70), file(""))
    else {
        panic!("not stalled");
    };
    assert_eq!(last_lines.as_deref(), Some("hello"));
    assert_eq!(screen_failure, None);
}

#[test]
fn a_failure_is_forgotten_when_the_screen_is_refused_or_gone_later() {
    let t = T::new();
    for later in [ScreenRead::NoScreen, ScreenRead::NotFound] {
        let mut s = t.state(1, None, None);
        s.step(
            t.at(0),
            Probe::Screen(ScreenRead::Failed("update noriba".into())),
        );
        s.step(t.at(10), Probe::Screen(later));
        let Verdict::Stalled { screen_failure, .. } = s.step(t.at(60), file("")) else {
            panic!("not stalled");
        };
        assert_eq!(screen_failure, None);
    }
}

// ---- peeked text: one reading of the child's answer ----------------------------

fn peek(code: i32, stdout: &str, stderr: &str) -> CliOutput {
    CliOutput {
        code,
        stdout: stdout.into(),
        stderr: stderr.into(),
    }
}

#[test]
fn peek_answers_are_classified() {
    assert_eq!(
        classify_peek(&peek(0, "a\nb\n", "")),
        ScreenRead::Text("a\nb\n".into())
    );
    assert_eq!(
        classify_peek(&peek(1, "", "noriba-cli: terminal not found: x\n")),
        ScreenRead::NotFound
    );
    assert_eq!(
        classify_peek(&peek(1, "", "terminal does not share its screen: x\n")),
        ScreenRead::NoScreen
    );
    assert_eq!(
        classify_peek(&peek(1, "", "terminal has no screen: x\n")),
        ScreenRead::NoScreen
    );
    assert_eq!(
        classify_peek(&peek(1, "", "timed out\n")),
        ScreenRead::Failed("timed out".into())
    );
    assert_eq!(
        classify_peek(&peek(-1, "", "")),
        ScreenRead::Failed("exit -1".into())
    );
}

#[test]
fn peeked_text_loses_control_and_invisible_format_characters() {
    let dirty = "ok\t1\x1b[31mred\x1b[0m\r\nbell\x07 c1\u{9b}x \u{202e}rtl\u{200b}z\x00\n";
    let ScreenRead::Text(t) = classify_peek(&peek(0, dirty, "")) else {
        panic!("not text");
    };
    assert_eq!(t, "ok\t1[31mred[0m\nbell c1x rtlz\n");
    assert!(t.chars().all(|c| c == '\n' || c == '\t' || !c.is_control()));
}

#[test]
fn the_printed_status_line_is_cleaned_but_matched_raw() {
    let outcome = outcome(
        Verdict::Done("Status: DONE\x1b[2K\u{202e}x\r".to_string()),
        TID,
    )
    .unwrap();
    assert_eq!(outcome.code, 0);
    assert_eq!(outcome.stdout, "Status: DONE[2Kx\n");
}
