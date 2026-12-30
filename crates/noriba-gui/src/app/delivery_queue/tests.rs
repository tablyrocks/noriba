use super::*;

const MS: fn(u64) -> Duration = Duration::from_millis;
/// Past the Enter of every short text these tests paste (under 50 characters).
const AFTER_ENTER: Duration = Duration::from_millis(400);

fn delivery(text: &str, enter: bool, source: DeliverySource) -> Delivery {
    Delivery {
        text: text.to_string(),
        enter,
        allow_newlines: false,
        source,
    }
}

fn msg(text: &str, enter: bool) -> Delivery {
    delivery(text, enter, DeliverySource::Message)
}

fn text_of(step: Step) -> String {
    match step {
        Step::Paste(d) => d.text,
        other => panic!("expected a paste, got {other:?}"),
    }
}

/// Step an ungated, bracketed queue at `now` and report the paste as written.
fn take(q: &mut TerminalQueue, now: Instant) -> Delivery {
    match q.step(now, true, true, None) {
        Step::Paste(d) => {
            q.pasted(&d, now);
            d
        }
        other => panic!("expected a paste, got {other:?}"),
    }
}

#[test]
fn a_paste_is_stepped_at_once_and_its_enter_304_ms_later_for_two_characters() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("hi", true)));
    take(&mut q, t0);
    assert!(!q.is_idle());
    assert_eq!(q.step(t0, true, true, None), Step::Wait(t0 + MS(304)));
    assert_eq!(
        q.step(t0 + MS(303), true, true, None),
        Step::Wait(t0 + MS(304))
    );
    assert_eq!(q.step(t0 + MS(304), true, true, None), Step::Enter);
    assert_eq!(q.step(t0 + MS(304), true, true, None), Step::Idle);
    assert!(q.is_idle());
}

#[test]
fn the_enter_delay_grows_by_2_ms_per_character_from_300_ms() {
    assert_eq!(enter_delay(""), MS(300));
    assert_eq!(enter_delay("hi"), MS(304));
    assert_eq!(enter_delay(&"a".repeat(1000)), MS(2300));
}

#[test]
fn the_enter_delay_counts_characters_not_bytes() {
    let text = "あ".repeat(100);
    assert_eq!(text.len(), 300);
    assert_eq!(enter_delay(&text), MS(500));
}

#[test]
fn the_enter_delay_stops_at_30_s() {
    assert_eq!(enter_delay(&"a".repeat(14_849)), MS(29_998));
    assert_eq!(enter_delay(&"a".repeat(14_850)), ENTER_DELAY_MAX);
    assert_eq!(enter_delay(&"a".repeat(MAX_QUEUED_BYTES)), ENTER_DELAY_MAX);
}

// #310: Codex on Windows takes about 0.8 ms per character to take a paste in
// (1,220 characters: 1,050 ms measured), and an Enter that arrives before that
// becomes a line break of the paste.
#[test]
fn the_enter_of_a_long_paste_is_not_due_300_ms_after_it() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg(&"a".repeat(1220), true)));
    take(&mut q, t0);
    assert!(
        matches!(q.step(t0 + MS(300), true, true, None), Step::Wait(_)),
        "Codex is still taking the paste in"
    );
    assert!(
        matches!(q.step(t0 + MS(2000), true, true, None), Step::Wait(_)),
        "about twice the measured time is still inside the margin"
    );
    assert_eq!(q.step(t0 + MS(2740), true, true, None), Step::Enter);
}

#[test]
fn a_delivery_without_enter_goes_straight_to_the_next() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", false)));
    assert!(q.push(msg("two", false)));
    assert_eq!(take(&mut q, t0).text, "one");
    assert_eq!(text_of(q.step(t0, true, true, None)), "two");
}

#[test]
fn the_second_paste_waits_for_the_first_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    assert!(q.push(msg("two", true)));
    assert_eq!(take(&mut q, t0).text, "one");
    assert!(matches!(
        q.step(t0 + MS(100), true, true, None),
        Step::Wait(_)
    ));
    assert_eq!(q.step(t0 + MS(306), true, true, None), Step::Enter);
    assert_eq!(text_of(q.step(t0 + MS(306), true, true, None)), "two");
}

