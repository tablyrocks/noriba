use super::super::ShellIntegrationEvent;
use super::super::Terminal;
use super::super::notify::{self, NotificationKind, TerminalNotification};

impl Terminal {
    /// Handle an OSC (Operating System Command). v0.1.0 recognises the
    /// title-setting family (`0`, `2`) and stores the new title on the
    /// terminal; OSC 7 sets the current working directory; OSC 133 (v0.4.6)
    /// carries shell integration events; OSC 9 / 777 / 99 (v0.4.23) are desktop
    /// notifications; OSC 7501 auto-replies to capability probes;
    /// other OSC kinds are ignored.
    #[inline(never)]
    pub(in crate::terminal) fn handle_osc(&mut self, params: &[Vec<u8>]) {
        let Some(kind) = params.first() else {
            return;
        };
        if kind == b"133" {
            // v0.4.6: shell integration (FinalTerm / FTCS).
            // Pass params starting from the subtype (drop the "133" itself).
            self.handle_osc_133(&params[1..]);
            return;
        }
        if kind == b"8" {
            self.handle_osc_8(params);
            return;
        }
        if kind == b"7501" {
            // OSC 7501 (Program Status Protocol): capability probe automatically replies.
            if params.get(1).map(|p| p.trim_ascii()) == Some(b"?") {
                self.push_out(b"\x1b]7501;?\x07");
                return;
            }
            if let Some(ev) = crate::osc::program_status::parse_osc_7501(params)
                && self.program_status_events.len() < 1024
            {
                self.program_status_events.push(ev);
            }
            return;
        }
        // v0.4.23: desktop notifications.
        match kind.as_slice() {
            b"9" => {
                if notify::osc9_is_notification(params) {
                    let body = notify::osc_text(&notify::join_payload(&params[1..]));
                    self.push_notification(NotificationKind::Osc9, None, body);
                }
                return;
            }
            b"777" => {
                if notify::osc777_is_notification(params) {
                    let title = params.get(2).and_then(|t| notify::osc_text(t));
                    let body = params
                        .get(3..)
                        .and_then(|rest| notify::osc_text(&notify::join_payload(rest)));
                    self.push_notification(NotificationKind::Osc777, title, body);
                }
                return;
            }
            b"99" => {
                let meta = params.get(1).map(Vec::as_slice).unwrap_or(b"");
                let payload = params
                    .get(2..)
                    .map(notify::join_payload)
                    .unwrap_or_default();
                self.handle_osc_99(meta, &payload);
                return;
            }
            _ => {}
        }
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

    fn push_notification(
        &mut self,
        kind: NotificationKind,
        title: Option<String>,
        body: Option<String>,
    ) {
        self.notifications
            .push(TerminalNotification { kind, title, body });
    }

    /// v0.4.23: kitty `OSC 99`. Counts a chunk that completes a
    /// notification (`d` absent or `1`, not a `p=?` query), unless it has
    /// the same id as the last counted one. v0.5.2: `p=title` / `p=body`
    /// (or no `p`) chunks of one id are joined; `e=1` (base64) is dropped.
    /// v0.12.0 (#38): each chunk is appended to the earlier ones, up to 4 KB
    /// per text.
    fn handle_osc_99(&mut self, meta: &[u8], payload: &[u8]) {
        let meta = notify::parse_osc99_meta(meta);
        if meta.query {
            return;
        }
        if self.osc99_pending.0 != meta.id || meta.id.is_none() {
            self.osc99_pending = (meta.id.clone(), None, None);
        }
        if !meta.base64
            && let Some(text) = notify::osc_text(payload)
        {
            match meta.payload_kind {
                notify::Osc99Payload::Title => {
                    notify::append_text(&mut self.osc99_pending.1, text);
                }
                notify::Osc99Payload::Body => {
                    notify::append_text(&mut self.osc99_pending.2, text);
                }
                notify::Osc99Payload::Other => {}
            }
        }
        if !meta.done {
            return;
        }
        if meta.id.is_some() && meta.id == self.last_osc99_id {
            return;
        }
        self.last_osc99_id = meta.id;
        let (_, title, body) = std::mem::take(&mut self.osc99_pending);
        self.push_notification(NotificationKind::Osc99, title, body);
    }

    /// v0.4.6: OSC 133 (FinalTerm shell integration / FTCS) subtype
    /// dispatch. `params` here excludes the leading `"133"` so `params[0]`
    /// is the subtype letter (A/B/C/D/E). Unknown subtypes are silently
    /// ignored for forward compatibility. Dispatched from `handle_osc`
    /// before the `value` guard (rather than as a further `else if` on
    /// it) because a payload like `OSC 133;D` has only one param after
    /// `"133"` — this method does its own bounds checking on the
    /// subtype-relative slice instead.
    pub(in crate::terminal) fn handle_osc_133(&mut self, params: &[Vec<u8>]) {
        let Some(subtype) = params.first() else {
            return;
        };
        match subtype.as_slice() {
            b"A" => self.shell_events.push(ShellIntegrationEvent::PromptStart),
            b"B" => self.shell_events.push(ShellIntegrationEvent::PromptEnd),
            b"C" => {
                let command = self.pending_command_line.take();
                self.shell_events
                    .push(ShellIntegrationEvent::CommandExec { command });
            }
            b"D" => {
                let exit_code = params
                    .get(1)
                    .and_then(|p| std::str::from_utf8(p).ok()?.trim().parse::<i32>().ok());
                self.shell_events
                    .push(ShellIntegrationEvent::CommandFinish { exit_code });
            }
            b"E" => {
                // Side channel: store the command line for the next C to consume.
                // Strip an optional "cmd=" prefix for FTCS spec compliance.
                if let Some(raw) = params.get(1)
                    && let Ok(s) = std::str::from_utf8(raw)
                {
                    let cmd = s.strip_prefix("cmd=").unwrap_or(s).trim().to_string();
                    self.pending_command_line = Some(cmd);
                }
            }
            b"P" => {
                if let Some(raw) = params.get(1)
                    && let Ok(s) = std::str::from_utf8(raw)
                    && let Some(h) = s.strip_prefix("home=").or_else(|| s.strip_prefix("Home="))
                    && h.len() <= 1024
                    && !h.chars().any(|c| c.is_control())
                {
                    self.home = Some(percent_decode(h));
                }
            }
            _ => {
                // Unknown subtype (F/G/H/L/N/P/Q/R and future extensions).
                // Silently ignore for forward compatibility.
            }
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
pub(in crate::terminal) fn percent_decode(s: &str) -> String {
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

/// Longest OSC 8 URI kept (bytes); a longer one acts like "no link".
pub const OSC8_URI_CAP: usize = 4096;

impl Terminal {
    /// OSC 8 (`ESC ] 8 ; params ; URI ST`): open (non-empty URI) or close
    /// (empty URI) the hyperlink applied to the cells printed next. Only
    /// http / https / file URIs within `OSC8_URI_CAP` are kept.
    fn handle_osc_8(&mut self, params: &[Vec<u8>]) {
        let uri = params
            .get(2..)
            .map(notify::join_payload)
            .unwrap_or_default();
        self.current_link = std::str::from_utf8(&uri)
            .ok()
            .filter(|s| s.len() <= OSC8_URI_CAP && osc8_scheme_allowed(s))
            .map(std::sync::Arc::from);
    }
}

fn osc8_scheme_allowed(uri: &str) -> bool {
    let Some((scheme, _)) = uri.split_once(':') else {
        return false;
    };
    ["http", "https", "file"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s))
}
