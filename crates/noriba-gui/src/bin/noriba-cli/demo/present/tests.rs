use super::*;

fn result(step: StepName, ok: bool) -> StepResult {
    StepResult {
        name: step,
        ok,
        ms: 1,
        detail: String::new(),
    }
}

fn passed(n: usize) -> Vec<StepResult> {
    StepName::ALL[..n]
        .iter()
        .map(|s| result(*s, true))
        .collect()
}

/// The marker (first four characters) of each row.
fn markers(rows: &str) -> Vec<&str> {
    rows.split('\n').map(|r| &r[..4]).collect()
}

fn repeat(marker: &str, n: usize) -> Vec<&str> {
    vec![marker; n]
}

#[test]
fn before_the_run_the_first_row_is_current() {
    let rows = progress_rows(Some(0), &[]);
    let mut want = vec!["[>] "];
    want.extend(repeat("[ ] ", 11));
    assert_eq!(markers(&rows), want);
}

#[test]
fn mid_run_shows_passed_current_and_waiting_rows() {
    let rows = progress_rows(Some(3), &passed(3));
    let mut want = repeat("[x] ", 3);
    want.push("[>] ");
    want.extend(repeat("[ ] ", 8));
    assert_eq!(markers(&rows), want);
}

#[test]
fn a_failed_final_list_marks_the_failed_row() {
    let mut results = passed(2);
    results.push(result(StepName::WorkerReady1, false));
    let rows = progress_rows(None, &results);
    let mut want = repeat("[x] ", 2);
    want.push("[!] ");
    want.extend(repeat("[ ] ", 9));
    assert_eq!(markers(&rows), want);
}

#[test]
fn a_passed_final_list_is_all_done() {
    let rows = progress_rows(None, &passed(12));
    assert_eq!(markers(&rows), repeat("[x] ", 12));
}

#[test]
fn rows_have_no_tab_no_control_char_and_short_ascii_labels() {
    let mut failed = passed(5);
    failed.push(result(StepName::CloseReviewer1, false));
    for rows in [
        progress_rows(Some(0), &[]),
        progress_rows(Some(4), &passed(4)),
        progress_rows(None, &failed),
        progress_rows(None, &passed(12)),
    ] {
        assert_eq!(rows.split('\n').count(), 12);
        for row in rows.split('\n') {
            assert!(!row.contains('\t'), "{row:?}");
            assert!(row.chars().all(|c| !c.is_control()), "{row:?}");
            assert!(row.is_ascii(), "{row:?}");
            assert!(row.len() > 4, "{row:?}");
            assert!(row[4..].len() <= 60, "{row:?}");
        }
    }
    for step in StepName::ALL {
        let label = step_label(step);
        assert!(!label.is_empty() && label.len() <= 60 && label.is_ascii());
    }
}

#[test]
fn the_wait_labels_name_the_attempt() {
    assert!(step_label(StepName::WorkerReady1).contains("attempt 1"));
    assert!(step_label(StepName::WorkerReady2).contains("attempt 2"));
}

fn headings() -> Vec<&'static str> {
    INTRO_MD
        .lines()
        .filter_map(|l| l.strip_prefix("## "))
        .collect()
}

#[test]
fn every_section_for_heading_is_in_the_intro() {
    let found = headings();
    for step in StepName::ALL {
        if let Some(h) = section_for(step) {
            assert!(found.contains(&h), "{h:?} is not a heading of intro.md");
            assert!(!h.contains('\n') && h.trim() == h);
            // `view find` lands on the first folded match, so the heading
            // text must occur exactly once in the page, as the viewer folds it.
            let folded = noriba_viewer::find::fold(INTRO_MD);
            assert_eq!(
                folded.matches(&noriba_viewer::find::fold(h)).count(),
                1,
                "{h:?}"
            );
        }
    }
}

#[test]
fn every_intro_heading_is_reachable_from_a_step() {
    let reached: Vec<&str> = StepName::ALL
        .iter()
        .filter_map(|s| section_for(*s))
        .collect();
    for h in headings() {
        assert!(reached.contains(&h), "no step opens {h:?}");
    }
    for step in [
        StepName::OpenWorker,
        StepName::SendTask,
        StepName::WorkerReady1,
        StepName::OpenReviewer1,
        StepName::CloseReviewer1,
        StepName::CloseAll,
    ] {
        assert!(section_for(step).is_some(), "{step:?}");
    }
}

#[test]
fn the_intro_says_nothing_about_transport_or_crypto() {
    let text = INTRO_MD.to_lowercase();
    for banned in [
        "mdns", "tcp", "cpace", "encrypt", "udp", "argon2", "aead", "hmac",
    ] {
        assert!(!text.contains(banned), "intro.md mentions {banned}");
    }
    // `port` only as a whole word (a network port); "report" is fine.
    let words = text.split(|c: char| !c.is_alphanumeric());
    assert!(!words.clone().any(|w| w == "port" || w == "ports"));
    assert!(!INTRO_MD.contains('\t'));
}

#[test]
fn the_intro_is_a_short_english_page() {
    assert!(
        INTRO_MD.lines().count() <= 120,
        "{}",
        INTRO_MD.lines().count()
    );
    assert!(INTRO_MD.lines().count() >= 40);
}
