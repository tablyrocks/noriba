//! The demo presentation as the controller drives it (#370, spec section 5.8).

use super::*;
use crate::demo::present::{INTRO_MD, LIST_TITLE, progress_rows, section_for};

fn display_calls(ran: &Ran) -> Vec<(&Vec<String>, &Option<String>)> {
    ran.calls
        .iter()
        .zip(&ran.stdins)
        .filter(|(a, _)| matches!(a.first().map(String::as_str), Some("list" | "view")))
        .collect()
}

fn list_sets(ran: &Ran) -> Vec<String> {
    display_calls(ran)
        .into_iter()
        .filter(|(a, _)| a[0] == "list")
        .map(|(_, stdin)| stdin.clone().expect("rows on stdin"))
        .collect()
}

#[test]
fn a_demo_starts_with_view_open_and_the_first_list() {
    let ran = run_demo(World::new(), good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    let shown = display_calls(&ran);
    let intro = ran.dir.join("intro.md").display().to_string();
    assert_eq!(shown[0].0, &["view", "open", intro.as_str()]);
    assert_eq!(
        shown[1].0,
        &["list", "set", "--title", LIST_TITLE, "--display-only", "-"]
    );
    assert_eq!(
        shown[1].1.as_deref(),
        Some(progress_rows(Some(0), &[]).as_str())
    );
    // Both come before the first terminal is opened.
    let first_open = ran
        .calls
        .iter()
        .position(|a| a[..2] == ["terminal", "open"]);
    let last_start = ran.calls.iter().position(|a| a[..2] == ["list", "set"]);
    assert!(last_start < first_open, "{:?}", ran.calls);
    assert_eq!(ran.file("intro.md"), INTRO_MD);
}

#[test]
fn every_step_sets_the_list_then_finds_the_section_then_pauses() {
    let ran = run_demo(World::new(), good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    let mut want = vec!["view open".to_string(), "list set".to_string()];
    for step in StepName::ALL {
        want.push("list set".to_string());
        if section_for(step).is_some() {
            want.push("view find".to_string());
        }
        want.push("sleep".to_string());
    }
    want.push("list set".to_string());
    assert_eq!(ran.trace, want);
    // The section is passed as one argument.
    let finds: Vec<&Vec<String>> = ran.calls_of("view find");
    let headings: Vec<&str> = StepName::ALL
        .iter()
        .filter_map(|s| section_for(*s))
        .collect();
    assert_eq!(finds.len(), headings.len());
    for (find, heading) in finds.iter().zip(headings) {
        assert_eq!(find.as_slice(), ["view", "find", heading]);
    }
}

#[test]
fn the_list_of_each_step_marks_the_steps_so_far() {
    let ran = run_demo(World::new(), good_replies());
    let sets = list_sets(&ran);
    // Start, 12 steps, finish.
    assert_eq!(sets.len(), 14);
    let mut results = Vec::new();
    for (i, step) in StepName::ALL.iter().enumerate() {
        assert_eq!(sets[i + 1], progress_rows(Some(i), &results), "step {i}");
        results.push(crate::demo::scenario::StepResult {
            name: *step,
            ok: true,
            ms: 0,
            detail: String::new(),
        });
    }
}

#[test]
fn a_passed_run_ends_with_every_row_done_before_cleanup() {
    let ran = run_demo(World::new(), good_replies());
    let last = list_sets(&ran).pop().unwrap();
    assert_eq!(last.split('\n').count(), 12);
    assert!(last.split('\n').all(|r| r.starts_with("[x] ")), "{last}");
}

#[test]
fn a_failed_run_ends_with_the_failed_row_before_cleanup() {
    let ran = run_demo(World::new(), vec![]);
    assert!(ran.exited(1), "{}", ran.out);
    let rows = list_sets(&ran).pop().unwrap();
    let marks: Vec<&str> = rows.split('\n').map(|r| &r[..4]).collect();
    assert_eq!(&marks[..3], ["[x] ", "[x] ", "[!] "]);
    assert!(marks[3..].iter().all(|m| *m == "[ ] "), "{rows}");
    // The final list is drawn before the cleanup closes the worker.
    let last_list = ran.calls.iter().rposition(|a| a[..2] == ["list", "set"]);
    let first_close = ran
        .calls
        .iter()
        .position(|a| a[..2] == ["terminal", "close"]);
    assert!(last_list < first_close, "{:?}", ran.calls);
}

#[test]
fn check_mode_makes_no_display_call_at_all() {
    let ran = run_check(World::new(), good_replies());
    assert!(ran.exited(0), "{}", ran.out);
    assert!(display_calls(&ran).is_empty(), "{:?}", ran.calls);
    assert!(ran.sleeps.is_empty());
    assert_eq!(ran.file("intro.md"), "");
    assert!(!ran.dir.join("intro.md").exists());
}

#[test]
fn a_failing_display_call_never_fails_the_run_and_is_logged() {
    for what in ["list set", "view open", "view find"] {
        let mut world = World::new();
        world.display_fails = Some(what);
        let ran = run_demo(world, good_replies());
        assert!(ran.exited(0), "{what}: {}", ran.out);
        let result = ran.result();
        assert!(result.ok, "{what}");
        assert!(result.steps.iter().all(|s| s.ok), "{what}");
        let log = ran.file("controller.log");
        assert!(
            log.contains(&format!("display: {what} failed: {what}: noriba said no")),
            "{what}: {log}"
        );
        // One clean line: nothing of the failure's control characters or second line.
        assert!(!log.contains('\x1b'), "{log}");
        assert!(!log.contains("second line"), "{log}");
        // The other display calls still happen: one failure stops none of them.
        let count = |w: &str| ran.trace.iter().filter(|t| *t == w).count();
        assert_eq!(count("view open"), 1, "{what}");
        assert_eq!(count("list set"), 14, "{what}");
        assert_eq!(count("view find"), 6, "{what}");
    }
}

#[test]
fn an_intro_that_cannot_be_written_is_logged_and_the_run_goes_on() {
    let (tx, rx) = inbox_of(good_replies());
    let hook: Box<dyn FnOnce() + Send> = Box::new(move || {
        let _ = tx.send(InputEvent::Enter);
    });
    // A directory where intro.md belongs: create_new fails.
    let ran = run_core(
        World::new(),
        rx,
        false,
        |dir| std::fs::create_dir(dir.path().join("intro.md")).unwrap(),
        Some(hook),
    );
    assert!(ran.exited(0), "{}", ran.out);
    assert!(
        ran.file("controller.log")
            .contains("display: intro.md failed:")
    );
    assert!(ran.calls_of("view open").is_empty());
}
