//! IPC between `noriba-cli` and the GUI (spec §6.3) and messages from the
//! page shell to the host (spec §5.3). Newline-delimited JSON, `v = 1`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::location::Location;
use crate::quote::CopyUnit;

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Reply deadline of a request the host answers by itself.
pub const REPLY_SECS: u64 = 5;
/// Reply deadline of a request that waits for the page (find / outline).
pub const PAGE_REPLY_SECS: u64 = 30;
/// What the IPC server answers when nothing answered a request in time or the answering side went away. A
/// `msg send` given this does not know whether its message was delivered.
pub const NOT_RESPONDING: &str = "noriba is not responding";
/// The line `noriba-cli` (and its WSL script) adds when a permission error kept it from reaching noriba: a
/// sandbox around the calling agent may be the reason (#444). The address is permanent (invariants §17).
pub const SANDBOX_HINT: &str = "noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba. For the user: using noriba-cli from a sandboxed agent is explained at https://github.com/tablyrocks/noriba/blob/main/docs/guide/en/sandbox.md";
/// What a `msg` request is answered while its project's messaging host is
/// still starting; `noriba-cli` resends on exactly this error.
pub const MSG_STARTING: &str = "messaging is starting, retry";
/// What a `msg` request is answered while its project's passcode is still
/// being read from the OS credential store (#332). `noriba-cli` does not
/// retry on it: the user may have a keychain dialog to answer.
pub const MSG_PASSCODE_LOADING: &str =
    "waiting for the passcode from the OS credential store (answer the keychain dialog), retry";
/// What a `msg` request is answered when the OS credential store could not
/// give the passcode back (#332). `noriba-cli` does not retry on it.
pub const MSG_PASSCODE_UNREADABLE: &str = "the passcode could not be read from the OS credential store; enter it again in the project settings";

/// #169: which of a terminal's two viewer slots a request targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    File,
    Web,
}

/// #169: the kind of document a clicked link came from; absent from older
/// pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkSource {
    Markdown,
    Pdf,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum IpcRequest {
    Open {
        terminal: String,
        path: PathBuf,
        /// v0.5.14: scroll to this location once opened; absent from older
        /// `noriba-cli`.
        #[serde(default)]
        at: Option<Location>,
    },
    /// #169: open a web page in the terminal's web slot.
    OpenUrl {
        terminal: String,
        url: String,
    },
    /// `slot` absent (older `noriba-cli`) means the default slot choice.
    Close {
        terminal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<Slot>,
    },
    // v0.5.14 viewer navigation
    Goto {
        terminal: String,
        at: Location,
    },
    Find {
        terminal: String,
        query: String,
        list: bool,
        nth: Option<u32>,
    },
    FindStep {
        terminal: String,
        forward: bool,
    },
    Outline {
        terminal: String,
    },
    ViewStatus {
        terminal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<Slot>,
    },
    // v0.5.4 messaging operations
    MsgJoin {
        terminal: String,
        role: String,
        desc: Option<String>,
        auto_enter: bool,
        /// v0.5.7: paste delivered text as is, without the sender header.
        /// `default` so a join from an older `noriba-cli` keeps the header.
        #[serde(default)]
        raw: bool,
        /// #87: publish this terminal's screen to the other machines' noriba.
        /// Defaults to true so a join from an older `noriba-cli` shares.
        #[serde(default = "default_true")]
        share_screen: bool,
    },
    MsgLeave {
        terminal: String,
    },
    MsgStatus {
        terminal: String,
    },
    MsgList {
        terminal: String,
        role_filter: Option<String>,
    },
    MsgSend {
        terminal: String,
        target_id: Option<String>,
        target_role: Option<String>,
        message: String,
        no_enter: bool,
        all: bool,
        wait_secs: Option<u64>,
    },
    TerminalOpen {
        terminal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shell: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        command: Vec<String>,
        #[serde(default)]
        close_on_exit: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
        #[serde(default = "default_true")]
        auto_enter: bool,
        #[serde(default)]
        raw: bool,
        #[serde(default = "default_true")]
        share_screen: bool,
        /// Create the tab without switching to it. Absent in requests from
        /// older clients, which means "foreground".
        #[serde(default)]
        background: bool,
    },
    TerminalClose {
        terminal: String,
        target_id: String,
    },
    /// #298: replace the calling terminal's sidebar list.
    ListSet {
        terminal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        rows: Vec<crate::list::ListRow>,
        /// #318: a list that only shows: no insert button, every row in the
        /// normal color, its scroll kept when another display-only list
        /// replaces it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        display_only: bool,
    },
    /// #298: remove the calling terminal's sidebar list.
    ListClear {
        terminal: String,
    },
    /// #383: print the live screen of a terminal of the caller's project.
    TerminalPeek {
        terminal: String,
        target_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lines: Option<u16>,
    },
    /// #446 prototype: add a pin to the person's list.
    PinAdd {
        terminal: String,
        text: String,
    },
}

