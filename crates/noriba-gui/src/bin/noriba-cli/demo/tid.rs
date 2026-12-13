//! The one terminal ID rule of the rehearsal (#370): every ID that reaches a
//! command line or a comparison goes through `normalise_tid`.

/// `s` as the hyphenated lowercase UUID noriba prints, when it is a UUID in
/// any accepted spelling (simple, braced, uppercase); `None` for anything else
/// (an option such as `--all`, an empty string). Each caller words its own error.
pub(crate) fn normalise_tid(s: &str) -> Option<String> {
    uuid::Uuid::parse_str(s)
        .ok()
        .map(|id| id.hyphenated().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

    #[test]
    fn a_uuid_in_any_accepted_spelling_becomes_hyphenated_lowercase() {
        for s in [
            ID.to_string(),
            ID.to_uppercase(),
            ID.replace('-', ""),
            format!("{{{ID}}}"),
        ] {
            assert_eq!(normalise_tid(&s).as_deref(), Some(ID), "{s}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for s in ["", "--all", "not-a-uuid", "x; rm -rf /", "35b404f4", " "] {
            assert_eq!(normalise_tid(s), None, "{s:?}");
        }
    }
}
