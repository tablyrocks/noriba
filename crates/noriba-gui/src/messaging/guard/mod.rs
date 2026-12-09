//! The per-project handshake policy of a messaging host.

use noriba_messaging::handshake::{
    InstanceId, ResponderGate, ResponderLease, SendLease, TicketCopy, TicketPolicy,
};

/// Interim until Task 20b; never released; branch builds use a throwaway passcode.
///
/// It keeps no tickets, opens every gate and holds no budget, so it limits no guessing at all: the
/// real policy (tickets, receive and send budgets, backoff) replaces it before the branch is finished.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenPolicy;

impl OpenPolicy {
    /// The lease of an `OfferPlan::Bare` attempt: it holds nothing, so spending or refunding it is a no-op.
    pub fn send_lease(&self) -> Box<dyn SendLease> {
        Box::new(OpenLease)
    }
}

/// Holds nothing; every settlement is a no-op.
struct OpenLease;

impl SendLease for OpenLease {
    fn spend(self: Box<Self>) {}
}

impl ResponderLease for OpenLease {
    fn msg2_write_started(&mut self) {}
    fn succeed(self: Box<Self>) {}
}

impl TicketPolicy for OpenPolicy {
    fn epoch(&self) -> u64 {
        0
    }

    fn ticket_for_offer(&self, _id: &[u8; 16], _peer: &InstanceId) -> Option<(TicketCopy, u64)> {
        None
    }

    fn accept_offer(&self, _id: &[u8; 16], _epoch: u64, _counter: u64) -> bool {
        false
    }

    fn mark_used(&self, _id: &[u8; 16], _epoch: u64) {}
}

impl ResponderGate for OpenPolicy {
    fn begin(&mut self, _ticketed: bool) -> Result<Box<dyn ResponderLease>, ()> {
        Ok(Box::new(OpenLease))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_policy_holds_no_tickets_and_always_opens() {
        let mut p = OpenPolicy;
        assert_eq!(p.epoch(), 0);
        assert!(p.ticket_for_offer(&[1; 16], &[2; 16]).is_none());
        assert!(!p.accept_offer(&[1; 16], 0, 1));
        let mut lease = p.begin(false).expect("a bare attempt opens");
        lease.msg2_write_started();
        lease.succeed();
        assert!(p.begin(true).is_ok());
        p.send_lease().spend();
    }
}
