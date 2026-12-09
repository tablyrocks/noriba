//! Tests of `discovery.rs`.

use super::*;
use std::time::Instant;

const TAG: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// Gate 2 re-review C: anyone on the LAN who knows the project tag
/// (computable from the project name alone) can advertise a record, so its TXT values are untrusted text that
/// `msg list` writes into the operator's terminal.
#[test]
fn txt_values_lose_control_characters_and_are_capped() {
    assert_eq!(
        txt_value("\x1b]0;owned\x07wor\u{9b}ker\r\n\t"),
        "]0;ownedworker"
    );
    assert_eq!(txt_value("\x7f"), "");
    let uuid = "7a1b3c5d-9e0f-4a2b-8c6d-1e2f3a4b5c6d";
    assert_eq!(txt_value(uuid), uuid);
    assert_eq!(txt_value("札幌-mac"), "札幌-mac");
    let long = "x".repeat(MAX_TXT_VALUE_CHARS + 10);
    assert_eq!(txt_value(&long).chars().count(), MAX_TXT_VALUE_CHARS);
}

/// #44 cycle 2: each refusal names its own reason.
#[test]
fn validate_role_refuses_each_bad_shape_with_its_reason() {
    assert_eq!(validate_role(""), Err("must not be empty"));
    assert_eq!(
        validate_role(&"a".repeat(65)),
        Err("must be at most 64 characters")
    );
    assert_eq!(
        validate_role("bad role"),
        Err("must not contain whitespace")
    );
    assert_eq!(validate_role(" "), Err("must not contain whitespace"));
    assert_eq!(validate_role("bad@role"), Err("must not contain \"@\""));
    assert_eq!(
        validate_role("bad[role"),
        Err("must not contain \"[\" or \"]\"")
    );
    assert_eq!(
        validate_role("bad]role"),
        Err("must not contain \"[\" or \"]\"")
    );
    assert_eq!(
        validate_role("dev\u{7}"),
        Err("must not contain control characters")
    );
    assert_eq!(
        validate_role("dev\u{9b}"),
        Err("must not contain control characters")
    );
}

/// #44 cycle 2: ordinary roles pass, and 64 characters is the inclusive limit.
#[test]
fn validate_role_accepts_plain_roles_and_the_64_character_limit() {
    assert_eq!(validate_role("architect"), Ok(()));
    assert_eq!(validate_role("builder-2.x"), Ok(()));
    assert_eq!(validate_role("札幌-dev"), Ok(()));
    assert_eq!(validate_role(&"a".repeat(MAX_TXT_VALUE_CHARS)), Ok(()));
}

#[test]
fn the_subtype_label_is_a_short_tag_that_fits_a_dns_label() {
    let domain = subtype_domain(TAG);
    assert_eq!(
        domain,
        "_0123456789abcdef0123456789abcdef._sub._noriba._tcp.local."
    );
    let label = domain.split('.').next().unwrap();
    assert!(label.len() <= 63, "DNS label limit: {label}");
    assert_eq!(subtype_domain("abc"), "_abc._sub._noriba._tcp.local.");
}

#[test]
fn the_registered_service_carries_the_subtype_under_the_base_type() {
    let info = terminal_service_info(
        TAG,
        "term-1",
        "dev",
        "my host",
        "noriba-0000abcd.local.",
        None,
        4000,
    )
    .expect("service info");
    assert_eq!(info.get_type(), SERVICE_TYPE);
    assert_eq!(
        info.get_subtype().as_deref(),
        Some(subtype_domain(TAG).as_str())
    );
    assert_eq!(info.get_fullname(), "term-1_4000._noriba._tcp.local.");
    assert_eq!(info.get_hostname(), "noriba-0000abcd.local.");
    assert_eq!(info.get_property_val_str("project"), Some(TAG));
}

