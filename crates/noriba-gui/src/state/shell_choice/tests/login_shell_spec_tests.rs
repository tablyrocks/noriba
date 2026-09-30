use super::super::*;

#[test]
fn login_shell_spawns_resolved_shell_with_dash_l_and_restore_cwd() {
    let cwd = PathBuf::from("/Users/test/src");
    let (spec, init) = ShellChoice::LoginShell.to_pty_spec(80, 24, Some(&cwd), true, None);
    assert_eq!(spec.exe, crate::state::login_shell::current_login_shell());
    assert_eq!(spec.args, vec![OsString::from("-l")]);
    assert_eq!(spec.cwd, Some(cwd));
    assert!(matches!(init, ShellInit::None));
    assert_eq!(
        spec.env
            .iter()
            .find(|(k, _)| k == "TERM_PROGRAM")
            .map(|(_, v)| v.as_str()),
        Some("noriba")
    );
}

#[test]
fn from_kind_maps_login_to_login_shell() {
    assert!(matches!(
        ShellChoice::from_kind(ShellKind::Login, None),
        ShellChoice::LoginShell
    ));
}

#[test]
fn login_shell_spec_sets_term_to_xterm_256color_on_every_branch() {
    let hook = PathBuf::from("/tmp/noriba-hook");
    for (shell, integration, hook_dir) in [
        ("/bin/zsh", true, Some(hook.as_path())),
        ("/bin/bash", true, Some(hook.as_path())),
        ("/opt/homebrew/bin/fish", true, Some(hook.as_path())),
        ("/bin/zsh", false, None),
    ] {
        let spec =
            login_shell_pty_spec(Path::new(shell), 80, 24, None, integration, hook_dir, None);
        assert_eq!(
            spec.env
                .iter()
                .find(|(k, _)| k == "TERM")
                .map(|(_, v)| v.as_str()),
            Some("xterm-256color"),
            "{shell} integration={integration}"
        );
    }
}
