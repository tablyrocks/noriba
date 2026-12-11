use super::*;
use crate::demo::scenario::StepName;
use serde_json::json;

fn step(name: StepName, ok: bool, ms: u64, detail: &str) -> StepResult {
    StepResult {
        name,
        ok,
        ms,
        detail: detail.to_string(),
    }
}

fn passing() -> Vec<StepResult> {
    StepName::ALL
        .iter()
        .enumerate()
        .map(|(i, n)| step(*n, true, i as u64 + 1, "fine"))
        .collect()
}

/// Steps 1 and 2 pass, step 3 fails.
fn failing_at_3() -> Vec<StepResult> {
    vec![
        step(StepName::OpenWorker, true, 40, "tid-w"),
        step(StepName::SendTask, true, 5, "sent"),
        step(StepName::WorkerReady1, false, 30000, "timed out\x1b[31m"),
    ]
}

fn build(mode: Mode, steps: &[StepResult], error: Option<&str>, dir: Option<&Path>) -> RunResult {
    RunResult::new(mode, steps, Duration::from_millis(1234), error, dir)
}

fn json_of(mode: Mode, steps: &[StepResult], error: Option<&str>, dir: Option<&Path>) -> Value {
    result_json(&build(mode, steps, error, dir))
}

// --- result_json ---

#[test]
fn every_key_is_present_with_the_right_type() {
    let v = json_of(
        Mode::Check,
        &failing_at_3(),
        None,
        Some(Path::new("/tmp/run")),
    );
    let o = v.as_object().expect("an object");
    let mut keys: Vec<_> = o.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "elapsed_ms",
            "error",
            "mode",
            "noriba_cli",
            "ok",
            "os",
            "run_dir",
            "schema",
            "steps"
        ]
    );
    assert_eq!(v["schema"], json!(1));
    assert!(v["ok"].is_boolean());
    assert_eq!(v["mode"], json!("check"));
    assert_eq!(v["noriba_cli"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(v["os"], json!(std::env::consts::OS));
    assert_eq!(v["elapsed_ms"], json!(1234u64));
    assert!(v["steps"].is_array());
    assert!(v["error"].is_null());
    assert!(v["run_dir"].is_string());
}

#[test]
fn demo_mode_is_written_as_demo() {
    assert_eq!(json_of(Mode::Demo, &passing(), None, None)["mode"], "demo");
}

#[test]
fn ok_is_true_only_when_every_step_passed_and_there_is_no_error() {
    assert_eq!(json_of(Mode::Check, &passing(), None, None)["ok"], true);
    assert_eq!(
        json_of(Mode::Check, &failing_at_3(), None, None)["ok"],
        false
    );
    assert_eq!(
        json_of(Mode::Check, &passing(), Some("cleanup failed"), None)["ok"],
        false
    );
}

#[test]
fn an_empty_step_list_is_never_ok() {
    assert_eq!(json_of(Mode::Check, &[], None, None)["ok"], false);
}

#[test]
fn error_is_the_text_or_null() {
    let v = json_of(Mode::Check, &passing(), Some("boom"), None);
    assert_eq!(v["error"], json!("boom"));
}

#[test]
fn run_dir_is_null_without_a_path_and_the_path_with_one_on_a_failed_run() {
    assert!(json_of(Mode::Check, &failing_at_3(), None, None)["run_dir"].is_null());
    let v = json_of(
        Mode::Check,
        &failing_at_3(),
        None,
        Some(Path::new("/tmp/run")),
    );
    assert_eq!(v["run_dir"], json!("/tmp/run"));
}

#[test]
fn run_dir_is_kept_only_when_the_run_did_not_pass() {
    let dir = Path::new("/tmp/run");
    // Passing: the directory is removed, so it is not recorded.
    assert_eq!(
        build(Mode::Check, &passing(), None, Some(dir)).run_dir,
        None
    );
    // Each way of not passing keeps it.
    for r in [
        build(Mode::Check, &failing_at_3(), None, Some(dir)),
        build(Mode::Check, &passing(), Some("cleanup"), Some(dir)),
        build(Mode::Check, &[], None, Some(dir)),
    ] {
        assert_eq!(r.run_dir.as_deref(), Some("/tmp/run"));
    }
}

#[test]
fn the_verdict_is_decided_once_in_new_and_written_as_it_is() {
    assert!(build(Mode::Check, &passing(), None, None).ok);
    assert!(!build(Mode::Check, &failing_at_3(), None, None).ok);
    assert!(!build(Mode::Check, &passing(), Some("e"), None).ok);
    assert!(!build(Mode::Check, &[], None, None).ok);
    let r = build(Mode::Check, &failing_at_3(), None, None);
    assert_eq!(result_json(&r)["ok"], json!(r.ok));
}

#[test]
fn a_result_whose_ok_disagrees_with_its_steps_is_written_as_it_is() {
    // result_json holds no second rule: it writes what the model says.
    let mut r = build(Mode::Check, &failing_at_3(), None, None);
    r.ok = true;
    assert_eq!(result_json(&r)["ok"], json!(true));
    let mut r = build(Mode::Check, &passing(), None, None);
    r.ok = false;
    assert_eq!(result_json(&r)["ok"], json!(false));
}

#[test]
fn steps_carry_the_spec_names_and_their_fields() {
    let v = json_of(Mode::Check, &passing(), None, None);
    let steps = v["steps"].as_array().unwrap();
    let names: Vec<_> = steps.iter().map(|s| s["name"].as_str().unwrap()).collect();
    let spec: Vec<_> = StepName::ALL.iter().map(|n| n.as_str()).collect();
    assert_eq!(names, spec);
    assert_eq!(steps[0]["name"], "open-worker");
    assert_eq!(steps[11]["name"], "close-again");
    let first = steps[0].as_object().unwrap();
    assert_eq!(first.len(), 4);
    assert_eq!(first["ok"], true);
    assert_eq!(first["ms"], json!(1u64));
    assert_eq!(first["detail"], "fine");
}

// --- summary ---

#[test]
fn an_all_pass_summary_has_one_line_per_step_and_a_pass_line() {
    let text = summary(&build(Mode::Check, &passing(), None, None));
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 13, "{text}");
    assert_eq!(lines[0], "  ok      open-worker  1 ms");
    assert_eq!(lines[11], "  ok      close-again  12 ms");
    assert_eq!(lines[12], "PASS");
}

