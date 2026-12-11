use super::*;

const ID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

fn task(t: &str) -> DemoRequest {
    DemoRequest::Task {
        task: t.to_string(),
    }
}

fn fix(t: &str, round: u32) -> DemoRequest {
    DemoRequest::Fix {
        task: t.to_string(),
        round,
    }
}

fn review(t: &str, round: u32) -> DemoRequest {
    DemoRequest::Review {
        task: t.to_string(),
        round,
    }
}

#[test]
fn each_kind_round_trips_through_render_and_parse() {
    for req in [task("demo-1"), fix("demo-1", 2), review("demo-1", 3)] {
        assert_eq!(parse_request(&render_request(&req)), Some(req));
    }
}

#[test]
fn the_rendered_text_has_the_exact_human_lines_and_a_trailing_demo_line() {
    assert_eq!(
        render_request(&task("demo-1")),
        "Task demo-1: add a greeting to the sample module and report back.\n\
         Reply to the controller with a Status line when done.\n\
         demo: kind=task task=demo-1"
    );
    assert_eq!(
        render_request(&fix("demo-1", 1)),
        "Fix demo-1 round 1: the reviewer asked for changes; apply them and report back.\n\
         Reply to the controller with a Status line when done.\n\
         demo: kind=fix task=demo-1 round=1"
    );
    assert_eq!(
        render_request(&review("demo-1", 2)),
        "Review demo-1 round 2: check the change against the brief.\n\
         Reply to the controller with a Status line when done.\n\
         demo: kind=review task=demo-1 round=2"
    );
}

#[test]
fn the_last_demo_line_wins_and_a_body_without_one_is_none() {
    let body = "demo: kind=task task=old\nsome text\ndemo: kind=fix task=new round=2";
    assert_eq!(parse_request(body), Some(fix("new", 2)));
    // A malformed last line is not rescued by an earlier good one.
    let body = "demo: kind=task task=old\ndemo: kind=bogus task=x";
    assert_eq!(parse_request(body), None);
    assert_eq!(parse_request("hello\nworld"), None);
    assert_eq!(parse_request(""), None);
    // The line must start with `demo: `.
    assert_eq!(parse_request("  demo: kind=task task=a"), None);
    assert_eq!(parse_request("xdemo: kind=task task=a"), None);
}

#[test]
fn keys_come_in_any_order_and_unknown_keys_are_ignored() {
    assert_eq!(
        parse_request("demo: round=2 task=t kind=review"),
        Some(review("t", 2))
    );
    assert_eq!(
        parse_request("demo: kind=task extra=1 task=t other=zz"),
        Some(task("t"))
    );
}

#[test]
fn missing_or_invalid_fields_give_none() {
    // missing kind / task / round
    assert_eq!(parse_request("demo: task=t"), None);
    assert_eq!(parse_request("demo: kind=task"), None);
    assert_eq!(parse_request("demo: kind=fix task=t"), None);
    assert_eq!(parse_request("demo: kind=review task=t"), None);
    // round 0, non-numeric, negative, empty
    assert_eq!(parse_request("demo: kind=fix task=t round=0"), None);
    assert_eq!(parse_request("demo: kind=review task=t round=x"), None);
    assert_eq!(parse_request("demo: kind=fix task=t round=-1"), None);
    assert_eq!(parse_request("demo: kind=fix task=t round="), None);
    assert_eq!(parse_request("demo: kind=fix task=t round=+1"), None);
    assert_eq!(
        parse_request("demo: kind=fix task=t round=99999999999"),
        None
    );
    // unknown kind
    assert_eq!(parse_request("demo: kind=bogus task=t"), None);
    // empty task
    assert_eq!(parse_request("demo: kind=task task="), None);
    // a field that is not key=value
    assert_eq!(parse_request("demo: kind=task task=t junk"), None);
}

#[test]
fn a_task_id_with_whitespace_is_refused() {
    // Splitting on whitespace would cut the id; a tab inside one field makes it
    // a different shape, so it must not parse into a different request.
    assert_eq!(parse_request("demo: kind=task task=a\tb"), None);
    assert_eq!(parse_request("demo: kind=task task=a\u{a0}b"), None);
}

#[test]
fn a_task_request_ignores_a_round_it_does_not_need() {
    assert_eq!(
        parse_request("demo: kind=task task=t round=0"),
        Some(task("t"))
    );
}

#[test]
fn the_status_strings_are_exact() {
    assert_eq!(
        ready_status("demo-1", 1),
        "Status: READY_FOR_REVIEW - demo-1 (attempt 1)"
    );
    assert_eq!(
        ready_status("demo-1", 2),
        "Status: READY_FOR_REVIEW - demo-1 (attempt 2)"
    );
    assert_eq!(
        review_status("demo-1", 1),
        "Status: CHANGES_REQUESTED - demo-1 (Spec, Round 1)"
    );
    assert_eq!(review_status("demo-1", 2), "Status: PASS - demo-1 (Spec)");
    assert_eq!(review_status("demo-1", 3), "Status: PASS - demo-1 (Spec)");
}

