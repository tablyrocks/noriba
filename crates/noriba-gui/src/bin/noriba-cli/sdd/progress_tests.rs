use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::test_support::ScriptedRunner;
use std::fs;

const OK: fn() -> CliOutput = || CliOutput {
    code: 0,
    stdout: String::new(),
    stderr: String::new(),
};

fn runner() -> ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput> {
    ScriptedRunner::new(|_, _| OK())
}

fn failing_runner() -> ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput> {
    ScriptedRunner::new(|_, _| CliOutput {
        code: 1,
        stdout: String::new(),
        stderr: "noriba is not answering".to_string(),
    })
}

/// A scratch folder named `name` under a temp dir.
fn dir_named(name: &str) -> (tempfile::TempDir, SddDir) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join(name);
    fs::create_dir(&p).unwrap();
    let d = SddDir::open(&p).unwrap();
    (t, d)
}

fn dir() -> (tempfile::TempDir, SddDir) {
    dir_named("demo-plan")
}

fn stored(d: &SddDir) -> String {
    d.read(FILE).unwrap().unwrap_or_default()
}

/// The stdin of the last `list set` call.
fn last_rows(r: &ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput>) -> String {
    r.calls()
        .last()
        .expect("a list set call")
        .1
        .clone()
        .unwrap()
}

const URL: &str = "https://github.com/tablyrocks/noriba/pull/386#issuecomment-1";

#[test]
fn plan_stores_the_rows_with_the_two_fixed_rows_and_renders_them() {
    let (_t, d) = dir();
    let r = runner();
    let (code, err) = plan(&r, &d, "Task 1: demo one\n\nTask 2: demo two\n");
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        stored(&d),
        "Task 1: demo one\ttodo\t\t\n\
         Task 2: demo two\ttodo\t\t\n\
         Final whole-branch review\ttodo\t\t\n\
         Finish\ttodo\t\t\n"
    );
    let calls = r.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].0,
        [
            "list",
            "set",
            "--display-only",
            "--title",
            "SDD demo-plan",
            "-"
        ]
    );
    assert_eq!(
        last_rows(&r),
        "⬜ Task 1: demo one\n⬜ Task 2: demo two\n⬜ Final whole-branch review\n⬜ Finish\n"
    );
}

#[test]
fn plan_keeps_backticks_dollars_and_quotes_and_strips_tabs() {
    let (_t, d) = dir();
    let r = runner();
    let (code, _) = plan(
        &r,
        &d,
        "Task 1: CLI `--display-only` $HOME \"q\" 'a'\nTask 2: ta\tbbed\r\n",
    );
    assert_eq!(code, 0);
    assert_eq!(
        last_rows(&r),
        "⬜ Task 1: CLI `--display-only` $HOME \"q\" 'a'\n⬜ Task 2: tabbed\n⬜ Final whole-branch review\n⬜ Finish\n"
    );
}

#[test]
fn plan_with_no_label_is_a_usage_error_and_stores_nothing() {
    let (_t, d) = dir();
    let r = runner();
    let (code, err) = plan(&r, &d, "\n  \n\t\n");
    assert_eq!(code, 2);
    assert!(err.contains("no task label"), "{err}");
    assert_eq!(d.read(FILE).unwrap(), None);
    assert!(r.calls().is_empty());
}

#[test]
fn a_201_char_label_is_refused_and_nothing_is_written() {
    let (_t, d) = dir();
    let r = runner();
    let (code, err) = plan(&r, &d, &format!("Task 1: ok\n{}\n", "x".repeat(201)));
    assert_eq!(code, 2);
    assert!(err.contains("row 2") || err.contains("label"), "{err}");
    assert_eq!(d.read(FILE).unwrap(), None);
    assert!(r.calls().is_empty());
}

#[test]
fn the_whole_row_label_counts_the_mark_toward_200() {
    // `⬜ ` + 198 = 200 fits; 199 does not.
    let (_t, d) = dir();
    assert_eq!(plan(&runner(), &d, &"x".repeat(198)).0, 0);
    let (_t2, d2) = dir();
    assert_eq!(plan(&runner(), &d2, &"x".repeat(199)).0, 2);
}

#[test]
fn a_label_with_a_control_character_is_refused() {
    let (_t, d) = dir();
    let (code, _) = plan(&runner(), &d, "Task 1: a\u{1b}[31mred\n");
    assert_eq!(code, 2);
    assert_eq!(d.read(FILE).unwrap(), None);
}

