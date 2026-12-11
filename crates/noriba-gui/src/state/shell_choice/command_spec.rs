//! Pure argument quoting and command line synthesis for shell launches.

/// Quote an argument for PowerShell by enclosing in single quotes and doubling internal quotes.
///
/// The PowerShell tokenizer (5.1 and 7) treats U+2018, U+2019, U+201A and
/// U+201B as single quotes, the same as ASCII `'`, so each of them ends a
/// quoted word early unless it is doubled. A doubled curly quote reads back
/// as that same character, so the argument keeps its characters.
pub fn powershell_quote_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('\'');
    for c in arg.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// Quote an argument for POSIX shells (zsh, bash, sh) by enclosing in single quotes and escaping internal quotes.
pub fn posix_quote_arg(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// Synthesize a PowerShell command string appending `; & <cmd> <args...>`.
pub fn synthesize_powershell_command(prefix: &str, command: &[String]) -> String {
    if command.is_empty() {
        return prefix.to_string();
    }
    let invocations: Vec<String> = command.iter().map(|s| powershell_quote_arg(s)).collect();
    let invocation_str = invocations.join(" ");
    if prefix.trim().is_empty() {
        format!("& {invocation_str}")
    } else {
        let sep = if prefix.trim_end().ends_with(';') {
            " "
        } else {
            "; "
        };
        format!("{prefix}{sep}& {invocation_str}")
    }
}

/// `command` as one POSIX command line, every word single-quoted.
pub fn posix_command_line(command: &[String]) -> String {
    let quoted: Vec<String> = command.iter().map(|s| posix_quote_arg(s)).collect();
    quoted.join(" ")
}

/// Synthesize a POSIX shell command string, protecting Ctrl+C and chaining `exec $SHELL -l` unless `close_on_exit`.
pub fn synthesize_posix_command(command: &[String], close_on_exit: bool) -> String {
    let inner = posix_command_line(command);
    if close_on_exit {
        inner
    } else {
        format!("( {inner} ) || true; exec $SHELL -l")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_quote_preserves_special_characters_and_quotes() {
        assert_eq!(powershell_quote_arg("hello world"), "'hello world'");
        assert_eq!(powershell_quote_arg("it's"), "'it''s'");
        assert_eq!(powershell_quote_arg("$VAR"), "'$VAR'");
        assert_eq!(powershell_quote_arg(""), "''");
    }

    #[test]
    fn powershell_quote_doubles_every_single_quote_character() {
        // PowerShell reads all of these as a single quote; doubling one keeps
        // the same character.
        for q in ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'] {
            let arg = format!("a{q}b");
            assert_eq!(powershell_quote_arg(&arg), format!("'a{q}{q}b'"), "{q:?}");
        }
    }

    /// The argv shape of the rehearsal's controller and agent tabs, with a
    /// path holding a space, a curly quote and a `$`.
    fn demo_argv() -> Vec<String> {
        let dir = r"C:\Users\a b\O’Brien$x\noriba-demo-1";
        [
            r"C:\Users\a b\O’Brien$x\noriba-cli.exe",
            "demo",
            "controller",
            "--run-dir",
            dir,
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn a_demo_argv_with_curly_quotes_is_one_single_quoted_word_each() {
        let s = synthesize_powershell_command("", &demo_argv());
        assert_eq!(
            s,
            "& 'C:\\Users\\a b\\O’’Brien$x\\noriba-cli.exe' 'demo' 'controller' '--run-dir' \
             'C:\\Users\\a b\\O’’Brien$x\\noriba-demo-1'"
        );
    }

    /// Runs the synthesized command in real Windows PowerShell and compares
    /// the code points each word arrives with.
    #[cfg(windows)]
    #[test]
    fn powershell_receives_a_curly_quoted_argv_unchanged() {
        let argv: Vec<String> = ["a b", "O’Brien$x", "‘x‚y‛", "it's"]
            .map(String::from)
            .to_vec();
        let mut cmd = synthesize_powershell_command("", &[String::from("Write-Output")]);
        cmd.push(' ');
        cmd.push_str(
            &argv
                .iter()
                .map(|a| powershell_quote_arg(a))
                .collect::<Vec<_>>()
                .join(","),
        );
        cmd.push_str(
            " | ForEach-Object { ($_.ToCharArray() | ForEach-Object { [int]$_ }) -join '.' }",
        );
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
            .output()
            .expect("powershell.exe runs");
        let got: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect();
        let want: Vec<String> = argv
            .iter()
            .map(|a| {
                a.chars()
                    .map(|c| (c as u32).to_string())
                    .collect::<Vec<_>>()
                    .join(".")
            })
            .collect();
        assert_eq!(
            got,
            want,
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn posix_quote_preserves_special_characters_and_quotes() {
        assert_eq!(posix_quote_arg("hello world"), "'hello world'");
        assert_eq!(posix_quote_arg("it's"), r"'it'\''s'");
        assert_eq!(posix_quote_arg("$VAR"), "'$VAR'");
        assert_eq!(posix_quote_arg(""), "''");
    }

    #[test]
    fn synthesize_powershell_command_appends_call_operator() {
        let cmd = vec!["claude".into(), "--model".into(), "sonnet 3.7".into()];
        let s = synthesize_powershell_command("init_hook;", &cmd);
        assert_eq!(s, "init_hook; & 'claude' '--model' 'sonnet 3.7'");
    }

    #[test]
    fn synthesize_posix_command_wraps_in_subshell_with_exec_fallback() {
        let cmd = vec!["claude".into(), "--model".into(), "sonnet 3.7".into()];
        let keep_open = synthesize_posix_command(&cmd, false);
        assert_eq!(
            keep_open,
            "( 'claude' '--model' 'sonnet 3.7' ) || true; exec $SHELL -l"
        );

        let auto_close = synthesize_posix_command(&cmd, true);
        assert_eq!(auto_close, "'claude' '--model' 'sonnet 3.7'");
    }
}