#[test]
fn a_delivery_splits_into_header_and_body() {
    let text = format!(
        "[noriba msg from demo-controller@AKICHI {ID}]\nline1\ndemo: kind=task task=demo-1"
    );
    let (header, body) = split_delivery(&text).expect("a header line");
    assert_eq!(header.role.as_deref(), Some("demo-controller"));
    assert_eq!(header.host.as_deref(), Some("AKICHI"));
    assert_eq!(header.id.as_deref(), Some(ID));
    assert_eq!(body, "line1\ndemo: kind=task task=demo-1");
}

#[test]
fn a_delivery_without_a_header_line_is_none() {
    assert_eq!(split_delivery("hello\nworld"), None);
    assert_eq!(split_delivery(""), None);
    assert_eq!(split_delivery("[noriba msg from broken\nbody"), None);
}

#[test]
fn a_header_with_no_body_gives_an_empty_body() {
    let text = format!("[noriba msg from a@b {ID}]");
    let (_, body) = split_delivery(&text).expect("a header line");
    assert_eq!(body, "");
    let text = format!("[noriba msg from a@b {ID}]\n");
    let (_, body) = split_delivery(&text).expect("a header line");
    assert_eq!(body, "");
}

#[test]
fn display_safe_drops_control_characters_but_keeps_newlines() {
    assert_eq!(display_safe("a\x1b[31mb", 10, 1000), "a[31mb");
    assert_eq!(display_safe("a\x07b", 10, 1000), "ab");
    assert_eq!(display_safe("a\x7fb", 10, 1000), "ab");
    assert_eq!(display_safe("a\u{9b}31mb", 10, 1000), "a31mb");
    assert_eq!(display_safe("a\u{80}b\u{9f}c", 10, 1000), "abc");
    assert_eq!(display_safe("a\tb\rc", 10, 1000), "abc");
    assert_eq!(display_safe("one\ntwo", 10, 1000), "one\ntwo");
}

#[test]
fn display_safe_caps_the_lines_and_marks_the_cut() {
    assert_eq!(display_safe("1\n2\n3\n4", 2, 1000), "1\n2…");
    assert_eq!(display_safe("1\n2", 2, 1000), "1\n2");
    assert_eq!(display_safe("1\n2\n", 2, 1000), "1\n2");
    assert_eq!(display_safe("1\n2\n3", 0, 1000), "…");
    assert_eq!(display_safe("", 3, 1000), "");
}

#[test]
fn display_safe_keeps_non_ascii_text() {
    assert_eq!(
        display_safe("こんにちは\n世界 🎉", 5, 1000),
        "こんにちは\n世界 🎉"
    );
}

#[test]
fn display_safe_drops_hidden_format_characters() {
    // Bidi override, zero-width space, a tag character and a BOM.
    assert_eq!(display_safe("a\u{202e}b\u{200b}c", 10, 1000), "abc");
    assert_eq!(display_safe("a\u{e0041}b\u{feff}c", 10, 1000), "abc");
}

#[test]
fn display_safe_caps_each_line_and_marks_the_cut() {
    let long = "a".repeat(300);
    assert_eq!(display_safe(&long, 5, 200), format!("{}…", "a".repeat(200)));
    // Only the long line is cut; a line of exactly the cap is kept whole.
    let text = format!("{}\nshort\n{}", "b".repeat(200), "c".repeat(201));
    assert_eq!(
        display_safe(&text, 5, 200),
        format!("{}\nshort\n{}…", "b".repeat(200), "c".repeat(200))
    );
    // The cap counts characters, not bytes.
    assert_eq!(display_safe("こんにちは", 5, 3), "こんに…");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic]
fn render_request_refuses_a_task_with_whitespace() {
    render_request(&task("demo 1"));
}

#[cfg(debug_assertions)]
#[test]
#[should_panic]
fn render_request_refuses_an_empty_task() {
    render_request(&task(""));
}

#[cfg(debug_assertions)]
#[test]
#[should_panic]
fn render_request_refuses_round_zero() {
    render_request(&review("demo-1", 0));
}

#[test]
fn a_task_is_a_short_token_of_safe_characters() {
    let line = |task: &str| format!("demo: kind=task task={task}");
    for ok in ["demo-1", "a", "A.b_c-9", &"x".repeat(64)] {
        assert_eq!(
            parse_request(&line(ok)),
            Some(DemoRequest::Task {
                task: ok.to_string()
            }),
            "{ok}"
        );
    }
    for bad in [
        "".to_string(),
        "x".repeat(65),
        "a\x1b[2Jb".to_string(),
        "a\u{202e}b".to_string(),
        "a/b".to_string(),
        "a;b".to_string(),
        "ä".to_string(),
    ] {
        assert_eq!(parse_request(&line(&bad)), None, "{bad:?}");
    }
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a task is 1-64")]
fn render_request_refuses_a_task_the_parser_would_refuse() {
    render_request(&task("a\x1bb"));
}
