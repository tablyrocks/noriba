//! A host's pinned handle (spec 5.7 "資格の世代"): it belongs to the epoch that was live when its host was
//! made, whatever the project's live epoch becomes.

use super::*;
use noriba_messaging::route::RouteError;
use std::net::{Ipv4Addr, SocketAddrV4};

fn project() -> ProjectGuard {
    ProjectGuard::new(Arc::new(FakeClock::new()))
}

#[test]
fn a_hosts_handle_keeps_its_epoch_while_the_live_one_moves_on() {
    let project = project();
    project.advance_epoch();
    let host = project.for_host();
    assert_eq!(
        (host.epoch(), host.live_epoch(), host.is_stale()),
        (1, 1, false)
    );
    project.advance_epoch();
    assert_eq!(
        (host.epoch(), host.live_epoch(), host.is_stale()),
        (1, 2, true)
    );
    assert_eq!(
        project.epoch(),
        2,
        "the project's own handle follows the live epoch"
    );
    assert!(!project.is_stale());
    assert_eq!(
        project.for_host().epoch(),
        2,
        "a host made later belongs to the later epoch"
    );
}

#[test]
fn a_stale_handle_is_given_no_send_lease_and_spends_nothing_of_the_new_epoch() {
    let project = project();
    let host = project.for_host();
    assert!(
        host.try_send_lease().is_some(),
        "the live epoch's host gets one"
    );
    project.advance_epoch();
    let budget = project.budgets().0;
    assert!(host.try_send_lease().is_none());
    assert_eq!(
        project.budgets().0,
        budget,
        "the new epoch's send budget is untouched"
    );
}

#[test]
fn what_a_stale_handle_reports_under_its_epoch_is_ignored() {
    let project = project();
    let host = project.for_host();
    project.advance_epoch();
    let addr = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 5), 7000);
    host.record_route_refusal(host.epoch(), addr, RouteError::LeavesLan);
    assert!(project.status().route_refusals.is_empty());
}
