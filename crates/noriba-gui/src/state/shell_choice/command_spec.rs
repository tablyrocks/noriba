//! Pure argument quoting and command line synthesis for shell launches.

/// Quote an argument for PowerShell by enclosing in single quotes and doubling internal quotes.
pub fn powershell_quote_arg(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "''"))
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
