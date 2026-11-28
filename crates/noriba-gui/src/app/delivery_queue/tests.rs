use super::*;

const MS: fn(u64) -> Duration = Duration::from_millis;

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

#[test]
fn a_paste_is_stepped_at_once_and_its_enter_300_ms_later() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("hi", true)));
    assert!(matches!(q.step(t0, true), Step::Paste(_)));
    q.pasted(true, t0);
    assert!(!q.is_idle());
    assert_eq!(q.step(t0, true), Step::Wait(t0 + ENTER_DELAY));
    assert_eq!(q.step(t0 + MS(299), true), Step::Wait(t0 + ENTER_DELAY));
    assert_eq!(q.step(t0 + MS(300), true), Step::Enter);
    assert_eq!(q.step(t0 + MS(300), true), Step::Idle);
    assert!(q.is_idle());
}

#[test]
fn a_delivery_without_enter_goes_straight_to_the_next() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", false)));
    assert!(q.push(msg("two", false)));
    assert_eq!(text_of(q.step(t0, true)), "one");
    q.pasted(false, t0);
    assert_eq!(text_of(q.step(t0, true)), "two");
}

#[test]
fn the_second_paste_waits_for_the_first_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    assert!(q.push(msg("two", true)));
    assert_eq!(text_of(q.step(t0, true)), "one");
    q.pasted(true, t0);
    assert!(matches!(q.step(t0 + MS(100), true), Step::Wait(_)));
    assert_eq!(q.step(t0 + MS(300), true), Step::Enter);
    assert_eq!(text_of(q.step(t0 + MS(300), true)), "two");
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
        out.push(text_of(q.step(t0, true)));
        q.pasted(false, t0);
    }
    assert_eq!(out, ["a", "b", "c"]);
    assert_eq!(q.step(t0, true), Step::Idle);
}

#[test]
fn a_failed_paste_leaves_no_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("lost", true)));
    assert!(q.push(msg("next", true)));
    assert_eq!(text_of(q.step(t0, true)), "lost");
    q.paste_failed();
    assert_eq!(text_of(q.step(t0 + MS(300), true)), "next");
    q.paste_failed();
    assert_eq!(q.step(t0 + MS(600), true), Step::Idle);
    assert!(q.is_idle());
}

#[test]
fn a_dead_terminal_drops_everything_including_a_pending_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("one", true)));
    assert!(q.push(msg("two", true)));
    assert!(matches!(q.step(t0, true), Step::Paste(_)));
    q.pasted(true, t0);
    assert_eq!(q.step(t0 + MS(300), false), Step::Idle);
    assert!(q.is_idle());
    assert_eq!(q.step(t0 + MS(300), true), Step::Idle);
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
        assert_eq!(text_of(q.step(t0, true)), format!("m{i}"));
        q.pasted(false, t0);
    }
    assert_eq!(q.step(t0, true), Step::Idle);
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
    assert!(matches!(q.step(t0, true), Step::Paste(_)));
    q.pasted(false, t0);
    assert!(q.push(msg("y", false)));
    assert!(!q.push(msg(&half, false)));
}

#[test]
fn drop_source_removes_only_that_source_and_keeps_a_pending_enter() {
    let t0 = Instant::now();
    let mut q = TerminalQueue::default();
    assert!(q.push(msg("first", true)));
    assert!(q.push(msg("m2", true)));
    assert!(q.push(delivery("reply", true, DeliverySource::RemoteReply)));
    assert!(q.push(msg("m3", true)));
    assert_eq!(text_of(q.step(t0, true)), "first");
    q.pasted(true, t0);
    q.drop_source(DeliverySource::Message);
    // The pending Enter of "first" stays; then only the reply remains.
    assert_eq!(q.step(t0 + MS(300), true), Step::Enter);
    assert_eq!(text_of(q.step(t0 + MS(300), true)), "reply");
    q.pasted(true, t0 + MS(300));
    assert_eq!(q.step(t0 + MS(600), true), Step::Enter);
    assert_eq!(q.step(t0 + MS(600), true), Step::Idle);
}