#[test]
fn deliveries_come_out_in_the_order_pushed() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    for t in ["a", "b", "c"] {
        assert!(q.push(msg(t, false)));
    }
    let mut out = Vec::new();
    for _ in 0..3 {
        out.push(take(&mut q, t0).text);
    }
    assert_eq!(out, ["a", "b", "c"]);
    assert_eq!(q.step(t0, true, true, None), Step::Idle);
}

#[test]
fn a_failed_paste_leaves_no_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("lost", true)));
    assert!(q.push(msg("next", true)));
    assert_eq!(text_of(q.step(t0, true, true, None)), "lost");
    q.paste_failed();
    assert_eq!(text_of(q.step(t0 + MS(300), true, true, None)), "next");
    q.paste_failed();
    assert_eq!(q.step(t0 + MS(600), true, true, None), Step::Idle);
    assert!(q.is_idle());
}

#[test]
fn a_dead_terminal_drops_everything_including_a_pending_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    assert!(q.push(msg("two", true)));
    take(&mut q, t0);
    assert_eq!(q.step(t0 + MS(300), false, true, None), Step::Idle);
    assert!(q.is_idle());
    assert_eq!(q.step(t0 + MS(300), true, true, None), Step::Idle);
}

#[test]
fn push_refuses_the_17th_delivery() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    for i in 0..MAX_QUEUED_DELIVERIES {
        assert!(q.push(msg(&format!("m{i}"), false)), "push {i}");
    }
    assert!(!q.push(msg("overflow", false)));
    // The refused push changed nothing: 16 come out, in order, then Idle.
    for i in 0..MAX_QUEUED_DELIVERIES {
        assert_eq!(take(&mut q, t0).text, format!("m{i}"));
    }
    assert_eq!(q.step(t0, true, true, None), Step::Idle);
    assert!(q.push(msg("again", false)));
}

#[test]
fn push_refuses_text_over_256_kib_in_total() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    let half = "x".repeat(MAX_QUEUED_BYTES / 2);
    assert!(q.push(msg(&half, false)));
    assert!(q.push(msg(&half, false)));
    assert!(!q.push(msg("y", false)));
    // Taking a paste out frees its bytes.
    take(&mut q, t0);
    assert!(q.push(msg("y", false)));
    assert!(!q.push(msg(&half, false)));
}

#[test]
fn drop_source_removes_that_sources_queued_deliveries_and_keeps_its_pending_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("first", true)));
    assert!(q.push(msg("m2", true)));
    assert!(q.push(delivery("reply", true, DeliverySource::RemoteReply)));
    assert!(q.push(msg("m3", true)));
    assert_eq!(take(&mut q, t0).text, "first");
    assert_eq!(q.drop_source(DeliverySource::Message), 2);
    // The Enter of the written message paste stays; the reply follows it.
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Enter);
    assert_eq!(text_of(q.step(t0 + AFTER_ENTER, true, true, None)), "reply");
}

#[test]
fn dropping_a_source_keeps_its_pending_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(delivery("reply", true, DeliverySource::RemoteReply)));
    assert_eq!(take(&mut q, t0).text, "reply");
    assert_eq!(q.drop_source(DeliverySource::RemoteReply), 0);
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Enter);
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Idle);
}

#[test]
fn drop_source_keeps_a_pending_enter_of_the_other_source() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(delivery("reply", true, DeliverySource::RemoteReply)));
    assert!(q.push(msg("m2", true)));
    assert_eq!(take(&mut q, t0).text, "reply");
    q.drop_source(DeliverySource::Message);
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Enter);
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Idle);
}

#[test]
fn drop_entering_removes_the_messages_that_want_an_enter_and_keeps_the_rest() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("first", false)));
    assert!(q.push(msg("wants", true)));
    assert!(q.push(delivery("reply", true, DeliverySource::RemoteReply)));
    assert!(q.push(msg("quiet", false)));
    assert_eq!(take(&mut q, t0).text, "first");
    assert_eq!(q.drop_entering(DeliverySource::Message), 1);
    assert_eq!(q.queued_len(), 2);
    assert_eq!(text_of(q.step(t0, true, true, None)), "reply");
}

#[test]
fn dropping_entering_messages_keeps_a_pending_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("first", true)));
    assert!(q.push(msg("second", true)));
    assert_eq!(take(&mut q, t0).text, "first");
    assert_eq!(q.drop_entering(DeliverySource::Message), 1);
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Enter);
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Idle);
}

