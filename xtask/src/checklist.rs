//! The generated manual checklist `docs/qa/results/<ver>-manual.md` (spec §3.8).

use crate::manifest::{Item, Kind, Os};
use crate::results::{RunResults, Verdict};
use crate::select;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub const ARCHIVE_HEADING: &str = "## 🗄 Previously checked (not selected this time)";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mark {
    pub checked: bool,
    pub ng: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub os: Os,
    pub title: String,
    /// Pre-indented detail lines rendered under the checkbox.
    pub details: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checklist {
    pub release: String,
    pub summary: Vec<String>,
    pub new_auto: Vec<String>,
    pub new_manual: Vec<Row>,
    pub regression: Vec<Row>,
    pub measure: Vec<Row>,
}

pub fn parse_line(line: &str) -> Option<(String, Os, Mark)> {
    let line = line.trim_end_matches('\r');
    let rest = line.strip_prefix("- [")?;
    let (mark, rest) = rest.split_at_checked(1)?;
    let checked = match mark {
        " " => false,
        "x" | "X" => true,
        _ => return None,
    };
    let rest = rest.strip_prefix("] **")?;
    let (id, rest) = rest.split_once("** (")?;
    let (os, rest) = rest.split_once(')')?;
    let os = match os {
        "windows" => Os::Windows,
        "macos" => Os::Macos,
        _ => return None,
    };
    let ng = rest
        .trim_end()
        .rsplit_once(" NG:")
        .filter(|(_, n)| n.is_empty() || n.starts_with(' '))
        .map(|(_, n)| n.trim().to_string());
    Some((id.to_string(), os, Mark { checked, ng }))
}

fn row(it: &Item, os: Os, touched: &[String]) -> Row {
    let mut details = vec!["- Steps:".to_string()];
    for l in it.steps.as_deref().unwrap_or_default().lines() {
        details.push(format!("  {l}"));
    }
    details.push(format!(
        "- Expect: {}",
        it.expect.as_deref().unwrap_or_default().trim()
    ));
    if !touched.is_empty() {
        details.push(format!("- Touched: {}", touched.join(", ")));
    }
    Row {
        id: it.id.clone(),
        os,
        title: it.title.clone(),
        details,
    }
}

pub fn build(
    release: &str,
    items: &[Item],
    changed: &[String],
    since: &str,
    win: Option<&RunResults>,
    mac: Option<&RunResults>,
    verdict: &Verdict,
) -> Checklist {
    let results_for = |os: Os| match os {
        Os::Windows => win,
        Os::Macos => mac,
    };
    let mut c = Checklist {
        release: release.to_string(),
        summary: Vec::new(),
        new_auto: Vec::new(),
        new_manual: Vec::new(),
        regression: Vec::new(),
        measure: Vec::new(),
    };
    for it in select::new_items(items, release) {
        for &os in &it.os {
            match it.kind {
                Kind::Auto => {
                    let status = results_for(os)
                        .and_then(|r| r.items.get(&it.id))
                        .map_or("missing", |i| i.status.as_str());
                    c.new_auto
                        .push(format!("**{}** ({os}) {} — {status}", it.id, it.title));
                }
                Kind::Manual => c.new_manual.push(row(it, os, &[])),
                Kind::Measure => c.measure.push(row(it, os, &[])),
            }
        }
    }
    for sel in select::regression(items, release, changed) {
        for &os in &sel.item.os {
            let r = row(sel.item, os, &sel.matched);
            if sel.item.kind == Kind::Measure {
                c.measure.push(r)
            } else {
                c.regression.push(r)
            }
        }
    }
    for os in [Os::Windows, Os::Macos] {
        c.summary.push(match results_for(os) {
            None => format!("{os}: results missing"),
            Some(r) => {
                let pass = r
                    .gates
                    .values()
                    .filter(|g| **g == crate::link::GateStatus::Pass)
                    .count();
                format!(
                    "{os}: commit `{}`, gates {pass}/{} pass, tests {} passed / {} failed",
                    short(&r.commit),
                    r.gates.len(),
                    r.test_totals.passed,
                    r.test_totals.failed
                )
            }
        });
    }
    c.summary
        .push(format!("Changed files since {since}: {}", changed.len()));
    c.summary.push(format!(
        "when-touched items not selected: {}",
        select::unselected_when_touched(items, release, changed)
    ));
    let retired: Vec<&str> = items
        .iter()
        .filter(|i| i.retired.as_deref() == Some(release))
        .map(|i| i.id.as_str())
        .collect();
    if !retired.is_empty() {
        c.summary
            .push(format!("Retired in {release}: {}", retired.join(", ")));
    }
    c.summary
        .extend(verdict.errors.iter().map(|e| format!("❌ {e}")));
    c.summary
        .extend(verdict.warnings.iter().map(|w| format!("⚠️ {w}")));
    c
}

fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

fn render_rows(s: &mut String, rows: &[Row], marks: &BTreeMap<(String, Os), Mark>) {
    if rows.is_empty() {
        let _ = writeln!(s, "- (none)");
    }
    for r in rows {
        let m = marks
            .get(&(r.id.clone(), r.os))
            .cloned()
            .unwrap_or_default();
        let ng =
            m.ng.map(|n| {
                if n.is_empty() {
                    " NG:".to_string()
                } else {
                    format!(" NG: {n}")
                }
            })
            .unwrap_or_default();
        let _ = writeln!(
            s,
            "- [{}] **{}** ({}) {}{ng}",
            if m.checked { "x" } else { " " },
            r.id,
            r.os,
            r.title
        );
        for d in &r.details {
            let _ = writeln!(s, "  {d}");
        }
    }
}

pub fn render(c: &Checklist, previous: &str) -> String {
    let mut marks = BTreeMap::new();
    let mut previous_lines: Vec<((String, Os), String)> = Vec::new();
    for line in previous.lines() {
        if let Some((id, os, m)) = parse_line(line) {
            marks.insert((id.clone(), os), m);
            previous_lines.push(((id, os), line.trim_end_matches('\r').to_string()));
        }
    }
    let mut s = String::new();
    let _ = writeln!(s, "# QA checklist — {}\n", c.release);
    let _ = writeln!(
        s,
        "Generated by `cargo xtask qa merge {}`. Tick `[x]` when an item passes; append ` NG: <note>` when it fails. Re-running merge keeps both.\n",
        c.release
    );
    let _ = writeln!(s, "## 📊 Summary\n");
    for l in &c.summary {
        let _ = writeln!(s, "- {l}");
    }
    let _ = writeln!(s, "\n## 🆕 New in {}\n\n### Automated\n", c.release);
    if c.new_auto.is_empty() {
        let _ = writeln!(s, "- (none)");
    }
    for l in &c.new_auto {
        let _ = writeln!(s, "- {l}");
    }
    let _ = writeln!(s, "\n### Manual\n");
    render_rows(&mut s, &c.new_manual, &marks);
    let _ = writeln!(s, "\n## 🔁 Manual regression\n");
    render_rows(&mut s, &c.regression, &marks);
    let _ = writeln!(s, "\n## 📏 Measurements\n");
    render_rows(&mut s, &c.measure, &marks);
    let current: BTreeSet<(String, Os)> = c
        .new_manual
        .iter()
        .chain(&c.regression)
        .chain(&c.measure)
        .map(|r| (r.id.clone(), r.os))
        .collect();
    let _ = writeln!(s, "\n{ARCHIVE_HEADING}\n");
    let mut archived = BTreeSet::new();
    for (key, line) in previous_lines {
        if !current.contains(&key) && archived.insert(key) {
            let _ = writeln!(s, "{line}");
        }
    }
    if archived.is_empty() {
        let _ = writeln!(s, "- (none)");
    }
    s
}

/// (unchecked rows, rows with an NG memo) above the archive section.
pub fn count_open(md: &str) -> (usize, usize) {
    let mut open = 0;
    let mut ng = 0;
    for line in md.lines() {
        if line.trim_end_matches('\r') == ARCHIVE_HEADING {
            break;
        }
        if let Some((_, _, m)) = parse_line(line) {
            open += usize::from(!m.checked);
            ng += usize::from(m.ng.is_some());
        }
    }
    (open, ng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_file;
    use crate::results::Verdict;

    fn items() -> Vec<Item> {
        let text = r#"
area = "x"
title = "X"

[[item]]
id = "X-001"
title = "New manual check"
introduced = "v0.4.16"
os = ["windows", "macos"]
kind = "manual"
reason = "real-ime"
recheck = "never"
steps = "1. Type\n2. Convert"
expect = "Converted"

[[item]]
id = "X-002"
title = "Old always check"
introduced = "v0.4.15"
os = ["windows"]
kind = "manual"
reason = "external-app"
recheck = "always"
steps = "Paste"
expect = "Same"

[[item]]
id = "X-003"
title = "New auto"
introduced = "v0.4.16"
os = ["windows"]
kind = "auto"
tests = ["a[lib]::b"]
"#;
        parse_file("x", text).unwrap().items
    }

    fn cl() -> Checklist {
        let all = items();
        let v = Verdict {
            errors: vec![],
            warnings: vec![],
        };
        build("v0.4.16", &all, &[], "v0.4.15", None, None, &v)
    }

    #[test]
    fn sections_hold_the_right_rows() {
        let c = cl();
        assert_eq!(c.new_manual.len(), 2);
        assert_eq!(c.regression.len(), 1);
        assert_eq!(c.regression[0].id, "X-002");
        assert_eq!(c.new_auto.len(), 1);
        assert!(c.new_auto[0].contains("missing"));
        let md = render(&c, "");
        assert!(md.contains("- [ ] **X-001** (windows) New manual check"));
        assert!(md.contains("- [ ] **X-001** (macos) New manual check"));
        assert!(md.contains("    1. Type"));
        assert_eq!(count_open(&md), (3, 0));
    }

    #[test]
    fn uppercase_x_and_ng_memo_are_kept() {
        let c = cl();
        let first = render(&c, "");
        let edited = first
            .replace(
                "- [ ] **X-001** (windows) New manual check",
                "- [X] **X-001** (windows) New manual check",
            )
            .replace(
                "- [ ] **X-002** (windows) Old always check",
                "- [ ] **X-002** (windows) Old always check NG: pasted garbage",
            );
        let again = render(&c, &edited);
        assert!(again.contains("- [x] **X-001** (windows) New manual check"));
        assert!(again.contains("- [ ] **X-002** (windows) Old always check NG: pasted garbage"));
        assert_eq!(count_open(&again), (2, 1));
    }

    #[test]
    fn crlf_checklist_keeps_marks() {
        let c = cl();
        let edited = render(&c, "")
            .replace("- [ ] **X-001** (macos)", "- [x] **X-001** (macos)")
            .replace('\n', "\r\n");
        assert!(render(&c, &edited).contains("- [x] **X-001** (macos) New manual check"));
    }

    #[test]
    fn unselected_rows_move_to_archive() {
        let c = cl();
        let previous = format!("{}\n- [x] **Z-009** (macos) Gone item\n", render(&c, ""));
        let md = render(&c, &previous);
        let archive = md.split(ARCHIVE_HEADING).nth(1).unwrap();
        assert!(archive.contains("- [x] **Z-009** (macos) Gone item"));
        assert_eq!(count_open(&md), (3, 0));
    }

    #[test]
    fn parse_line_rejects_other_bullets() {
        assert!(parse_line("- **X-003** (windows) New auto — pass").is_none());
        assert!(parse_line("  - Expect: Same").is_none());
        let (id, os, m) = parse_line("- [x] **A-001** (macos) T").unwrap();
        assert_eq!(
            (id.as_str(), os, m.checked, m.ng),
            ("A-001", Os::Macos, true, None)
        );
    }

    #[test]
    fn bare_ng_marker_survives_and_counts() {
        let c = cl();
        for tail in [" NG:", " NG: "] {
            let edited = render(&c, "").replace(
                "- [ ] **X-002** (windows) Old always check",
                &format!("- [ ] **X-002** (windows) Old always check{tail}"),
            );
            let (_, _, m) =
                parse_line(edited.lines().find(|l| l.contains("X-002")).unwrap()).unwrap();
            assert_eq!(m.ng, Some(String::new()));
            let again = render(&c, &edited);
            assert!(again.contains("- [ ] **X-002** (windows) Old always check NG:\n"));
            assert_eq!(count_open(&again), (3, 1));
        }
    }
}
