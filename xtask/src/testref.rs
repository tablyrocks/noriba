//! Test references used in QA manifests:
//! `<package>[<target>]::<test path>` or `gate:<name>`.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TargetKind {
    Lib,
    Bin(String),
    Test(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TargetId {
    pub package: String,
    pub kind: TargetKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TestRef {
    Test { target: TargetId, path: String },
    Gate(String),
}

impl fmt::Display for TargetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            TargetKind::Lib => write!(f, "{}[lib]", self.package),
            TargetKind::Bin(n) => write!(f, "{}[bin:{n}]", self.package),
            TargetKind::Test(n) => write!(f, "{}[test:{n}]", self.package),
        }
    }
}

impl fmt::Display for TestRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TestRef::Test { target, path } => write!(f, "{target}::{path}"),
            TestRef::Gate(g) => write!(f, "gate:{g}"),
        }
    }
}

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn parse(s: &str) -> Result<TestRef, String> {
    if let Some(name) = s.strip_prefix("gate:") {
        return if is_ident(name) {
            Ok(TestRef::Gate(name.to_string()))
        } else {
            Err(format!("`{s}`: invalid gate name"))
        };
    }
    let open = s
        .find('[')
        .ok_or_else(|| format!("`{s}`: expected `<package>[<target>]::<test path>`"))?;
    let close = s[open..]
        .find("]::")
        .map(|i| open + i)
        .ok_or_else(|| format!("`{s}`: missing `]::`"))?;
    let package = &s[..open];
    let inner = &s[open + 1..close];
    let path = &s[close + 3..];
    if !is_ident(package) {
        return Err(format!("`{s}`: invalid package name"));
    }
    if path.is_empty() {
        return Err(format!("`{s}`: empty test path"));
    }
    let named = |n: &str| {
        if is_ident(n) {
            Ok(n.to_string())
        } else {
            Err(format!("`{s}`: invalid target name"))
        }
    };
    let kind = if inner == "lib" {
        TargetKind::Lib
    } else if let Some(n) = inner.strip_prefix("bin:") {
        TargetKind::Bin(named(n)?)
    } else if let Some(n) = inner.strip_prefix("test:") {
        TargetKind::Test(named(n)?)
    } else {
        return Err(format!(
            "`{s}`: target must be `lib`, `bin:<name>` or `test:<name>` (doctests cannot be referenced)"
        ));
    };
    Ok(TestRef::Test {
        target: TargetId {
            package: package.to_string(),
            kind,
        },
        path: path.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test(package: &str, kind: TargetKind, path: &str) -> TestRef {
        TestRef::Test {
            target: TargetId {
                package: package.into(),
                kind,
            },
            path: path.into(),
        }
    }

    #[test]
    fn parses_each_target_kind() {
        assert_eq!(
            parse("noriba-gui[test:input_router]::right_press").unwrap(),
            test(
                "noriba-gui",
                TargetKind::Test("input_router".into()),
                "right_press"
            )
        );
        assert_eq!(
            parse("noriba-config[lib]::cli::tests::x").unwrap(),
            test("noriba-config", TargetKind::Lib, "cli::tests::x")
        );
        assert_eq!(
            parse("noriba-gui[bin:noriba]::a").unwrap(),
            test("noriba-gui", TargetKind::Bin("noriba".into()), "a")
        );
        assert_eq!(
            parse("gate:pixel-gui").unwrap(),
            TestRef::Gate("pixel-gui".into())
        );
    }

    #[test]
    fn test_path_may_contain_colons_and_brackets() {
        assert_eq!(
            parse("p[lib]::a::b[1]::c").unwrap(),
            test("p", TargetKind::Lib, "a::b[1]::c")
        );
    }

    #[test]
    fn display_round_trips() {
        for s in [
            "noriba-gui[test:input_router]::a::b",
            "noriba-config[lib]::x",
            "noriba-gui[bin:noriba]::y",
            "gate:pixel-gallery",
        ] {
            assert_eq!(parse(s).unwrap().to_string(), s);
        }
    }

    #[test]
    fn rejects_malformed_references() {
        for s in [
            "noriba-gui/input_router::a",
            "noriba-gui[test:input_router]a",
            "noriba-gui[doc]::a",
            "noriba-gui[test:]::a",
            "[lib]::a",
            "noriba-gui[lib]::",
            "gate:",
            "gate:pixel gui",
        ] {
            assert!(parse(s).is_err(), "{s} should be rejected");
        }
    }
}
