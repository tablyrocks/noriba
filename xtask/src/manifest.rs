//! QA manifest schema (`docs/qa/<area>.toml`) and its static validation.

use crate::testref::{self, TestRef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

pub const ALWAYS_LIMIT: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Macos,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else {
            Os::Macos
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::Macos => "macos",
        }
    }
}

impl fmt::Display for Os {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Auto,
    Manual,
    Measure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Debug,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    ExternalApp,
    RealIme,
    VisualJudgement,
    OsEvent,
    Power,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Recheck {
    Always,
    WhenTouched,
    Never,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub introduced: String,
    pub os: Vec<Os>,
    pub kind: Kind,
    #[serde(default)]
    pub tests: Vec<String>,
    pub tests_windows: Option<Vec<String>>,
    pub tests_macos: Option<Vec<String>>,
    #[serde(default)]
    pub ignored: bool,
    pub profile: Option<Profile>,
    pub reason: Option<Reason>,
    pub automate_in: Option<String>,
    pub recheck: Option<Recheck>,
    #[serde(default)]
    pub paths: Vec<String>,
    pub steps: Option<String>,
    pub expect: Option<String>,
    pub retired: Option<String>,
}

impl Item {
    pub fn applies_to(&self, os: Os) -> bool {
        self.os.contains(&os)
    }

    pub fn is_retired(&self) -> bool {
        self.retired.is_some()
    }

    /// The references that apply on `os`: `tests_<os>` when present, else `tests`.
    pub fn test_refs(&self, os: Os) -> Vec<&str> {
        let list = match os {
            Os::Windows => self.tests_windows.as_ref(),
            Os::Macos => self.tests_macos.as_ref(),
        }
        .unwrap_or(&self.tests);
        list.iter().map(String::as_str).collect()
    }

