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

/// What the handshakes see through `&dyn TicketPolicy` is the handle's own epoch, not the live one.
#[test]
fn the_ticket_policy_of_a_hosts_handle_reports_its_pinned_epoch() {
    use noriba_messaging::handshake::TicketPolicy;
    let project = project();
    let host = project.for_host();
    let before = host.epoch();
    project.advance_epoch();
    let policy: &dyn TicketPolicy = &host;
    assert_eq!(policy.epoch(), before, "the pin, not the live epoch");
    let policy: &dyn TicketPolicy = &project;
    assert_eq!(
        policy.epoch(),
        before + 1,
        "the project's own handle follows"
    );
}

#[test]
fn a_stale_handle_offers_accepts_and_marks_no_ticket_of_the_live_epoch() {
    use noriba_messaging::handshake::{PendingTicket, TicketPolicy};
    let project = project();
    project.set_own_instance([0x0F; 16]);
    let host = project.for_host();
    project.advance_epoch();
    let peer = [9u8; 16];
    let id = [1u8; 16];
    project.install_ticket(PendingTicket {
        id,
        secret: zeroize::Zeroizing::new([0x81; 32]),
        peer,
        epoch: project.epoch(),
    });
    assert!(project.has_tickets(&peer));
    let live = project.epoch();
    // The project's own handle serves the ticket (the control) ...
    assert!(TicketPolicy::ticket_for_offer(&project, &id, &peer).is_some());
    // ... a stale host's does not offer it, plan it, accept it, or mark it used.
    assert!(host.offer_plan(&peer).is_empty());
    // The stale plan took no counter: the project's own first plan still starts at 1.
    let plan = project.offer_plan(&peer);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].1, 1, "the stale handle's plan moved no counter");
    assert!(TicketPolicy::ticket_for_offer(&host, &id, &peer).is_none());
    assert!(!TicketPolicy::accept_offer(&host, &id, live, 1));
    TicketPolicy::mark_used(&host, &id, live);
    assert_eq!(project.ticket_used(&id), Some(false));
    assert!(TicketPolicy::accept_offer(&project, &id, live, 1));
}
