use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::test_support::ScriptedRunner;
use crate::sdd::{handoff, progress};
use std::cell::RefCell;
use std::fs;

const TID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

fn out(code: i32, stdout: &str, stderr: &str) -> CliOutput {
    CliOutput {
        code,
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    }
}

fn dir() -> (tempfile::TempDir, SddDir) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("plan");
    fs::create_dir(&p).unwrap();
    let d = SddDir::open(&p).unwrap();
    (t, d)
}

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|s| s.to_string()).collect()
}

fn launch() -> Vec<String> {
    argv(&["claude", "--model", "x y", "$(rm -rf)"])
}

fn req<'a>(launch: &'a [String]) -> OpenReq<'a> {
    OpenReq {
        role: "worker",
        desc: None,
        item: None,
        stage: None,
        handoff: None,
        fresh: false,
        launch,
    }
}

/// `terminal open` answers with `TID`, `msg send` with `send_code`, `list set` ok.
fn runner(send: i32) -> ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput> {
    ScriptedRunner::new(move |args, _| match args[0].as_str() {
        "terminal" => out(0, &format!("{TID}\n"), ""),
        "msg" => out(send, "", if send == 0 { "" } else { "boom" }),
        _ => out(0, "", ""),
    })
}

fn msg_calls(
    r: &ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput>,
) -> Vec<(Vec<String>, Option<String>)> {
    r.calls().into_iter().filter(|c| c.0[0] == "msg").collect()
}

#[test]
fn open_runs_the_exact_terminal_open_argv_and_prints_the_tid() {
    let (_t, d) = dir();
    let l = launch();
    let r = runner(0);
    let mut q = req(&l);
    q.desc = Some("Task 1 worker");
    let o = open(&r, &d, &q, "do the thing");
    assert_eq!(
        (o.code, o.stdout.as_str(), o.stderr.as_str()),
        (0, &*format!("{TID}\n"), "")
    );
    let calls = r.calls();
    assert_eq!(
        calls[0].0,
        argv(&[
            "terminal",
            "open",
            "--role",
            "worker",
            "--desc",
            "Task 1 worker",
            "--background",
            "--",
            "claude",
            "--model",
            "x y",
            "$(rm -rf)"
        ])
    );
    assert_eq!(calls[0].1, None);
    assert_eq!(
        calls[1],
        (
            argv(&["msg", "send", TID, "-"]),
            Some("do the thing".to_string())
        )
    );
    assert_eq!(calls.len(), 2);
    assert_eq!(
        d.registered().unwrap(),
        vec![(TID.to_string(), "worker".to_string())]
    );
}

#[test]
fn open_without_a_desc_has_neither_desc_nor_close_on_exit_nor_shell() {
    let (_t, d) = dir();
    let l = launch();
    let r = runner(0);
    open(&r, &d, &req(&l), "m");
    let a = &r.calls()[0].0;
    for flag in ["--desc", "--close-on-exit", "--shell"] {
        assert!(!a.contains(&flag.to_string()), "{a:?}");
    }
}

#[test]
fn open_registers_and_records_the_baseline_before_it_sends() {
    let (t, d) = dir();
    let h = t.path().join("h.md");
    fs::write(&h, "old").unwrap();
    let l = launch();
    let seen = RefCell::new(None);
    let dp = d.path().to_path_buf();
    let r = ScriptedRunner::new(|args, _| match args[0].as_str() {
        "terminal" => out(0, &format!("{TID}\n"), ""),
        _ => {
            *seen.borrow_mut() = Some((
                fs::read_to_string(dp.join("terminals.txt")).unwrap_or_default(),
                fs::read_to_string(dp.join("handoffs.tsv")).unwrap_or_default(),
            ));
            out(0, "", "")
        }
    });
    let mut q = req(&l);
    q.handoff = Some(&h);
    assert_eq!(open(&r, &d, &q, "m").code, 0);
    let (terminals, tsv) = seen.borrow().clone().expect("the send ran");
    assert_eq!(terminals, format!("{TID} worker\n"));
    assert!(tsv.starts_with(h.to_str().unwrap()), "{tsv}");
    assert!(tsv.contains("\t3\t"), "{tsv}");
}

#[test]
fn without_a_handoff_no_baseline_file_is_written() {
    let (_t, d) = dir();
    let l = launch();
    open(&runner(0), &d, &req(&l), "m");
    assert_eq!(d.read(handoff::FILE).unwrap(), None);
}

