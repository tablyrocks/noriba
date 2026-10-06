use super::super::*;

#[test]
fn powershell_variants_produce_no_init_bytes() {
    let (_, init5) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, true, None, None);
    let (_, init7) = ShellChoice::PowerShell7.to_pty_spec(80, 24, None, true, None, None);
    assert!(matches!(init5, ShellInit::None));
    assert!(matches!(init7, ShellInit::None));
}

#[test]
fn wsl_variant_appends_exec_sh_c_wrapper_when_integration_enabled() {
    let hook = Path::new(r"C:\Users\me\AppData\Local\noriba\shell-integration");
    let (spec, init) =
        ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, true, Some(hook), None);
    assert!(
        matches!(init, ShellInit::None),
        "WSL init must be None in rcfile mode"
    );
    let sh_idx = spec
        .args
        .iter()
        .position(|a| a == "--exec")
        .unwrap_or_else(|| panic!("expected --exec sh -c wrapper in argv; got {:?}", spec.args));
    assert_eq!(
        spec.args.get(sh_idx + 1).and_then(|a| a.to_str()),
        Some("sh")
    );
    assert_eq!(
        spec.args.get(sh_idx + 2).and_then(|a| a.to_str()),
        Some("-c")
    );
    let wrapper = spec.args.get(sh_idx + 3).unwrap().to_string_lossy();
    assert!(wrapper.contains("*/bash)"));
    assert!(wrapper.contains("*/zsh)"));
    assert!(wrapper.contains("shell integration not supported"));
}

#[test]
fn wsl_variant_omits_exec_wrapper_when_integration_disabled() {
    let (spec, init) =
        ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, false, None, None);
    assert!(matches!(init, ShellInit::None));
    assert!(
        spec.args.iter().all(|a| a != "--exec"),
        "disabled integration must not add --exec sh -c wrapper; got {:?}",
        spec.args
    );
}