#[test]
fn at_most_200_rows_so_198_tasks_fit_and_199_do_not() {
    let many = |n: usize| {
        (1..=n)
            .map(|i| format!("Task {i}: t\n"))
            .collect::<String>()
    };
    let (_t, d) = dir();
    assert_eq!(plan(&runner(), &d, &many(198)).0, 0);
    let (_t2, d2) = dir();
    let (code, err) = plan(&runner(), &d2, &many(199));
    assert_eq!(code, 2);
    assert!(err.contains("too many"), "{err}");
}

#[test]
fn the_title_is_cut_to_60_chars_not_bytes() {
    let (_t, d) = dir_named(&"あ".repeat(70));
    let r = runner();
    assert_eq!(plan(&r, &d, "Task 1: x\n").0, 0);
    let title = r.calls()[0].0[4].clone();
    assert_eq!(title.chars().count(), 60);
    assert!(title.starts_with("SDD あ"), "{title}");
}

#[test]
fn a_list_set_failure_is_a_note_and_the_exit_stays_0() {
    let (_t, d) = dir();
    let (code, err) = plan(&failing_runner(), &d, "Task 1: x\n");
    assert_eq!(code, 0);
    assert!(
        err.contains("list set") && err.contains("not answering"),
        "{err}"
    );
    // The rows were stored all the same.
    assert!(stored(&d).starts_with("Task 1: x\ttodo"));
}

fn planned() -> (tempfile::TempDir, SddDir) {
    let (t, d) = dir();
    assert_eq!(
        plan(&runner(), &d, "Task 1: demo one\nTask 2: demo two\n").0,
        0
    );
    (t, d)
}

#[test]
fn each_state_renders_its_row() {
    let (_t, d) = planned();
    let r = runner();
    assert_eq!(
        progress(
            &r,
            &d,
            1,
            &SddState::Work("Stage 1 review, round 2".into()),
            None,
            None
        )
        .0,
        0
    );
    assert_eq!(
        progress(
            &r,
            &d,
            2,
            &SddState::Stopped,
            None,
            Some("needs a decision")
        )
        .0,
        0
    );
    assert_eq!(progress(&r, &d, 3, &SddState::Done, None, None).0, 0);
    assert_eq!(
        last_rows(&r),
        "🔄 Task 1: demo one — Stage 1 review, round 2\n\
         ⛔ Task 2: demo two — stopped: needs a decision\n\
         ✅ Final whole-branch review\n\
         ⬜ Finish\n"
    );
    assert_eq!(
        r.calls().last().unwrap().0,
        [
            "list",
            "set",
            "--display-only",
            "--title",
            "SDD demo-plan",
            "-"
        ]
    );
}

#[test]
fn a_done_row_with_a_url_opens_it_and_without_one_has_no_tab() {
    let (_t, d) = planned();
    let r = runner();
    assert_eq!(progress(&r, &d, 1, &SddState::Done, Some(URL), None).0, 0);
    assert_eq!(progress(&r, &d, 2, &SddState::Done, None, None).0, 0);
    let rows = last_rows(&r);
    let lines: Vec<&str> = rows.lines().collect();
    assert_eq!(lines[0], format!("✅ Task 1: demo one\t{URL}"));
    assert_eq!(lines[1], "✅ Task 2: demo two");
    assert!(!lines[1].contains('\t'));
    assert!(stored(&d).starts_with(&format!("Task 1: demo one\tdone\t{URL}\t\n")));
}

#[test]
fn going_back_to_work_drops_the_url_and_the_reason() {
    let (_t, d) = planned();
    let r = runner();
    progress(&r, &d, 1, &SddState::Done, Some(URL), None);
    progress(&r, &d, 1, &SddState::Work("worker".into()), None, None);
    assert!(stored(&d).starts_with("Task 1: demo one\twork:worker\t\t\n"));
    assert!(last_rows(&r).starts_with("🔄 Task 1: demo one — worker\n"));
}

#[test]
fn a_stopped_row_without_a_reason_says_only_stopped() {
    let (_t, d) = planned();
    let r = runner();
    progress(&r, &d, 1, &SddState::Stopped, None, None);
    assert!(last_rows(&r).starts_with("⛔ Task 1: demo one — stopped\n"));
}