#[test]
fn fresh_moves_an_existing_handoff_to_the_first_free_number() {
    let (t, d) = dir();
    let h = t.path().join("h.md");
    let l = launch();
    let mut q = req(&l);
    q.handoff = Some(&h);
    q.fresh = true;
    // No file yet: nothing is moved.
    open(&runner(0), &d, &q, "m");
    assert!(!h.exists() && !t.path().join("h.md.1").exists());
    fs::write(&h, "round one").unwrap();
    open(&runner(0), &d, &q, "m");
    assert!(!h.exists());
    assert_eq!(
        fs::read_to_string(t.path().join("h.md.1")).unwrap(),
        "round one"
    );
    fs::write(&h, "round two").unwrap();
    open(&runner(0), &d, &q, "m");
    assert_eq!(
        fs::read_to_string(t.path().join("h.md.1")).unwrap(),
        "round one"
    );
    assert_eq!(
        fs::read_to_string(t.path().join("h.md.2")).unwrap(),
        "round two"
    );
    // The baseline is that of the file after the move: missing.
    let rows = d.read(handoff::FILE).unwrap().unwrap();
    assert!(rows.contains("\t0\t\t"), "{rows}");
}

#[test]
fn without_fresh_an_existing_handoff_stays_and_is_the_baseline() {
    let (t, d) = dir();
    let h = t.path().join("h.md");
    fs::write(&h, "kept").unwrap();
    let l = launch();
    let mut q = req(&l);
    q.handoff = Some(&h);
    open(&runner(0), &d, &q, "m");
    assert_eq!(fs::read_to_string(&h).unwrap(), "kept");
    assert!(d.read(handoff::FILE).unwrap().unwrap().contains("\t4\t"));
}

#[test]
fn a_failed_send_is_exit_5_with_the_tid_and_no_second_send() {
    let (_t, d) = dir();
    let l = launch();
    let r = runner(1);
    let o = open(&r, &d, &req(&l), "secret body");
    assert_eq!(o.code, 5);
    assert_eq!(o.stdout, format!("{TID}\n"));
    assert!(
        o.stderr.contains("send failed") || o.stderr.contains("not sent"),
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains(TID), "{}", o.stderr);
    assert!(!o.stderr.contains("secret body"));
    assert_eq!(msg_calls(&r).len(), 1);
    assert_eq!(d.registered().unwrap().len(), 1);
}

#[test]
fn an_uncertain_send_is_also_exit_5_and_not_resent() {
    let (_t, d) = dir();
    let l = launch();
    let r = runner(3);
    let o = open(&r, &d, &req(&l), "m");
    assert_eq!(o.code, 5);
    assert_eq!(o.stdout, format!("{TID}\n"));
    assert_eq!(msg_calls(&r).len(), 1);
}

#[test]
fn a_failed_open_is_exit_1_and_registers_nothing() {
    let (_t, d) = dir();
    let l = launch();
    let r = ScriptedRunner::new(|_, _| out(1, "", "terminal open: no such role"));
    let o = open(&r, &d, &req(&l), "m");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert!(o.stderr.contains("no such role"), "{}", o.stderr);
    assert_eq!(d.registered().unwrap(), vec![]);
    assert_eq!(d.read("terminals.txt").unwrap(), None);
    assert_eq!(r.calls().len(), 1, "no send after a failed open");
}

#[test]
fn an_open_that_prints_no_id_is_a_failure() {
    let (_t, d) = dir();
    let l = launch();
    let r = ScriptedRunner::new(|_, _| out(0, "hello\n", ""));
    assert_eq!(open(&r, &d, &req(&l), "m").code, 1);
    assert_eq!(d.read("terminals.txt").unwrap(), None);
}

#[test]
fn item_sets_the_progress_row_after_the_send() {
    let (_t, d) = dir();
    progress::plan(&runner(0), &d, "Task 1: a\nTask 2: b\n");
    let l = launch();
    let r = runner(0);
    let mut q = req(&l);
    q.item = Some(2);
    q.stage = Some("worker");
    let o = open(&r, &d, &q, "m");
    assert_eq!(o.code, 0, "{}", o.stderr);
    let stored = d.read(progress::FILE).unwrap().unwrap();
    assert!(stored.contains("Task 2: b\twork:worker\t"), "{stored}");
    let kinds: Vec<String> = r.calls().iter().map(|c| c.0[0].clone()).collect();
    assert_eq!(kinds, ["terminal", "msg", "list"]);
}

#[test]
fn a_progress_failure_is_a_note_and_the_open_still_succeeds() {
    let (_t, d) = dir();
    // No sdd plan was run, so there is no list to update.
    let l = launch();
    let mut q = req(&l);
    q.item = Some(1);
    q.stage = Some("worker");
    let o = open(&runner(0), &d, &q, "m");
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, format!("{TID}\n"));
    assert!(o.stderr.contains("sdd plan"), "{}", o.stderr);
}

#[test]
fn a_failed_send_skips_the_progress_row() {
    let (_t, d) = dir();
    progress::plan(&runner(0), &d, "Task 1: a\n");
    let l = launch();
    let mut q = req(&l);
    q.item = Some(1);
    q.stage = Some("worker");
    let r = runner(1);
    assert_eq!(open(&r, &d, &q, "m").code, 5);
    assert!(
        d.read(progress::FILE)
            .unwrap()
            .unwrap()
            .contains("\ttodo\t")
    );
}

