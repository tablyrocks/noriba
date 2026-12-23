//! `cargo xtask qa run`: every gate on this OS, then report.md / results.json.

use crate::artifacts::{self, TestExe};
use crate::exec::{self, Cmd, Exit};
use crate::gitinfo;
use crate::link::{self, Evidence, GateStatus, ItemResult, ItemStatus, TargetList};
use crate::manifest::{self, Kind, Manifest, Os, Profile};
use crate::report;
use crate::results::{self, RunResults, Totals};
use crate::testlist;
use crate::testref::{self, TargetId, TargetKind, TestRef};
use crate::testrun::{self, BinaryRun, BinaryStatus, Outcome};
use crate::timefmt;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const GATES: [&str; 13] = [
    "lint",
    "licenses",
    "secrets",
    "fmt",
    "clippy",
    "check-cross",
    "build",
    "test",
    "doctest",
    "link",
    "ignored",
    "pixel-gui",
    "pixel-gallery",
];

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub record: Option<String>,
    pub timeout_test: Duration,
    pub timeout_build: Duration,
    /// `None` = every gate.
    pub gates: Option<BTreeSet<String>>,
}

pub fn parse_run_options(args: &[String]) -> Result<RunOptions, String> {
    let mut o = RunOptions {
        record: None,
        timeout_test: Duration::from_secs(10 * 60),
        timeout_build: Duration::from_secs(40 * 60),
        gates: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--record" => {
                let v = value()?;
                if !manifest::is_version(&v) {
                    return Err(format!("--record: `{v}` is not a version like v0.4.16"));
                }
                o.record = Some(v);
            }
            "--timeout-test" => o.timeout_test = minutes(&value()?)?,
            "--timeout-build" => o.timeout_build = minutes(&value()?)?,
            "--gates" => {
                let set: BTreeSet<String> = value()?.split(',').map(str::to_string).collect();
                if let Some(bad) = set.iter().find(|g| !GATES.contains(&g.as_str())) {
                    return Err(format!(
                        "unknown gate `{bad}` (known: {})",
                        GATES.join(", ")
                    ));
                }
                o.gates = Some(set);
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    if o.record.is_some() && o.gates.is_some() {
        return Err(
            "--record cannot be combined with --gates: release evidence requires a full run".into(),
        );
    }
    Ok(o)
}

fn minutes(v: &str) -> Result<Duration, String> {
    let m: u64 = v
        .parse()
        .map_err(|_| format!("`{v}` is not a number of minutes"))?;
    if m == 0 {
        return Err("a timeout of 0 minutes would kill every child at once".into());
    }
    m.checked_mul(60)
        .map(Duration::from_secs)
        .ok_or_else(|| format!("`{v}` minutes is too large"))
}

/// HEAD and the dirty flag of the working tree at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct GitState {
    pub head: String,
    pub dirty: bool,
}

fn git_state(root: &Path) -> Result<GitState, String> {
    Ok(GitState {
        head: gitinfo::head(root)?,
        dirty: gitinfo::dirty(root)?,
    })
}

/// `--record` needs a clean tree: refuse before any gate runs.
pub fn check_record_start(record: Option<&str>, start: &GitState) -> Result<(), String> {
    match record {
        Some(release) if start.dirty => Err(format!(
            "--record {release}: the working tree has changes outside docs/qa/results/; \
             commit or stash them first (release evidence must describe a committed state)"
        )),
        _ => Ok(()),
    }
}

/// The commit and dirty flag to record. The start snapshot is the tested
/// state; anything that moved during the (long) run makes the result dirty,
/// and a git failure at the end never discards the run.
pub fn recorded_git_state(
    start: &GitState,
    end: Result<GitState, String>,
) -> (GitState, Option<String>) {
    let mut state = start.clone();
    let note = match end {
        Err(e) => Some(format!(
            "git state could not be re-read after the run ({e}); recorded the state from the start"
        )),
        Ok(end) if end.head != start.head => {
            state.dirty = true;
            Some(format!(
                "HEAD changed during the run ({} -> {}); the evidence may describe untested code",
                start.head, end.head
            ))
        }
        Ok(end) if end.dirty && !start.dirty => {
            state.dirty = true;
            Some(
                "files were modified during the run; the evidence may describe untested code"
                    .into(),
            )
        }
        Ok(_) => None,
    };
    (state, note)
}

