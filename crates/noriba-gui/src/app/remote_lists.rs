//! #474: a remote terminal's sidebar list, from the mirror inbox into the
//! `ListHub` under the terminal's local id.

use std::collections::HashMap;

use noriba_messaging::mirror::TerminalUuid;

use super::App;
use crate::messaging::mirror_lists::RemoteList;
use crate::messaging::mirror_watch::PeerKey;
use crate::state::ids::ProjectId;

impl App {
    /// Applies the lists of `pid`'s inbox, after that pass's events and
    /// screens: a terminal that stopped sharing in the same pass must not get
    /// its list back. Reports whether the shown (active) list changed; only
    /// that asks for a frame.
    pub(super) fn apply_remote_lists(
        &mut self,
        pid: ProjectId,
        lists: HashMap<(PeerKey, TerminalUuid), Option<RemoteList>>,
    ) -> bool {
        let mut active_changed = false;
        for ((peer, remote), list) in lists {
            let Some(tid) = self.state.remote.known(&peer, remote) else {
                continue;
            };
            let shown_here = self
                .state
                .remote
                .get(tid)
                .is_some_and(|t| t.project == pid && t.shares_screen);
            if !shown_here {
                continue;
            }
            let changed = match list {
                Some(list) => {
                    self.state
                        .lists
                        .replace_remote(tid, list.title, list.labels);
                    true
                }
                None => self.state.lists.clear(tid),
            };
            if changed && self.state.active_terminal == Some(tid) {
                self.list_changed();
                active_changed = true;
            }
        }
        active_changed
    }
}
