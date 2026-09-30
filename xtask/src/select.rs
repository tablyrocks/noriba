//! Which items a release checklist lists (spec §3.8).

use crate::glob;
use crate::manifest::{Item, Kind, Recheck};

pub struct Selected<'a> {
    pub item: &'a Item,
    /// Changed files that matched `paths` (empty for `recheck = "always"`).
    pub matched: Vec<String>,
}

pub fn new_items<'a>(items: impl IntoIterator<Item = &'a Item>, release: &str) -> Vec<&'a Item> {
    items
        .into_iter()
        .filter(|it| it.introduced == release && !it.is_retired())
        .collect()
}

fn regression_candidates<'a>(
    items: impl IntoIterator<Item = &'a Item>,
    release: &str,
) -> impl Iterator<Item = &'a Item> {
    let release = release.to_string();
    items
        .into_iter()
        .filter(move |it| it.kind != Kind::Auto && !it.is_retired() && it.introduced != release)
}

fn touched(it: &Item, changed: &[String]) -> Vec<String> {
    changed
        .iter()
        .filter(|f| it.paths.iter().any(|p| glob::matches(p, f)))
        .cloned()
        .collect()
}

pub fn regression<'a>(
    items: impl IntoIterator<Item = &'a Item>,
    release: &str,
    changed: &[String],
) -> Vec<Selected<'a>> {
    regression_candidates(items, release)
        .filter_map(|it| match it.recheck {
            Some(Recheck::Always) => Some(Selected {
                item: it,
                matched: Vec::new(),
            }),
            Some(Recheck::WhenTouched) => {
                let matched = touched(it, changed);
                (!matched.is_empty()).then_some(Selected { item: it, matched })
            }
            _ => None,
        })
        .collect()
}

pub fn unselected_when_touched<'a>(
    items: impl IntoIterator<Item = &'a Item>,
    release: &str,
    changed: &[String],
) -> usize {
    regression_candidates(items, release)
        .filter(|it| it.recheck == Some(Recheck::WhenTouched) && touched(it, changed).is_empty())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_file;

    fn items() -> Vec<Item> {
        let text = r#"
area = "x"
title = "X"

[[item]]
id = "X-001"
title = "new manual"
introduced = "v0.4.16"
os = ["windows"]
kind = "manual"
reason = "other"
recheck = "never"
steps = "s"
expect = "e"

[[item]]
id = "X-002"
title = "old always"
introduced = "v0.4.15"
os = ["windows", "macos"]
kind = "manual"
reason = "real-ime"
recheck = "always"
steps = "s"
expect = "e"

[[item]]
id = "X-003"
title = "old touched"
introduced = "v0.4.15"
os = ["macos"]
kind = "measure"
recheck = "when-touched"
paths = ["crates/noriba-gui/src/platform/macos/**"]
steps = "s"
expect = "e"

[[item]]
id = "X-004"
title = "old never"
introduced = "v0.4.14"
os = ["windows"]
kind = "manual"
reason = "other"
recheck = "never"
steps = "s"
expect = "e"

[[item]]
id = "X-005"
title = "retired always"
introduced = "v0.4.14"
os = ["windows"]
kind = "manual"
reason = "other"
recheck = "always"
retired = "v0.4.16"
steps = "s"
expect = "e"

[[item]]
id = "X-006"
title = "old auto"
introduced = "v0.4.14"
os = ["windows"]
kind = "auto"
tests = ["a[lib]::b"]
"#;
        parse_file("x", text).unwrap().items
    }

    fn ids<'a>(v: impl IntoIterator<Item = &'a Item>) -> Vec<&'a str> {
        v.into_iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn new_items_are_the_release_ones_that_are_not_retired() {
        let all = items();
        assert_eq!(ids(new_items(&all, "v0.4.16")), vec!["X-001"]);
    }

    #[test]
    fn regression_takes_always_and_touched_items_only() {
        let all = items();
        let untouched = regression(&all, "v0.4.16", &["README.md".to_string()]);
        assert_eq!(ids(untouched.iter().map(|s| s.item)), vec!["X-002"]);
        let changed = vec!["crates/noriba-gui/src/platform/macos/view.rs".to_string()];
        let touched = regression(&all, "v0.4.16", &changed);
        assert_eq!(ids(touched.iter().map(|s| s.item)), vec!["X-002", "X-003"]);
        assert_eq!(touched[1].matched, changed);
        assert!(touched[0].matched.is_empty());
    }

    #[test]
    fn counts_when_touched_items_left_out() {
        let all = items();
        assert_eq!(unselected_when_touched(&all, "v0.4.16", &[]), 1);
        let changed = vec!["crates/noriba-gui/src/platform/macos/view.rs".to_string()];
        assert_eq!(unselected_when_touched(&all, "v0.4.16", &changed), 0);
    }
}