pub fn parse_os_version(text: &str) -> String {
    let t = text.trim();
    if let Some(start) = t.find("[Version ") {
        return t[start + "[Version ".len()..]
            .trim_end_matches(']')
            .trim()
            .to_string();
    }
    t.lines().next().unwrap_or("unknown").trim().to_string()
}

fn os_version() -> String {
    let cmd = if cfg!(windows) {
        Cmd::new("cmd").args(["/C", "ver"])
    } else {
        Cmd::new("sw_vers").arg("-productVersion")
    };
    exec::run(&cmd.timeout(Duration::from_secs(30)))
        .map(|o| parse_os_version(&o.text))
        .unwrap_or_else(|_| "unknown".into())
}

pub fn gate_from_exit(exit: &Exit) -> GateStatus {
    match exit {
        Exit::Code(0) => GateStatus::Pass,
        Exit::TimedOut => GateStatus::Timeout,
        _ => GateStatus::Fail,
    }
}

/// Gates that `--gates` did not select (all of them are recorded, as skipped).
fn unselected_gates(selected: Option<&BTreeSet<String>>) -> Vec<&'static str> {
    GATES
        .iter()
        .copied()
        .filter(|g| selected.is_some_and(|s| !s.contains(*g)))
        .collect()
}

/// `link` before item evaluation: `gate:link` references resolve against this.
fn link_provisional(built: bool, any_listing_failed: bool) -> GateStatus {
    if !built {
        GateStatus::Skipped
    } else if any_listing_failed {
        GateStatus::Fail
    } else {
        GateStatus::Pass
    }
}

/// `link` after evaluation: broken links downgrade a provisional pass.
fn link_final(provisional: GateStatus, items: &BTreeMap<String, ItemResult>) -> GateStatus {
    let broken = items.values().any(|r| {
        matches!(
            r.status,
            ItemStatus::BrokenLink | ItemStatus::IgnoredMismatch
        )
    });
    if provisional == GateStatus::Pass && broken {
        GateStatus::Fail
    } else {
        provisional
    }
}

pub fn exit_code(r: &RunResults, lint_failed: bool) -> u8 {
    let manifest_error = lint_failed
        || r.items.values().any(|i| {
            matches!(
                i.status,
                ItemStatus::BrokenLink | ItemStatus::IgnoredMismatch
            )
        });
    let failure = r
        .gates
        .values()
        .any(|g| matches!(g, GateStatus::Fail | GateStatus::Timeout))
        || r.items.values().any(|i| i.status == ItemStatus::Fail);
    if manifest_error {
        2
    } else if failure {
        1
    } else {
        0
    }
}

struct Ctx<'a> {
    root: &'a Path,
    cargo: String,
    out_dir: PathBuf,
    opts: &'a RunOptions,
    notes: Vec<String>,
}

impl Ctx<'_> {
    fn want(&self, gate: &str) -> bool {
        self.opts.gates.as_ref().is_none_or(|g| g.contains(gate))
    }

    fn log(&self, name: &str, text: &str) {
        let _ = fs::write(self.out_dir.join("logs").join(format!("{name}.log")), text);
    }

    fn cargo_cmd(&self, args: &[&str]) -> Cmd {
        Cmd::new(&self.cargo)
            .args(args.iter().copied())
            .cwd(self.root)
            .timeout(self.opts.timeout_build)
    }

    fn simple_gate(&mut self, name: &str, cmd: Cmd) -> GateStatus {
        match exec::run(&cmd) {
            Ok(out) => {
                self.log(name, &out.text);
                gate_from_exit(&out.exit)
            }
            Err(e) => {
                self.notes
                    .push(format!("{name}: failed to start `{}`: {e}", cmd.display()));
                GateStatus::Fail
            }
        }
    }
}

