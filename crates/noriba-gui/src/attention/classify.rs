//! The window-title table (spec §2.4): which agent titles mean "working"
//! and which mean "waiting for the user". One place, pinned by tests;
//! when an agent changes its titles, edit this table.

/// What a window title says about the program in the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TitleClass {
    Working,
    Waiting,
    /// Not an agent title we know (plain shells, paths, Codex's
    /// marker-less idle title).
    #[default]
    Unknown,
}

pub fn classify_title(title: &str) -> TitleClass {
    let title = title.trim_start();
    // Codex: approval / question prompt, blinking `[ ! ]` / `[ . ]`.
    if title.starts_with("[ ! ] Action Required") || title.starts_with("[ . ] Action Required") {
        return TitleClass::Waiting;
    }
    let Some(first) = title.chars().next() else {
        return TitleClass::Unknown;
    };
    match first {
        // Claude Code: ◐ / ◑ alternate while working.
        '\u{25D0}' | '\u{25D1}' => TitleClass::Working,
        // Codex: braille spinner.
        '\u{2800}'..='\u{28FF}' => TitleClass::Working,
        // Gemini CLI: ✦ / ⏲ while working.
        '\u{2726}' | '\u{23F2}' => TitleClass::Working,
        // Claude Code: ✳ at the prompt and at a permission prompt.
        '\u{2733}' => TitleClass::Waiting,
        // Gemini CLI: ✋ action required, ◇ ready.
        '\u{270B}' | '\u{25C7}' => TitleClass::Waiting,
        _ => TitleClass::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_code_titles() {
        assert_eq!(classify_title("◐ Fix the parser"), TitleClass::Working);
        assert_eq!(classify_title("◑ Fix the parser"), TitleClass::Working);
        assert_eq!(classify_title("✳ Claude Code"), TitleClass::Waiting);
        assert_eq!(classify_title("✳ Fix the parser"), TitleClass::Waiting);
    }

    #[test]
    fn codex_titles() {
        assert_eq!(classify_title("⠋ thread | noriba"), TitleClass::Working);
        assert_eq!(classify_title("\u{2800} edge"), TitleClass::Working);
        assert_eq!(classify_title("\u{28FF} edge"), TitleClass::Working);
        assert_eq!(classify_title("\u{27FF} outside"), TitleClass::Unknown);
        assert_eq!(classify_title("\u{2900} outside"), TitleClass::Unknown);
        assert_eq!(
            classify_title("[ ! ] Action Required | thread | noriba"),
            TitleClass::Waiting
        );
        assert_eq!(
            classify_title("[ . ] Action Required | thread | noriba"),
            TitleClass::Waiting
        );
        // Codex after a turn: no marker; the tracker handles Working -> Unknown.
        assert_eq!(classify_title("thread | noriba"), TitleClass::Unknown);
    }

    #[test]
    fn gemini_cli_titles() {
        assert_eq!(classify_title("✦  Working… (noriba)"), TitleClass::Working);
        assert_eq!(classify_title("⏲  Working… (noriba)"), TitleClass::Working);
        assert_eq!(
            classify_title("✋  Action Required (noriba)"),
            TitleClass::Waiting
        );
        assert_eq!(classify_title("◇  Ready (noriba)"), TitleClass::Waiting);
    }

    #[test]
    fn plain_shell_titles_are_unknown() {
        for title in [
            "pwsh",
            "PowerShell 7",
            "C:\\Users\\x",
            "~/src/noriba",
            "noriba",
            "",
            "   ",
        ] {
            assert_eq!(classify_title(title), TitleClass::Unknown, "{title:?}");
        }
    }

    #[test]
    fn leading_spaces_are_ignored() {
        assert_eq!(classify_title("  ✳ Claude Code"), TitleClass::Waiting);
    }
}