#[test]
fn a_row_number_out_of_range_is_refused() {
    let (_t, d) = planned();
    let r = runner();
    let (code, err) = progress(&r, &d, 5, &SddState::Done, None, None);
    assert_eq!(code, 2);
    assert!(err.contains("4 rows") || err.contains("1 to 4"), "{err}");
    assert!(r.calls().is_empty());
}

#[test]
fn progress_before_plan_says_to_run_plan_first() {
    let (_t, d) = dir();
    let (code, err) = progress(&runner(), &d, 1, &SddState::Done, None, None);
    assert_eq!(code, 1);
    assert!(err.contains("sdd plan"), "{err}");
}

#[test]
fn a_bad_url_label_or_reason_is_refused_before_anything_is_stored() {
    let (_t, d) = planned();
    let before = stored(&d);
    let r = runner();
    for (state, url, reason) in [
        (SddState::Done, Some("javascript:alert(1)"), None),
        (SddState::Done, Some("not a url"), None),
        (SddState::Work("x".repeat(300)), None, None),
        (SddState::Stopped, None, Some("a\nb")),
        (SddState::Stopped, None, Some("")),
    ] {
        let (code, err) = progress(&r, &d, 1, &state, url, reason);
        assert_eq!(code, 2, "{state:?} {url:?} {reason:?}: {err}");
        assert_eq!(stored(&d), before);
    }
    assert!(r.calls().is_empty());
}

#[test]
fn a_list_set_failure_on_progress_keeps_the_update_and_exits_0() {
    let (_t, d) = planned();
    let (code, err) = progress(&failing_runner(), &d, 1, &SddState::Done, None, None);
    assert_eq!(code, 0);
    assert!(err.contains("list set"), "{err}");
    assert!(stored(&d).starts_with("Task 1: demo one\tdone"));
}

#[test]
fn two_updates_through_the_lock_both_land() {
    let (t, d) = planned();
    let path = d.path().to_path_buf();
    drop(d);
    std::thread::scope(|s| {
        for n in [1usize, 2] {
            let path = path.clone();
            s.spawn(move || {
                let d = SddDir::open(&path).unwrap();
                for round in 0..20 {
                    let state = if round % 2 == 0 {
                        SddState::Work(format!("r{round}"))
                    } else {
                        SddState::Done
                    };
                    assert_eq!(progress(&runner(), &d, n, &state, None, None).0, 0);
                }
            });
        }
    });
    let d = SddDir::open(&path).unwrap();
    let text = stored(&d);
    // Row 1 and row 2 each ended on `done` (round 19); neither update was lost.
    assert!(text.contains("Task 1: demo one\tdone"), "{text}");
    assert!(text.contains("Task 2: demo two\tdone"), "{text}");
    assert!(!path.join("sdd.lock").exists());
    drop(t);
}

#[test]
fn a_folder_name_that_is_not_a_valid_title_falls_back_to_sdd() {
    assert_eq!(title_from_name("demo-plan"), "SDD demo-plan");
    assert_eq!(title_from_name("bad\u{7}name"), "SDD");
    assert_eq!(title_from_name(""), "SDD");
    // A zero-width character is hidden text too.
    assert_eq!(title_from_name("a\u{200b}b"), "SDD");
}

#[test]
fn the_state_words_round_trip_through_the_shared_parser() {
    for s in [
        SddState::Todo,
        SddState::Done,
        SddState::Stopped,
        SddState::Work("worker".to_string()),
    ] {
        assert_eq!(SddState::from_word(&s.word()), Some(s));
    }
    // The stricter rule: a stage is trimmed and not empty.
    assert_eq!(SddState::from_word("work:"), None);
    assert_eq!(SddState::from_word("work:  "), None);
    assert_eq!(
        SddState::from_word("work: review "),
        Some(SddState::Work("review".to_string()))
    );
    assert_eq!(SddState::from_word("nonsense"), None);
}

#[test]
fn a_stored_row_with_a_blank_stage_is_corrupt() {
    let (_t, d) = dir();
    d.replace(FILE, "Task 1\twork:  \t\t\n").unwrap();
    let (code, err) = progress(&runner(), &d, 1, &SddState::Done, None, None);
    assert_eq!(code, 1);
    assert!(err.contains("not a progress row"), "{err}");
}