fn build_test_exes(cx: &mut Ctx, release: bool, filter: &[String]) -> Result<Vec<TestExe>, String> {
    let meta = exec::run(&cx.cargo_cmd(&["metadata", "--no-deps", "--format-version", "1"]))
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !meta.exit.success() {
        return Err(format!("cargo metadata failed: {}", meta.text.trim()));
    }
    let packages = artifacts::parse_metadata(&meta.text)?;
    let mut args = vec![
        "test".to_string(),
        "--no-run".into(),
        "--message-format=json".into(),
    ];
    if release {
        args.push("--release".into());
    }
    if filter.is_empty() {
        args.push("--workspace".into());
    } else {
        args.extend(filter.iter().cloned());
    }
    let cmd = Cmd::new(&cx.cargo)
        .args(args)
        .cwd(cx.root)
        .timeout(cx.opts.timeout_build);
    let out = exec::run(&cmd).map_err(|e| format!("build: {e}"))?;
    let log = if release { "build-release" } else { "build" };
    cx.log(log, &out.text);
    if !out.exit.success() {
        return Err(format!("build failed ({:?}); see logs/{log}.log", out.exit));
    }
    artifacts::parse_artifacts(&out.text, &packages)
}

fn test_cmd(cx: &Ctx, exe: &TestExe, extra: &[&str]) -> Cmd {
    // Reproduce the runtime environment `cargo test` gives a test binary.
    let dir = exe.package.dir();
    let mut cmd = Cmd::new(&exe.exe)
        .args(extra.iter().copied())
        .cwd(&dir)
        .env("CARGO_MANIFEST_DIR", dir.display().to_string())
        .env("CARGO_PKG_NAME", exe.package.name.clone())
        .env("CARGO_PKG_VERSION", exe.package.version.clone())
        .env("CARGO_CRATE_NAME", exe.crate_name.clone())
        .env("CARGO", cx.cargo.clone())
        .timeout(cx.opts.timeout_test);
    if Os::current() == Os::Macos {
        cmd = cmd.env("NORIBA_REQUIRE_METAL", "1");
    }
    cmd
}

fn log_name(t: &TargetId) -> String {
    t.to_string().replace(['[', ']', ':'], "-")
}

fn run_exe(cx: &Ctx, exe: &TestExe, extra: &[&str], log_suffix: &str) -> BinaryRun {
    let dir = cx.out_dir.join("logs").join("test");
    let base = format!("{}{log_suffix}", log_name(&exe.target));
    let libtest_log = dir.join(format!("{base}.libtest.log"));
    let _ = fs::remove_file(&libtest_log);
    let logfile = libtest_log.display().to_string();
    let mut args: Vec<&str> = extra.to_vec();
    args.extend(["--logfile", logfile.as_str()]);
    match exec::run(&test_cmd(cx, exe, &args)) {
        Ok(out) => {
            let _ = fs::write(dir.join(format!("{base}.log")), &out.text);
            let log = fs::read_to_string(&libtest_log).ok();
            testrun::parse_run_with_log(&out.text, log.as_deref(), &out.exit)
        }
        Err(e) => BinaryRun {
            results: BTreeMap::new(),
            summary: None,
            status: BinaryStatus::ParserError(format!("failed to start: {e}")),
        },
    }
}

fn list_exe(cx: &Ctx, exe: &TestExe) -> Result<TargetList, String> {
    let all = exec::run(&test_cmd(cx, exe, &["--list"])).map_err(|e| e.to_string())?;
    let ignored =
        exec::run(&test_cmd(cx, exe, &["--list", "--ignored"])).map_err(|e| e.to_string())?;
    Ok(TargetList {
        all: testlist::parse_list(&all.text)?.into_iter().collect(),
        ignored: testlist::parse_list(&ignored.text)?.into_iter().collect(),
    })
}

fn target_filter(t: &TargetId) -> Vec<String> {
    let mut v = vec!["-p".to_string(), t.package.clone()];
    match &t.kind {
        TargetKind::Lib => v.push("--lib".into()),
        TargetKind::Bin(n) => v.extend(["--bin".to_string(), n.clone()]),
        TargetKind::Test(n) => v.extend(["--test".to_string(), n.clone()]),
    }
    v
}