#[test]
fn a_run_that_failed_at_step_3_shows_the_detail_without_the_escape_and_ends_in_fail() {
    let text = summary(&build(Mode::Check, &failing_at_3(), None, None));
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "  ok      open-worker  40 ms",
            "  ok      send-task  5 ms",
            "  FAILED  worker-ready-1  timed out[31m",
            "FAIL",
        ]
    );
    assert!(!text.contains('\x1b'));
}

#[test]
fn a_long_multi_line_detail_is_cut_to_one_short_line() {
    let long = format!("first\nsecond {}", "x".repeat(500));
    let steps = vec![step(StepName::OpenWorker, false, 1, &long)];
    let text = summary(&build(Mode::Check, &steps, None, None));
    assert_eq!(text.lines().count(), 2, "{text}");
    let line = text.lines().next().unwrap();
    let detail = line.strip_prefix("  FAILED  open-worker  ").expect(line);
    assert_eq!(detail, "first…", "cut after the first line");
    let one_line = vec![step(StepName::OpenWorker, false, 1, &"y".repeat(500))];
    let text = summary(&build(Mode::Check, &one_line, None, None));
    let detail = text
        .lines()
        .next()
        .unwrap()
        .strip_prefix("  FAILED  open-worker  ")
        .unwrap();
    assert_eq!(
        detail,
        format!("{}…", "y".repeat(200)),
        "cut at 200 columns"
    );
}

#[test]
fn an_empty_summary_is_a_fail() {
    assert_eq!(
        summary(&build(Mode::Check, &[], None, None)).trim_end(),
        "FAIL"
    );
}

