use super::super::*;

#[test]
fn login_shell_spawns_resolved_shell_with_dash_l_and_restore_cwd() {
    let cwd = PathBuf::from("/Users/test/src");
    let (spec, init) = ShellChoice::LoginShell.to_pty_spec(80, 24, Some(&cwd), true, None, None);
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
        let spec = login_shell_pty_spec(
            Path::new(shell),
            80,
            24,
            None,
            integration,
            hook_dir,
            None,
            None,
        );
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

#[test]
fn login_shell_spec_adds_lang_only_when_given_on_every_branch() {
    let hook = PathBuf::from("/tmp/noriba-hook");
    for (shell, integration, hook_dir) in [
        ("/bin/zsh", true, Some(hook.as_path())),
        ("/bin/bash", true, Some(hook.as_path())),
        ("/opt/homebrew/bin/fish", true, Some(hook.as_path())),
        ("/bin/zsh", false, None),
    ] {
        let lang_of = |spec: &PtySpec| {
            spec.env
                .iter()
                .filter(|(k, _)| k == "LANG")
                .map(|(_, v)| v.clone())
                .collect::<Vec<_>>()
        };
        let with = login_shell_pty_spec(
            Path::new(shell),
            80,
            24,
            None,
            integration,
            hook_dir,
            None,
            Some("ja_JP.UTF-8"),
        );
        assert_eq!(
            lang_of(&with),
            vec!["ja_JP.UTF-8".to_string()],
            "{shell} integration={integration}"
        );
        let without = login_shell_pty_spec(
            Path::new(shell),
            80,
            24,
            None,
            integration,
            hook_dir,
            None,
            None,
        );
        assert!(
            lang_of(&without).is_empty(),
            "{shell} integration={integration}"
        );
    }
}

#[test]
fn to_pty_spec_passes_lang_to_the_login_shell() {
    let (spec, _) =
        ShellChoice::LoginShell.to_pty_spec(80, 24, None, false, None, Some("ja_JP.UTF-8"));
    assert!(
        spec.env
            .iter()
            .any(|(k, v)| k == "LANG" && v == "ja_JP.UTF-8")
    );
}