#[test]
fn dropping_queued_deliveries_without_a_pending_enter_keeps_the_other_source() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("first", false)));
    assert!(q.push(delivery("reply", true, DeliverySource::RemoteReply)));
    assert!(q.push(msg("m3", true)));
    assert_eq!(take(&mut q, t0).text, "first");
    assert_eq!(q.drop_source(DeliverySource::Message), 1);
    assert_eq!(text_of(q.step(t0, true, true, None)), "reply");
}

#[test]
fn dropping_frees_the_dropped_bytes() {
    let mut q = TerminalQueue::default();
    assert!(q.push(msg(&"x".repeat(MAX_QUEUED_BYTES), false)));
    assert!(!q.push(msg("y", false)));
    assert_eq!(q.drop_source(DeliverySource::Message), 1);
    assert!(q.push(msg("y", false)));
}

// ---- startup gate ----

fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s)
}

#[test]
fn a_gated_queue_holds_until_bracketed_paste_is_on() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(q.is_gated());
    assert!(q.push(msg("hi", false)));
    assert!(matches!(
        q.step(t0 + secs(5.0), true, false, None),
        Step::Wait(_)
    ));
    assert!(q.is_gated());
}

#[test]
fn a_gated_queue_holds_until_output_has_been_quiet_for_1_s() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(q.push(msg("hi", false)));
    q.note_output(t0 + secs(2.0));
    assert_eq!(
        q.step(t0 + secs(2.9), true, true, None),
        Step::Wait(t0 + secs(3.0))
    );
    assert_eq!(text_of(q.step(t0 + secs(3.0), true, true, None)), "hi");
    assert!(!q.is_gated());
}

#[test]
fn output_during_the_hold_moves_the_ready_time() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(q.push(msg("hi", false)));
    q.note_output(t0 + secs(2.0));
    assert_eq!(
        q.step(t0 + secs(2.5), true, true, None),
        Step::Wait(t0 + secs(3.0))
    );
    q.note_output(t0 + secs(2.8));
    assert_eq!(
        q.step(t0 + secs(3.0), true, true, None),
        Step::Wait(t0 + secs(3.8))
    );
    assert_eq!(text_of(q.step(t0 + secs(3.8), true, true, None)), "hi");
}

#[test]
fn the_gate_opens_after_30_s_even_without_bracketed_paste() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(q.push(msg("hi", false)));
    assert!(matches!(
        q.step(t0 + GATE_TIMEOUT - MS(1), true, false, None),
        Step::Wait(_)
    ));
    assert_eq!(text_of(q.step(t0 + GATE_TIMEOUT, true, false, None)), "hi");
    assert!(!q.is_gated());
}

#[test]
fn a_wait_never_points_past_the_timeout() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(q.push(msg("hi", false)));
    assert_eq!(
        q.step(t0 + secs(1.0), true, false, None),
        Step::Wait(t0 + GATE_TIMEOUT)
    );
    // Output near the end pushes the quiet time past the timeout; the wait is capped.
    q.note_output(t0 + GATE_TIMEOUT - MS(100));
    assert_eq!(
        q.step(t0 + GATE_TIMEOUT - MS(50), true, true, None),
        Step::Wait(t0 + GATE_TIMEOUT)
    );
}

#[test]
fn an_opened_gate_stays_open() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(q.push(msg("one", false)));
    assert!(q.push(msg("two", false)));
    assert_eq!(text_of(q.step(t0 + secs(2.0), true, true, None)), "one");
    q.note_output(t0 + secs(2.0));
    assert_eq!(text_of(q.step(t0 + secs(2.0), true, false, None)), "two");
}

#[test]
fn an_empty_gated_queue_opens_its_gate_when_ready_and_then_is_idle() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert_eq!(q.step(t0 + secs(2.0), true, true, None), Step::Idle);
    assert!(!q.is_gated());
    assert!(q.is_idle());
}

#[test]
fn an_empty_gated_queue_waits_while_not_ready() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(matches!(q.step(t0, true, false, None), Step::Wait(_)));
    assert!(q.is_gated());
    assert!(!q.is_idle());
}

#[test]
fn a_dead_gated_terminal_is_idle() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::gated(t0);
    assert!(q.push(msg("hi", true)));
    assert_eq!(q.step(t0, false, true, None), Step::Idle);
    assert!(q.is_idle());
    assert!(!q.is_gated());
}

// ---- input hold (#438) ----