impl IpcRequest {
    /// How long the CLI waits for this request's answer: longer for the
    /// requests that round-trip through the page.
    pub fn reply_secs(&self) -> u64 {
        match self {
            IpcRequest::Find { .. } | IpcRequest::FindStep { .. } | IpcRequest::Outline { .. } => {
                PAGE_REPLY_SECS
            }
            _ => REPLY_SECS,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    v: u32,
    #[serde(flatten)]
    req: IpcRequest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// v0.5.4: optional response payload (JSON string or formatted data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// #357: what a `msg send` came to for each destination it reached for. Added beside `ok` / `error` /
    /// `data`, which keep their meaning: an older `noriba-cli` ignores the key and prints today's text, and a
    /// reply from an older noriba has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<TargetOutcome>,
}

/// #357: how one destination of a `msg send` ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetState {
    /// The whole frame was written (whether the receiver pasted it is not known).
    Written,
    /// The frame may have left and the connection broke: the message may or may not have arrived.
    Uncertain,
    /// It ended before any byte of the body left.
    NotSent,
}

/// #357: one destination's result in an [`IpcResponse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetOutcome {
    pub host: String,
    pub state: TargetState,
    /// Why a `NotSent` target was not tried, when there is more to say (a paused address: the time it
    /// resumes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl IpcResponse {
    pub fn ok() -> Self {
        Self {
            ok: true,
            error: None,
            data: None,
            targets: Vec::new(),
        }
    }
    pub fn ok_with_data(data: impl Into<String>) -> Self {
        Self {
            ok: true,
            error: None,
            data: Some(data.into()),
            targets: Vec::new(),
        }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            data: None,
            targets: Vec::new(),
        }
    }
    /// This reply with the per-destination results of a `msg send`.
    pub fn with_targets(mut self, targets: Vec<TargetOutcome>) -> Self {
        self.targets = targets;
        self
    }
}

/// Fails (instead of panicking) when the request cannot be serialised, e.g.
/// a path that is not valid UTF-8.
pub fn encode_request(req: &IpcRequest) -> Result<String, String> {
    let mut s = serde_json::to_string(&Envelope {
        v: PROTOCOL_VERSION,
        req: req.clone(),
    })
    .map_err(|e| format!("cannot encode the request (is the path valid UTF-8?): {e}"))?;
    s.push('\n');
    Ok(s)
}

pub fn decode_request(line: &str) -> Result<IpcRequest, String> {
    let value: serde_json::Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let v = value.get("v").and_then(|v| v.as_u64()).unwrap_or(0);
    if v != u64::from(PROTOCOL_VERSION) {
        return Err(format!("unsupported protocol version {v}"));
    }
    serde_json::from_value::<Envelope>(value)
        .map(|e| e.req)
        .map_err(|e| e.to_string())
}

pub fn encode_response(r: &IpcResponse) -> String {
    let mut s = serde_json::to_string(r).expect("response serialises");
    s.push('\n');
    s
}

pub fn decode_response(line: &str) -> Result<IpcResponse, String> {
    serde_json::from_str(line).map_err(|e| e.to_string())
}

pub fn ipc_endpoint_name(instance_key: &str, pid: u32) -> String {
    if cfg!(windows) {
        format!(r"\\.\pipe\noriba-{instance_key}-{pid}")
    } else {
        format!("noriba-{instance_key}-{pid}.sock")
    }
}