    pub fn all_refs(&self) -> impl Iterator<Item = &str> {
        self.tests
            .iter()
            .chain(self.tests_windows.iter().flatten())
            .chain(self.tests_macos.iter().flatten())
            .map(String::as_str)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaFile {
    pub area: String,
    pub title: String,
    #[serde(default, rename = "item")]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone)]
pub struct Manifest {
    /// `(file stem, contents)`, sorted by file name.
    pub files: Vec<(String, AreaFile)>,
}

impl Manifest {
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.files.iter().flat_map(|(_, f)| f.items.iter())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintError {
    pub file: String,
    pub id: Option<String>,
    pub message: String,
}

impl fmt::Display for LintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.id {
            Some(id) => write!(f, "{}: {id}: {}", self.file, self.message),
            None => write!(f, "{}: {}", self.file, self.message),
        }
    }
}

pub fn parse_file(stem: &str, text: &str) -> Result<AreaFile, LintError> {
    toml::from_str(text).map_err(|e| LintError {
        file: format!("{stem}.toml"),
        id: None,
        message: e.to_string(),
    })
}

pub fn load_dir(dir: &Path) -> Result<Manifest, Vec<LintError>> {
    let dir_error = |message: String| {
        vec![LintError {
            file: dir.display().to_string(),
            id: None,
            message,
        }]
    };
    let entries = std::fs::read_dir(dir)
        .map_err(|e| dir_error(format!("cannot read manifest directory: {e}")))?;
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(dir_error("no *.toml manifests found".into()));
    }
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match std::fs::read_to_string(&path) {
            Ok(text) => match parse_file(&stem, &text) {
                Ok(f) => files.push((stem, f)),
                Err(e) => errors.push(e),
            },
            Err(e) => errors.push(LintError {
                file: format!("{stem}.toml"),
                id: None,
                message: e.to_string(),
            }),
        }
    }
    if errors.is_empty() {
        Ok(Manifest { files })
    } else {
        Err(errors)
    }
}

pub fn is_version(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('v') else {
        return false;
    };
    let (core, suffix) = match rest.split_once('-') {
        Some((c, sfx)) => (c, Some(sfx)),
        None => (rest, None),
    };
    let nums: Vec<&str> = core.split('.').collect();
    if nums.len() != 3
        || !nums
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    match suffix {
        None => true,
        Some(sfx) => {
            let Some(m) = sfx.strip_prefix("mac.") else {
                return false;
            };
            let digits = m.bytes().take_while(u8::is_ascii_digit).count();
            let (d, tail) = m.split_at(digits);
            !d.is_empty()
                && (tail.is_empty()
                    || (tail.len() == 1 && tail.bytes().all(|b| b.is_ascii_lowercase())))
        }
    }
}

fn is_id(s: &str) -> bool {
    match s.split_once('-') {
        Some((area, num)) => {
            !area.is_empty()
                && area.bytes().all(|b| b.is_ascii_uppercase())
                && num.len() == 3
                && num.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    }
}

fn blank(v: &Option<String>) -> bool {
    v.as_deref().is_none_or(|s| s.trim().is_empty())
}

fn lint_item(file: &str, it: &Item, errors: &mut Vec<LintError>) {
    let mut e = |message: String| {
        errors.push(LintError {
            file: file.to_string(),
            id: Some(it.id.clone()),
            message,
        })
    };
    if !is_id(&it.id) {
        e(format!(
            "invalid id `{}` (expected <AREA>-<3 digits>)",
            it.id
        ));
    }
    if it.title.trim().is_empty() {
        e("title is empty".into());
    }
    if !is_version(&it.introduced) {
        e(format!("invalid introduced `{}`", it.introduced));
    }
    for (name, value) in [("retired", &it.retired), ("automate_in", &it.automate_in)] {
        if let Some(v) = value
            && !is_version(v)
        {
            e(format!("invalid {name} `{v}`"));
        }
    }
    if it.os.is_empty() {
        e("os must list at least one of windows / macos".into());
    }
    match it.kind {
        Kind::Auto => {
            for os in &it.os {
                if it.test_refs(*os).is_empty() {
                    e(format!("auto item has no tests for {os}"));
                }
            }
            for r in it.all_refs() {
                match testref::parse(r) {
                    Err(m) => e(m),
                    Ok(TestRef::Gate(_)) if it.ignored => {
                        e("gate references cannot be combined with ignored = true".into())
                    }
                    Ok(_) => {}
                }
            }
            if it.reason.is_some()
                || it.steps.is_some()
                || it.expect.is_some()
                || it.recheck.is_some()
                || !it.paths.is_empty()
            {
                e("auto items must not set reason / steps / expect / recheck / paths".into());
            }
            if it.profile.is_some() && !it.ignored {
                e("profile requires ignored = true".into());
            }
        }
        Kind::Manual | Kind::Measure => {
            if !it.tests.is_empty()
                || it.tests_windows.is_some()
                || it.tests_macos.is_some()
                || it.ignored
                || it.profile.is_some()
            {
                e("only auto items may set tests / tests_<os> / ignored / profile".into());
            }
            if it.kind == Kind::Manual && it.reason.is_none() {
                e("manual items require reason".into());
            }
            if it.kind == Kind::Measure && it.reason.is_some() {
                e("measure items must not set reason".into());
            }
            if blank(&it.steps) {
                e("steps is required".into());
            }
            if blank(&it.expect) {
                e("expect is required".into());
            }
            match it.recheck {
                None => e("recheck is required".into()),
                Some(Recheck::WhenTouched) if it.paths.is_empty() => {
                    e("recheck = \"when-touched\" requires paths".into())
                }
                Some(_) => {}
            }
        }
    }
}

pub fn lint(m: &Manifest) -> Vec<LintError> {
    let mut errors = Vec::new();
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    let mut always: BTreeMap<Os, Vec<&str>> = BTreeMap::new();
    for (stem, file) in &m.files {
        let file_name = format!("{stem}.toml");
        if file.area != *stem {
            errors.push(LintError {
                file: file_name.clone(),
                id: None,
                message: format!("area `{}` does not match the file name", file.area),
            });
        }
        for it in &file.items {
            lint_item(&file_name, it, &mut errors);
            if let Some(prev) = seen.insert(&it.id, stem) {
                errors.push(LintError {
                    file: file_name.clone(),
                    id: Some(it.id.clone()),
                    message: format!("duplicate id (also in {prev}.toml)"),
                });
            }
            if !it.is_retired() && it.recheck == Some(Recheck::Always) {
                for os in &it.os {
                    always.entry(*os).or_default().push(&it.id);
                }
            }
        }
    }
    for (os, ids) in always {
        if ids.len() > ALWAYS_LIMIT {
            errors.push(LintError {
                file: "<all manifests>".into(),
                id: None,
                message: format!(
                    "{} always items for {os} (limit {ALWAYS_LIMIT}): {}",
                    ids.len(),
                    ids.join(", ")
                ),
            });
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTO: &str = r#"
area = "clip"
title = "Clip"

[[item]]
id = "CLIP-001"
title = "Right-click pastes"
introduced = "v0.4.15"
os = ["windows", "macos"]
kind = "auto"
tests = ["noriba-gui[test:input_router]::right_press"]
"#;

    const MANUAL: &str = r#"
area = "clip"
title = "Clip"

[[item]]
id = "CLIP-002"
title = "Paste into Notepad"
introduced = "v0.4.15"
os = ["windows"]
kind = "manual"
reason = "external-app"
recheck = "when-touched"
paths = ["crates/noriba-gui/src/app/input/**"]
steps = "1. Select\n2. Paste"
expect = "Same text"
"#;

    fn one(text: &str) -> Manifest {
        Manifest {
            files: vec![("clip".into(), parse_file("clip", text).expect("parses"))],
        }
    }

    fn messages(m: &Manifest) -> Vec<String> {
        lint(m).into_iter().map(|e| e.message).collect()
    }

    #[test]
    fn valid_items_have_no_errors() {
        assert!(lint(&one(AUTO)).is_empty());
        assert!(lint(&one(MANUAL)).is_empty());
    }

    #[test]
    fn unknown_field_is_a_parse_error() {
        assert!(parse_file("clip", &format!("{AUTO}typo = 1\n")).is_err());
    }

    #[test]
    fn area_must_match_file_name() {
        let m = Manifest {
            files: vec![("other".into(), parse_file("other", AUTO).unwrap())],
        };
        assert!(
            messages(&m)
                .iter()
                .any(|e| e.contains("does not match the file name"))
        );
    }

    #[test]
    fn manual_item_rules() {
        let no_reason = MANUAL.replace("reason = \"external-app\"\n", "");
        assert!(
            messages(&one(&no_reason))
                .iter()
                .any(|e| e.contains("require reason"))
        );
        let no_paths = MANUAL.replace("paths = [\"crates/noriba-gui/src/app/input/**\"]\n", "");
        assert!(
            messages(&one(&no_paths))
                .iter()
                .any(|e| e.contains("requires paths"))
        );
        let with_tests = MANUAL.replace(
            "kind = \"manual\"",
            "kind = \"manual\"\ntests = [\"a[lib]::b\"]",
        );
        assert!(
            messages(&one(&with_tests))
                .iter()
                .any(|e| e.contains("only auto items"))
        );
    }

    #[test]
    fn auto_item_rules() {
        let with_steps = AUTO.replace("kind = \"auto\"", "kind = \"auto\"\nsteps = \"x\"");
        assert!(
            messages(&one(&with_steps))
                .iter()
                .any(|e| e.contains("must not set"))
        );
        let gate_ignored = AUTO.replace(
            "tests = [\"noriba-gui[test:input_router]::right_press\"]",
            "tests = [\"gate:pixel-gui\"]\nignored = true",
        );
        assert!(
            messages(&one(&gate_ignored))
                .iter()
                .any(|e| e.contains("gate references"))
        );
        let profile_only =
            AUTO.replace("kind = \"auto\"", "kind = \"auto\"\nprofile = \"release\"");
        assert!(
            messages(&one(&profile_only))
                .iter()
                .any(|e| e.contains("profile requires"))
        );
        let win_only = AUTO.replace("tests = [", "tests_windows = [");
        assert!(
            messages(&one(&win_only))
                .iter()
                .any(|e| e.contains("no tests for macos"))
        );
        let bad_ref = AUTO.replace("[test:input_router]", "/input_router");
        assert!(!messages(&one(&bad_ref)).is_empty());
    }

    #[test]
    fn versions_and_ids_are_checked() {
        assert!(is_version("v0.4.16"));
        assert!(is_version("v0.5.0-mac.5b"));
        assert!(is_version("v0.5.0-mac.10"));
        for bad in [
            "0.4.16",
            "v0.4",
            "v0.4.16-rc1",
            "v0.5.0-mac.",
            "v0.5.0-mac.5bb",
            "v0.5.0-mac.5B",
        ] {
            assert!(!is_version(bad), "{bad}");
        }
        let bad_id = AUTO.replace("CLIP-001", "clip-1");
        assert!(
            messages(&one(&bad_id))
                .iter()
                .any(|e| e.contains("invalid id"))
        );
    }

    #[test]
    fn duplicate_ids_across_files_are_rejected() {
        let other = AUTO.replace("area = \"clip\"", "area = \"keys\"");
        let m = Manifest {
            files: vec![
                ("clip".into(), parse_file("clip", AUTO).unwrap()),
                ("keys".into(), parse_file("keys", &other).unwrap()),
            ],
        };
        assert!(messages(&m).iter().any(|e| e.contains("duplicate id")));
    }

    #[test]
    fn always_items_are_limited_per_os() {
        let mut text = String::from("area = \"clip\"\ntitle = \"Clip\"\n");
        for n in 1..=6 {
            text.push_str(&format!(
                "[[item]]\nid = \"CLIP-{n:03}\"\ntitle = \"t\"\nintroduced = \"v0.4.15\"\nos = [\"windows\"]\nkind = \"manual\"\nreason = \"other\"\nrecheck = \"always\"\nsteps = \"s\"\nexpect = \"e\"\n"
            ));
        }
        let errors = messages(&one(&text));
        assert!(
            errors
                .iter()
                .any(|e| e.contains("6 always items for windows"))
        );
        let retired = text.replacen(
            "recheck = \"always\"",
            "recheck = \"always\"\nretired = \"v0.4.16\"",
            1,
        );
        assert!(lint(&one(&retired)).is_empty());
    }

    #[test]
    fn missing_or_empty_dir_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_dir(&dir.path().join("nope")).is_err());
        assert!(load_dir(dir.path()).is_err());
        std::fs::write(dir.path().join("clip.toml"), AUTO).unwrap();
        let m = load_dir(dir.path()).unwrap();
        assert_eq!(m.items().count(), 1);
    }

    #[test]
    fn test_refs_prefers_the_os_override() {
        let m = one(&AUTO.replace(
            "tests = [\"noriba-gui[test:input_router]::right_press\"]",
            "tests = [\"a[lib]::shared\"]\ntests_macos = [\"a[lib]::mac\"]",
        ));
        let item = m.items().next().unwrap();
        assert_eq!(item.test_refs(Os::Windows), vec!["a[lib]::shared"]);
        assert_eq!(item.test_refs(Os::Macos), vec!["a[lib]::mac"]);
    }
}