/// Step an ungated, bracketed queue at `now` under a hold until `until`.
fn held_step(q: &mut TerminalQueue, now: Instant, until: Instant) -> Step {
    q.step(now, true, true, Some(until))
}

#[test]
fn a_delivery_waits_for_the_input_hold() {
    let t0 = Instant::now();
    let until = t0 + secs(60.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("hi", true)));
    assert_eq!(held_step(&mut q, t0, until), Step::Wait(until));
    assert_eq!(q.held_len(t0, Some(until)), 1);
    assert_eq!(q.held_len(t0, None), 0);
}

#[test]
fn the_hold_ends_at_its_time() {
    let t0 = Instant::now();
    let until = t0 + secs(60.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("hi", true)));
    assert_eq!(text_of(held_step(&mut q, until, until)), "hi");
}

#[test]
fn held_len_is_zero_once_the_hold_time_passed() {
    let t0 = Instant::now();
    let until = t0 + secs(60.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("hi", true)));
    assert_eq!(q.held_len(until - MS(1), Some(until)), 1);
    assert_eq!(q.held_len(until, Some(until)), 0);
    assert_eq!(q.held_len(until + MS(1), Some(until)), 0);
}

#[test]
fn no_hold_time_pastes_at_once() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("hi", true)));
    assert_eq!(text_of(q.step(t0, true, true, None)), "hi");
}

#[test]
fn a_pending_enter_is_written_during_a_hold() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    assert!(q.push(msg("two", true)));
    take(&mut q, t0);
    // While the Enter is pending, it is what the next delivery waits for.
    assert_eq!(held_step(&mut q, t0, far), Step::Wait(t0 + MS(306)));
    assert_eq!(q.held_len(t0, Some(far)), 0);
    assert_eq!(held_step(&mut q, t0 + MS(306), far), Step::Enter);
    assert_eq!(q.held_len(t0 + MS(306), Some(far)), 1);
    assert_eq!(held_step(&mut q, t0 + MS(306), far), Step::Wait(far));
}

#[test]
fn the_startup_gate_comes_before_the_input_hold() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::gated(t0);
    assert!(q.push(msg("hi", false)));
    assert_eq!(
        q.step(t0, true, false, Some(far)),
        Step::Wait(t0 + GATE_TIMEOUT)
    );
    assert_eq!(q.held_len(t0, Some(far)), 0);
    // Once the gate opens, the input hold takes over.
    assert_eq!(held_step(&mut q, t0 + secs(2.0), far), Step::Wait(far));
    assert_eq!(q.held_len(t0 + secs(2.0), Some(far)), 1);
}

#[test]
fn eight_deliveries_release_the_hold() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    for i in 0..HOLD_RELEASE_DELIVERIES - 1 {
        assert!(q.push(msg(&format!("m{i}"), false)));
        assert_eq!(held_step(&mut q, t0, far), Step::Wait(far), "push {i}");
        assert_eq!(q.held_len(t0, Some(far)), i + 1);
    }
    assert!(q.push(msg("m7", false)));
    assert_eq!(q.held_len(t0, Some(far)), 0);
    for i in 0..HOLD_RELEASE_DELIVERIES {
        assert_eq!(text_of(held_step(&mut q, t0, far)), format!("m{i}"));
    }
    assert_eq!(held_step(&mut q, t0, far), Step::Idle);
}

#[test]
fn a_released_queue_still_writes_the_enter_of_every_paste() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    for _ in 0..HOLD_RELEASE_DELIVERIES {
        assert!(q.push(msg("m", true)));
    }
    let mut now = t0;
    for i in 0..HOLD_RELEASE_DELIVERIES {
        let Step::Paste(d) = held_step(&mut q, now, far) else {
            panic!("paste {i}");
        };
        q.pasted(&d, now);
        now += AFTER_ENTER;
        assert_eq!(held_step(&mut q, now, far), Step::Enter, "enter {i}");
    }
    assert!(q.is_idle());
}

#[test]
fn a_text_of_128_kib_releases_the_hold() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    let half = "x".repeat(64 * 1024);
    assert!(q.push(msg(&half, false)));
    assert_eq!(held_step(&mut q, t0, far), Step::Wait(far));
    assert!(q.push(msg(&half, false)));
    assert_eq!(text_of(held_step(&mut q, t0, far)), half);
    assert_eq!(text_of(held_step(&mut q, t0, far)), half);
}