/// A position in a PDF's text layer: text item index and character offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPos {
    pub item: u32,
    pub offset: u32,
}

/// One search hit in a PDF.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfMatch {
    pub page: u32,
    pub excerpt: String,
    pub start: TextPos,
    pub end: TextPos,
}

/// Where the host asks the page to scroll to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum JumpTarget {
    Lines {
        first: u32,
        last: u32,
        #[serde(default)]
        text: Option<String>,
    },
    Page {
        page: u32,
    },
    PdfMatch {
        page: u32,
        start: TextPos,
        end: TextPos,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PageMessage {
    Ready,
    Copy {
        text: String,
        start_line: u32,
        end_line: u32,
        mode: String,
        /// v0.5.8: pages for a PDF selection; absent from older shells.
        #[serde(default)]
        unit: CopyUnit,
        /// v0.5.8: the PDF version the selection came from (the host drops
        /// a copy for another version); absent from Markdown copies.
        #[serde(default)]
        version: Option<u64>,
    },
    Link {
        href: String,
        /// #169: the link's visible text; absent from older pages.
        #[serde(default)]
        text: Option<String>,
        /// #169: where the link was clicked; absent from older pages.
        #[serde(default)]
        source: Option<LinkSource>,
    },
    /// `version`: the document version the page was showing (from
    /// `setDocument`); `None` (absent or null) when it had none.
    Scroll {
        ratio: f32,
        #[serde(default)]
        version: Option<u64>,
        /// v0.5.14: the source lines in view (code / Markdown).
        #[serde(default)]
        first_line: Option<u32>,
        #[serde(default)]
        last_line: Option<u32>,
    },
    FocusTerminal,
    SelectDone,
    /// v0.5.8: the page the PDF viewport's top edge is in, its ratio within
    /// that page, and the zoom (`None` = fit-width); echoes the version.
    PdfPosition {
        version: u64,
        page: u32,
        pages: u32,
        y_ratio: f32,
        #[serde(default)]
        zoom: Option<f32>,
    },
    /// v0.5.8: the PDF opened: its page count.
    PdfInfo {
        version: u64,
        pages: u32,
    },
    /// v0.5.8: pdf.js could not show the document, or the WebKit is too old.
    PdfError {
        #[serde(default)]
        version: Option<u64>,
        error: PdfErrorKind,
        message: String,
    },
    /// v0.5.26: the image decoded: its natural size in pixels.
    ImageInfo {
        version: u64,
        width: u32,
        height: u32,
    },
    /// v0.5.26: how the image is shown: the zoom (`None` = fit) and the
    /// scroll as a share of the scrollable range on each axis.
    ImageView {
        version: u64,
        #[serde(default)]
        zoom: Option<f32>,
        x_ratio: f32,
        y_ratio: f32,
    },
    /// v0.5.26: the page could not decode the image.
    ImageError {
        version: u64,
    },
    /// v0.5.14: the answer to a `find` request.
    FindResult {
        req: u64,
        version: u64,
        matches: Vec<PdfMatch>,
        truncated: bool,
    },
    /// v0.5.14: the answer to an `outline` request.
    OutlineResult {
        req: u64,
        version: u64,
        items: Vec<OutlineItem>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PdfErrorKind {
    Open,
    Unsupported,
}

pub fn decode_page_message(json: &str) -> Result<PageMessage, String> {
    serde_json::from_str(json).map_err(|e| e.to_string())
}

/// #169: the `href` of a `kind: "link"` message whose other fields (`text`,
/// `source`) could not be decoded, so the click can still be treated as
/// "different" (asked about) instead of silently dropped. `None` for any
/// other kind or a missing / non-string `href`.
pub fn decode_link_href(json: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Bare {
        kind: String,
        href: String,
    }
    let bare: Bare = serde_json::from_str(json).ok()?;
    (bare.kind == "link").then_some(bare.href)
}

/// One heading of a document's outline: Markdown headings carry a source
/// `line`, PDF outline entries a `page`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineItem {
    pub level: u8,
    pub title: String,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub page: Option<u32>,
}

#[cfg(test)]
mod tests;
