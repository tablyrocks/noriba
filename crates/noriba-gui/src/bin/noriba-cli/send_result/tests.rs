use noriba_viewer::protocol::{
    IpcResponse, NOT_RESPONDING, TargetOutcome, TargetState, decode_response,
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
