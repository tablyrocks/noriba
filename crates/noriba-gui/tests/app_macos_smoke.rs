#![cfg(target_os = "macos")]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use noriba_config::Config;
use noriba_config::settings::SettingsState;
use noriba_config::workspace::{CURRENT_WORKSPACE_SCHEMA_VERSION, WorkspaceState};
use noriba_gui::app::{App, Persistence};
use noriba_gui::platform::Window;
use noriba_gui::session::session_with_fake;
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::state::project::{Project, TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::{
    LoginShellFamily, ShellChoice, login_shell_family, login_shell_pty_spec,
};
use noriba_render::metal::test_support::metal_backend;

/// A workspace with zero projects/terminals. `App::new_macos` restores
/// this via `restore_from_workspace` instead of falling into `first_run`,
/// which would spawn the user's real login shell — these tests must stay
/// hermetic (no process spawned, and nothing read from or written to the
/// real `~/Library/Application Support/noriba/`: persistence is either
/// `Disabled` or pointed at a `TempDir`).
fn empty_workspace() -> WorkspaceState {
    WorkspaceState {
        schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: 288.0,
        sidebar_collapsed: false,
        active_project: None,
        active_terminal: None,
        projects: Vec::new(),
    }
}

#[test]
fn test_app_new_macos_smoke() {
    let Some(backend) = metal_backend("test_app_new_macos_smoke") else {
        return;
    };

    let wake_flag = Arc::new(AtomicBool::new(false));
    let wake_flag_clone = wake_flag.clone();
    let wake_fn: noriba_pty::WakeFn = Arc::new(move || {
        wake_flag_clone.store(true, Ordering::SeqCst);
    });

    let config = Config::default();
    let settings = SettingsState::default();
    let cli = noriba_gui::cli::Cli::parse_from(["noriba"]);

    let app = App::new_macos(
        backend,
        Window::headless(),
        wake_fn,
        &config,
        2.0,
        Some(empty_workspace()),
        None,
        settings,
        cli,
        Vec::new(),
        Persistence::Disabled,
        None,
        None,
        None,
    );

    assert!(
        app.is_ok(),
        "App::new_macos should succeed: {:?}",
        app.err()
    );
    let app = app.unwrap();

    assert_eq!(app.present_scale(), 2.0);
    // Rev.2 C4: `from_parts` must retarget the backend's own DPI via
    // `set_dpi`, not just record the requested scale in `App::dpi_scale`
    // — an earlier version of this code let the two silently disagree.
    assert_eq!(app.test_backend_dpi_scale(), 2.0);

    assert!(app.wake_fn.is_some());

    // `Persistence::Disabled` spawns no save handle regardless of whether
    // a workspace was passed in.
    assert!(app.save.is_none());
}

#[test]
fn test_app_new_macos_persists_only_to_the_given_paths() {
    let Some(backend) = metal_backend("test_app_new_macos_persists_only_to_the_given_paths") else {
        return;
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let workspace_path = dir.path().join("workspace.toml");
    let settings_path = dir.path().join("settings.toml");

    let mut app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &Config::default(),
        1.0,
        Some(empty_workspace()),
        None,
        SettingsState::default(),
        noriba_gui::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        Persistence::Enabled {
            workspace: workspace_path.clone(),
            settings: settings_path.clone(),
        },
        None,
        None,
        None,
    )
    .expect("App::new_macos");

    assert!(
        app.save.is_some(),
        "Enabled spawns the workspace save thread"
    );
    app.mark_settings_dirty();
    app.settings_save
        .take()
        .expect("Enabled spawns the settings save thread")
        .flush_and_join();

    let written = noriba_config::settings_io::load(&settings_path).expect("settings.toml");
    assert_eq!(written.terminal, SettingsState::default().terminal);
    // Headless `Window::geometry()` is `None` and nothing was loaded, so
    // no `[window]` is invented.
    assert_eq!(written.window, None);
    // An empty restored workspace is not dirty, so nothing else is written.
    assert!(!workspace_path.exists());
}

/// v0.5.0-mac.5a: the hook dir written by the boot path is what every
/// spawn path reads back (`App::hook_dir`).
#[test]
fn test_app_new_macos_keeps_the_given_hook_dir() {
    let Some(backend) = metal_backend("test_app_new_macos_keeps_the_given_hook_dir") else {
        return;
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &Config::default(),
        1.0,
        Some(empty_workspace()),
        None,
        SettingsState::default(),
        noriba_gui::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        Persistence::Disabled,
        Some(dir.path().to_path_buf()),
        None,
        None,
    )
    .expect("App::new_macos");
    assert_eq!(app.hook_dir(), Some(dir.path()));
}

/// v0.5.0-mac.5a Review Focus: reconnecting a dead LoginShell session
/// relaunches with exactly the argv + env of its first spawn (`ZDOTDIR`,
/// `NORIBA_BASH_LOGIN`, `TERM_PROGRAM`, …): `reconnect_terminal` reads
/// `App.hook_dir` and the integration flag through the same `launch_spec`
/// as `spawn_terminal`. No shell is spawned: the session is a `FakePty`
/// and only the launch that Reconnect would use is inspected.
#[test]
fn reconnect_of_a_dead_login_shell_relaunches_with_the_spawn_env() {
    let Some(backend) =
        metal_backend("reconnect_of_a_dead_login_shell_relaunches_with_the_spawn_env")
    else {
        return;
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let hook = dir.path().join("shell-integration");
    // A launch only uses the hook dir while its files are on disk.
    noriba_gui::shell_integration::write_hook_files_to(&hook).expect("write hook files");
    let mut app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &Config::default(),
        1.0,
        Some(empty_workspace()),
        None,
        SettingsState::default(),
        noriba_gui::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        Persistence::Disabled,
        Some(hook.clone()),
        None,
        None,
    )
    .expect("App::new_macos");

    let tid = TerminalId::new();
    app.state_mut().projects.push(Project {
        id: ProjectId::new(),
        name: "p".into(),
        is_default: true,
        passcode: None,
        previews_hidden: None,
        terminals: vec![TerminalSpec {
            home: None,
            id: tid,
            shell: ShellChoice::LoginShell,
            name: "zsh".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        }],
    });
    app.insert_test_session(tid, session_with_fake(80, 24).0);
    // What `spawn_terminal` built for this terminal (no restore cwd).
    let (spawned, _) = app.launch_spec(&ShellChoice::LoginShell, 80, 24, None);

    app.simulate_session_exit(tid, Some(1), false);
    assert!(
        matches!(app.terminal_status(tid), Some(TerminalStatus::Dead { .. })),
        "abnormal exit keeps the terminal as DEAD"
    );

    let (reconnect, _) = app.reconnect_launch_spec(tid).expect("tid is known");
    assert_eq!(reconnect.exe, spawned.exe);
    assert_eq!(reconnect.args, spawned.args);
    assert_eq!(reconnect.env, spawned.env);
    assert_eq!(reconnect.cwd, spawned.cwd);

    // And that env really is the integrated launch, not the plain one.
    let shell = noriba_gui::state::login_shell::current_login_shell();
    let expected = login_shell_pty_spec(
        &shell,
        80,
        24,
        None,
        true,
        Some(&hook),
        std::env::var_os("ZDOTDIR").as_deref(),
        None,
    );
    assert_eq!(reconnect.env, expected.env, "login shell {shell:?}");
    assert_eq!(reconnect.args, expected.args, "login shell {shell:?}");
    assert!(
        reconnect
            .env
            .iter()
            .any(|(k, v)| k == "TERM_PROGRAM" && v == "noriba")
    );
    if login_shell_family(&shell) == LoginShellFamily::Zsh && std::env::var_os("ZDOTDIR").is_none()
    {
        let zdotdir = hook.join("zdotdir");
        assert!(
            reconnect
                .env
                .iter()
                .any(|(k, v)| k == "ZDOTDIR" && Path::new(v) == zdotdir),
            "{:?}",
            reconnect.env
        );
    }
}

/// If the hook directory vanishes while noriba runs, a new zsh / bash launch
/// must be the plain `-l` one rather than pointing `ZDOTDIR` / `--rcfile` at
/// missing files (which would leave a bare shell without PATH).
#[test]
fn launch_spec_without_hook_files_is_the_plain_login_launch() {
    let Some(backend) = metal_backend("launch_spec_without_hook_files_is_the_plain_login_launch")
    else {
        return;
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let hook = dir.path().join("shell-integration");
    noriba_gui::shell_integration::write_hook_files_to(&hook).expect("write hook files");
    let mut app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &Config::default(),
        1.0,
        Some(empty_workspace()),
        None,
        SettingsState::default(),
        noriba_gui::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        Persistence::Disabled,
        Some(hook.clone()),
        None,
        None,
    )
    .expect("App::new_macos");
    let shell = noriba_gui::state::login_shell::current_login_shell();
    let plain = login_shell_pty_spec(&shell, 80, 24, None, true, None, None, None);

    std::fs::remove_dir_all(&hook).expect("remove hook dir");
    let (spec, _) = app.launch_spec(&ShellChoice::LoginShell, 80, 24, None);
    assert_eq!(spec.args, plain.args);
    assert_eq!(spec.env, plain.env);
    assert!(!spec.env.iter().any(|(k, _)| k == "ZDOTDIR"));
    let _ = &mut app;
}

/// Spec §3-4: crashes detected at startup reach the macOS `App` as
/// `ToastItem::StartupCrash`, the same as on Windows.
#[test]
fn test_app_new_macos_surfaces_previous_crashes_as_startup_toasts() {
    use noriba_gui::crash::PreviousCrash;
    use noriba_gui::state::app_state::ToastItem;

    let Some(backend) =
        metal_backend("test_app_new_macos_surfaces_previous_crashes_as_startup_toasts")
    else {
        return;
    };
    let wake_fn: noriba_pty::WakeFn = Arc::new(|| {});
    let crashes = vec![PreviousCrash {
        report_filename: "crash-2026-09-29T10-11-12-345Z.json".into(),
        summary: "SIGSEGV".into(),
        timestamp: "2026-09-29T10:11:12.345Z".into(),
    }];

    let app = App::new_macos(
        backend,
        Window::headless(),
        wake_fn,
        &Config::default(),
        2.0,
        Some(empty_workspace()),
        None,
        SettingsState::default(),
        noriba_gui::cli::Cli::parse_from(["noriba"]),
        crashes,
        Persistence::Disabled,
        None,
        None,
        None,
    )
    .expect("App::new_macos");

    assert_eq!(
        app.toasts(),
        &[ToastItem::StartupCrash {
            report_filename: "crash-2026-09-29T10-11-12-345Z.json".into(),
            summary: "SIGSEGV".into(),
            reports_dir: noriba_gui::crash::default_reports_dir(),
        }]
    );
}

/// An `App` whose hook dir holds real hook files, built with `settings`
/// and the parsed `argv`, so `launch_spec` would integrate unless the
/// setting or the flag turns integration off. No shell is spawned.
fn app_with_hook_files(
    what: &str,
    settings: SettingsState,
    argv: &[&str],
    hook: &Path,
) -> Option<App> {
    let backend = metal_backend(what)?;
    noriba_gui::shell_integration::write_hook_files_to(hook).expect("write hook files");
    Some(
        App::new_macos(
            backend,
            Window::headless(),
            Arc::new(|| {}),
            &Config::default(),
            1.0,
            Some(empty_workspace()),
            None,
            settings,
            noriba_gui::cli::Cli::parse_from(argv.iter().copied()),
            Vec::new(),
            Persistence::Disabled,
            Some(hook.to_path_buf()),
            None,
            None,
        )
        .expect("App::new_macos"),
    )
}

/// The plain `-l` login launch: no `ZDOTDIR` / `--rcfile` shim env.
fn assert_plain_login_launch(app: &App, hook: &Path, what: &str) {
    let shell = noriba_gui::state::login_shell::current_login_shell();
    let plain = login_shell_pty_spec(
        &shell,
        80,
        24,
        None,
        false,
        Some(hook),
        std::env::var_os("ZDOTDIR").as_deref(),
        None,
    );
    let (spec, _) = app.launch_spec(&ShellChoice::LoginShell, 80, 24, None);
    assert_eq!(spec.args, plain.args, "{what}: login shell {shell:?}");
    assert_eq!(spec.env, plain.env, "{what}: login shell {shell:?}");
    for key in ["ZDOTDIR", "NORIBA_USER_ZDOTDIR", "NORIBA_BASH_LOGIN"] {
        assert!(
            !spec.env.iter().any(|(k, _)| k == key),
            "{what}: {key} in {:?}",
            spec.env
        );
    }
    assert!(
        spec.args.iter().all(|a| a != "--rcfile"),
        "{what}: {:?}",
        spec.args
    );
}

/// QA SHELL-010 (settings half): `[shell_integration] enabled = false`
/// makes the App launch the plain `-l` login shell even though the hook
/// files are on disk; the same App with the default setting integrates.
#[test]
fn shell_integration_disabled_in_settings_launches_the_plain_login_shell() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let hook = dir.path().join("shell-integration");
    let what = "shell_integration_disabled_in_settings_launches_the_plain_login_shell";

    let Some(on) = app_with_hook_files(what, SettingsState::default(), &["noriba"], &hook) else {
        return;
    };
    let (integrated, _) = on.launch_spec(&ShellChoice::LoginShell, 80, 24, None);
    drop(on);

    let mut settings = SettingsState::default();
    settings.shell_integration.enabled = false;
    let Some(off) = app_with_hook_files(what, settings, &["noriba"], &hook) else {
        return;
    };
    assert_plain_login_launch(&off, &hook, "enabled = false");
    let shell = noriba_gui::state::login_shell::current_login_shell();
    if login_shell_family(&shell) != LoginShellFamily::Other {
        let (plain, _) = off.launch_spec(&ShellChoice::LoginShell, 80, 24, None);
        assert_ne!(
            (integrated.args, integrated.env),
            (plain.args, plain.env),
            "the default setting must integrate {shell:?}"
        );
    }
}

