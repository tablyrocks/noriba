//! The rows of the Network tab (#375, spec 5.5): the hub's name states combined with what the projects'
//! directories hold. `combine` is pure so it can be tested without an `App` (which `cargo test` cannot build).

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddrV4};

use noriba_messaging::handshake::InstanceId;
use noriba_messaging::named::NameState;
use noriba_messaging::route::RouteError;

use noriba_config::network::NetworkSettings;

use crate::messaging::named::{LookupNameState, NameStatus};
use crate::messaging::status_view::route_reason;

use super::App;
use crate::state::modal::ModalForm;
use crate::state::modal::terminal_settings::SettingsTab;

/// What one configured name shows in the Network tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRowView {
    pub name: String,
    pub ips: Vec<Ipv4Addr>,
    pub state: NamedRowState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamedRowState {
    Resolving,
    NotFound,
    ThisPc,
    NoTunnel,
    NoAnswer,
    /// A peer answered but no session is up; `note` is a route refusal of one of its addresses (the lowest address wins).
    Answered {
        note: Option<String>,
    },
    /// Connected through this name, in this many projects.
    Connected(usize),
}

/// Combines the hub's states with the directories. `usable_by_project` holds, per project, the instances of its
/// `Usable` directory rows. A row is `Connected(n)` when `n >= 1` projects hold an instance proved for the name
/// (matched by instance, never by address).
pub fn combine(
    states: &[NameStatus],
    proved: &HashMap<String, HashSet<InstanceId>>,
    usable_by_project: &[HashSet<InstanceId>],
    route_refusals: &[(SocketAddrV4, RouteError)],
) -> Vec<NamedRowView> {
    states
        .iter()
        .map(|s| {
            let (ips, state) = match &s.state {
                NameState::Resolving => (Vec::new(), NamedRowState::Resolving),
                NameState::NotFound => (Vec::new(), NamedRowState::NotFound),
                NameState::ThisPc => (Vec::new(), NamedRowState::ThisPc),
                NameState::Resolved(ips) => {
                    let state = match s.lookup {
                        LookupNameState::NoTunnel => NamedRowState::NoTunnel,
                        // No query has a result yet: the name is still being looked up.
                        LookupNameState::Pending => NamedRowState::Resolving,
                        LookupNameState::NoAnswer => NamedRowState::NoAnswer,
                        LookupNameState::Answered => {
                            answered(&s.name, ips, proved, usable_by_project, route_refusals)
                        }
                    };
                    (ips.clone(), state)
                }
            };
            NamedRowView {
                name: s.name.clone(),
                ips,
                state,
            }
        })
        .collect()
}

/// `Connected(n)` when `n >= 1` projects hold a `Usable` row of an instance proved for `name`, else `Answered`
/// with a route refusal of one of the name's addresses (the lowest address, then the lowest reason) as its note.
fn answered(
    name: &str,
    ips: &[Ipv4Addr],
    proved: &HashMap<String, HashSet<InstanceId>>,
    usable_by_project: &[HashSet<InstanceId>],
    route_refusals: &[(SocketAddrV4, RouteError)],
) -> NamedRowState {
    if let Some(instances) = proved.get(name) {
        let n = usable_by_project
            .iter()
            .filter(|usable| !usable.is_disjoint(instances))
            .count();
        if n >= 1 {
            return NamedRowState::Connected(n);
        }
    }
    // Deterministic whatever the project order: the refusal with the lowest address, then the lowest reason text.
    let note = route_refusals
        .iter()
        .filter(|(addr, _)| ips.contains(addr.ip()))
        .map(|(addr, why)| (*addr, route_reason(*why)))
        .min()
        .map(|(_, reason)| reason.to_string());
    NamedRowState::Answered { note }
}

impl App {
    /// The Network tab's rows, for the current hub state and every project's directory.
    pub fn named_status_view(&self) -> Vec<NamedRowView> {
        if let Some(rows) = &self.named_rows_override {
            return rows.clone();
        }
        let (states, _port) = self.named_hub.states();
        let proved = self.named_hub.proved();
        let usable: Vec<HashSet<InstanceId>> = self
            .messaging_nets
            .values()
            .map(|net| {
                net.directory
                    .snapshot()
                    .into_iter()
                    .filter(|row| row.live)
                    .map(|row| row.instance)
                    .collect()
            })
            .collect();
        let refusals: Vec<(SocketAddrV4, RouteError)> = self
            .messaging_nets
            .values()
            .flat_map(|net| net.guard.status().route_refusals)
            .collect();
        combine(&states, &proved, &usable, &refusals)
    }

