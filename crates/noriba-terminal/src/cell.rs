#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attributes {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub reverse: bool,
}

/// A single terminal grid cell.
///
/// `ch` holds the leading Unicode scalar for the cluster the cell
/// represents. For single-scalar cells (ASCII, CJK, single-code-point
/// emoji, continuation cells) this is the only content and `text` is
/// `None`. For clusters that combine multiple scalars (VS16/VS15,
/// ZWJ sequences, skin-tone modifiers, regional-indicator pairs) the
/// full cluster is retained in `text` while `ch` keeps the first
/// scalar for cursor / SGR / hit-testing paths that only need one
/// character to reason about.
///
/// `text` is `Arc<str>` because the grid is cloned wholesale on
/// reflow/resize; the reference-count bump keeps cluster clones
/// zero-copy on that hot path. `Option` skips the allocation entirely
/// for the ASCII/CJK common case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub text: Option<std::sync::Arc<str>>,
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attributes,
    /// OSC 8 hyperlink URI this cell belongs to (http / https / file only).
    pub link: Option<std::sync::Arc<str>>,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            text: None,
            fg: Color::default(),
            bg: Color::default(),
            attrs: Attributes::default(),
            link: None,
        }
    }
}

impl Cell {
    pub fn new(ch: char) -> Self {
        Self {
            ch,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_default_is_space_with_default_colors() {
        let c = Cell::default();
        assert_eq!(c.ch, ' ');
        assert_eq!(c.fg, Color::Default);
        assert_eq!(c.bg, Color::Default);
        assert!(!c.attrs.bold);
    }

    #[test]
    fn cell_new_sets_char_and_defaults_the_rest() {
        let c = Cell::new('A');
        assert_eq!(c.ch, 'A');
        assert_eq!(c.fg, Color::Default);
    }

    #[test]
    fn default_cell_has_no_cluster_text() {
        let c = Cell::default();
        assert_eq!(c.ch, ' ');
        assert!(c.text.is_none());
    }

    #[test]
    fn cell_is_cloneable() {
        let c1 = Cell {
            ch: '\u{2764}',
            link: None,
            text: Some(std::sync::Arc::<str>::from("\u{2764}\u{FE0F}")),
            fg: Color::default(),
            bg: Color::default(),
            attrs: Attributes::default(),
        };
        let c2 = c1.clone();
        assert_eq!(c1.ch, c2.ch);
        assert_eq!(c1.text.as_deref(), c2.text.as_deref());
        // Arc pointer equality — clone must share the same allocation
        assert!(std::sync::Arc::ptr_eq(
            c1.text.as_ref().unwrap(),
            c2.text.as_ref().unwrap()
        ));
    }
}