fn run_ignored(
    cx: &mut Ctx,
    manifest: Option<&Manifest>,
    os: Os,
    debug_exes: &[TestExe],
    out: &mut BTreeMap<String, Outcome>,
) -> GateStatus {
    let Some(m) = manifest else {
        return GateStatus::Skipped;
    };
    // (reference, target, test path, release profile)
    let mut wanted: Vec<(String, TargetId, String, bool)> = Vec::new();
    for it in m.items() {
        if it.kind != Kind::Auto || !it.ignored || it.is_retired() || !it.applies_to(os) {
            continue;
        }
        let release = it.profile == Some(Profile::Release);
        for r in it.test_refs(os) {
            if let Ok(TestRef::Test { target, path }) = testref::parse(r) {
                wanted.push((r.to_string(), target, path, release));
            }
        }
    }
    if wanted.is_empty() {
        return GateStatus::Pass;
    }
    let release_targets: BTreeSet<TargetId> =
        wanted.iter().filter(|w| w.3).map(|w| w.1.clone()).collect();
    let release_exes = if release_targets.is_empty() {
        Vec::new()
    } else {
        let filter: Vec<String> = release_targets.iter().flat_map(target_filter).collect();
        match build_test_exes(cx, true, &filter) {
            Ok(v) => v,
            Err(e) => {
                cx.notes.push(format!("ignored: {e}"));
                return GateStatus::Fail;
            }
        }
    };
    let mut ok = true;
    for (r, target, path, release) in &wanted {
        let pool = if *release {
            &release_exes[..]
        } else {
            debug_exes
        };
        let Some(exe) = pool.iter().find(|e| e.target == *target) else {
            cx.notes.push(format!("ignored: {r}: target not built"));
            ok = false;
            continue;
        };
        let run = run_exe(
            cx,
            exe,
            &["--ignored", "--exact", path.as_str()],
            "-ignored",
        );
        let outcome = run.results.get(path).copied();
        if outcome != Some(Outcome::Ok) {
            ok = false;
            cx.notes.push(format!(
                "ignored: {r}: {}",
                outcome.map_or("not run".to_string(), |o| format!("{o:?}"))
            ));
        }
        if let Some(o) = outcome {
            out.insert(r.clone(), o);
        }
    }
    if ok {
        GateStatus::Pass
    } else {
        GateStatus::Fail
    }
}