    /// The hub's wake narrowed to what is visible: a change of the named-peer states repaints the Settings modal
    /// only while it is open on the Network tab (the one place that draws them). Returns whether it repainted. A
    /// change seen while the modal shows another tab, or no modal is open, is dropped: the Network tab reads the
    /// current states when it is drawn.
    pub(crate) fn sync_named_status_modal(&mut self) -> bool {
        let version = self.named_hub.states_version();
        let states_changed = version != self.named_states_seen;
        self.named_states_seen = version;
        let on_network_tab = self.state.modal_stack.last().is_some_and(
            |m| matches!(&m.form, ModalForm::TerminalSettings(s) if s.tab == SettingsTab::Network),
        );
        if !on_network_tab {
            return false;
        }
        // `Connected (n)` follows the proved instances and the directories, which do not move the states version
        // (a session coming up or ending does not change what the lookup thread publishes).
        let connected: Vec<(usize, usize)> = self
            .named_status_view()
            .iter()
            .enumerate()
            .filter_map(|(i, row)| match row.state {
                NamedRowState::Connected(n) => Some((i, n)),
                _ => None,
            })
            .collect();
        let connected_changed = connected != self.named_connected_seen;
        self.named_connected_seen = connected;
        if states_changed || connected_changed {
            self.invalidate();
        }
        states_changed || connected_changed
    }

    /// Hands the Network tab the current states of its names and of the lookup port, for the paint that follows.
    /// Does nothing unless a Settings modal is open on that tab (the only place the states are drawn).
    pub(crate) fn feed_network_live(&mut self) {
        let showing = self.state.modal_stack.iter().any(
            |m| matches!(&m.form, ModalForm::TerminalSettings(s) if s.tab == SettingsTab::Network),
        );
        if !showing {
            return;
        }
        let rows = self.named_status_view();
        let (_, port) = self.named_hub.states();
        for modal in &mut self.state.modal_stack {
            if let ModalForm::TerminalSettings(s) = &mut modal.form
                && s.tab == SettingsTab::Network
            {
                s.network.set_live(rows.clone(), port);
            }
        }
    }

