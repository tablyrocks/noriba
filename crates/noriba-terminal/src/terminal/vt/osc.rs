use super::super::Terminal;

impl Terminal {
    /// Handle an OSC (Operating System Command). v0.1.0 recognises the
    /// title-setting family (`0`, `2`) and stores the new title on the
    /// terminal; OSC 7 sets the current working directory; other OSC kinds
    /// are ignored.
    pub(in crate::terminal) fn handle_osc(&mut self, params: &[Vec<u8>]) {
        let Some(kind) = params.first() else {
            return;
        };
        let Some(value) = params.get(1) else {
            return;
        };
        if (kind == b"0" || kind == b"2")
            && let Ok(s) = std::str::from_utf8(value)
        {
            self.title = Some(s.to_string());
            self.title_updated = true;
        } else if kind == b"7"
            && let Some(cwd) = parse_osc7_payload(value)
        {
            self.cwd = Some(cwd);
        }
    }
}

/// Extract the path from an OSC 7 payload. Returns `None` when the payload
/// is malformed. Format: `file://<host><path>` where <host> is an optional
/// ASCII label ([A-Za-z0-9._-]+) followed by either a `/` (Unix path) or
/// a drive letter + `:` (Windows path).
fn parse_osc7_payload(bytes: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(bytes).ok()?;
    let rest = s.strip_prefix("file://")?;
    // Find the earliest path separator: either `/` (Unix) or `:` (Windows drive letter).
    // For Windows paths like "DANDYC:\path", path starts at the drive letter ('C'),
    // which is the character before the ':'.
    let slash_pos = rest.find('/');
    let colon_pos = rest.find(':');
    let path_start = match (slash_pos, colon_pos) {
        (Some(s), Some(c)) => {
            if s < c {
                s // Unix path: `/` comes first
            } else {
                // Windows path: `:` comes first. Path includes the drive letter.
                let before_colon = &rest[..c];
                let last_char = before_colon.chars().last()?;
                c - last_char.len_utf8()
            }
        }
        (Some(s), None) => s,
        (None, Some(c)) => {
            // Windows path only. Path includes the drive letter.
            let before_colon = &rest[..c];
            let last_char = before_colon.chars().last()?;
            c - last_char.len_utf8()
        }
        (None, None) => return None,
    };
    let raw = &rest[path_start..];
    if raw.is_empty() {
        return None;
    }
    Some(percent_decode(raw))
}

/// Decode `%HH` sequences. Any invalid `%HH` is left as-is so a shell
/// that emits raw bytes still round-trips. Accumulates decoded bytes into
/// a buffer and converts to UTF-8 at the end to handle multibyte sequences.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut buf: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                buf.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        buf.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&buf).into_owned()
}
