use super::super::*;

#[test]
fn powershell5_display_name() {
    assert_eq!(
        shell_display_name(&ShellChoice::PowerShell5),
        "PowerShell 5"
    );
}

#[test]
fn powershell7_display_name() {
    assert_eq!(
        shell_display_name(&ShellChoice::PowerShell7),
        "PowerShell 7"
    );
}

#[test]
fn wsl_without_distribution_display_name() {
    assert_eq!(
        shell_display_name(&ShellChoice::Wsl { distribution: None }),
        "WSL"
    );
}

#[test]
fn wsl_with_ubuntu_display_name() {
    assert_eq!(
        shell_display_name(&ShellChoice::Wsl {
            distribution: Some("Ubuntu".into())
        }),
        "WSL (Ubuntu)"
    );
}

#[test]
fn wsl_with_versioned_distribution_display_name() {
    assert_eq!(
        shell_display_name(&ShellChoice::Wsl {
            distribution: Some("Ubuntu-20.04".into())
        }),
        "WSL (Ubuntu-20.04)"
    );
}

#[test]
fn all_variants_never_return_empty() {
    for shell in [
        ShellChoice::PowerShell5,
        ShellChoice::PowerShell7,
        ShellChoice::Wsl { distribution: None },
        ShellChoice::Wsl {
            distribution: Some("Kali".into()),
        },
    ] {
        let name = shell_display_name(&shell);
        assert!(!name.is_empty(), "empty display name for {shell:?}");
    }
}
