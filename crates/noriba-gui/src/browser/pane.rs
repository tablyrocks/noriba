//! Spec §5.2: a terminal has a file slot and a web slot sharing one pane
//! beside the terminal. Which one is in front is a pure rule.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaneFront {
    File,
    Web,
}

/// Both slots filled: the stored front (default `File`); one: that one;
/// none: no pane.
pub fn effective_front(file: bool, web: bool, stored: Option<PaneFront>) -> Option<PaneFront> {
    match (file, web) {
        (true, true) => Some(stored.unwrap_or(PaneFront::File)),
        (true, false) => Some(PaneFront::File),
        (false, true) => Some(PaneFront::Web),
        (false, false) => None,
    }
}