#[test]
fn the_registered_service_skips_probing_and_uses_a_noriba_host_label() {
    let label = new_host_label();
    let hex = label
        .strip_prefix("noriba-")
        .and_then(|s| s.strip_suffix(".local."))
        .expect("noriba-<hex8>.local.");
    assert_eq!(hex.len(), 8, "{label}");
    assert!(
        hex.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "{label}"
    );
    let info = terminal_service_info(TAG, "term-1", "dev", "my host", &label, None, 4000)
        .expect("service info");
    assert!(!info.requires_probe());
    assert_eq!(info.get_hostname(), label);
    assert_eq!(info.get_property_val_str("host"), Some("my host"));
}

/// #237: a probing registration renames itself when it hears another
/// answer for its instance (mdns-sd also hears its own packets after a
/// Wi-Fi reconnect that way). Without probing nothing is renamed.
#[test]
fn a_second_daemon_registering_the_same_instance_is_not_renamed() {
    const PROJECT: &str = "4444444444444444444444444444444444444444444444444444444444444444";
    let first = DiscoveryService::new().expect("daemon");
    let second = DiscoveryService::new().expect("daemon");
    let events = second
        .daemon
        .as_ref()
        .expect("enabled")
        .monitor()
        .expect("monitor");
    let a = first
        .register_terminal(PROJECT, "term-same", "dev", "host-a", None, 4400)
        .expect("register");
    // Let the first registration finish announcing before the second probes.
    std::thread::sleep(Duration::from_millis(1500));
    let b = second
        .register_terminal(PROJECT, "term-same", "dev", "host-b", None, 4400)
        .expect("register");
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut renamed = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match events.recv_timeout(left) {
            Ok(mdns_sd::DaemonEvent::NameChange(change)) => renamed.push(format!("{change:?}")),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = first.unregister(&a);
    let _ = second.unregister(&b);
    assert!(
        renamed.is_empty(),
        "the second registration was renamed: {renamed:?}"
    );
}

/// `stop_browse` for the type ends the daemon's query and sends the
/// listener `SearchStopped`; the continuous browse asks again and keeps
/// receiving.
#[test]
fn a_continuous_browse_survives_a_stop_browse_on_the_same_daemon() {
    const PROJECT: &str = "3333333333333333333333333333333333333333333333333333333333333333";
    let browser = DiscoveryService::new().expect("daemon");
    let table = PeerTable::new();
    let mut handle = browser
        .browse_peers_continuous(PROJECT, Arc::clone(&table))
        .expect("browse");
    browser
        .daemon
        .as_ref()
        .expect("enabled")
        .stop_browse(SERVICE_TYPE)
        .expect("stop_browse");
    // Let the thread see SearchStopped and re-issue before the peer joins.
    std::thread::sleep(Duration::from_millis(500));

    let registrar = DiscoveryService::new().expect("daemon");
    let instance = registrar
        .register_terminal(PROJECT, "term-after-stop", "dev", "h", None, 4325)
        .expect("register");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline
        && !table
            .snapshot()
            .iter()
            .any(|p| p.terminal_id == "term-after-stop")
    {
        table.wait_for_change(Duration::from_millis(200));
    }
    handle.stop();
    registrar.unregister(&instance).expect("goodbye");
    assert!(
        table
            .snapshot()
            .iter()
            .any(|p| p.terminal_id == "term-after-stop"),
        "the continuous browse still receives: {:?}",
        table.snapshot()
    );
}

fn timing(requery_every: Duration, offset: Arc<std::sync::atomic::AtomicI64>) -> BrowseTiming {
    BrowseTiming {
        requery_every,
        clock_jump: CLOCK_JUMP,
        now_wall: Arc::new(move || {
            let o = offset.load(Ordering::Relaxed);
            let now = std::time::SystemTime::now();
            if o >= 0 {
                now + Duration::from_secs(o as u64)
            } else {
                now - Duration::from_secs(o.unsigned_abs())
            }
        }),
    }
}

/// Fix round 1: a `ServiceRemoved` still queued on a retired receiver must
/// reach the table, or the peer would stay listed for good. Driven through
/// the generic drain helper (no channel type is constructible here without
/// a new dependency).
#[test]
fn draining_a_retired_receiver_applies_its_queued_removal() {
    let table = PeerTable::new();
    let fullname = "t_1._noriba._tcp.local.".to_string();
    table.apply(PeerEvent::Resolved(DiscoveredPeer {
        instance_name: fullname.clone(),
        project_tag: TAG.into(),
        terminal_id: "t".into(),
        role: "dev".into(),
        host: "host".into(),
        desc: None,
        port: 1,
        addresses: vec!["127.0.0.1".parse().unwrap()],
    }));
    assert_eq!(table.snapshot().len(), 1);
    let mut queued = vec![ServiceEvent::ServiceRemoved(
        SERVICE_TYPE.to_string(),
        fullname,
    )]
    .into_iter();
    drain_events(|| queued.next(), TAG, &table);
    assert!(table.snapshot().is_empty(), "{:?}", table.snapshot());
}

#[test]
fn requery_reason_prefers_a_wake_and_ignores_a_clock_going_back() {
    let t = BrowseTiming::default();
    assert_eq!(
        requery_reason(Duration::ZERO, Some(Duration::from_millis(150)), &t),
        None
    );
    assert_eq!(
        requery_reason(REQUERY_EVERY, Some(Duration::from_millis(150)), &t),
        Some("interval")
    );
    assert_eq!(
        requery_reason(Duration::ZERO, Some(CLOCK_JUMP), &t),
        Some("wake")
    );
    assert_eq!(
        requery_reason(REQUERY_EVERY, Some(CLOCK_JUMP), &t),
        Some("wake")
    );
    // A clock set back gives no step at all.
    assert_eq!(requery_reason(Duration::ZERO, None, &t), None);
}

#[test]
fn a_continuous_browse_requeries_after_the_interval_and_keeps_receiving() {
    const PROJECT: &str = "5555555555555555555555555555555555555555555555555555555555555555";
    let browser = DiscoveryService::new().expect("daemon");
    let table = PeerTable::new();
    let offset = Arc::new(std::sync::atomic::AtomicI64::new(0));
    let mut handle = browser
        .browse_with(
            PROJECT,
            Arc::clone(&table),
            timing(Duration::from_millis(300), offset),
        )
        .expect("browse");
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && handle.requery_count() < 2 {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        handle.requery_count() >= 2,
        "requeries: {}",
        handle.requery_count()
    );

    let registrar = DiscoveryService::new().expect("daemon");
    let instance = registrar
        .register_terminal(PROJECT, "term-after-requery", "dev", "h", None, 4326)
        .expect("register");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline
        && !table
            .snapshot()
            .iter()
            .any(|p| p.terminal_id == "term-after-requery")
    {
        table.wait_for_change(Duration::from_millis(200));
    }
    handle.stop();
    registrar.unregister(&instance).expect("goodbye");
    assert!(
        table
            .snapshot()
            .iter()
            .any(|p| p.terminal_id == "term-after-requery"),
        "the re-issued browse still receives: {:?}",
        table.snapshot()
    );
}

#[test]
fn a_wall_clock_jump_requeries_at_once_and_a_step_back_does_not() {
    const PROJECT: &str = "6666666666666666666666666666666666666666666666666666666666666666";
    let browser = DiscoveryService::new().expect("daemon");
    let offset = Arc::new(std::sync::atomic::AtomicI64::new(0));
    let mut handle = browser
        .browse_with(
            PROJECT,
            PeerTable::new(),
            timing(Duration::from_secs(3600), Arc::clone(&offset)),
        )
        .expect("browse");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(handle.requery_count(), 0, "no requery before the jump");

    offset.store(3600, Ordering::Relaxed); // one hour of sleep
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline && handle.requery_count() == 0 {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        handle.requery_count(),
        1,
        "a wake re-issues the browse once"
    );

    offset.store(-3600, Ordering::Relaxed); // the clock is set back
    std::thread::sleep(Duration::from_millis(600));
    handle.stop();
    assert_eq!(
        handle.requery_count(),
        1,
        "a clock set back re-issues nothing"
    );
}