#[test]
fn a_summary_of_a_parsed_result_follows_its_ok_not_its_steps() {
    // Twelve passing steps and an error: ok is false, so the last line is FAIL.
    let r = build(Mode::Check, &passing(), Some("cleanup failed"), None);
    let parsed = parse_result(&result_json(&r).to_string()).unwrap();
    let text = summary(&parsed);
    assert_eq!(text.lines().last(), Some("FAIL"), "{text}");
    assert!(text.contains("  error   cleanup failed"), "{text}");
    // ok is read as written: a tampered true prints PASS.
    let mut v = result_json(&r);
    v["ok"] = json!(true);
    let text = summary(&parse_result(&v.to_string()).unwrap());
    assert_eq!(text.lines().last(), Some("PASS"), "{text}");
}

#[test]
fn the_name_and_the_error_of_a_parsed_result_print_as_one_clean_line_each() {
    let mut v = json_of(
        Mode::Check,
        &failing_at_3(),
        Some("bad\x1b[2J\nsecond"),
        None,
    );
    v["steps"][0]["name"] = json!("evil\x1b]0;x\x07\nname");
    let text = summary(&parse_result(&v.to_string()).unwrap());
    assert!(!text.contains('\x1b') && !text.contains('\x07'), "{text:?}");
    // 3 steps + the error line + FAIL: a newline in a name or error adds none.
    assert_eq!(text.lines().count(), 5, "{text:?}");
    let first = text.lines().next().unwrap();
    assert!(first.starts_with("  ok      evil"), "{first:?}");
    assert!(
        first.ends_with("…  40 ms"),
        "cut after the first line: {first:?}"
    );
    let error = text.lines().find(|l| l.starts_with("  error")).unwrap();
    assert!(error.ends_with('…'), "cut after the first line: {error:?}");
}

// --- parse_result ---

fn round_trip(steps: &[StepResult], error: Option<&str>) -> RunResult {
    let v = json_of(Mode::Demo, steps, error, Some(Path::new("/r")));
    parse_result(&v.to_string()).expect("parses")
}

#[test]
fn a_parsed_result_equals_the_one_that_was_written() {
    for (steps, error) in [(passing(), None), (failing_at_3(), Some("boom"))] {
        let built = build(Mode::Demo, &steps, error, Some(Path::new("/r")));
        assert_eq!(parse_result(&result_json(&built).to_string()), Ok(built));
    }
}

#[test]
fn a_passing_result_round_trips() {
    let r = round_trip(&passing(), None);
    assert!(r.ok);
    assert_eq!(r.run_dir, None, "a passing run keeps no directory");
    assert_eq!(r.mode, Mode::Demo);
    assert_eq!(r.elapsed_ms, 1234);
    assert_eq!(r.steps.len(), 12);
    assert_eq!(
        r.steps[0],
        StepRecord {
            name: "open-worker".into(),
            ok: true,
            ms: 1,
            detail: "fine".into()
        }
    );
    assert_eq!(r.error, None);
}

#[test]
fn a_failing_result_round_trips() {
    let r = round_trip(&failing_at_3(), Some("boom"));
    assert!(!r.ok);
    assert_eq!(r.steps.len(), 3);
    assert!(!r.steps[2].ok);
    assert_eq!(r.steps[2].detail, "timed out\x1b[31m");
    assert_eq!(r.error.as_deref(), Some("boom"));
    assert_eq!(r.run_dir.as_deref(), Some("/r"));
}

#[test]
fn a_null_run_dir_parses_as_none() {
    let v = json_of(Mode::Check, &failing_at_3(), None, None);
    assert_eq!(parse_result(&v.to_string()).unwrap().run_dir, None);
}

#[test]
fn ok_is_read_as_written_not_recomputed() {
    let mut v = json_of(Mode::Check, &failing_at_3(), None, None);
    v["ok"] = json!(true);
    assert!(parse_result(&v.to_string()).unwrap().ok);
}

fn valid() -> Value {
    json_of(Mode::Check, &passing(), None, None)
}