#[test]
fn send_records_the_baseline_again_and_sends() {
    let (t, d) = dir();
    let h = t.path().join("h.md");
    fs::write(&h, "round one findings").unwrap();
    let r = runner(0);
    assert_eq!(send(&r, &d, TID, Some(&h), "fix it").code, 0);
    fs::write(&h, "round one findings\nround two").unwrap();
    let r2 = runner(0);
    let o = send(&r2, &d, TID, Some(&h), "fix it again");
    assert_eq!((o.code, o.stdout.as_str(), o.stderr.as_str()), (0, "", ""));
    let rows = d.read(handoff::FILE).unwrap().unwrap();
    assert_eq!(rows.lines().count(), 1, "{rows}");
    assert!(rows.contains(&format!("\t{}\t", "round one findings\nround two".len())));
    assert_eq!(
        msg_calls(&r2),
        vec![(
            argv(&["msg", "send", TID, "-"]),
            Some("fix it again".to_string())
        )]
    );
}

#[test]
fn send_without_a_handoff_writes_no_baseline() {
    let (_t, d) = dir();
    assert_eq!(send(&runner(0), &d, TID, None, "m").code, 0);
    assert_eq!(d.read(handoff::FILE).unwrap(), None);
}

#[test]
fn send_exit_codes_are_0_1_and_3() {
    let (_t, d) = dir();
    for (child, want) in [(0, 0), (1, 1), (2, 1), (3, 3), (-1, 1)] {
        let r = runner(child);
        let o = send(&r, &d, TID, None, "m");
        assert_eq!(o.code, want, "child {child}");
        assert_eq!(msg_calls(&r).len(), 1, "never resent");
        if want != 0 {
            assert!(!o.stderr.is_empty());
        }
    }
}

#[test]
fn send_refuses_a_non_uuid_tid_without_spawning() {
    let (_t, d) = dir();
    let r = runner(0);
    let o = send(&r, &d, "--all", None, "m");
    assert_eq!(o.code, 1);
    assert!(r.calls().is_empty());
}

#[test]
fn send_does_not_send_when_the_baseline_cannot_be_recorded() {
    let (t, d) = dir();
    d.replace(handoff::FILE, "garbage\n").unwrap();
    let r = runner(0);
    let o = send(&r, &d, TID, Some(&t.path().join("h.md")), "m");
    assert_eq!(o.code, 1);
    assert!(r.calls().is_empty());
}

/// `terminal open` answers with `TID`; `terminal close` with `close`; anything else is a test failure.
fn closing_runner(
    close: CliOutput,
) -> ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput> {
    ScriptedRunner::new(move |args, _| match (args[0].as_str(), args[1].as_str()) {
        ("terminal", "open") => out(0, &format!("{TID}\n"), ""),
        ("terminal", "close") => close.clone(),
        _ => panic!("unexpected call: {args:?}"),
    })
}

/// `register` fails: `terminals.txt` is a directory.
fn unregisterable() -> (tempfile::TempDir, SddDir) {
    let (t, d) = dir();
    fs::create_dir(d.path().join("terminals.txt")).unwrap();
    (t, d)
}

#[test]
fn a_register_failure_closes_the_tab_before_any_message_and_exits_1() {
    let (_t, d) = unregisterable();
    let l = launch();
    let r = closing_runner(out(0, "", ""));
    let o = open(&r, &d, &req(&l), "m");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert!(o.stderr.contains("closed again"), "{}", o.stderr);
    let calls = r.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[1].0, argv(&["terminal", "close", TID]));
    assert!(msg_calls(&r).is_empty());
}

#[test]
fn a_register_failure_with_a_failed_close_keeps_the_tid_and_the_hint() {
    let (_t, d) = unregisterable();
    let l = launch();
    let r = closing_runner(out(1, "", "close refused"));
    let o = open(&r, &d, &req(&l), "m");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, format!("{TID}\n"));
    assert!(o.stderr.contains("close refused"), "{}", o.stderr);
    assert!(
        o.stderr
            .contains(&format!("noriba-cli terminal close {TID}")),
        "{}",
        o.stderr
    );
    assert_eq!(r.calls()[1].0, argv(&["terminal", "close", TID]));
    assert!(msg_calls(&r).is_empty());
}

#[test]
fn a_corrupt_baseline_store_makes_open_spawn_nothing() {
    let (t, d) = dir();
    d.replace(handoff::FILE, "garbage\n").unwrap();
    let l = launch();
    let h = t.path().join("h.md");
    let mut q = req(&l);
    q.handoff = Some(&h);
    let r = runner(0);
    let o = open(&r, &d, &q, "m");
    assert_eq!(o.code, 1);
    assert!(r.calls().is_empty());
    assert_eq!(d.read("terminals.txt").unwrap(), None);
}
