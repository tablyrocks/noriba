//! Identifiers for widgets that participate in IME / focus / hit-test
//! routing. Phase 0 only defines `MainTerminal` since the current UI
//! has a single interactive surface — later Phases will add variants
//! for the sidebar's edit fields, project rename inline input, etc.

/// A widget within noriba's UI that can receive input events and
/// keyboard focus. Values are stable across the app's lifetime so
/// event streams can be tagged (`DispatchOp::WidgetImeComposition`
/// carries one). Compared for equality only — no ordering meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    /// The main terminal canvas — currently the only IME-consuming
    /// widget. Every keystroke and every IME composition flows here
    /// while it's focused.
    MainTerminal,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_terminal_equals_itself() {
        assert_eq!(WidgetId::MainTerminal, WidgetId::MainTerminal);
    }

    #[test]
    fn widget_id_is_copy() {
        // Compile-time check via mem::swap on a Copy value — this
        // regression-guards against accidentally making WidgetId non-Copy.
        let a = WidgetId::MainTerminal;
        let _b = a;
        let _c = a; // Still usable after being copied
    }
}
