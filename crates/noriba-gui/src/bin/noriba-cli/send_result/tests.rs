use noriba_viewer::protocol::{
    IpcResponse, NOT_RESPONDING, SANDBOX_HINT, TargetOutcome, TargetState, decode_response,
};

use super::*;

const PAUSED: &str = "address paused after an authentication failure; retrying after 09:30";

fn target(host: &str, state: TargetState, reason: Option<&str>) -> TargetOutcome {
    TargetOutcome {
        host: host.into(),
        state,
        reason: reason.map(str::to_string),
    }
}

#[test]
fn an_uncertain_single_target_prints_the_exact_line_and_exits_three() {
    let error = "delivery uncertain: the connection to MAC broke while the message was being sent; it may or may not have arrived";
    let resp =
        IpcResponse::err(error).with_targets(vec![target("MAC", TargetState::Uncertain, None)]);
    assert_eq!(
        send_verdict(&resp),
        Verdict {
            stdout: String::new(),
            stderr: format!("noriba-cli: {error}\n"),
            code: 3,
        }
    );
}

#[test]
fn all_with_an_uncertain_target_prints_the_summary_and_exits_three() {
    let text =
        "Message delivered to 2 terminal(s); delivery uncertain for 2 terminal(s) (MAC, LINUX)";
    let resp = IpcResponse::ok_with_data(text).with_targets(vec![
        target("DANDY", TargetState::Written, None),
        target("MAC", TargetState::Uncertain, None),
        target("LINUX", TargetState::Uncertain, None),
        target("WIN", TargetState::Written, None),
    ]);
    assert_eq!(
        send_verdict(&resp),
        Verdict {
            stdout: format!("{text}\n"),
            stderr: String::new(),
            code: 3,
        }
    );
}

#[test]
fn all_without_an_uncertain_target_exits_zero_even_with_a_paused_one() {
    // A paused target is a `NotSent` with its reason, not an uncertain delivery.
    let resp = IpcResponse::ok_with_data("Message delivered to 1 terminal(s)").with_targets(vec![
        target("MAC", TargetState::Written, None),
        target("LINUX", TargetState::NotSent, Some(PAUSED)),
    ]);
    let v = send_verdict(&resp);
    assert_eq!(v.code, 0);
    assert_eq!(v.stdout, "Message delivered to 1 terminal(s)\n");
    assert_eq!(v.stderr, "");
}

