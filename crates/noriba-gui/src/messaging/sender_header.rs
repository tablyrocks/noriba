//! The line pasted before a delivered message so the receiving agent knows
//! who is talking and where to answer (v0.5.7).

use noriba_messaging::discovery::txt_value;

/// Start of the header line; an agent can match on it.
pub const SENDER_HEADER_PREFIX: &str = "[noriba msg from ";

/// `[noriba msg from <role>@<host> <id>]`: `role` is the role the sending
/// terminal joined with (`-` when it joined none or runs a pre-v0.5.7
/// noriba), `host` the sender's host name and `id` the sending terminal's
/// full UUID (`-` when the payload names none), so the agent can answer with `noriba-cli msg send <id>`. Every value
/// is the sender's own claim (an authenticated peer could already inject any
/// text), so it is not verified, but it passes the TXT hygiene (`txt_value`:
/// no control / C1 characters, capped) so the line can neither steer the
/// terminal nor hide a second line. The caller appends `\n` and the text.
pub fn format_sender_header(host: &str, term: Option<&str>, role: Option<&str>) -> String {
    format!(
        "{SENDER_HEADER_PREFIX}{}@{} {}]",
        field(role),
        field(Some(host)),
        field(term)
    )
}

/// One header value: cleaned, or `-` when absent or empty after cleaning.
fn field(value: Option<&str>) -> String {
    let clean = value.map(txt_value).unwrap_or_default();
    if clean.is_empty() {
        "-".to_string()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_messaging::discovery::MAX_TXT_VALUE_CHARS;
    use noriba_messaging::header::{SenderHeader, parse_sender_header};

    const ID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

    fn parsed(role: Option<&str>, host: Option<&str>, id: Option<&str>) -> Option<SenderHeader> {
        Some(SenderHeader {
            role: role.map(str::to_string),
            host: host.map(str::to_string),
            id: id.map(str::to_string),
        })
    }

    #[test]
    fn the_header_round_trips_through_the_parser() {
        // Joined sender.
        assert_eq!(
            parse_sender_header(&format_sender_header(
                "penkichi-1054",
                Some(ID),
                Some("mac")
            )),
            parsed(Some("mac"), Some("penkichi-1054"), Some(ID))
        );
        // Missing role, missing id, all empty: `-` comes back as None.
        assert_eq!(
            parse_sender_header(&format_sender_header("DANDY", Some(ID), None)),
            parsed(None, Some("DANDY"), Some(ID))
        );
        assert_eq!(
            parse_sender_header(&format_sender_header("DANDY", None, Some("win"))),
            parsed(Some("win"), Some("DANDY"), None)
        );
        assert_eq!(
            parse_sender_header(&format_sender_header("", Some(""), Some(""))),
            parsed(None, None, None)
        );
        // Control characters are dropped by the formatter. The cleaned id
        // `id]` keeps its inner `]`: only the final `]` ends the header.
        assert_eq!(
            parse_sender_header(&format_sender_header(
                "PE\x1b[31mER\n",
                Some("id\r\n]"),
                Some("ma\x07c\u{9b}")
            )),
            parsed(Some("mac"), Some("PE[31mER"), Some("id]"))
        );
        // Capped values come back capped.
        let long = "x".repeat(MAX_TXT_VALUE_CHARS + 10);
        let capped = "x".repeat(MAX_TXT_VALUE_CHARS);
        assert_eq!(
            parse_sender_header(&format_sender_header(&long, Some(&long), Some(&long))),
            parsed(Some(&capped), Some(&capped), Some(&capped))
        );
    }

    #[test]
    fn the_two_prefix_constants_are_equal() {
        assert_eq!(
            noriba_messaging::header::SENDER_HEADER_PREFIX,
            SENDER_HEADER_PREFIX
        );
    }

    #[test]
    fn a_joined_sender_is_named_role_at_host_and_its_full_id() {
        assert_eq!(
            format_sender_header("penkichi-1054", Some(ID), Some("mac")),
            format!("[noriba msg from mac@penkichi-1054 {ID}]")
        );
        assert!(format_sender_header("h", Some(ID), Some("r")).starts_with(SENDER_HEADER_PREFIX));
    }

    #[test]
    fn a_missing_or_empty_role_or_id_becomes_a_dash() {
        assert_eq!(
            format_sender_header("DANDY", Some(ID), None),
            format!("[noriba msg from -@DANDY {ID}]")
        );
        assert_eq!(
            format_sender_header("DANDY", None, Some("win")),
            "[noriba msg from win@DANDY -]"
        );
        assert_eq!(
            format_sender_header("", Some(""), Some("")),
            "[noriba msg from -@- -]"
        );
    }

    #[test]
    fn header_values_lose_control_characters_and_never_add_a_line() {
        let header = format_sender_header("PE\x1b[31mER\n", Some("id\r\n]"), Some("ma\x07c\u{9b}"));
        assert_eq!(header, "[noriba msg from mac@PE[31mER id]]");
        assert!(!header.contains('\n') && !header.contains('\r'));
        let only_controls = format_sender_header("\x1b\x07", Some("\n"), Some("\u{85}"));
        assert_eq!(only_controls, "[noriba msg from -@- -]");
    }

    #[test]
    fn header_values_are_capped_like_txt_values() {
        let long = "x".repeat(MAX_TXT_VALUE_CHARS + 10);
        let header = format_sender_header(&long, Some(&long), Some(&long));
        let capped = "x".repeat(MAX_TXT_VALUE_CHARS);
        assert_eq!(
            header,
            format!("[noriba msg from {capped}@{capped} {capped}]")
        );
    }
}
