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
/// What a `msg` request is answered while its project's messaging host is
/// still starting; `noriba-cli` resends on exactly this error.
pub const MSG_STARTING: &str = "messaging is starting, retry";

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
    Close {
        terminal: String,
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
}

impl IpcResponse {
    pub fn ok() -> Self {
        Self {
            ok: true,
            error: None,
            data: None,
        }
    }
    pub fn ok_with_data(data: impl Into<String>) -> Self {
        Self {
            ok: true,
            error: None,
            data: Some(data.into()),
        }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            data: None,
        }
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
mod tests {
    use super::*;

    #[test]
    fn open_request_round_trips() {
        let req = IpcRequest::Open {
            terminal: "t1".into(),
            path: PathBuf::from("/w/a.md"),
            at: None,
        };
        let line = encode_request(&req).unwrap();
        assert!(
            line.ends_with('\n') && line.contains("\"v\":1") && line.contains("\"op\":\"open\""),
            "{line}"
        );
        assert_eq!(decode_request(line.trim_end()).unwrap(), req);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_path_is_an_encode_error() {
        use std::os::unix::ffi::OsStrExt;
        let path = PathBuf::from(std::ffi::OsStr::from_bytes(b"a\xff.md"));
        let req = IpcRequest::Open {
            terminal: "t1".into(),
            path,
            at: None,
        };
        assert!(encode_request(&req).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn non_utf8_path_is_an_encode_error() {
        use std::os::windows::ffi::OsStringExt;
        let path = PathBuf::from(std::ffi::OsString::from_wide(&[0xD800]));
        let req = IpcRequest::Open {
            terminal: "t1".into(),
            path,
            at: None,
        };
        assert!(encode_request(&req).is_err());
    }

    #[test]
    fn close_request_round_trips() {
        let req = IpcRequest::Close {
            terminal: "t1".into(),
        };
        assert_eq!(
            decode_request(encode_request(&req).unwrap().trim_end()).unwrap(),
            req
        );
    }

    #[test]
    fn msg_ipc_requests_roundtrip() {
        let join = IpcRequest::MsgJoin {
            terminal: "t1".into(),
            role: "worker".into(),
            desc: Some("DirectX tests".into()),
            auto_enter: true,
            raw: true,
            share_screen: false,
        };
        assert_eq!(
            decode_request(encode_request(&join).unwrap().trim_end()).unwrap(),
            join
        );

        let send = IpcRequest::MsgSend {
            terminal: "t1".into(),
            target_id: Some("peer-a".into()),
            target_role: None,
            message: "ls -la".into(),
            wait_secs: Some(5),
            no_enter: false,
            all: false,
        };
        assert_eq!(
            decode_request(encode_request(&send).unwrap().trim_end()).unwrap(),
            send
        );

        let status = IpcRequest::MsgStatus {
            terminal: "t1".into(),
        };
        assert_eq!(
            decode_request(encode_request(&status).unwrap().trim_end()).unwrap(),
            status
        );

        let leave = IpcRequest::MsgLeave {
            terminal: "t1".into(),
        };
        assert_eq!(
            decode_request(encode_request(&leave).unwrap().trim_end()).unwrap(),
            leave
        );

        // `msg list` with and without `--role`, and a join with no `--desc`:
        // the `Option` fields must survive both ways.
        for role_filter in [Some("worker".to_string()), None] {
            let list = IpcRequest::MsgList {
                terminal: "t1".into(),
                role_filter,
            };
            assert_eq!(
                decode_request(encode_request(&list).unwrap().trim_end()).unwrap(),
                list
            );
        }
        let join_without_desc = IpcRequest::MsgJoin {
            terminal: "t1".into(),
            role: "manager".into(),
            desc: None,
            auto_enter: false,
            raw: false,
            share_screen: true,
        };
        assert_eq!(
            decode_request(encode_request(&join_without_desc).unwrap().trim_end()).unwrap(),
            join_without_desc
        );
    }

    /// v0.5.7: `raw` is optional on the wire so a join sent by an older
    /// `noriba-cli` keeps the sender header.
    #[test]
    fn a_join_without_raw_reads_as_a_header_join() {
        let req = decode_request(
            r#"{"v":1,"op":"msgjoin","terminal":"t1","role":"dev","desc":null,"auto_enter":true}"#,
        )
        .unwrap();
        assert_eq!(
            req,
            IpcRequest::MsgJoin {
                terminal: "t1".into(),
                role: "dev".into(),
                desc: None,
                auto_enter: true,
                raw: false,
                share_screen: true,
            }
        );
    }

    /// #87: `share_screen` is optional on the wire; a join from a v0.5.14
    /// `noriba-cli` shares, one that says `false` does not.
    #[test]
    fn a_join_without_share_screen_reads_as_sharing() {
        let req = decode_request(
            r#"{"v":1,"op":"msgjoin","terminal":"t1","role":"dev","desc":null,"auto_enter":true,"raw":false}"#,
        )
        .unwrap();
        assert!(matches!(
            req,
            IpcRequest::MsgJoin {
                share_screen: true,
                ..
            }
        ));
        let off = decode_request(
            r#"{"v":1,"op":"msgjoin","terminal":"t1","role":"dev","desc":null,"auto_enter":true,"share_screen":false}"#,
        )
        .unwrap();
        assert!(matches!(
            off,
            IpcRequest::MsgJoin {
                share_screen: false,
                ..
            }
        ));
    }

    #[test]
    fn unknown_version_and_garbage_are_errors() {
        assert!(
            decode_request(r#"{"v":2,"op":"close","terminal":"t"}"#)
                .unwrap_err()
                .contains("version")
        );
        assert!(decode_request("not json").is_err());
        assert!(decode_request(r#"{"v":1,"op":"nope"}"#).is_err());
    }

    #[test]
    fn response_round_trips() {
        let r = IpcResponse::err("no such file");
        assert_eq!(decode_response(encode_response(&r).trim_end()).unwrap(), r);
        assert!(
            decode_response(encode_response(&IpcResponse::ok()).trim_end())
                .unwrap()
                .ok
        );
    }

    #[test]
    fn endpoint_names_are_per_instance() {
        let n = ipc_endpoint_name("abc", 42);
        if cfg!(windows) {
            assert_eq!(n, r"\\.\pipe\noriba-abc-42");
        } else {
            assert_eq!(n, "noriba-abc-42.sock");
        }
    }

    #[test]
    fn pdf_messages_decode_and_copy_unit_defaults_to_line() {
        let copy = decode_page_message(
            r#"{"kind":"copy","text":"t","start_line":3,"end_line":4,"mode":"preview"}"#,
        )
        .unwrap();
        assert_eq!(
            copy,
            PageMessage::Copy {
                text: "t".into(),
                start_line: 3,
                end_line: 4,
                mode: "preview".into(),
                unit: CopyUnit::Line,
                version: None
            }
        );
        let copy = decode_page_message(r#"{"kind":"copy","text":"t","start_line":3,"end_line":4,"mode":"preview","unit":"page"}"#).unwrap();
        assert!(matches!(
            copy,
            PageMessage::Copy {
                unit: CopyUnit::Page,
                version: None,
                ..
            }
        ));
        let copy = decode_page_message(r#"{"kind":"copy","text":"t","start_line":3,"end_line":3,"mode":"preview","unit":"page","version":9}"#).unwrap();
        assert!(matches!(
            copy,
            PageMessage::Copy {
                version: Some(9),
                ..
            }
        ));
        let pos = decode_page_message(
            r#"{"kind":"pdf-position","version":7,"page":3,"pages":12,"y_ratio":0.25,"zoom":null}"#,
        )
        .unwrap();
        assert_eq!(
            pos,
            PageMessage::PdfPosition {
                version: 7,
                page: 3,
                pages: 12,
                y_ratio: 0.25,
                zoom: None
            }
        );
        let info = decode_page_message(r#"{"kind":"pdf-info","version":7,"pages":12}"#).unwrap();
        assert_eq!(
            info,
            PageMessage::PdfInfo {
                version: 7,
                pages: 12
            }
        );
        let err = decode_page_message(
            r#"{"kind":"pdf-error","version":7,"error":"unsupported","message":"import failed"}"#,
        )
        .unwrap();
        assert_eq!(
            err,
            PageMessage::PdfError {
                version: Some(7),
                error: PdfErrorKind::Unsupported,
                message: "import failed".into()
            }
        );
        let err = decode_page_message(
            r#"{"kind":"pdf-error","version":null,"error":"open","message":"Invalid PDF"}"#,
        )
        .unwrap();
        assert!(matches!(
            err,
            PageMessage::PdfError {
                version: None,
                error: PdfErrorKind::Open,
                ..
            }
        ));
    }

    #[test]
    fn image_messages_decode() {
        assert_eq!(
            decode_page_message(r#"{"kind":"image-info","version":7,"width":1200,"height":800}"#)
                .unwrap(),
            PageMessage::ImageInfo {
                version: 7,
                width: 1200,
                height: 800
            }
        );
        assert_eq!(
            decode_page_message(
                r#"{"kind":"image-view","version":7,"zoom":0.75,"x_ratio":0.5,"y_ratio":0.25}"#
            )
            .unwrap(),
            PageMessage::ImageView {
                version: 7,
                zoom: Some(0.75),
                x_ratio: 0.5,
                y_ratio: 0.25
            }
        );
        assert!(matches!(
            decode_page_message(r#"{"kind":"image-view","version":7,"x_ratio":0,"y_ratio":0}"#)
                .unwrap(),
            PageMessage::ImageView { zoom: None, .. }
        ));
        assert_eq!(
            decode_page_message(r#"{"kind":"image-error","version":7}"#).unwrap(),
            PageMessage::ImageError { version: 7 }
        );
    }

    #[test]
    fn page_messages_decode() {
        assert_eq!(
            decode_page_message(
                r#"{"kind":"copy","text":"a","start_line":3,"end_line":4,"mode":"preview"}"#
            )
            .unwrap(),
            PageMessage::Copy {
                text: "a".into(),
                start_line: 3,
                end_line: 4,
                mode: "preview".into(),
                unit: CopyUnit::Line,
                version: None
            }
        );
        assert_eq!(
            decode_page_message(r#"{"kind":"scroll","ratio":0.5,"version":7}"#).unwrap(),
            PageMessage::Scroll {
                ratio: 0.5,
                version: Some(7),
                first_line: None,
                last_line: None
            }
        );
        for no_version in [
            r#"{"kind":"scroll","ratio":0.5}"#,
            r#"{"kind":"scroll","ratio":0.5,"version":null}"#,
        ] {
            assert_eq!(
                decode_page_message(no_version).unwrap(),
                PageMessage::Scroll {
                    ratio: 0.5,
                    version: None,
                    first_line: None,
                    last_line: None
                },
                "{no_version}"
            );
        }
        assert_eq!(
            decode_page_message(r#"{"kind":"focus-terminal"}"#).unwrap(),
            PageMessage::FocusTerminal
        );
        assert_eq!(
            decode_page_message(r#"{"kind":"select-done"}"#).unwrap(),
            PageMessage::SelectDone
        );
        assert!(decode_page_message(r#"{"kind":"evil"}"#).is_err());
    }

    #[test]
    fn view_requests_roundtrip_and_name_their_ops() {
        let at = Location::Lines {
            first: 12,
            last: 20,
        };
        let reqs = [
            IpcRequest::Open {
                terminal: "t".into(),
                path: "/a.md".into(),
                at: Some(at),
            },
            IpcRequest::Goto {
                terminal: "t".into(),
                at: Location::Pages { first: 3, last: 3 },
            },
            IpcRequest::Find {
                terminal: "t".into(),
                query: "x y".into(),
                list: false,
                nth: Some(2),
            },
            IpcRequest::FindStep {
                terminal: "t".into(),
                forward: false,
            },
            IpcRequest::Outline {
                terminal: "t".into(),
            },
            IpcRequest::ViewStatus {
                terminal: "t".into(),
            },
        ];
        for (req, op) in
            reqs.iter()
                .zip(["open", "goto", "find", "findstep", "outline", "viewstatus"])
        {
            let line = encode_request(req).unwrap();
            assert!(line.contains(&format!("\"op\":\"{op}\"")), "{line}");
            assert_eq!(decode_request(line.trim_end()).unwrap(), *req);
        }
        // An old noriba-cli sends no `at`.
        let old = decode_request(r#"{"v":1,"op":"open","terminal":"t","path":"/a.md"}"#).unwrap();
        assert_eq!(
            old,
            IpcRequest::Open {
                terminal: "t".into(),
                path: "/a.md".into(),
                at: None
            }
        );
        assert_eq!(reqs[2].reply_secs(), PAGE_REPLY_SECS);
        assert_eq!(reqs[3].reply_secs(), PAGE_REPLY_SECS);
        assert_eq!(reqs[4].reply_secs(), PAGE_REPLY_SECS);
        assert_eq!(reqs[1].reply_secs(), REPLY_SECS);
        assert_eq!(
            IpcRequest::Close {
                terminal: "t".into()
            }
            .reply_secs(),
            REPLY_SECS
        );
    }

    #[test]
    fn navigation_page_messages_decode() {
        let s = decode_page_message(
            r#"{"kind":"scroll","ratio":0.5,"version":3,"first_line":40,"last_line":72}"#,
        )
        .unwrap();
        assert_eq!(
            s,
            PageMessage::Scroll {
                ratio: 0.5,
                version: Some(3),
                first_line: Some(40),
                last_line: Some(72)
            }
        );
        let old = decode_page_message(r#"{"kind":"scroll","ratio":0.5,"version":3}"#).unwrap();
        assert!(matches!(
            old,
            PageMessage::Scroll {
                first_line: None,
                last_line: None,
                ..
            }
        ));
        let f = decode_page_message(r#"{"kind":"find-result","req":7,"version":3,"matches":[{"page":2,"excerpt":"…p2 line 7…","start":{"item":5,"offset":3},"end":{"item":5,"offset":9}}],"truncated":false}"#).unwrap();
        assert_eq!(
            f,
            PageMessage::FindResult {
                req: 7,
                version: 3,
                truncated: false,
                matches: vec![PdfMatch {
                    page: 2,
                    excerpt: "…p2 line 7…".into(),
                    start: TextPos { item: 5, offset: 3 },
                    end: TextPos { item: 5, offset: 9 }
                }]
            }
        );
        let o = decode_page_message(r#"{"kind":"outline-result","req":8,"version":3,"items":[{"level":1,"title":"Chapter One","page":1},{"level":2,"title":"Section","page":null}]}"#).unwrap();
        assert_eq!(
            o,
            PageMessage::OutlineResult {
                req: 8,
                version: 3,
                items: vec![
                    OutlineItem {
                        level: 1,
                        title: "Chapter One".into(),
                        line: None,
                        page: Some(1)
                    },
                    OutlineItem {
                        level: 2,
                        title: "Section".into(),
                        line: None,
                        page: None
                    }
                ]
            }
        );
        assert!(decode_page_message(r#"{"kind":"jump-done"}"#).is_err());
    }

    #[test]
    fn jump_targets_serialize_with_a_kind_tag() {
        let v = serde_json::to_value(JumpTarget::Lines {
            first: 1,
            last: 2,
            text: None,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({"kind":"lines","first":1,"last":2,"text":null})
        );
        let v = serde_json::to_value(JumpTarget::PdfMatch {
            page: 3,
            start: TextPos { item: 0, offset: 1 },
            end: TextPos { item: 0, offset: 4 },
        })
        .unwrap();
        assert_eq!(v["kind"], "pdf-match");
        assert_eq!(
            serde_json::to_value(JumpTarget::Page { page: 9 }).unwrap(),
            serde_json::json!({"kind":"page","page":9})
        );
    }

    #[test]
    fn ipc_request_terminal_open_round_trips_json() {
        let req = IpcRequest::TerminalOpen {
            terminal: "term-123".into(),
            shell: Some("pwsh".into()),
            cwd: Some(PathBuf::from(r"C:\work")),
            command: vec!["claude".into(), "--model".into(), "sonnet".into()],
            close_on_exit: true,
            role: Some("coder".into()),
            desc: Some("auxiliary worker".into()),
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: false,
        };
        let json = serde_json::to_string(&req).expect("serialize");
        let back: IpcRequest = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(req, back);

        let encoded = encode_request(&req).expect("encode");
        assert!(encoded.contains(r#""op":"terminalopen""#));
        let decoded = decode_request(encoded.trim_end()).expect("decode");
        assert_eq!(req, decoded);

        // Test minimal fields with defaults
        let minimal_json = r#"{"v":1,"op":"terminalopen","terminal":"term-minimal"}"#;
        let decoded_minimal = decode_request(minimal_json).expect("decode minimal");
        assert_eq!(
            decoded_minimal,
            IpcRequest::TerminalOpen {
                terminal: "term-minimal".into(),
                shell: None,
                cwd: None,
                command: vec![],
                close_on_exit: false,
                role: None,
                desc: None,
                auto_enter: true,
                raw: false,
                share_screen: true,
                background: false,
            }
        );
    }

    #[test]
    fn test_terminal_open_background() {
        let req = IpcRequest::TerminalOpen {
            terminal: "t".into(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background: true,
        };
        let encoded = encode_request(&req).expect("encode");
        assert!(encoded.contains(r#""background":true"#));
        assert_eq!(decode_request(encoded.trim_end()).expect("decode"), req);

        // Older clients omit the field: it defaults to false.
        let old = r#"{"v":1,"op":"terminalopen","terminal":"t"}"#;
        match decode_request(old).expect("decode old") {
            IpcRequest::TerminalOpen { background, .. } => assert!(!background),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn ipc_request_terminal_close_round_trips_json() {
        let req = IpcRequest::TerminalClose {
            terminal: "term-123".into(),
            target_id: "target-456".into(),
        };
        let json = serde_json::to_string(&req).expect("serialize");
        let back: IpcRequest = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(req, back);

        let encoded = encode_request(&req).expect("encode");
        assert!(encoded.contains(r#""op":"terminalclose""#));
        let decoded = decode_request(encoded.trim_end()).expect("decode");
        assert_eq!(req, decoded);
    }
}
