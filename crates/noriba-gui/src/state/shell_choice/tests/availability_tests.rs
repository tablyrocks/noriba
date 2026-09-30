use super::super::*;

#[cfg(target_os = "windows")]
#[test]
fn windows_availability_matrix() {
    assert!(ShellChoice::PowerShell5.is_available());
    assert!(ShellChoice::PowerShell7.is_available());
    assert!(ShellChoice::Wsl { distribution: None }.is_available());
    assert!(!ShellChoice::LoginShell.is_available());
}

#[cfg(target_os = "macos")]
#[test]
fn macos_availability_matrix() {
    assert!(ShellChoice::LoginShell.is_available());
    assert!(!ShellChoice::PowerShell5.is_available());
    assert!(!ShellChoice::PowerShell7.is_available());
    assert!(!ShellChoice::Wsl { distribution: None }.is_available());
}

#[test]
fn platform_default_is_available_and_matches_config_default() {
    let d = ShellChoice::platform_default();
    assert!(d.is_available());
    assert_eq!(
        shell_display_name(&d),
        shell_display_name(&ShellChoice::from_kind(ShellKind::platform_default(), None))
    );
}

#[test]
fn or_platform_default_keeps_available_and_replaces_unavailable() {
    let kept = ShellChoice::platform_default().or_platform_default();
    assert!(kept.is_available());
    #[cfg(target_os = "windows")]
    assert!(matches!(
        ShellChoice::LoginShell.or_platform_default(),
        ShellChoice::PowerShell5
    ));
}

/// Review Focus #5: `kind = "login"` in config.toml on Windows.
#[cfg(target_os = "windows")]
#[test]
fn from_config_login_falls_back_on_windows() {
    let mut cfg = Config::default();
    cfg.shell.kind = ShellKind::Login;
    assert!(matches!(
        ShellChoice::from_config(&cfg),
        ShellChoice::PowerShell5
    ));
}