#[test]
fn another_schema_is_refused_and_named() {
    let mut v = valid();
    v["schema"] = json!(2);
    let e = parse_result(&v.to_string()).unwrap_err();
    assert!(e.contains('2'), "{e}");
    assert!(e.contains("schema"), "{e}");
    v["schema"] = json!(0);
    let e = parse_result(&v.to_string()).unwrap_err();
    assert!(e.contains("schema 0"), "{e}");
}

#[test]
fn a_missing_field_is_refused() {
    for key in [
        "schema",
        "ok",
        "mode",
        "elapsed_ms",
        "steps",
        "error",
        "run_dir",
    ] {
        let mut v = valid();
        v.as_object_mut().unwrap().remove(key);
        assert!(parse_result(&v.to_string()).is_err(), "missing {key}");
    }
}

#[test]
fn a_mistyped_field_is_refused() {
    for (key, bad) in [
        ("schema", json!("1")),
        ("schema", json!(1.5)),
        ("schema", json!(-1)),
        ("ok", json!("yes")),
        ("mode", json!(1)),
        ("elapsed_ms", json!("1")),
        ("elapsed_ms", json!(-1)),
        ("steps", json!({})),
        ("error", json!(5)),
        ("run_dir", json!(5)),
    ] {
        let mut v = valid();
        v[key] = bad;
        assert!(parse_result(&v.to_string()).is_err(), "mistyped {key}");
    }
}

#[test]
fn a_negative_or_fractional_schema_is_a_number_of_the_wrong_kind() {
    for bad in [json!(-1), json!(1.5)] {
        let mut v = valid();
        v["schema"] = bad;
        let e = parse_result(&v.to_string()).unwrap_err();
        assert!(e.contains("non-negative integer"), "{e}");
    }
}

#[test]
fn a_mistyped_step_field_is_refused() {
    for key in ["name", "ok", "ms", "detail"] {
        let mut v = valid();
        v["steps"][2][key] = json!([]);
        let e = parse_result(&v.to_string()).unwrap_err();
        assert!(e.starts_with("step 3: ") && e.contains(key), "{e}");
        let mut v = valid();
        v["steps"][2].as_object_mut().unwrap().remove(key);
        let e = parse_result(&v.to_string()).unwrap_err();
        assert!(e.starts_with("step 3: ") && e.contains(key), "{e}");
    }
}

#[test]
fn a_step_that_is_not_an_object_is_refused_with_its_number() {
    let mut v = valid();
    v["steps"][4] = json!(7);
    let e = parse_result(&v.to_string()).unwrap_err();
    assert!(e.starts_with("step 5: "), "{e}");
}

#[test]
fn an_unknown_mode_is_refused() {
    let mut v = valid();
    v["mode"] = json!("other");
    assert!(parse_result(&v.to_string()).is_err());
}

#[test]
fn an_extra_key_is_ignored() {
    let mut v = valid();
    v["future"] = json!({"a": 1});
    v["steps"][0]["extra"] = json!(true);
    assert!(parse_result(&v.to_string()).is_ok());
}

#[test]
fn text_that_is_not_json_or_not_an_object_is_refused() {
    for text in ["", "not json", "[]", "null", "3", "\"s\""] {
        assert!(parse_result(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_truncated_document_never_panics() {
    let text = valid().to_string();
    for end in 0..text.len() {
        if text.is_char_boundary(end) {
            assert!(parse_result(&text[..end]).is_err(), "cut at {end}");
        }
    }
}

#[test]
fn a_long_name_and_a_long_error_are_cut_at_their_caps() {
    let mut v = json_of(Mode::Check, &failing_at_3(), Some(&"e".repeat(300)), None);
    v["steps"][0]["name"] = json!("n".repeat(60));
    let text = summary(&parse_result(&v.to_string()).unwrap());
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[0], format!("  ok      {}…  40 ms", "n".repeat(40)));
    assert_eq!(lines[3], format!("  error   {}…", "e".repeat(200)));
}
