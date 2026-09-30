//! Human-readable report.md for one `qa run`.

use crate::link::{GateStatus, ItemStatus};
use crate::results::RunResults;
use std::fmt::Write;

fn needs_attention(s: ItemStatus) -> bool {
    matches!(
        s,
        ItemStatus::Fail
            | ItemStatus::BrokenLink
            | ItemStatus::IgnoredMismatch
            | ItemStatus::Skipped
    )
}

pub fn render(r: &RunResults, notes: &[String]) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# QA run — {} ({})\n",
        r.release.as_deref().unwrap_or("unrecorded"),
        r.os
    );
    let _ = writeln!(
        s,
        "- Commit: `{}`{}",
        r.commit,
        if r.dirty { " (dirty)" } else { "" }
    );
    let _ = writeln!(s, "- OS version: {}", r.os_version);
    let _ = writeln!(s, "- Started: {}\n", r.started_at);
    let _ = writeln!(s, "## Gates\n\n| gate | status |\n|---|---|");
    for (g, st) in &r.gates {
        let _ = writeln!(s, "| {g} | {} |", st.as_str());
    }
    let _ = writeln!(s, "\n## Items needing attention\n");
    let mut any = false;
    for (id, item) in r.items.iter().filter(|(_, i)| needs_attention(i.status)) {
        any = true;
        let _ = writeln!(s, "- **{id}** {}", item.status.as_str());
        for (t, note) in &item.tests {
            let _ = writeln!(s, "  - {t}: {note}");
        }
    }
    if !any {
        let _ = writeln!(s, "- (none)");
    }
    let t = &r.test_totals;
    let _ = writeln!(
        s,
        "\n## Test totals\n\n- {} passed / {} failed / {} ignored",
        t.passed, t.failed, t.ignored
    );
    let _ = writeln!(s, "\n## Notes\n");
    if notes.is_empty() {
        let _ = writeln!(s, "- (none)");
    }
    for n in notes {
        let _ = writeln!(s, "- {n}");
    }
    s
}

pub fn summary_line(r: &RunResults) -> String {
    let pass = r.gates.values().filter(|g| **g == GateStatus::Pass).count();
    let count = |st: ItemStatus| r.items.values().filter(|i| i.status == st).count();
    format!(
        "qa run ({}): gates {pass}/{} pass; items {} pass / {} fail / {} broken / {} skipped; tests {} passed / {} failed / {} ignored",
        r.os,
        r.gates.len(),
        count(ItemStatus::Pass),
        count(ItemStatus::Fail),
        count(ItemStatus::BrokenLink) + count(ItemStatus::IgnoredMismatch),
        count(ItemStatus::Skipped),
        r.test_totals.passed,
        r.test_totals.failed,
        r.test_totals.ignored,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{GateStatus, ItemResult, ItemStatus};
    use crate::manifest::Os;
    use crate::results::{RunResults, SCHEMA, Totals};
    use std::collections::BTreeMap;

    fn sample() -> RunResults {
        RunResults {
            schema: SCHEMA,
            release: Some("v0.4.16".into()),
            os: Os::Windows,
            os_version: "10.0.26300".into(),
            commit: "abc".into(),
            dirty: false,
            started_at: "2026-10-01T00:00:00Z".into(),
            gates: BTreeMap::from([
                ("fmt".to_string(), GateStatus::Pass),
                ("test".to_string(), GateStatus::Fail),
            ]),
            items: BTreeMap::from([
                (
                    "A-001".to_string(),
                    ItemResult {
                        status: ItemStatus::Pass,
                        tests: BTreeMap::new(),
                    },
                ),
                (
                    "A-002".to_string(),
                    ItemResult {
                        status: ItemStatus::BrokenLink,
                        tests: BTreeMap::from([(
                            "p[lib]::x".to_string(),
                            "no such test".to_string(),
                        )]),
                    },
                ),
            ]),
            test_totals: Totals {
                passed: 10,
                failed: 1,
                ignored: 2,
            },
        }
    }

    #[test]
    fn report_lists_gates_and_only_items_needing_attention() {
        let md = render(&sample(), &["test: p[lib] binary crashed".to_string()]);
        assert!(md.contains("| test | fail |"));
        assert!(md.contains("**A-002** broken-link"));
        assert!(md.contains("p[lib]::x: no such test"));
        assert!(!md.contains("**A-001**"));
        assert!(md.contains("binary crashed"));
    }

    #[test]
    fn summary_line_counts() {
        let line = summary_line(&sample());
        assert!(line.contains("gates 1/2 pass"), "{line}");
        assert!(line.contains("1 broken"), "{line}");
    }
}
