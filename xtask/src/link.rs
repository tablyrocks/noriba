//! Resolves manifest references against what this run built, listed and ran.

use crate::manifest::{Item, Kind, Os};
use crate::testref::{self, TargetId, TestRef};
use crate::testrun::{BinaryRun, BinaryStatus, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetList {
    pub all: BTreeSet<String>,
    pub ignored: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateStatus {
    Pass,
    Fail,
    Timeout,
    Skipped,
    NotBlessed,
}

impl GateStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            GateStatus::Pass => "pass",
            GateStatus::Fail => "fail",
            GateStatus::Timeout => "timeout",
            GateStatus::Skipped => "skipped",
            GateStatus::NotBlessed => "not-blessed",
        }
    }
}

/// For auto items the declaration order is the severity order (`max` wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemStatus {
    Pass,
    Skipped,
    Fail,
    IgnoredMismatch,
    BrokenLink,
    Manual,
    NotApplicable,
    Retired,
}

impl ItemStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemStatus::Pass => "pass",
            ItemStatus::Skipped => "skipped",
            ItemStatus::Fail => "fail",
            ItemStatus::IgnoredMismatch => "ignored-mismatch",
            ItemStatus::BrokenLink => "broken-link",
            ItemStatus::Manual => "manual",
            ItemStatus::NotApplicable => "not-applicable",
            ItemStatus::Retired => "retired",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemResult {
    pub status: ItemStatus,
    /// Reference -> short note ("ok", "FAILED", "no such test", ...).
    pub tests: BTreeMap<String, String>,
}

pub struct Evidence<'a> {
    pub os: Os,
    /// Empty when nothing was built (the build gate failed or was not run).
    pub lists: &'a BTreeMap<TargetId, TargetList>,
    pub runs: &'a BTreeMap<TargetId, BinaryRun>,
    /// Keyed by the reference string, from the `ignored` gate.
    pub ignored_runs: &'a BTreeMap<String, Outcome>,
    pub gates: &'a BTreeMap<String, GateStatus>,
    /// Targets that were built but whose test listing failed (a runner problem, not a broken link).
    pub failed_lists: &'a BTreeSet<TargetId>,
}

pub fn evaluate(item: &Item, ev: &Evidence) -> ItemResult {
    let mut tests = BTreeMap::new();
    let status = if item.is_retired() {
        ItemStatus::Retired
    } else if !item.applies_to(ev.os) {
        ItemStatus::NotApplicable
    } else if item.kind != Kind::Auto {
        ItemStatus::Manual
    } else {
        let mut worst = ItemStatus::Pass;
        for r in item.test_refs(ev.os) {
            let (status, note) = match testref::parse(r) {
                Err(e) => (ItemStatus::BrokenLink, e),
                Ok(TestRef::Gate(g)) => gate_status(ev.gates.get(&g).copied()),
                Ok(TestRef::Test { target, path }) => test_status(item, &target, &path, r, ev),
            };
            tests.insert(r.to_string(), note);
            worst = worst.max(status);
        }
        worst
    };
    ItemResult { status, tests }
}

fn gate_status(g: Option<GateStatus>) -> (ItemStatus, String) {
    match g {
        Some(GateStatus::Pass) => (ItemStatus::Pass, "pass".into()),
        Some(GateStatus::Skipped) => (ItemStatus::Skipped, "gate skipped".into()),
        Some(GateStatus::NotBlessed) => (ItemStatus::Skipped, "not blessed".into()),
        Some(GateStatus::Fail) => (ItemStatus::Fail, "gate failed".into()),
        Some(GateStatus::Timeout) => (ItemStatus::Fail, "gate timed out".into()),
        None => (ItemStatus::BrokenLink, "unknown gate".into()),
    }
}

