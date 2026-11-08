//! Validation rules for the workspace `repository` URL.
//!
//! The canonical home of noriba is `https://github.com/tablyrocks/noriba`.
//! The check is intentionally strict (exact scheme, host, and path, no
//! query or fragment, no surrounding whitespace) so that a stray fork or
//! decorated URL cannot slip back into `[workspace.package].repository`.

use std::fmt;

/// The only repository URL accepted for the workspace.
pub const CANONICAL_REPOSITORY: &str = "https://github.com/tablyrocks/noriba";

const SCHEME_PREFIX: &str = "https://";
const REQUIRED_HOST: &str = "github.com";
const REQUIRED_PATH: &str = "tablyrocks/noriba";

/// Reasons a repository URL is rejected by [`validate_repository_url`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoMetaError {
    /// The URL has leading or trailing whitespace.
    SurroundingWhitespace,
    /// The URL does not start with `https://`.
    NotHttps,
    /// The host is not `github.com`.
    WrongHost { found: String },
    /// The path is not exactly `tablyrocks/noriba`.
    WrongPath { found: String },
    /// The URL carries a query string or a fragment.
    QueryOrFragment,
}

impl fmt::Display for RepoMetaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SurroundingWhitespace => {
                write!(f, "repository URL must not have surrounding whitespace")
            }
            Self::NotHttps => write!(f, "repository URL must use the https:// scheme"),
            Self::WrongHost { found } => write!(
                f,
                "repository URL host must be {REQUIRED_HOST:?}, found {found:?}"
            ),
            Self::WrongPath { found } => write!(
                f,
                "repository URL path must be exactly {REQUIRED_PATH:?}, found {found:?}"
            ),
            Self::QueryOrFragment => {
                write!(f, "repository URL must not contain a query or fragment")
            }
        }
    }
}

impl std::error::Error for RepoMetaError {}

/// Checks that `url` is exactly the canonical noriba repository URL form:
/// `https://github.com/tablyrocks/noriba`.
pub fn validate_repository_url(url: &str) -> Result<(), RepoMetaError> {
    if url.trim() != url {
        return Err(RepoMetaError::SurroundingWhitespace);
    }

    let rest = url
        .strip_prefix(SCHEME_PREFIX)
        .ok_or(RepoMetaError::NotHttps)?;

    if rest.contains(['?', '#']) {
        return Err(RepoMetaError::QueryOrFragment);
    }

    let (host, path) = match rest.split_once('/') {
        Some((host, path)) => (host, path),
        None => (rest, ""),
    };

    if host != REQUIRED_HOST {
        return Err(RepoMetaError::WrongHost {
            found: host.to_string(),
        });
    }

    if path != REQUIRED_PATH {
        return Err(RepoMetaError::WrongPath {
            found: path.to_string(),
        });
    }

    Ok(())
}

/// Reads the workspace root `Cargo.toml` and checks that
/// `[workspace.package].repository` satisfies [`validate_repository_url`].
///
/// Returns a human-readable message naming the manifest path on failure.
pub fn check_workspace_manifest(root: &std::path::Path) -> Result<(), String> {
    let path = root.join("Cargo.toml");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
    let repo = table
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("repository"))
        .and_then(|r| r.as_str())
        .ok_or_else(|| {
            format!(
                "[workspace.package].repository is missing in {}",
                path.display()
            )
        })?;
    validate_repository_url(repo)
        .map_err(|e| format!("{}: [workspace.package].repository: {e}", path.display()))?;
    Ok(())
}
