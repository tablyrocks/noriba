//! The rows of the Network tab (#375, spec 5.5, v7): the PC layer only, "does that PC's lookup responder answer".
//! What a project has with a PC (connected, wrong passcode, not on that PC) is the project layer, built per
//! project from the same hub states. `combine` is pure so it can be tested without an `App` (which `cargo test`
//! cannot build).

use std::net::Ipv4Addr;

use noriba_messaging::named::NameState;

use noriba_config::network::NetworkSettings;

use crate::messaging::named::{LookupNameState, NameStatus};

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

/// The PC layer of one name (spec 5.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamedRowState {
    Resolving,
    NotFound,
    ThisPc,
    NoTunnel,
    /// Resolved and routable; the probe has not been answered yet, nor missed twice.
    Probing,
    /// Two probes in a row went unanswered.
    NoAnswer,
    /// A probe was answered.
    Reachable,
}

/// The PC layer of one name.
pub fn row_state(s: &NameStatus) -> NamedRowState {
    match &s.state {
        NameState::Resolving => NamedRowState::Resolving,
        NameState::NotFound => NamedRowState::NotFound,
        NameState::ThisPc => NamedRowState::ThisPc,
        NameState::Resolved(_) => match s.lookup {
            LookupNameState::NoTunnel => NamedRowState::NoTunnel,
            // The lookup thread has not judged the name yet: it is still being looked up.
            LookupNameState::Pending => NamedRowState::Resolving,
            LookupNameState::Probing => NamedRowState::Probing,
            LookupNameState::NoAnswer => NamedRowState::NoAnswer,
            LookupNameState::Reachable => NamedRowState::Reachable,
        },
    }
}

/// The Network tab's rows for the hub's name states.
pub fn combine(states: &[NameStatus]) -> Vec<NamedRowView> {
    states
        .iter()
        .map(|s| {
            let ips = match &s.state {
                NameState::Resolved(ips) => ips.clone(),
                _ => Vec::new(),
            };
            NamedRowView {
                name: s.name.clone(),
                ips,
                state: row_state(s),
            }
        })
        .collect()
}

impl App {
    /// The Network tab's rows, for the current hub state.
    pub fn named_status_view(&self) -> Vec<NamedRowView> {
        if let Some(rows) = &self.named_rows_override {
            return rows.clone();
        }
        let (states, _port) = self.named_hub.states();
        combine(&states)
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
        if states_changed {
            self.invalidate();
        }
        states_changed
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
        let (_, hub_port) = self.named_hub.states();
        let port = self.named_port_override.unwrap_or(hub_port);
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
            tags: Vec::new(),
        }
    }

    fn resolved(name: &str, ips: &[Ipv4Addr], lookup: LookupNameState) -> NameStatus {
        status(name, NameState::Resolved(ips.to_vec()), lookup)
    }

    #[test]
    fn this_pc_not_found_and_no_tunnel_pass_through() {
        let rows = combine(&[
            status("me", NameState::ThisPc, LookupNameState::Pending),
            status("gone", NameState::NotFound, LookupNameState::Pending),
            resolved("far", &[ip(9)], LookupNameState::NoTunnel),
            status("wait", NameState::Resolving, LookupNameState::Pending),
        ]);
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
    fn a_resolved_name_shows_the_probe_result_with_its_addresses() {
        let rows = combine(&[
            resolved("a", &[ip(84)], LookupNameState::Probing),
            resolved("b", &[ip(85)], LookupNameState::NoAnswer),
            resolved("c", &[ip(86)], LookupNameState::Reachable),
            resolved("d", &[ip(87)], LookupNameState::Pending),
        ]);
        let states: Vec<_> = rows.iter().map(|r| r.state.clone()).collect();
        assert_eq!(
            states,
            vec![
                NamedRowState::Probing,
                NamedRowState::NoAnswer,
                NamedRowState::Reachable,
                NamedRowState::Resolving,
            ]
        );
        assert_eq!(rows[2].ips, vec![ip(86)]);
    }

    #[test]
    fn the_rows_never_show_a_connection_even_when_a_tag_answered() {
        // A tag that answered is the project layer; the Network tab's row stays the PC's.
        let mut name = resolved("box", &[ip(84)], LookupNameState::Reachable);
        name.tags = vec![([7u8; 32], crate::messaging::named::TagLookup::Answered)];
        let rows = combine(&[name]);
        assert_eq!(rows[0].state, NamedRowState::Reachable);
        let shown = format!("{:?}", rows[0].state);
        assert!(!shown.contains("Connected") && !shown.contains("Answered"));
    }
}