#[test]
fn a_refused_push_does_not_release_the_hold() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("small", false)));
    assert!(!q.push(msg(&"x".repeat(MAX_QUEUED_BYTES), false)));
    assert_eq!(held_step(&mut q, t0, far), Step::Wait(far));
}

#[test]
fn release_hold_pastes_everything_queued() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", false)));
    assert!(q.push(msg("two", false)));
    q.release_hold();
    assert_eq!(q.held_len(t0, Some(far)), 0);
    assert_eq!(text_of(held_step(&mut q, t0, far)), "one");
    assert_eq!(text_of(held_step(&mut q, t0, far)), "two");
    let mut anew = TerminalQueue::default();
    assert!(anew.push(msg("three", false)));
    assert_eq!(held_step(&mut anew, t0, far), Step::Wait(far));
}

#[test]
fn release_hold_on_an_empty_queue_does_not_release_a_later_hold() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    // A queue survives with nothing waiting while an Enter is pending.
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    take(&mut q, t0);
    q.release_hold();
    assert!(q.push(msg("two", false)));
    assert_eq!(held_step(&mut q, t0 + AFTER_ENTER, far), Step::Enter);
    assert_eq!(held_step(&mut q, t0 + AFTER_ENTER, far), Step::Wait(far));
    // And while its startup gate is up.
    let mut gated = TerminalQueue::gated(t0);
    gated.release_hold();
    assert!(gated.push(msg("three", false)));
    assert_eq!(held_step(&mut gated, t0 + secs(2.0), far), Step::Wait(far));
}

#[test]
fn a_dead_terminal_ends_the_release() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", false)));
    q.release_hold();
    assert_eq!(q.step(t0, false, true, Some(far)), Step::Idle);
    assert!(q.push(msg("two", false)));
    assert_eq!(held_step(&mut q, t0, far), Step::Wait(far));
}

#[test]
fn an_empty_queue_never_waits_for_the_hold() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert_eq!(held_step(&mut q, t0, t0 + secs(600.0)), Step::Idle);
}

#[test]
fn a_delivery_pushed_after_the_released_queue_drained_is_held_again() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    q.release_hold();
    take(&mut q, t0);
    // Nothing waits any more, though the Enter is still pending.
    assert!(q.push(msg("two", false)));
    assert_eq!(held_step(&mut q, t0 + AFTER_ENTER, far), Step::Enter);
    assert_eq!(held_step(&mut q, t0 + AFTER_ENTER, far), Step::Wait(far));
}

#[test]
fn a_failed_paste_keeps_the_release_only_while_something_still_waits() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("lost", true)));
    assert!(q.push(msg("next", true)));
    q.release_hold();
    assert_eq!(text_of(held_step(&mut q, t0, far)), "lost");
    q.paste_failed();
    assert_eq!(text_of(held_step(&mut q, t0, far)), "next");
    q.paste_failed();
    assert!(q.push(msg("later", false)));
    assert_eq!(held_step(&mut q, t0, far), Step::Wait(far));
}

#[test]
fn the_rest_is_parked_when_the_program_exits_after_deliver() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    assert!(q.push(msg("two", true)));
    q.follow_program(true);
    q.note_input_hold(t0, Some(far));
    q.release_hold();
    let Step::Paste(d) = held_step(&mut q, t0, far) else {
        panic!("the first paste");
    };
    assert_eq!(d.text, "one");
    q.pasted(&d, t0);
    q.note_input_hold(t0, Some(far));
    // The program exits before the queue is drained.
    q.follow_program(false);
    assert!(q.is_parked());
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Enter);
    assert_eq!(q.step(t0 + AFTER_ENTER, true, true, None), Step::Idle);
    assert_eq!(q.held_len(t0 + AFTER_ENTER, None), 1);
}

#[test]
fn dropping_everything_that_waits_ends_the_release() {
    let t0 = Instant::now();
    let far = t0 + secs(600.0);
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    assert!(q.push(delivery("reply", true, DeliverySource::RemoteReply)));
    q.release_hold();
    take(&mut q, t0);
    assert_eq!(q.drop_source(DeliverySource::RemoteReply), 1);
    assert!(q.push(msg("two", false)));
    assert_eq!(held_step(&mut q, t0 + AFTER_ENTER, far), Step::Enter);
    assert_eq!(held_step(&mut q, t0 + AFTER_ENTER, far), Step::Wait(far));
}
