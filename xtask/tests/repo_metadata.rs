//! The workspace root Cargo.toml must point `repository` at the canonical
//! GitHub home of noriba (tablyrocks/noriba), not the old personal fork.
//!
//! The URL rules live in `xtask::repo_meta::validate_repository_url`; these
//! tests pin its accept/reject behavior, and the integration test at the end
//! checks that the real workspace manifest satisfies it.

use std::path::PathBuf;

use xtask::repo_meta::{CANONICAL_REPOSITORY, RepoMetaError, validate_repository_url};

fn workspace_root_manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives inside the workspace root")
        .join("Cargo.toml")
}

#[test]
fn accepts_canonical_repository_url() {
    assert!(
        validate_repository_url(CANONICAL_REPOSITORY).is_ok(),
        "canonical URL {CANONICAL_REPOSITORY:?} must be accepted"
    );
}

#[test]
fn rejects_legacy_personal_fork_url() {
    let url = "https://github.com/yoichiro/noriba";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::WrongPath {
            found: "yoichiro/noriba".to_string(),
        }),
        "legacy fork URL {url:?} must be rejected as WrongPath"
    );
}

#[test]
fn rejects_non_https_scheme() {
    let url = "http://github.com/tablyrocks/noriba";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::NotHttps),
        "non-https URL {url:?} must be rejected as NotHttps"
    );
}

#[test]
fn rejects_trailing_slash() {
    let url = "https://github.com/tablyrocks/noriba/";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::WrongPath {
            found: "tablyrocks/noriba/".to_string(),
        }),
        "URL with trailing slash {url:?} must be rejected as WrongPath"
    );
}

#[test]
fn rejects_git_suffix() {
    let url = "https://github.com/tablyrocks/noriba.git";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::WrongPath {
            found: "tablyrocks/noriba.git".to_string(),
        }),
        "URL with .git suffix {url:?} must be rejected as WrongPath"
    );
}

#[test]
fn rejects_wrong_host() {
    let url = "https://gitlab.com/tablyrocks/noriba";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::WrongHost {
            found: "gitlab.com".to_string(),
        }),
        "wrong-host URL {url:?} must be rejected as WrongHost"
    );
}

#[test]
fn rejects_wrong_repository_name() {
    let url = "https://github.com/tablyrocks/other";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::WrongPath {
            found: "tablyrocks/other".to_string(),
        }),
        "wrong-repo URL {url:?} must be rejected as WrongPath"
    );
}

#[test]
fn rejects_surrounding_whitespace() {
    let url = " https://github.com/tablyrocks/noriba ";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::SurroundingWhitespace),
        "URL with surrounding whitespace {url:?} must be rejected as SurroundingWhitespace"
    );
}

#[test]
fn rejects_query_string() {
    let url = "https://github.com/tablyrocks/noriba?x=1";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::QueryOrFragment),
        "URL with query string {url:?} must be rejected as QueryOrFragment"
    );
}

#[test]
fn rejects_fragment() {
    let url = "https://github.com/tablyrocks/noriba#readme";
    assert_eq!(
        validate_repository_url(url),
        Err(RepoMetaError::QueryOrFragment),
        "URL with fragment {url:?} must be rejected as QueryOrFragment"
    );
}

#[test]
fn workspace_repository_passes_validation() {
    let path = workspace_root_manifest();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let manifest: toml::Table =
        toml::from_str(&text).unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()));

    let repository = manifest
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("repository"))
        .and_then(|r| r.as_str())
        .unwrap_or_else(|| {
            panic!(
                "[workspace.package].repository is missing in {}",
                path.display()
            )
        });

    assert!(
        validate_repository_url(repository).is_ok(),
        "workspace repository {repository:?} in {} failed validate_repository_url",
        path.display()
    );
}
