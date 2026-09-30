use super::super::*;

#[test]
fn is_wsl_returns_true_for_wsl_without_distro() {
    assert!(ShellChoice::Wsl { distribution: None }.is_wsl());
}

#[test]
fn is_wsl_returns_true_for_wsl_with_distro() {
    assert!(
        ShellChoice::Wsl {
            distribution: Some("Ubuntu".into()),
        }
        .is_wsl()
    );
}

#[test]
fn is_wsl_returns_false_for_powershell5() {
    assert!(!ShellChoice::PowerShell5.is_wsl());
}

#[test]
fn is_wsl_returns_false_for_powershell7() {
    assert!(!ShellChoice::PowerShell7.is_wsl());
}
