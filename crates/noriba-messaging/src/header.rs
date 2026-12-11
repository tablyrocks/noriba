//! Parser for the header line noriba pastes before a delivered message.

/// Start of the header line that noriba pastes before a delivered message.
pub const SENDER_HEADER_PREFIX: &str = "[noriba msg from ";

/// The values a sender header names; `None` where the header wrote `-`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenderHeader {
    pub role: Option<String>,
    pub host: Option<String>,
    pub id: Option<String>,
}

/// Parses `[noriba msg from <role>@<host> <id>]`; a `-` value becomes None.
/// None when the line is not a header.
///
/// The input is one line: a `\n` or `\r` anywhere makes it None. The id is
/// everything after the LAST space, because it is a UUID and never holds a
/// space, so a space in the host stays in the host. `role@host` is split at
/// the FIRST `@`, because [`crate::discovery::validate_role`] forbids `@` in
/// a role, so any further `@` belongs to the host. Only the final `]` ends
/// the header, so a value may hold an inner `]` (`id]` parses as the id
/// `id]`). An empty field is None, because the formatter writes `-` for an
/// empty value.
///
/// The values are the sender's unverified claim and are returned as written:
/// a caller compares the id before answering and cleans the values before
/// showing them.
pub fn parse_sender_header(line: &str) -> Option<SenderHeader> {
    if line.contains(['\n', '\r']) {
        return None;
    }
    let inner = line.strip_prefix(SENDER_HEADER_PREFIX)?.strip_suffix(']')?;
    let (sender, id) = inner.rsplit_once(' ')?;
    let (role, host) = sender.split_once('@')?;
    if role.is_empty() || host.is_empty() || id.is_empty() {
        return None;
    }
    Some(SenderHeader {
        role: dash_is_none(role),
        host: dash_is_none(host),
        id: dash_is_none(id),
    })
}

/// One header value: None for the `-` placeholder.
fn dash_is_none(value: &str) -> Option<String> {
    (value != "-").then(|| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

    #[test]
    fn a_joined_sender_parses_into_role_host_and_id() {
        let line = format!("[noriba msg from mac@penkichi-1054 {ID}]");
        assert_eq!(
            parse_sender_header(&line),
            Some(SenderHeader {
                role: Some("mac".to_string()),
                host: Some("penkichi-1054".to_string()),
                id: Some(ID.to_string()),
            })
        );
    }

    #[test]
    fn the_id_is_after_the_last_space_and_the_role_ends_at_the_first_at() {
        let host_with_space = format!("[noriba msg from mac@my host {ID}]");
        assert_eq!(
            parse_sender_header(&host_with_space),
            Some(SenderHeader {
                role: Some("mac".to_string()),
                host: Some("my host".to_string()),
                id: Some(ID.to_string()),
            })
        );
        let second_at = format!("[noriba msg from mac@b@c {ID}]");
        assert_eq!(
            parse_sender_header(&second_at),
            Some(SenderHeader {
                role: Some("mac".to_string()),
                host: Some("b@c".to_string()),
                id: Some(ID.to_string()),
            })
        );
        // Only the final `]` ends the header.
        assert_eq!(
            parse_sender_header("[noriba msg from a@b x]y]"),
            Some(SenderHeader {
                role: Some("a".to_string()),
                host: Some("b".to_string()),
                id: Some("x]y".to_string()),
            })
        );
    }

    #[test]
    fn dashes_become_none() {
        let line = format!("[noriba msg from -@DANDY {ID}]");
        assert_eq!(
            parse_sender_header(&line),
            Some(SenderHeader {
                role: None,
                host: Some("DANDY".to_string()),
                id: Some(ID.to_string()),
            })
        );
        assert_eq!(
            parse_sender_header("[noriba msg from win@DANDY -]"),
            Some(SenderHeader {
                role: Some("win".to_string()),
                host: Some("DANDY".to_string()),
                id: None,
            })
        );
        assert_eq!(
            parse_sender_header("[noriba msg from -@- -]"),
            Some(SenderHeader {
                role: None,
                host: None,
                id: None,
            })
        );
    }

    #[test]
    fn a_line_without_the_prefix_or_the_closing_bracket_is_none() {
        assert_eq!(
            parse_sender_header(&format!("noriba msg from a@b {ID}]")),
            None
        );
        assert_eq!(
            parse_sender_header(&format!("[noriba msg to a@b {ID}]")),
            None
        );
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from a@b {ID}")),
            None
        );
        assert_eq!(
            parse_sender_header(&format!(" [noriba msg from a@b {ID}]")),
            None
        );
        assert_eq!(parse_sender_header(""), None);
        assert_eq!(parse_sender_header(SENDER_HEADER_PREFIX), None);
    }

    #[test]
    fn a_line_with_a_newline_is_none() {
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from a@b {ID}]\n")),
            None
        );
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from a@b {ID}]\r")),
            None
        );
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from a@b\n {ID}]")),
            None
        );
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from a@b\r {ID}]")),
            None
        );
    }

    #[test]
    fn a_missing_at_or_space_is_none() {
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from ab {ID}]")),
            None
        );
        assert_eq!(parse_sender_header("[noriba msg from a@b]"), None);
        assert_eq!(parse_sender_header("[noriba msg from ]"), None);
        // Empty fields are never written by the formatter (it writes `-`).
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from @b {ID}]")),
            None
        );
        assert_eq!(
            parse_sender_header(&format!("[noriba msg from a@ {ID}]")),
            None
        );
        assert_eq!(parse_sender_header("[noriba msg from a@b ]"), None);
    }
}
