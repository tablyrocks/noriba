use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::test_support::ScriptedRunner;
use std::cell::Cell;
use std::fs;

const A: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
const B: &str = "11111111-2222-4333-8444-555555555555";
const C: &str = "99999999-8888-4777-8666-555555555555";

fn out(code: i32, stderr: &str) -> CliOutput {
    CliOutput {
        code,
        stdout: String::new(),
        stderr: stderr.to_string(),
    }
}

fn dir() -> (tempfile::TempDir, SddDir) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("run");
    fs::create_dir(&p).unwrap();
    let d = SddDir::open(&p).unwrap();
    (t, d)
}

fn ids(d: &SddDir) -> Vec<String> {
    d.registered().unwrap().into_iter().map(|e| e.0).collect()
}

/// `terminal close <tid>` answers through `answer`.
fn runner(
    answer: impl Fn(&str) -> CliOutput,
) -> ScriptedRunner<impl Fn(&[String], Option<&str>) -> CliOutput> {
    ScriptedRunner::new(move |args, _| {
        assert_eq!(&args[..2], ["terminal", "close"]);
        answer(&args[2])
    })
}

#[test]
fn closed_tab_is_unregistered_and_exits_0() {
    let (_t, d) = dir();
    d.register(A, "worker").unwrap();
    d.register(B, "reviewer").unwrap();
    let r = runner(|_| out(0, ""));
    let o = close(&r, &d, &SddCloseTarget::Tid(A.into()));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(ids(&d), vec![B.to_string()]);
    assert!(o.stdout.contains(A), "{}", o.stdout);
    assert_eq!(r.calls().len(), 1);
}

#[test]
fn a_tab_that_is_already_gone_is_unregistered_and_exits_0() {
    let (_t, d) = dir();
    d.register(A, "worker").unwrap();
    let r = runner(|_| out(1, "noriba-cli: terminal not found\n"));
    let o = close(&r, &d, &SddCloseTarget::Tid(A.into()));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(ids(&d).is_empty());
}

#[test]
fn a_failed_close_keeps_the_entry_and_exits_1() {
    let (_t, d) = dir();
    d.register(A, "worker").unwrap();
    let r = runner(|_| out(1, "pipe broke\n"));
    let o = close(&r, &d, &SddCloseTarget::Tid(A.into()));
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stderr,
        format!("close failed: {A} (worker): pipe broke\n")
    );
    assert_eq!(ids(&d), vec![A.to_string()]);
}

#[test]
fn a_tid_not_in_the_registry_is_still_closed_and_exits_by_the_result() {
    let (_t, d) = dir();
    d.register(B, "worker").unwrap();
    let r = runner(|_| out(0, ""));
    assert_eq!(close(&r, &d, &SddCloseTarget::Tid(A.into())).code, 0);
    assert_eq!(r.calls().len(), 1);
    assert_eq!(ids(&d), vec![B.to_string()]);
    let r = runner(|_| out(1, "pipe broke"));
    let o = close(&r, &d, &SddCloseTarget::Tid(A.into()));
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains(A), "{}", o.stderr);
}

#[test]
fn all_with_a_mix_keeps_only_what_failed() {
    let (_t, d) = dir();
    d.register(A, "worker").unwrap();
    d.register(B, "reviewer").unwrap();
    d.register(C, "worker").unwrap();
    let r = runner(|tid| match tid {
        A => out(0, ""),
        B => out(1, "terminal not found"),
        _ => out(1, "stuck"),
    });
    let o = close(&r, &d, &SddCloseTarget::All);
    assert_eq!(o.code, 1);
    assert_eq!(o.stderr, format!("close failed: {C} (worker): stuck\n"));
    assert_eq!(ids(&d), vec![C.to_string()]);
    assert_eq!(r.calls().len(), 3);
}

#[test]
fn all_that_closes_everything_exits_0_with_an_empty_registry() {
    let (_t, d) = dir();
    d.register(A, "worker").unwrap();
    d.register(B, "reviewer").unwrap();
    let r = runner(|_| out(0, ""));
    let o = close(&r, &d, &SddCloseTarget::All);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(ids(&d).is_empty());
}

#[test]
fn all_on_an_empty_registry_exits_0_and_runs_nothing() {
    let (_t, d) = dir();
    let r = runner(|_| out(0, ""));
    assert_eq!(close(&r, &d, &SddCloseTarget::All).code, 0);
    assert!(r.calls().is_empty());
}

#[test]
fn the_lock_is_free_while_a_close_runs() {
    let (_t, d) = dir();
    d.register(A, "worker").unwrap();
    d.register(B, "reviewer").unwrap();
    let free = Cell::new(0);
    let r = runner(|_| {
        // `lock` waits seconds for a holder, so a held lock fails this.
        if d.lock().is_ok() {
            free.set(free.get() + 1);
        }
        out(0, "")
    });
    assert_eq!(close(&r, &d, &SddCloseTarget::All).code, 0);
    assert_eq!(free.get(), 2);
}