/// QA SHELL-010 (CLI half): the parsed `--no-shell-integration` flag
/// turns integration off through the App even with the setting on.
#[test]
fn no_shell_integration_flag_launches_the_plain_login_shell() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let hook = dir.path().join("shell-integration");
    let Some(app) = app_with_hook_files(
        "no_shell_integration_flag_launches_the_plain_login_shell",
        SettingsState::default(),
        &["noriba", "--no-shell-integration"],
        &hook,
    ) else {
        return;
    };
    assert!(app.settings().shell_integration.enabled);
    assert_plain_login_launch(&app, &hook, "--no-shell-integration");
}

/// v0.5.0-mac.6 (spec §2.3): the `LANG` `App::new_macos` was given reaches `App::launch_spec`, which `spawn_terminal` and Reconnect both build through.
#[test]
fn launch_spec_carries_the_boot_lang() {
    let Some(backend) = metal_backend("launch_spec_carries_the_boot_lang") else {
        return;
    };
    let app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &Config::default(),
        1.0,
        Some(empty_workspace()),
        None,
        SettingsState::default(),
        noriba_gui::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        Persistence::Disabled,
        None,
        Some("ja_JP.UTF-8".to_string()),
        None,
    )
    .expect("App::new_macos");
    assert_eq!(app.lang(), Some("ja_JP.UTF-8"));
    let (spec, _) = app.launch_spec(&ShellChoice::LoginShell, 80, 24, None);
    assert!(
        spec.env
            .iter()
            .any(|(k, v)| k == "LANG" && v == "ja_JP.UTF-8")
    );
}