#[test]
fn an_old_format_success_reply_prints_the_old_text_and_exits_zero() {
    // A literal line from a noriba that predates per-target results.
    let resp =
        decode_response(r#"{"ok":true,"data":"Message delivered to 1 terminal(s)"}"#).unwrap();
    assert_eq!(
        send_verdict(&resp),
        Verdict {
            stdout: "Message delivered to 1 terminal(s)\n".into(),
            stderr: String::new(),
            code: 0,
        }
    );
}

#[test]
fn an_old_format_failure_reply_prints_the_old_text_and_exits_one() {
    let resp = decode_response(
        r#"{"ok":false,"error":"failed to send message: failed to deliver message to target terminals"}"#,
    )
    .unwrap();
    assert_eq!(
        send_verdict(&resp),
        Verdict {
            stdout: String::new(),
            stderr: "noriba-cli: failed to send message: failed to deliver message to target terminals\n"
                .into(),
            code: 1,
        }
    );
}

#[test]
fn every_target_not_sent_is_todays_failure_with_its_reason() {
    let error = format!("failed to send message: {PAUSED}");
    let resp = IpcResponse::err(error.clone()).with_targets(vec![target(
        "MAC",
        TargetState::NotSent,
        Some(PAUSED),
    )]);
    let v = send_verdict(&resp);
    assert_eq!(v.code, 1);
    assert_eq!(v.stderr, format!("noriba-cli: {error}\n"));
}

#[test]
fn a_refusal_without_targets_stays_a_plain_failure() {
    let v = send_verdict(&IpcResponse::err("no passcode configured for this project"));
    assert_eq!(v.code, 1);
    assert_eq!(
        v.stderr,
        "noriba-cli: no passcode configured for this project\n"
    );
}

#[test]
fn noriba_not_responding_to_a_send_is_uncertain() {
    let v = send_verdict(&IpcResponse::err(NOT_RESPONDING));
    assert_eq!(v.code, 3);
    assert_eq!(v.stdout, "");
    assert_eq!(
        v.stderr,
        "noriba-cli: delivery uncertain: noriba did not answer after the message was sent (noriba is not responding); it may or may not have arrived\n"
    );
}

#[test]
fn no_reply_after_the_request_was_written_is_uncertain() {
    let v = no_reply_verdict("connection reset");
    assert_eq!(
        v,
        Verdict {
            stdout: String::new(),
            stderr: "noriba-cli: delivery uncertain: noriba did not answer after the message was sent (connection reset); it may or may not have arrived\n".into(),
            code: 3,
        }
    );
}

// ---- how a round trip settles (spec 5.3: a lost reply is uncertain, never resent) ----

fn io(kind: std::io::ErrorKind) -> std::io::Error {
    kind.into()
}

#[test]
fn a_msg_send_with_no_reply_after_the_request_was_written_is_uncertain() {
    for kind in [
        std::io::ErrorKind::TimedOut,
        std::io::ErrorKind::UnexpectedEof,
        std::io::ErrorKind::ConnectionReset,
    ] {
        let why = io(kind).to_string();
        assert_eq!(
            settle(Err(RoundTripError::NoReply(io(kind))), true),
            Settled::Done(no_reply_verdict(&why)),
            "{kind:?}"
        );
    }
}

#[test]
fn a_msg_send_whose_request_was_not_written_cannot_communicate_and_exits_one() {
    let e = io(std::io::ErrorKind::NotFound);
    let text = e.to_string();
    assert_eq!(
        settle(Err(RoundTripError::NotWritten(e)), true),
        Settled::Done(Verdict {
            stdout: String::new(),
            stderr: format!("noriba-cli: cannot communicate with noriba: {text}\n"),
            code: 1,
        })
    );
}

#[test]
fn another_command_with_no_reply_cannot_communicate_and_exits_one() {
    let e = io(std::io::ErrorKind::TimedOut);
    let text = e.to_string();
    assert_eq!(
        settle(Err(RoundTripError::NoReply(e)), false),
        Settled::Done(Verdict {
            stdout: String::new(),
            stderr: format!("noriba-cli: cannot communicate with noriba: {text}\n"),
            code: 1,
        })
    );
}

#[test]
fn a_msg_send_answer_goes_through_send_verdict_and_garbage_is_uncertain() {
    let ok = r#"{"ok":true,"data":"Message delivered to 1 terminal(s)"}"#;
    assert_eq!(
        settle(Ok(format!("{ok}\n")), true),
        Settled::Done(Verdict {
            stdout: "Message delivered to 1 terminal(s)\n".into(),
            stderr: String::new(),
            code: 0,
        })
    );
    match settle(Ok("not json\n".into()), true) {
        Settled::Done(v) => {
            assert_eq!(v.code, 3);
            assert!(
                v.stderr
                    .starts_with("noriba-cli: delivery uncertain: noriba did not answer after the message was sent (corrupted response: "),
                "{}",
                v.stderr
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn another_commands_answer_is_left_to_the_caller() {
    assert_eq!(
        settle(Ok("{\"ok\":true}\n".into()), false),
        Settled::Answer("{\"ok\":true}\n".into())
    );
}

/// What `settle` gives for a round trip that could not reach noriba, with or without the sandbox hint (#444).
fn cannot_communicate(e: &std::io::Error, hint: bool) -> Settled {
    let mut stderr = format!("noriba-cli: cannot communicate with noriba: {e}\n");
    if hint {
        stderr.push_str(SANDBOX_HINT);
        stderr.push('\n');
    }
    Settled::Done(Verdict {
        stdout: String::new(),
        stderr,
        code: 1,
    })
}

#[test]
fn a_permission_error_before_the_request_was_written_adds_the_sandbox_hint() {
    for is_msg_send in [false, true] {
        let e = io(std::io::ErrorKind::PermissionDenied);
        let want = cannot_communicate(&e, true);
        assert_eq!(
            settle(Err(RoundTripError::NotWritten(e)), is_msg_send),
            want
        );
    }
}

#[test]
fn the_os_errors_a_sandbox_returns_count_as_permission_errors() {
    // macOS answers EPERM (1) to a sandboxed connect, Windows ERROR_ACCESS_DENIED (5) to a sandboxed pipe open.
    let code = if cfg!(windows) { 5 } else { 1 };
    let e = std::io::Error::from_raw_os_error(code);
    let want = cannot_communicate(&e, true);
    assert_eq!(settle(Err(RoundTripError::NotWritten(e)), false), want);
}

#[test]
fn other_failures_get_no_sandbox_hint() {
    for kind in [
        std::io::ErrorKind::NotFound,
        std::io::ErrorKind::ConnectionRefused,
        std::io::ErrorKind::TimedOut,
    ] {
        let e = io(kind);
        let want = cannot_communicate(&e, false);
        assert_eq!(
            settle(Err(RoundTripError::NotWritten(e)), false),
            want,
            "{kind:?}"
        );
    }
    // The request was written: noriba was reached, so a sandbox is not what stopped it.
    let e = io(std::io::ErrorKind::PermissionDenied);
    let want = cannot_communicate(&e, false);
    assert_eq!(settle(Err(RoundTripError::NoReply(e)), false), want);
}

#[test]
fn the_sandbox_hint_is_one_line_with_the_guide_address() {
    assert!(SANDBOX_HINT.starts_with("noriba-cli: hint: "));
    assert!(!SANDBOX_HINT.contains('\n'));
    assert!(SANDBOX_HINT.contains(" may "));
    assert!(
        SANDBOX_HINT
            .ends_with("https://github.com/tablyrocks/noriba/blob/main/docs/guide/en/sandbox.md")
    );
}
