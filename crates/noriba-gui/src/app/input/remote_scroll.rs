//! Routing remote keyboard shortcuts and mouse wheel events for remote terminals (#174).

use noriba_messaging::mirror::{
    InputAction, InputKey, supports_edit_keys, supports_input, supports_scroll_input,
};

use crate::app::App;

impl App {
    /// Send an `InputKey` to the active remote terminal.
    ///
    /// If the remote input panel is open, delegates to `send_remote_input_key`.
    /// Otherwise, verifies peer input capability, scroll input support (for
    /// page/scroll keys) and edit key support (for edit keys), creates a
    /// sequence number, and forwards via recorder or messaging host.
    pub(crate) fn send_remote_active_key(&mut self, key: InputKey) -> bool {
        if !self.active_is_remote() {
            return false;
        }
        let Some(tid) = self.state.active_terminal else {
            return false;
        };
        if self.state.remote_input.is_some() {
            return self.send_remote_input_key(key);
        }
        let Some(terminal) = self.state.remote.get(tid) else {
            return false;
        };
        let (peer, remote_id) = (terminal.peer.clone(), terminal.remote_id);
        let Some(remote_peer) = self.state.remote.peer(&peer) else {
            return false;
        };
        let project = remote_peer.project;
        if !supports_input(&remote_peer.app_version) {
            return false;
        }
        let is_scroll_or_page = matches!(
            key,
            InputKey::PageUp | InputKey::PageDown | InputKey::ScrollUp | InputKey::ScrollDown
        );
        if is_scroll_or_page && !supports_scroll_input(&remote_peer.app_version) {
            return false;
        }
        // An edit key the peer would not decode is never sent (#452).
        if key.is_edit() && !supports_edit_keys(&remote_peer.app_version) {
            return false;
        }
        // Before the input, so the resize does not undo what it scrolls.
        self.flush_viewer_fit();
        self.state.next_reply_seq += 1;
        let seq = self.state.next_reply_seq;
        let action = InputAction::Key(key);
        match &mut self.remote_input_recorder {
            Some(rec) => {
                rec.sends.push((peer.clone(), seq, remote_id, action));
                rec.accept
            }
            None => self
                .messaging
                .get(&project)
                .is_some_and(|host| host.send_remote_input(&peer, seq, remote_id, action)),
        }
    }

    /// Test seam: `send_remote_active_key` for integration tests.
    #[doc(hidden)]
    pub fn test_send_remote_active_key(&mut self, key: InputKey) -> bool {
        self.send_remote_active_key(key)
    }
}
