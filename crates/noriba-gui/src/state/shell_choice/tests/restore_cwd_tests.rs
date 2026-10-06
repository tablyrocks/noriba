use super::super::*;
use std::path::Path;

#[test]
fn powershell_carries_restore_cwd_into_ptyspec() {
    let cwd = Path::new(r"C:\Users\yoichiro\projects\noriba");
    let (spec, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, Some(cwd), true, None, None);
    assert_eq!(spec.cwd.as_deref(), Some(cwd));
}

#[test]
fn wsl_carries_restore_cwd_as_dashcd_argv_not_ptyspec_cwd() {
    let cwd = Path::new("/home/yoichiro/projects/noriba");
    let (spec, _) =
        ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, Some(cwd), true, None, None);
    assert_eq!(spec.cwd, None, "WSL must not set the Win32 process cwd");
    // Arg list should start with --cd <path> (before any -d <distro>).
    assert_eq!(spec.args.first().and_then(|a| a.to_str()), Some("--cd"));
    assert_eq!(
        spec.args.get(1).and_then(|a| a.to_str()),
        Some("/home/yoichiro/projects/noriba")
    );
}

#[test]
fn wsl_with_distribution_and_restore_cwd_orders_dashcd_first() {
    // integration_enabled=false keeps the argv focused on the ordering
    // guarantee we care about (--cd MUST come before -d). The
    // integration-enabled variant appends `--exec sh -c <wrapper>` at
    // the tail, which is covered by
    // `wsl_variant_appends_exec_sh_c_wrapper_when_integration_enabled`.
    let cwd = Path::new("/tmp");
    let (spec, _) = ShellChoice::Wsl {
        distribution: Some("Ubuntu".into()),
    }
    .to_pty_spec(80, 24, Some(cwd), false, None, None);
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(&args[..], &["--cd", "/tmp", "-d", "Ubuntu"]);
}

#[test]
fn no_restore_cwd_leaves_ptyspec_and_args_unchanged() {
    let (ps, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, true, None, None);
    assert!(ps.cwd.is_none());
    let (wsl, _) =
        ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, false, None, None);
    assert!(wsl.args.iter().all(|a| a != "--cd"));
}