pub fn run(root: &Path, opts: &RunOptions) -> Result<u8, String> {
    let start_git = git_state(root)?;
    check_record_start(opts.record.as_deref(), &start_git)?;
    let os = Os::current();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let out_dir = root
        .join("target")
        .join("qa")
        .join(format!("{}-{os}", timefmt::stamp(now)));
    fs::create_dir_all(out_dir.join("logs").join("test"))
        .map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let mut cx = Ctx {
        root,
        cargo: std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()),
        out_dir,
        opts,
        notes: Vec::new(),
    };
    let mut gates: BTreeMap<String, GateStatus> = BTreeMap::new();

    // 1. lint
    let (manifest, lint_errors) = match manifest::load_dir(&root.join("docs").join("qa")) {
        Ok(m) => {
            let errors = manifest::lint(&m);
            (Some(m), errors)
        }
        Err(errors) => (None, errors),
    };
    let lint_failed = !lint_errors.is_empty();
    gates.insert(
        "lint".into(),
        if lint_failed {
            GateStatus::Fail
        } else {
            GateStatus::Pass
        },
    );
    cx.notes
        .extend(lint_errors.iter().map(|e| format!("lint: {e}")));

    // 2. licenses: the allow-list and the committed notices
    if cx.want("licenses") {
        let (status, log) =
            crate::licenses_gate::run_gate(root, Path::new(&cx.cargo), opts.timeout_build);
        cx.log("licenses", &log);
        gates.insert("licenses".into(), status);
    }

    // 3. secrets: the history scan and its canary
    if cx.want("secrets") {
        let (status, log) = crate::secrets_gate::run_gate(root, opts.timeout_build);
        cx.log("secrets", &log);
        gates.insert("secrets".into(), status);
    }

    // 4-6. fmt / clippy / cross-target type check
    let cross = if os == Os::Windows {
        "check-mac"
    } else {
        "check-win"
    };
    let simple: [(&str, Vec<&str>); 3] = [
        ("fmt", vec!["fmt", "--all", "--check"]),
        (
            "clippy",
            vec![
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("check-cross", vec![cross]),
    ];
    for (name, args) in simple {
        if cx.want(name) {
            let cmd = cx.cargo_cmd(&args);
            let status = cx.simple_gate(name, cmd);
            gates.insert(name.into(), status);
        }
    }

    // 7. build
    let exes = if ["build", "test", "link", "ignored"]
        .iter()
        .any(|g| cx.want(g))
    {
        match build_test_exes(&mut cx, false, &[]) {
            Ok(v) => {
                gates.insert("build".into(), GateStatus::Pass);
                v
            }
            Err(msg) => {
                gates.insert("build".into(), GateStatus::Fail);
                cx.notes.push(msg);
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    let built = gates.get("build") == Some(&GateStatus::Pass);

    // 8. test: every test executable, one at a time
    let mut runs: BTreeMap<TargetId, BinaryRun> = BTreeMap::new();
    let mut totals = Totals::default();
    if cx.want("test") {
        let mut ok = built;
        if built {
            for exe in &exes {
                let run = run_exe(&cx, exe, &[], "");
                if run.status != BinaryStatus::Completed {
                    ok = false;
                    cx.notes
                        .push(format!("test: {}: {:?}", exe.target, run.status));
                }
                if let Some(s) = run.summary {
                    totals.add(s);
                    ok &= s.failed == 0;
                }
                runs.insert(exe.target.clone(), run);
            }
        }
        let status = if !built {
            GateStatus::Skipped
        } else if ok {
            GateStatus::Pass
        } else {
            GateStatus::Fail
        };
        gates.insert("test".into(), status);
    }

    // 9. doctest
    if cx.want("doctest") {
        let mut cmd = cx.cargo_cmd(&["test", "--workspace", "--doc"]);
        if Os::current() == Os::Macos {
            cmd = cmd.env("NORIBA_REQUIRE_METAL", "1");
        }
        let status = match exec::run(&cmd) {
            Ok(out) => {
                cx.log("doctest", &out.text);
                totals.add(testrun::sum_summaries(&out.text));
                gate_from_exit(&out.exit)
            }
            Err(e) => {
                cx.notes.push(format!("doctest: {e}"));
                GateStatus::Fail
            }
        };
        gates.insert("doctest".into(), status);
    }

    // 10. link: collect test lists
    let mut lists: BTreeMap<TargetId, TargetList> = BTreeMap::new();
    let mut failed_lists: BTreeSet<TargetId> = BTreeSet::new();
    if cx.want("link") && built {
        for exe in &exes {
            match list_exe(&cx, exe) {
                Ok(l) => {
                    lists.insert(exe.target.clone(), l);
                }
                Err(e) => {
                    cx.notes.push(format!("link: {}: {e}", exe.target));
                    failed_lists.insert(exe.target.clone());
                }
            }
        }
    }

    // 11. ignored
    let mut ignored_runs: BTreeMap<String, Outcome> = BTreeMap::new();
    if cx.want("ignored") {
        let status = if built {
            run_ignored(&mut cx, manifest.as_ref(), os, &exes, &mut ignored_runs)
        } else {
            GateStatus::Skipped
        };
        gates.insert("ignored".into(), status);
    }

    // 12. pixel gates; gates `--gates` did not select are recorded as skipped
    let pixel_gates = {
        let want = |g: &str| cx.want(g);
        crate::pixel::run_gates(root, os, &cx.cargo, &cx.out_dir, opts.timeout_build, &want)
    };
    for g in pixel_gates {
        gates.insert(g.name.into(), g.status);
        cx.notes.extend(g.notes);
    }
    for name in unselected_gates(opts.gates.as_ref()) {
        gates.insert(name.into(), GateStatus::Skipped);
    }
    let provisional = link_provisional(built, !failed_lists.is_empty());
    if cx.want("link") {
        gates.insert("link".into(), provisional);
    }

    // Evaluate every item against the evidence.
    let ev = Evidence {
        os,
        lists: &lists,
        runs: &runs,
        ignored_runs: &ignored_runs,
        gates: &gates,
        failed_lists: &failed_lists,
    };
    let items: BTreeMap<String, ItemResult> = manifest
        .as_ref()
        .map(|m| {
            m.items()
                .map(|it| (it.id.clone(), link::evaluate(it, &ev)))
                .collect()
        })
        .unwrap_or_default();
    if cx.want("link") {
        gates.insert("link".into(), link_final(provisional, &items));
    }

    let (recorded, git_note) = recorded_git_state(&start_git, git_state(root));
    cx.notes.extend(git_note);
    let results = RunResults {
        schema: results::SCHEMA,
        release: opts.record.clone(),
        os,
        os_version: os_version(),
        commit: recorded.head,
        dirty: recorded.dirty,
        started_at: timefmt::iso_utc(now),
        gates,
        items,
        test_totals: totals,
    };
    let json = serde_json::to_string_pretty(&results).map_err(|e| e.to_string())?;
    let write = |path: &Path, text: &str| {
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    write(&cx.out_dir.join("results.json"), &json)?;
    write(
        &cx.out_dir.join("report.md"),
        &report::render(&results, &cx.notes),
    )?;
    if let Some(release) = &opts.record {
        let path = results::results_path(root, release, os);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        write(&path, &json)?;
        println!("recorded: {}", path.display());
    }
    println!("{}", report::summary_line(&results));
    println!("report: {}", cx.out_dir.join("report.md").display());
    Ok(exit_code(&results, lint_failed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{GateStatus, ItemResult, ItemStatus};

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|a| a.to_string()).collect()
    }

    fn gs(head: &str, dirty: bool) -> GitState {
        GitState {
            head: head.into(),
            dirty,
        }
    }

    #[test]
    fn record_refuses_a_dirty_tree_before_running() {
        assert!(check_record_start(Some("v0.4.16"), &gs("a", true)).is_err());
        assert!(check_record_start(Some("v0.4.16"), &gs("a", false)).is_ok());
        // Without --record a dirty tree is only noted in the result.
        assert!(check_record_start(None, &gs("a", true)).is_ok());
    }

    #[test]
    fn recorded_state_is_the_start_snapshot_when_nothing_moved() {
        let (g, note) = recorded_git_state(&gs("a", false), Ok(gs("a", false)));
        assert_eq!((g.head.as_str(), g.dirty, note), ("a", false, None));
    }

    #[test]
    fn a_commit_during_the_run_marks_the_result_dirty_but_keeps_the_tested_commit() {
        let (g, note) = recorded_git_state(&gs("a", false), Ok(gs("b", false)));
        assert_eq!((g.head.as_str(), g.dirty), ("a", true));
        assert!(note.unwrap().contains("HEAD changed"));
    }

    #[test]
    fn an_edit_during_the_run_marks_the_result_dirty() {
        let (g, note) = recorded_git_state(&gs("a", false), Ok(gs("a", true)));
        assert_eq!((g.head.as_str(), g.dirty), ("a", true));
        assert!(note.unwrap().contains("modified"));
    }

    #[test]
    fn a_git_failure_at_the_end_keeps_the_start_snapshot_and_adds_a_note() {
        let (g, note) = recorded_git_state(&gs("a", false), Err("boom".into()));
        assert_eq!((g.head.as_str(), g.dirty), ("a", false));
        assert!(note.unwrap().contains("boom"));
        let (g, _) = recorded_git_state(&gs("a", true), Err("boom".into()));
        assert!(g.dirty);
    }

    #[test]
    fn a_dirty_start_stays_dirty() {
        let (g, _) = recorded_git_state(&gs("a", true), Ok(gs("a", false)));
        assert!(g.dirty);
    }

    #[test]
    fn timeouts_reject_zero_and_overflow() {
        assert!(parse_run_options(&args(&["--timeout-test", "0"])).is_err());
        assert!(parse_run_options(&args(&["--timeout-build", "0"])).is_err());
        let huge = u64::MAX.to_string();
        assert!(parse_run_options(&args(&["--timeout-test", &huge])).is_err());
        assert!(parse_run_options(&args(&["--timeout-test", "1"])).is_ok());
    }

    #[test]
    fn parses_options() {
        let o = parse_run_options(&args(&["--timeout-test", "3", "--gates", "lint,link"])).unwrap();
        assert_eq!(o.record, None);
        assert_eq!(o.timeout_test, Duration::from_secs(180));
        assert_eq!(o.timeout_build, Duration::from_secs(40 * 60));
        assert_eq!(o.gates.unwrap().len(), 2);
        assert!(parse_run_options(&args(&["--gates", "lint,nope"])).is_err());
        assert!(parse_run_options(&args(&["--record", "0.4.16"])).is_err());
        assert!(parse_run_options(&args(&["--bogus"])).is_err());
        let e = parse_run_options(&args(&["--record", "v0.4.16", "--gates", "lint"])).unwrap_err();
        assert!(e.contains("full run"));
    }

    #[test]
    fn unselected_gates_are_recorded_as_skipped() {
        let sel: BTreeSet<String> = ["lint".to_string()].into();
        let skipped = unselected_gates(Some(&sel));
        assert_eq!(skipped.len(), GATES.len() - 1);
        assert!(
            skipped.contains(&"pixel-gui")
                && skipped.contains(&"link")
                && !skipped.contains(&"lint")
        );
        assert!(unselected_gates(None).is_empty());
    }

    #[test]
    fn the_licenses_gate_is_selectable_and_follows_lint() {
        let lint = GATES.iter().position(|g| *g == "lint").unwrap();
        assert_eq!(GATES.get(lint + 1), Some(&"licenses"));
        let o = parse_run_options(&args(&["--gates", "licenses"])).unwrap();
        assert_eq!(o.gates, Some(BTreeSet::from(["licenses".to_string()])));
    }

    #[test]
    fn the_secrets_gate_is_selectable_and_follows_licenses() {
        let licenses = GATES.iter().position(|g| *g == "licenses").unwrap();
        assert_eq!(GATES.get(licenses + 1), Some(&"secrets"));
        let o = parse_run_options(&args(&["--gates", "secrets"])).unwrap();
        assert_eq!(o.gates, Some(BTreeSet::from(["secrets".to_string()])));
    }

    #[test]
    fn link_gate_provisional_and_final_status() {
        assert_eq!(link_provisional(false, false), GateStatus::Skipped);
        assert_eq!(link_provisional(true, true), GateStatus::Fail);
        assert_eq!(link_provisional(true, false), GateStatus::Pass);
        let broken = BTreeMap::from([(
            "A".to_string(),
            ItemResult {
                status: ItemStatus::BrokenLink,
                tests: BTreeMap::new(),
            },
        )]);
        assert_eq!(link_final(GateStatus::Pass, &broken), GateStatus::Fail);
        assert_eq!(
            link_final(GateStatus::Pass, &BTreeMap::new()),
            GateStatus::Pass
        );
        assert_eq!(
            link_final(GateStatus::Skipped, &broken),
            GateStatus::Skipped
        );
    }

    #[test]
    fn os_version_parsing() {
        assert_eq!(
            parse_os_version("\r\nMicrosoft Windows [Version 10.0.26300.1234]\r\n"),
            "10.0.26300.1234"
        );
        assert_eq!(parse_os_version("15.6.1\n"), "15.6.1");
    }

    #[test]
    fn exit_code_prefers_manifest_errors() {
        let mut r = crate::results::RunResults {
            schema: 1,
            release: None,
            os: Os::Windows,
            os_version: String::new(),
            commit: String::new(),
            dirty: false,
            started_at: String::new(),
            gates: BTreeMap::from([("fmt".to_string(), GateStatus::Pass)]),
            items: BTreeMap::new(),
            test_totals: Default::default(),
        };
        assert_eq!(exit_code(&r, false), 0);
        r.items.insert(
            "A-001".into(),
            ItemResult {
                status: ItemStatus::Fail,
                tests: BTreeMap::new(),
            },
        );
        assert_eq!(exit_code(&r, false), 1);
        r.items.insert(
            "A-002".into(),
            ItemResult {
                status: ItemStatus::BrokenLink,
                tests: BTreeMap::new(),
            },
        );
        assert_eq!(exit_code(&r, false), 2);
        r.items.clear();
        r.gates.insert("clippy".into(), GateStatus::Timeout);
        assert_eq!(exit_code(&r, false), 1);
        assert_eq!(exit_code(&r, true), 2);
    }
}
