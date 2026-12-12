//! The diagnostic lines of `msg status` (spec 5.3 / 5.4 / 5.7, N4): what the host dropped and why a route was
//! not taken. Each line appears only when there is something to say, so a quiet host answers as it always did.

use noriba_messaging::route::RouteError;

use super::guard::GuardStatus;

/// The words of a route refusal in `msg status` (and in a per-target result). The three reasons are distinct:
/// a user told the route leaves the LAN looks at a VPN, one told the interface list is unavailable looks at the
/// OS, and a changed source is neither.
pub fn route_reason(why: RouteError) -> &'static str {
    match why {
        RouteError::LeavesLan => "route leaves the LAN",
        RouteError::InterfacesUnavailable => "network interface list unavailable",
        RouteError::SourceChanged => "connection source address changed",
        RouteError::LeavesTunnel => "route leaves the tunnel",
    }
}

/// The lines to add to the `msg status` answer, in order, without line breaks: the incoming messages dropped
/// because the queue was full, the reports discarded for a stale credential epoch, and one line per address
/// whose last route was refused.
pub fn diagnostic_lines(status: &GuardStatus, incoming_dropped: u64) -> Vec<String> {
    let mut lines = Vec::new();
    if incoming_dropped > 0 {
        lines.push(format!("Incoming-Dropped: {incoming_dropped}"));
    }
    if status.epoch_discards > 0 {
        lines.push(format!("Epoch-Discards: {}", status.epoch_discards));
    }
    for (addr, why) in &status.route_refusals {
        lines.push(format!("Route-Refused: {addr} ({})", route_reason(*why)));
    }
    lines
}

#[cfg(test)]
mod tests;
