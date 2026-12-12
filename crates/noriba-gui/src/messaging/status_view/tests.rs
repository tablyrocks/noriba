use std::net::{Ipv4Addr, SocketAddrV4};

use noriba_messaging::route::RouteError;

use super::*;

fn quiet() -> GuardStatus {
    GuardStatus {
        epoch: 1,
        source_backoffs: 0,
        address_backoffs: 0,
        paused: Vec::new(),
        reserve_hints: 0,
        dial_hints: 0,
        route_refusals: Vec::new(),
        epoch_discards: 0,
        hourly_retry_bad_tags: 0,
    }
}

fn addr(last: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, last), port)
}

#[test]
fn a_quiet_host_adds_no_lines() {
    assert!(diagnostic_lines(&quiet(), 0).is_empty());
}

#[test]
fn the_dropped_incoming_count_is_shown() {
    assert_eq!(
        diagnostic_lines(&quiet(), 7),
        vec!["Incoming-Dropped: 7".to_string()]
    );
}

#[test]
fn the_epoch_discard_count_is_shown() {
    let mut s = quiet();
    s.epoch_discards = 3;
    assert_eq!(
        diagnostic_lines(&s, 0),
        vec!["Epoch-Discards: 3".to_string()]
    );
}

#[test]
fn the_four_route_reasons_are_distinct_strings() {
    assert_eq!(route_reason(RouteError::LeavesLan), "route leaves the LAN");
    assert_eq!(
        route_reason(RouteError::InterfacesUnavailable),
        "network interface list unavailable"
    );
    assert_eq!(
        route_reason(RouteError::SourceChanged),
        "connection source address changed"
    );
    assert_eq!(
        route_reason(RouteError::LeavesTunnel),
        "route leaves the tunnel"
    );
}

#[test]
fn each_refused_address_gets_one_line_with_its_own_reason() {
    let mut s = quiet();
    s.route_refusals = vec![
        (addr(5, 7000), RouteError::LeavesLan),
        (addr(6, 7001), RouteError::InterfacesUnavailable),
    ];
    assert_eq!(
        diagnostic_lines(&s, 0),
        vec![
            "Route-Refused: 192.168.1.5:7000 (route leaves the LAN)".to_string(),
            "Route-Refused: 192.168.1.6:7001 (network interface list unavailable)".to_string(),
        ]
    );
}

#[test]
fn all_the_lines_come_in_a_fixed_order() {
    let mut s = quiet();
    s.epoch_discards = 2;
    s.route_refusals = vec![(addr(5, 7000), RouteError::LeavesLan)];
    assert_eq!(
        diagnostic_lines(&s, 4),
        vec![
            "Incoming-Dropped: 4".to_string(),
            "Epoch-Discards: 2".to_string(),
            "Route-Refused: 192.168.1.5:7000 (route leaves the LAN)".to_string(),
        ]
    );
}
