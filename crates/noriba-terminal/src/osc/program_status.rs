//! OSC 7501 (Program Status Protocol) payload parser and event delivery.
//!
//! Format: `ESC ] 7501 ; key=value [: key=value]... BEL` (or ST)
//! Parameters:
//! - `state`: `idle` | `working` | `blocked` | `done` | `error` | `clear`
//! - `kind`: `permission` | `question` | `auth`
//! - `title` / `msg`: standard Base64 decoded, max 2048 bytes, C0/C1 control characters replaced with space
//! - `progress`: `0..=100` integer
//! - `id`: subagent id string

/// Program execution states reported by OSC 7501.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramState {
    Idle,
    Working,
    Blocked,
    Done,
    Error,
    Clear,
}

/// Blocked reason categories reported by OSC 7501 (`kind=...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramBlockedKind {
    Permission,
    Question,
    Auth,
}

/// Parsed program status event from an OSC 7501 sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramStatusEvent {
    pub state: ProgramState,
    pub kind: Option<ProgramBlockedKind>,
    pub title: Option<String>,
    pub message: Option<String>,
    pub progress: Option<u8>,
    pub id: Option<String>,
}

/// Maximum decoded byte length for title and msg payloads.
pub const MAX_PAYLOAD_BYTES: usize = 2048;

fn b64_char_value(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// Decode standard (and URL-safe) Base64 bytes.
/// Returns None on corrupted characters, invalid length, or invalid padding.
pub fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let input = input.trim_ascii();
    if input.is_empty() {
        return Some(Vec::new());
    }

    let mut clean = Vec::with_capacity(input.len());
    for &b in input {
        if b.is_ascii_whitespace() {
            continue;
        }
        clean.push(b);
    }

    if clean.is_empty() {
        return Some(Vec::new());
    }

    let mut pad_count = 0;
    while clean.last() == Some(&b'=') {
        clean.pop();
        pad_count += 1;
    }

    if pad_count > 2 {
        return None;
    }

    let total_len = clean.len() + pad_count;
    if pad_count > 0 && total_len % 4 != 0 {
        return None;
    }
    if pad_count == 0 && clean.len() % 4 == 1 {
        return None;
    }

    let mut out = Vec::with_capacity((clean.len() * 3) / 4);
    let (chunks, rem) = clean.as_chunks::<4>();
    for chunk in chunks {
        let b0 = b64_char_value(chunk[0])?;
        let b1 = b64_char_value(chunk[1])?;
        let b2 = b64_char_value(chunk[2])?;
        let b3 = b64_char_value(chunk[3])?;

        out.push((b0 << 2) | (b1 >> 4));
        out.push(((b1 & 0x0f) << 4) | (b2 >> 2));
        out.push(((b2 & 0x03) << 6) | b3);
    }

    match rem.len() {
        0 => {}
        2 => {
            let b0 = b64_char_value(rem[0])?;
            let b1 = b64_char_value(rem[1])?;
            out.push((b0 << 2) | (b1 >> 4));
        }
        3 => {
            let b0 = b64_char_value(rem[0])?;
            let b1 = b64_char_value(rem[1])?;
            let b2 = b64_char_value(rem[2])?;
            out.push((b0 << 2) | (b1 >> 4));
            out.push(((b1 & 0x0f) << 4) | (b2 >> 2));
        }
        _ => return None,
    }

    Some(out)
}

