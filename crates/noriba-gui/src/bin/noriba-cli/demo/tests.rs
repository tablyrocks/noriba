use super::*;

const CTRL: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

#[test]
fn check_turns_the_pacing_off_and_the_idle_limit_is_two_minutes() {
    let paced = agent_config(AgentKind::Worker, CTRL.to_string(), false);
    assert!(paced.paced);
    assert_eq!(paced.idle_limit, Duration::from_secs(120));
    assert_eq!(paced.controller, CTRL);
    let checked = agent_config(AgentKind::Reviewer, CTRL.to_string(), true);
    assert!(!checked.paced);
    assert_eq!(checked.kind, AgentKind::Reviewer);
}

#[test]
fn a_missing_run_dir_is_a_usage_error_before_anything_else_happens() {
    let missing = std::env::temp_dir().join("noriba-demo-agent-no-such-dir-9f3a");
    assert!(!missing.exists());
    // Refused before the console is touched, so this is safe in a test.
    let code = run_demo_agent(AgentKind::Worker, &missing, CTRL.to_string(), true);
    assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::from(2)));
}

#[test]
fn a_file_is_not_a_run_dir() {
    let file = std::env::temp_dir().join(format!("noriba-demo-agent-file-{}", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    let code = run_demo_agent(AgentKind::Worker, &file, CTRL.to_string(), true);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::from(2)));
}

#[test]
fn the_entry_config_carries_every_demo_sdd_argument() {
    let cfg = entry_config(
        true,
        false,
        45,
        CTRL.to_string(),
        "exe".into(),
        "base".into(),
    );
    assert!(cfg.check && !cfg.json);
    assert_eq!(cfg.timeout, Duration::from_secs(45));
    assert_eq!(cfg.origin, CTRL);
    assert_eq!(cfg.exe, std::path::PathBuf::from("exe"));
    assert_eq!(cfg.base, std::path::PathBuf::from("base"));
    let cfg = entry_config(false, true, 600, CTRL.to_string(), "e".into(), "b".into());
    assert!(!cfg.check && cfg.json);
    assert_eq!(cfg.timeout, Duration::from_secs(600));
}

#[test]
fn a_tab_command_that_finished_exits_zero_whatever_its_outcome() {
    for code in [0u8, 1, 2, 130, 255] {
        assert_eq!(
            format!("{:?}", exit_for_tab(code)),
            format!("{:?}", ExitCode::SUCCESS),
            "code {code}"
        );
    }
}

#[test]
fn only_a_usage_error_keeps_a_non_zero_process_exit() {
    assert_eq!(
        format!("{:?}", tab_end("demo agent", TabEnd::Usage)),
        format!("{:?}", ExitCode::from(2))
    );
    for code in [0u8, 1, 130] {
        assert_eq!(
            format!("{:?}", tab_end("demo controller", TabEnd::Done(code))),
            format!("{:?}", ExitCode::SUCCESS)
        );
    }
}