    /// Applies the `[network]` settings the user saved: sanitizes them, and when they differ from the ones in force
    /// stores them, tells the named-peer service and queues a settings save. The same settings change nothing.
    pub fn apply_network_settings(&mut self, new: NetworkSettings) {
        let new = new.sanitized();
        if new == self.settings.network {
            return;
        }
        self.named_peers.reconfigure((&new).into());
        self.settings.network = new;
        self.mark_settings_dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(d: u8) -> Ipv4Addr {
        Ipv4Addr::new(100, 120, 19, d)
    }

    fn status(name: &str, state: NameState, lookup: LookupNameState) -> NameStatus {
        NameStatus {
            name: name.into(),
            state,
            lookup,
        }
    }

    fn resolved(name: &str, ips: &[Ipv4Addr], lookup: LookupNameState) -> NameStatus {
        status(name, NameState::Resolved(ips.to_vec()), lookup)
    }

    fn proved(name: &str, instances: &[InstanceId]) -> HashMap<String, HashSet<InstanceId>> {
        HashMap::from([(name.to_owned(), instances.iter().copied().collect())])
    }

    fn set(instances: &[InstanceId]) -> HashSet<InstanceId> {
        instances.iter().copied().collect()
    }

    #[test]
    fn a_proved_instance_usable_in_two_projects_is_connected_in_2() {
        let a = [1u8; 16];
        let rows = combine(
            &[resolved("box", &[ip(84)], LookupNameState::Answered)],
            &proved("box", &[a]),
            &[set(&[a]), set(&[a]), set(&[])],
            &[],
        );
        assert_eq!(rows[0].state, NamedRowState::Connected(2));
        assert_eq!(rows[0].ips, vec![ip(84)]);
    }

    #[test]
    fn answered_with_no_usable_row_stays_answered() {
        let a = [1u8; 16];
        let rows = combine(
            &[resolved("box", &[ip(84)], LookupNameState::Answered)],
            &proved("box", &[a]),
            &[set(&[])],
            &[],
        );
        assert_eq!(rows[0].state, NamedRowState::Answered { note: None });
    }

    #[test]
    fn this_pc_not_found_and_no_tunnel_pass_through() {
        let rows = combine(
            &[
                status("me", NameState::ThisPc, LookupNameState::Pending),
                status("gone", NameState::NotFound, LookupNameState::Pending),
                resolved("far", &[ip(9)], LookupNameState::NoTunnel),
                status("wait", NameState::Resolving, LookupNameState::Pending),
            ],
            &HashMap::new(),
            &[],
            &[],
        );
        let states: Vec<_> = rows.iter().map(|r| r.state.clone()).collect();
        assert_eq!(
            states,
            vec![
                NamedRowState::ThisPc,
                NamedRowState::NotFound,
                NamedRowState::NoTunnel,
                NamedRowState::Resolving,
            ]
        );
        assert_eq!(rows[0].name, "me");
    }

    #[test]
    fn resolved_with_no_query_result_yet_is_resolving() {
        let rows = combine(
            &[resolved("box", &[ip(84)], LookupNameState::Pending)],
            &HashMap::new(),
            &[],
            &[],
        );
        assert_eq!(rows[0].state, NamedRowState::Resolving);
    }

    #[test]
    fn resolved_with_no_answer_is_no_answer() {
        let rows = combine(
            &[resolved("box", &[ip(84)], LookupNameState::NoAnswer)],
            &HashMap::new(),
            &[],
            &[],
        );
        assert_eq!(rows[0].state, NamedRowState::NoAnswer);
    }

    #[test]
    fn connected_matches_by_instance_not_by_address() {
        // Another instance is Usable (it could even sit at the same IP); the proved one is not.
        let proved_instance = [1u8; 16];
        let other = [2u8; 16];
        let rows = combine(
            &[resolved("box", &[ip(84)], LookupNameState::Answered)],
            &proved("box", &[proved_instance]),
            &[set(&[other])],
            &[],
        );
        assert_eq!(rows[0].state, NamedRowState::Answered { note: None });
    }

    #[test]
    fn the_answered_note_is_the_route_refusal_of_one_of_the_names_ips() {
        let refused = SocketAddrV4::new(ip(84), 7000);
        let elsewhere = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 6), 7000);
        let rows = combine(
            &[resolved("box", &[ip(84)], LookupNameState::Answered)],
            &HashMap::new(),
            &[],
            &[
                (elsewhere, RouteError::LeavesLan),
                (refused, RouteError::LeavesTunnel),
            ],
        );
        assert_eq!(
            rows[0].state,
            NamedRowState::Answered {
                note: Some("route leaves the tunnel".into())
            }
        );
        assert_eq!(
            route_reason(RouteError::LeavesTunnel),
            "route leaves the tunnel"
        );
    }

    #[test]
    fn a_refusal_of_an_address_that_is_not_the_names_gives_no_note() {
        let elsewhere = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 6), 7000);
        let rows = combine(
            &[resolved("box", &[ip(84)], LookupNameState::Answered)],
            &HashMap::new(),
            &[],
            &[(elsewhere, RouteError::LeavesLan)],
        );
        assert_eq!(rows[0].state, NamedRowState::Answered { note: None });
    }

    #[test]
    fn the_answered_note_does_not_depend_on_the_order_of_the_refusals() {
        let lan = SocketAddrV4::new(ip(84), 7000);
        let tun = SocketAddrV4::new(ip(84), 7001);
        let states = [resolved("box", &[ip(84)], LookupNameState::Answered)];
        let a = [
            (tun, RouteError::LeavesTunnel),
            (lan, RouteError::SourceChanged),
        ];
        let b = [a[1], a[0]];
        let note = |r: &[(SocketAddrV4, RouteError)]| {
            combine(&states, &HashMap::new(), &[], r)[0].state.clone()
        };
        assert_eq!(note(&a), note(&b));
        assert_eq!(
            note(&a),
            NamedRowState::Answered {
                note: Some("connection source address changed".into())
            }
        );
    }
}
