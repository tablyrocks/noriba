#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCode {
    Char(char),
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub modifiers: Modifiers,
}

impl KeyEvent {
    pub fn char(ch: char) -> Self {
        Self {
            code: KeyCode::Char(ch),
            modifiers: Modifiers::default(),
        }
    }

    pub fn special(code: KeyCode) -> Self {
        Self {
            code,
            modifiers: Modifiers::default(),
        }
    }

    pub fn with_modifiers(mut self, mods: Modifiers) -> Self {
        self.modifiers = mods;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_key_has_no_modifiers_by_default() {
        let k = KeyEvent::char('a');
        assert_eq!(k.code, KeyCode::Char('a'));
        assert!(!k.modifiers.ctrl);
        assert!(!k.modifiers.alt);
        assert!(!k.modifiers.shift);
    }

    #[test]
    fn special_key_wraps_code() {
        let k = KeyEvent::special(KeyCode::Enter);
        assert_eq!(k.code, KeyCode::Enter);
    }

    #[test]
    fn with_modifiers_returns_updated_event() {
        let k = KeyEvent::char('c').with_modifiers(Modifiers {
            ctrl: true,
            alt: false,
            shift: false,
        });
        assert!(k.modifiers.ctrl);
    }
}