/// Decode Base64 bytes, clamp to `MAX_PAYLOAD_BYTES`, and replace C0/C1 control
/// characters with spaces.
pub fn decode_and_sanitize(input: &[u8]) -> Option<String> {
    let bytes = decode_base64(input)?;
    if bytes.is_empty() {
        return None;
    }

    let truncated = if bytes.len() > MAX_PAYLOAD_BYTES {
        &bytes[..MAX_PAYLOAD_BYTES]
    } else {
        &bytes[..]
    };

    let text = String::from_utf8_lossy(truncated);
    let mut end = text.len().min(MAX_PAYLOAD_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let text = &text[..end];

    let sanitized: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();

    if sanitized.is_empty() {
        None
    } else {
        Some(sanitized)
    }
}

/// Parse OSC 7501 parameters into a `ProgramStatusEvent`.
pub fn parse_osc_7501(params: &[Vec<u8>]) -> Option<ProgramStatusEvent> {
    let payload = if params.first().map(|p| p.as_slice()) == Some(b"7501") {
        &params[1..]
    } else {
        params
    };

    let mut state: Option<ProgramState> = None;
    let mut kind: Option<ProgramBlockedKind> = None;
    let mut title: Option<String> = None;
    let mut message: Option<String> = None;
    let mut progress: Option<u8> = None;
    let mut id: Option<String> = None;

    for param in payload {
        for pair in param.split(|&b| b == b':') {
            if pair.is_empty() {
                continue;
            }
            let Some(eq_pos) = pair.iter().position(|&b| b == b'=') else {
                continue;
            };
            let key = pair[..eq_pos].trim_ascii();
            let val = pair[eq_pos + 1..].trim_ascii();

            match key.to_ascii_lowercase().as_slice() {
                b"state" => {
                    state = match val.to_ascii_lowercase().as_slice() {
                        b"idle" => Some(ProgramState::Idle),
                        b"working" => Some(ProgramState::Working),
                        b"blocked" => Some(ProgramState::Blocked),
                        b"done" => Some(ProgramState::Done),
                        b"error" => Some(ProgramState::Error),
                        b"clear" => Some(ProgramState::Clear),
                        _ => None,
                    };
                }
                b"kind" => {
                    kind = match val.to_ascii_lowercase().as_slice() {
                        b"permission" => Some(ProgramBlockedKind::Permission),
                        b"question" => Some(ProgramBlockedKind::Question),
                        b"auth" => Some(ProgramBlockedKind::Auth),
                        _ => None,
                    };
                }
                b"title" => {
                    title = decode_and_sanitize(val);
                }
                b"msg" | b"message" => {
                    message = decode_and_sanitize(val);
                }
                b"progress" => {
                    if let Ok(p_str) = std::str::from_utf8(val)
                        && let Ok(p_val) = p_str.parse::<u32>()
                    {
                        progress = Some(p_val.min(100) as u8);
                    }
                }
                b"id" => {
                    let id_str = String::from_utf8_lossy(val);
                    let sanitized_id: String = id_str.chars().filter(|c| !c.is_control()).collect();
                    if !sanitized_id.is_empty() {
                        id = Some(sanitized_id);
                    }
                }
                _ => {}
            }
        }
    }

    let state = state?;
    Some(ProgramStatusEvent {
        state,
        kind,
        title,
        message,
        progress,
        id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_base64_decode_valid() {
        assert_eq!(decode_base64(b"").unwrap(), b"");
        assert_eq!(decode_base64(b"YQ==").unwrap(), b"a");
        assert_eq!(decode_base64(b"YWI=").unwrap(), b"ab");
        assert_eq!(decode_base64(b"YWJj").unwrap(), b"abc");
        assert_eq!(
            decode_base64(b"SGVsbG8sIHdvcmxkIQ==").unwrap(),
            b"Hello, world!"
        );
    }

    #[test]
    fn test_base64_decode_invalid() {
        assert!(decode_base64(b"invalid!").is_none());
        assert!(decode_base64(b"===").is_none());
        assert!(decode_base64(b"A").is_none());
    }

    #[test]
    fn test_decode_and_sanitize() {
        // "line1\nline2\x1b[31m"
        let raw = b"line1\nline2\x1b[31m";
        let b64 = b"bGluZTEKbGluZTIbWzMxbQ==";
        assert_eq!(decode_base64(b64).unwrap(), raw);
        let sanitized = decode_and_sanitize(b64).unwrap();
        assert_eq!(sanitized, "line1 line2 [31m");
    }

    #[test]
    fn test_parse_osc_7501_all_fields() {
        let params = vec![
            b"7501".to_vec(),
            b"state=blocked:kind=permission:progress=80:id=worker-1:title=VGl0bGU=:msg=TXNn"
                .to_vec(),
        ];
        let ev = parse_osc_7501(&params).expect("parsed event");
        assert_eq!(ev.state, ProgramState::Blocked);
        assert_eq!(ev.kind, Some(ProgramBlockedKind::Permission));
        assert_eq!(ev.progress, Some(80));
        assert_eq!(ev.id.as_deref(), Some("worker-1"));
        assert_eq!(ev.title.as_deref(), Some("Title"));
        assert_eq!(ev.message.as_deref(), Some("Msg"));
    }
}
