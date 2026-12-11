//! A path that is not valid Unicode is refused before it reaches a tab
//! command (#370).

use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::test_support::{ScriptedRunner, not_unicode};

#[test]
fn an_executable_path_that_is_not_unicode_exits_one_and_opens_nothing() {
    let base = tempfile::tempdir().unwrap();
    let runner = ScriptedRunner::new(|args: &[String], _stdin: Option<&str>| {
        match (
            args.first().map(String::as_str),
            args.get(1).map(String::as_str),
        ) {
            (Some("msg"), Some("status")) => CliOutput {
                code: 0,
                stdout: String::new(),
                stderr: String::new(),
            },
            other => panic!("unexpected call: {other:?}"),
        }
    });
    let cfg = EntryConfig {
        exe: PathBuf::from(not_unicode()),
        origin: "44444444-4444-4444-8444-444444444444".to_string(),
        check: true,
        json: false,
        timeout: Duration::from_secs(60),
        base: base.path().to_path_buf(),
    };
    let flag = AtomicBool::new(false);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let timing = Timing {
        clock: &SystemClock,
        sleep: &|_| {},
        poll: Duration::from_millis(1),
        list_poll: Duration::from_millis(1),
        check_leave_limit: Duration::from_secs(1),
        controller_check: Duration::from_secs(1),
        controller_grace: Duration::from_secs(15),
        done: &|| {},
    };
    let code = run_entry_with(&cfg, &runner, &flag, &mut out, &mut err, &timing);
    assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::from(1)));
    let err = String::from_utf8_lossy(&err);
    assert!(err.contains("not valid Unicode"), "{err}");
    // The directory was only ours and nothing was opened: it is gone.
    assert_eq!(fs::read_dir(base.path()).unwrap().count(), 0);
    assert_eq!(runner.calls().len(), 1);
}