fn test_status(
    item: &Item,
    target: &TargetId,
    path: &str,
    r: &str,
    ev: &Evidence,
) -> (ItemStatus, String) {
    if ev.failed_lists.contains(target) {
        return (ItemStatus::Skipped, "listing failed".into());
    }
    let Some(list) = ev.lists.get(target) else {
        return if ev.lists.is_empty() {
            (ItemStatus::Skipped, "not built".into())
        } else {
            (ItemStatus::BrokenLink, format!("no test target {target}"))
        };
    };
    if !list.all.contains(path) {
        return (ItemStatus::BrokenLink, "no such test".into());
    }
    if list.ignored.contains(path) != item.ignored {
        let note = if item.ignored {
            "test is not #[ignore]"
        } else {
            "test is #[ignore]; set ignored = true"
        };
        return (ItemStatus::IgnoredMismatch, note.into());
    }
    if item.ignored {
        return match ev.ignored_runs.get(r) {
            Some(Outcome::Ok) => (ItemStatus::Pass, "ok".into()),
            Some(Outcome::Failed) => (ItemStatus::Fail, "FAILED".into()),
            Some(Outcome::Ignored) | None => (ItemStatus::Fail, "not run".into()),
        };
    }
    let Some(run) = ev.runs.get(target) else {
        return (ItemStatus::Skipped, "not run".into());
    };
    match run.results.get(path) {
        Some(Outcome::Ok) => (ItemStatus::Pass, "ok".into()),
        Some(Outcome::Failed) => (ItemStatus::Fail, "FAILED".into()),
        Some(Outcome::Ignored) => (ItemStatus::Fail, "ignored".into()),
        None => {
            let note = match &run.status {
                BinaryStatus::Crashed(_) => "binary crashed",
                BinaryStatus::TimedOut => "binary timed out",
                _ => "no result",
            };
            (ItemStatus::Fail, note.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_file;
    use crate::testref::TargetKind;
    use crate::testrun::BinaryStatus;

    fn item(extra: &str) -> Item {
        let text = format!(
            "area = \"x\"\ntitle = \"X\"\n[[item]]\nid = \"X-001\"\ntitle = \"t\"\nintroduced = \"v0.4.16\"\nos = [\"windows\"]\nkind = \"auto\"\n{extra}\n"
        );
        parse_file("x", &text).unwrap().items.remove(0)
    }

    fn target() -> TargetId {
        TargetId {
            package: "p".into(),
            kind: TargetKind::Test("t".into()),
        }
    }

    struct World {
        lists: BTreeMap<TargetId, TargetList>,
        runs: BTreeMap<TargetId, BinaryRun>,
        ignored_runs: BTreeMap<String, Outcome>,
        gates: BTreeMap<String, GateStatus>,
        failed_lists: BTreeSet<TargetId>,
    }

    impl World {
        fn new() -> World {
            let mut list = TargetList::default();
            list.all.extend([
                "ok_test".to_string(),
                "bad_test".to_string(),
                "slow_test".to_string(),
            ]);
            list.ignored.insert("slow_test".into());
            let mut results = BTreeMap::new();
            results.insert("ok_test".to_string(), Outcome::Ok);
            results.insert("bad_test".to_string(), Outcome::Failed);
            results.insert("slow_test".to_string(), Outcome::Ignored);
            World {
                lists: BTreeMap::from([(target(), list)]),
                runs: BTreeMap::from([(
                    target(),
                    BinaryRun {
                        results,
                        summary: None,
                        status: BinaryStatus::Completed,
                    },
                )]),
                ignored_runs: BTreeMap::from([("p[test:t]::slow_test".to_string(), Outcome::Ok)]),
                gates: BTreeMap::from([("pixel-gui".to_string(), GateStatus::NotBlessed)]),
                failed_lists: BTreeSet::new(),
            }
        }

        fn eval(&self, it: &Item) -> ItemStatus {
            let ev = Evidence {
                os: Os::Windows,
                lists: &self.lists,
                runs: &self.runs,
                ignored_runs: &self.ignored_runs,
                gates: &self.gates,
                failed_lists: &self.failed_lists,
            };
            evaluate(it, &ev).status
        }
    }

    #[test]
    fn failed_listing_is_skipped_not_broken() {
        let mut w = World::new();
        w.lists.remove(&target());
        w.failed_lists.insert(target());
        let it = item("tests = [\"p[test:t]::ok_test\"]");
        assert_eq!(w.eval(&it), ItemStatus::Skipped);
        w.failed_lists.clear();
        w.lists.insert(
            TargetId {
                package: "q".into(),
                kind: TargetKind::Lib,
            },
            TargetList::default(),
        );
        assert_eq!(w.eval(&it), ItemStatus::BrokenLink);
    }

    #[test]
    fn statuses_for_each_kind_of_reference() {
        let w = World::new();
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::ok_test\"]")),
            ItemStatus::Pass
        );
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::bad_test\"]")),
            ItemStatus::Fail
        );
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::gone\"]")),
            ItemStatus::BrokenLink
        );
        assert_eq!(
            w.eval(&item("tests = [\"p[test:other]::ok_test\"]")),
            ItemStatus::BrokenLink
        );
        assert_eq!(
            w.eval(&item("tests = [\"gate:pixel-gui\"]")),
            ItemStatus::Skipped
        );
        assert_eq!(
            w.eval(&item("tests = [\"gate:nope\"]")),
            ItemStatus::BrokenLink
        );
    }

    #[test]
    fn ignored_flag_must_match_the_test() {
        let w = World::new();
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::slow_test\"]")),
            ItemStatus::IgnoredMismatch
        );
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::ok_test\"]\nignored = true")),
            ItemStatus::IgnoredMismatch
        );
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::slow_test\"]\nignored = true")),
            ItemStatus::Pass
        );
    }

    #[test]
    fn ignored_item_that_did_not_run_fails() {
        let mut w = World::new();
        w.ignored_runs.clear();
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::slow_test\"]\nignored = true")),
            ItemStatus::Fail
        );
    }

    #[test]
    fn worst_reference_wins() {
        let w = World::new();
        let both = item("tests = [\"p[test:t]::ok_test\", \"p[test:t]::gone\"]");
        assert_eq!(w.eval(&both), ItemStatus::BrokenLink);
    }

    #[test]
    fn nothing_built_means_skipped_not_broken() {
        let mut w = World::new();
        w.lists.clear();
        w.runs.clear();
        assert_eq!(
            w.eval(&item("tests = [\"p[test:t]::ok_test\"]")),
            ItemStatus::Skipped
        );
    }

    #[test]
    fn non_auto_other_os_and_retired_items() {
        let w = World::new();
        let mut mac = item("tests = [\"p[test:t]::ok_test\"]");
        mac.os = vec![Os::Macos];
        assert_eq!(w.eval(&mac), ItemStatus::NotApplicable);
        let mut retired = item("tests = [\"p[test:t]::ok_test\"]");
        retired.retired = Some("v0.4.16".into());
        assert_eq!(w.eval(&retired), ItemStatus::Retired);
        let mut manual = item("tests = [\"p[test:t]::ok_test\"]");
        manual.kind = Kind::Manual;
        assert_eq!(w.eval(&manual), ItemStatus::Manual);
    }
}
