//! The per-session content generation behind preview-card redraw decisions,
//! and the viewport helpers of [`Session`] that bump it.

use super::Session;

impl Session {
    /// See [`ContentGeneration`].
    pub fn content_generation(&self) -> u64 {
        self.generation.get()
    }

    /// Shift the viewport by `delta` rows. Positive `delta` walks into
    /// history (toward older rows), negative `delta` walks back toward
    /// live.
    /// Returns whether the viewport moved.
    pub fn scroll_by(&mut self, delta: i32) -> bool {
        let before = self.terminal.viewport_top();
        self.terminal.scroll_by(delta);
        self.note_viewport_move(before)
    }

    /// Snap the viewport back to the live tail. Called from `App` after
    /// any key press that will be forwarded to the PTY.
    pub fn scroll_to_live(&mut self) {
        let before = self.terminal.viewport_top();
        self.terminal.scroll_to_live();
        self.note_viewport_move(before);
    }

    fn note_viewport_move(&mut self, before: usize) -> bool {
        let moved = self.terminal.viewport_top() != before;
        if moved {
            self.generation.bump();
        }
        moved
    }

    /// Get ready for input the user is about to send to the shell: snap
    /// to the live tail and drop the selection. Shell output no longer
    /// clears a selection (v0.4.13), so typing is what dismisses it.
    /// Returns whether noriba's own view changed (viewport moved or a
    /// selection dropped); only a viewport move bumps the generation.
    pub fn prepare_for_typing(&mut self) -> bool {
        let before = self.terminal.viewport_top();
        self.terminal.scroll_to_live();
        let moved = self.note_viewport_move(before);
        let had_selection = self.terminal.selection().is_some();
        self.terminal.clear_selection();
        moved || had_selection
    }
}

/// Bumped whenever what a preview card shows of this session may have changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ContentGeneration(u64);

impl ContentGeneration {
    /// Advance to the next generation.
    pub fn bump(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }

    /// The current generation number.
    pub fn get(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Session, session_with_fake};
    use noriba_pty::FakePty;
    use std::sync::{Arc, Mutex};

    fn accumulate_scrollback(session: &mut Session, fake: &Arc<Mutex<FakePty>>, n: usize) {
        let mut payload = Vec::new();
        for i in 0..n {
            payload.push(b'A' + (i as u8 % 26));
            payload.extend_from_slice(b"\r\n");
        }
        fake.lock().unwrap().push_incoming(&payload);
        session.pump();
    }

    #[test]
    fn bump_advances_the_number() {
        let mut g = ContentGeneration::default();
        assert_eq!(g.get(), 0);
        g.bump();
        assert_eq!(g.get(), 1);
    }

    #[test]
    fn generation_advances_on_fed_bytes_and_not_on_an_empty_pump() {
        let (mut s, fake) = session_with_fake(6, 3);
        let g0 = s.content_generation();
        s.pump();
        assert_eq!(s.content_generation(), g0);
        fake.lock().unwrap().push_incoming(b"abc");
        s.pump();
        assert_ne!(s.content_generation(), g0);
    }

    #[test]
    fn generation_advances_on_resize() {
        let (mut s, _) = session_with_fake(6, 3);
        let g0 = s.content_generation();
        s.resize(6, 3).unwrap();
        assert_eq!(s.content_generation(), g0);
        s.resize(8, 4).unwrap();
        assert_ne!(s.content_generation(), g0);
    }

    #[test]
    fn scroll_by_reports_movement_and_bumps_only_when_it_moved() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 8);
        let g0 = s.content_generation();
        assert!(s.scroll_by(2));
        let g1 = s.content_generation();
        assert_ne!(g1, g0);
        assert!(s.scroll_by(-2));
        assert_ne!(s.content_generation(), g1);
        let g2 = s.content_generation();
        // At the live edge a further step toward live does not move.
        assert!(!s.scroll_by(-1));
        assert_eq!(s.content_generation(), g2);
        // At the oldest row a further step into history does not move.
        s.scroll_by(1000);
        let g3 = s.content_generation();
        assert!(!s.scroll_by(1));
        assert_eq!(s.content_generation(), g3);
    }

    #[test]
    fn scroll_to_live_bumps_only_when_it_moved() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 8);
        s.scroll_by(2);
        let g0 = s.content_generation();
        s.scroll_to_live();
        let g1 = s.content_generation();
        assert_ne!(g1, g0);
        s.scroll_to_live();
        assert_eq!(s.content_generation(), g1);
    }

    #[test]
    fn prepare_for_typing_reports_a_local_change() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 8);
        // Live, no selection: nothing changed.
        let g0 = s.content_generation();
        assert!(!s.prepare_for_typing());
        assert_eq!(s.content_generation(), g0);
        // Scrolled back: the viewport moves.
        s.scroll_by(3);
        let g1 = s.content_generation();
        assert!(s.prepare_for_typing());
        assert_ne!(s.content_generation(), g1);
        // A selection alone is reported but does not bump the generation.
        s.begin_selection(0, 0, noriba_terminal::SelectionMode::Character);
        s.update_selection(0, 1);
        let g2 = s.content_generation();
        assert!(s.prepare_for_typing());
        assert_eq!(s.content_generation(), g2);
        assert!(!s.prepare_for_typing());
    }

    #[test]
    fn reconnect_bumps_the_content_generation() {
        let (mut s, _) = session_with_fake(20, 3);
        let g0 = s.content_generation();
        s.reconnect(Box::new(FakePty::new()));
        assert_ne!(
            s.content_generation(),
            g0,
            "the banner changes what the preview card shows"
        );
    }

    #[test]
    fn the_alternate_screen_never_scrolls() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 8);
        fake.lock().unwrap().push_incoming(b"\x1b[?1049h");
        s.pump();
        assert_eq!(s.terminal().viewport_top(), 0);
        let g0 = s.content_generation();
        assert!(!s.scroll_by(2));
        assert_eq!(s.content_generation(), g0);
    }
}
