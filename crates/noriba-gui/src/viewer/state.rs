//! Per-terminal viewer state (spec §2.1, §3).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use noriba_config::workspace::{PersistedViewMode, PersistedViewer};
use noriba_viewer::location::Location;
use noriba_viewer::protocol::JumpTarget;
use noriba_viewer::quote::CopyFormat;
use noriba_viewer::resolve::DocumentKind;

use crate::state::ids::TerminalId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Preview,
    Raw,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocStatus {
    Loading,
    Ready,
    NotFound,
    Deleted,
    /// Over the kind's limit (spec v0.5.8 D8: Markdown 10 MB, PDF 50 MB).
    TooLarge(DocumentKind),
    /// A source file that looks like binary data (NUL bytes).
    Binary,
    /// v0.5.26: the page could not decode the image.
    NotImage,
    Error(String),
}

/// What the loader produced (spec v0.5.8 §2.1). PDF bytes are kept as read;
/// the page fetches them through the resource handler.
#[derive(Debug, Eq)]
pub enum DocContent {
    Markdown {
        html: String,
        raw: String,
    },
    Pdf {
        bytes: Vec<u8>,
        digest: u64,
    },
    /// A source file: normalized text and its highlight.js language id.
    /// `highlight` is false above `code::MAX_HIGHLIGHT_BYTES`.
    Code {
        text: String,
        language: &'static str,
        highlight: bool,
    },
    /// v0.5.26: an image file's bytes, served to the page as `image/<version>`.
    Image {
        bytes: Vec<u8>,
        mime: &'static str,
        digest: u64,
    },
    /// v0.5.34: a Mermaid diagram's text, rendered on the page by mermaid.js.
    Mermaid {
        text: String,
    },
}

impl DocContent {
    pub fn is_pdf(&self) -> bool {
        matches!(self, DocContent::Pdf { .. })
    }

    /// Whether the page fetches the content as bytes (a PDF or an image).
    pub fn has_bytes(&self) -> bool {
        matches!(self, DocContent::Pdf { .. } | DocContent::Image { .. })
    }
}

/// `Pdf` compares by digest and length only: the macOS host compares the
/// whole declaration every frame, and a 50 MB byte compare there would
/// cost more than the frame.
/// `Image` follows the same rule.
impl PartialEq for DocContent {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                DocContent::Markdown { html: a, raw: b },
                DocContent::Markdown { html: c, raw: d },
            ) => a == c && b == d,
            (
                DocContent::Pdf {
                    bytes: a,
                    digest: x,
                },
                DocContent::Pdf {
                    bytes: b,
                    digest: y,
                },
            ) => x == y && a.len() == b.len(),
            (
                DocContent::Code {
                    text: a,
                    language: b,
                    highlight: c,
                },
                DocContent::Code {
                    text: d,
                    language: e,
                    highlight: f,
                },
            ) => a == d && b == e && c == f,
            (
                DocContent::Image {
                    bytes: a,
                    digest: x,
                    ..
                },
                DocContent::Image {
                    bytes: b,
                    digest: y,
                    ..
                },
            ) => x == y && a.len() == b.len(),
            (DocContent::Mermaid { text: a }, DocContent::Mermaid { text: b }) => a == b,
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ViewerState {
    pub path: PathBuf,
    pub mode: ViewMode,
    pub scroll: f32,
    pub status: DocStatus,
    /// Last good content; kept while a reload fails (spec §3.3).
    pub content: Option<Arc<DocContent>>,
    /// Bumped whenever `content` changes; the platform pushes on change.
    pub version: u64,
    /// Bumped on every open; load results from an older generation are
    /// dropped (Review Focus 3).
    pub generation: u64,
    pub updated_at: Option<Instant>,
    /// 📄: opened while the terminal was in the background (spec §3.1).
    pub unseen_open: bool,
    /// v0.5.8: where this terminal is reading its PDF (`None` for Markdown).
    pub pdf_view: Option<PdfView>,
    /// v0.5.26: how this terminal is viewing its image (`None` for other kinds).
    pub image_view: Option<ImageView>,
    /// v0.5.14: the last `view goto` / `find` jump the page is asked to show.
    pub jump: Option<Jump>,
    /// v0.5.14: the line range the page reports on screen (code / Markdown).
    pub lines_on_screen: Option<(u32, u32)>,
    /// v0.5.14: the current `view find` session.
    pub find: Option<FindSession>,
    /// v0.5.14: a question the page answers (PDF search, outline).
    pub page_request: Option<PageRequest>,
}

/// A jump request; `seq` is unique across the hub, so the page push is
/// edge-triggered on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Jump {
    pub seq: u64,
    pub target: JumpTarget,
}

/// One hit of a `view find` session.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundMatch {
    pub location: Location,
    pub excerpt: String,
    pub target: JumpTarget,
}

/// The matches of one search over the document `version`.
#[derive(Debug, Clone, PartialEq)]
pub struct FindSession {
    pub query: String,
    pub version: u64,
    pub matches: Vec<FoundMatch>,
    pub current: Option<usize>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageRequestKind {
    FindInPdf { query: String },
    Outline,
}

/// A question for the page; `req` is unique across the hub like `Jump::seq`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageRequest {
    pub req: u64,
    pub kind: PageRequestKind,
}

/// Where a PDF is being read (spec v0.5.8 §3.4): the page the viewport's
/// top edge is in, how far into it, and the zoom (`None` = fit-width).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfView {
    pub page: u32,
    pub pages: u32,
    pub y_ratio: f32,
    pub zoom: Option<f32>,
}

pub const PDF_ZOOM_MIN: f32 = 0.25;
pub const PDF_ZOOM_MAX: f32 = 5.0;

/// A zoom from the page or a hand-edited file: non-finite becomes
/// fit-width, anything else is clamped to `PDF_ZOOM_MIN..=PDF_ZOOM_MAX`.
pub fn sanitize_zoom(z: Option<f32>) -> Option<f32> {
    z.filter(|z| z.is_finite())
        .map(|z| z.clamp(PDF_ZOOM_MIN, PDF_ZOOM_MAX))
}

impl PdfView {
    /// A view from the page or a file made safe: page >= 1, ratio 0..=1.
    pub fn sanitized(self) -> PdfView {
        PdfView {
            page: self.page.max(1),
            pages: self.pages,
            y_ratio: sanitize_ratio(self.y_ratio, 0.0),
            zoom: sanitize_zoom(self.zoom),
        }
    }
}

/// v0.5.26: how the page shows an image (spec §2.2): its natural size, the
/// zoom (`None` = fit) and the scroll as a share of the scrollable range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageView {
    pub width: u32,
    pub height: u32,
    pub zoom: Option<f32>,
    pub x_ratio: f32,
    pub y_ratio: f32,
}

impl ImageView {
    /// A view from the page or a file made safe: zoom as for a PDF, ratios 0..=1.
    pub fn sanitized(self) -> ImageView {
        ImageView {
            width: self.width,
            height: self.height,
            zoom: sanitize_zoom(self.zoom),
            x_ratio: sanitize_ratio(self.x_ratio, 0.0),
            y_ratio: sanitize_ratio(self.y_ratio, 0.0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ViewerHub {
    per_terminal: HashMap<TerminalId, ViewerState>,
    next_generation: u64,
    /// Document versions are unique across every open of every terminal:
    /// the page is told "already pushed" by (terminal, version), so a new
    /// open restarting at 0 would hide the new file behind the old one.
    next_version: u64,
    /// Sequence numbers of jumps and page requests (never reused).
    next_seq: u64,
    /// The page has keyboard focus (spec §4.4). Set by the platform.
    pub focused: bool,
    /// Mirrors `settings.viewer.width_ratio` for the layout.
    pub width_ratio: f32,
    /// Mirrors `settings.viewer.copy_format` (the header toggle).
    pub copy_format: CopyFormat,
    /// Why the platform cannot show the page (WebView2 missing or failed);
    /// drawn in the body instead.
    pub platform_error: Option<String>,
    /// The "WebKit too old for pdf.js" warning was logged (once per App,
    /// spec §3.7).
    pub unsupported_warned: bool,
}

impl Default for ViewerHub {
    fn default() -> Self {
        Self {
            per_terminal: HashMap::new(),
            next_generation: 1,
            next_version: 1,
            next_seq: 1,
            focused: false,
            width_ratio: 0.5,
            copy_format: CopyFormat::Quote,
            platform_error: None,
            unsupported_warned: false,
        }
    }
}

/// How long the `✨ Updated` flash stays (spec §4.2).
pub const VIEWER_UPDATED_FLASH: std::time::Duration = std::time::Duration::from_secs(2);
/// The last part of the flash during which it fades out.
const VIEWER_UPDATED_FADE: std::time::Duration = std::time::Duration::from_millis(300);

/// Opacity of the `✨ Updated` flash at `now`: 1.0 for the first 1.7 s,
/// then a linear fade to 0.0 at 2 s; 0.0 when there is no update.
pub fn updated_alpha(updated_at: Option<Instant>, now: Instant) -> f32 {
    let Some(at) = updated_at else { return 0.0 };
    let age = now.saturating_duration_since(at);
    if age >= VIEWER_UPDATED_FLASH {
        return 0.0;
    }
    let fade_start = VIEWER_UPDATED_FLASH - VIEWER_UPDATED_FADE;
    if age <= fade_start {
        1.0
    } else {
        1.0 - (age - fade_start).as_secs_f32() / VIEWER_UPDATED_FADE.as_secs_f32()
    }
}

/// Make a ratio read from a hand-edited file safe: a non-finite value
/// becomes `default`, anything else is clamped to `0.0..=1.0`
/// (`f32::clamp` keeps NaN, so it must be handled first).
pub fn sanitize_ratio(v: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        default
    }
}

impl ViewerHub {
    /// A document version never handed out before (see `next_version`).
    pub fn next_version(&mut self) -> u64 {
        let v = self.next_version;
        self.next_version += 1;
        v
    }

    /// A jump / page-request number never handed out before.
    pub fn next_seq(&mut self) -> u64 {
        let v = self.next_seq;
        self.next_seq += 1;
        v
    }

    /// Ask `tid`'s page to jump; the seq, or `None` without a viewer.
    pub fn set_jump(&mut self, tid: TerminalId, target: JumpTarget) -> Option<u64> {
        if !self.per_terminal.contains_key(&tid) {
            return None;
        }
        let seq = self.next_seq();
        self.per_terminal.get_mut(&tid)?.jump = Some(Jump { seq, target });
        Some(seq)
    }

    /// Ask `tid`'s page a question; the req, or `None` without a viewer.
    pub fn set_page_request(&mut self, tid: TerminalId, kind: PageRequestKind) -> Option<u64> {
        if !self.per_terminal.contains_key(&tid) {
            return None;
        }
        let req = self.next_seq();
        self.per_terminal.get_mut(&tid)?.page_request = Some(PageRequest { req, kind });
        Some(req)
    }

    pub fn open(&mut self, tid: TerminalId, path: PathBuf, active: bool) -> u64 {
        let generation = self.next_generation;
        self.next_generation += 1;
        let version = self.next_version();
        self.per_terminal.insert(
            tid,
            ViewerState {
                path,
                mode: ViewMode::Preview,
                scroll: 0.0,
                status: DocStatus::Loading,
                content: None,
                version,
                generation,
                updated_at: None,
                unseen_open: !active,
                pdf_view: None,
                image_view: None,
                jump: None,
                lines_on_screen: None,
                find: None,
                page_request: None,
            },
        );
        generation
    }

    /// Remove `tid`'s viewer. `active` says whether `tid` is the active
    /// terminal: only its viewer can hold focus, so closing a background
    /// terminal's viewer (e.g. `noriba-cli close` from that terminal) leaves
    /// the active viewer's focus alone.
    pub fn close(&mut self, tid: TerminalId, active: bool) -> bool {
        let removed = self.per_terminal.remove(&tid).is_some();
        if removed && active {
            self.focused = false;
        }
        removed
    }

    pub fn forget(&mut self, tid: TerminalId) {
        self.per_terminal.remove(&tid);
    }

    pub fn get(&self, tid: TerminalId) -> Option<&ViewerState> {
        self.per_terminal.get(&tid)
    }

    pub fn get_mut(&mut self, tid: TerminalId) -> Option<&mut ViewerState> {
        self.per_terminal.get_mut(&tid)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&TerminalId, &ViewerState)> {
        self.per_terminal.iter()
    }

    /// Whether any viewer's `✨ Updated` flash is still showing at `now`
    /// (the anim tick must keep frames coming), widened by `slack` so the
    /// caller can notice the moment it ends.
    pub fn flash_active(&self, now: Instant, slack: std::time::Duration) -> bool {
        self.per_terminal.values().any(|s| {
            s.updated_at
                .is_some_and(|t| now.saturating_duration_since(t) < VIEWER_UPDATED_FLASH + slack)
        })
    }

    pub fn mark_seen(&mut self, tid: TerminalId) {
        if let Some(s) = self.per_terminal.get_mut(&tid) {
            s.unseen_open = false;
        }
    }

    pub fn has_unseen(&self, tid: TerminalId) -> bool {
        self.per_terminal.get(&tid).is_some_and(|s| s.unseen_open)
    }

    pub fn restore(&mut self, tid: TerminalId, p: PersistedViewer) {
        self.open(tid, p.path, true);
        let s = self.per_terminal.get_mut(&tid).expect("just opened");
        s.mode = match p.mode {
            PersistedViewMode::Preview => ViewMode::Preview,
            PersistedViewMode::Raw => ViewMode::Raw,
        };
        s.scroll = sanitize_ratio(p.scroll, 0.0);
        s.pdf_view = p.pdf_page.map(|page| {
            PdfView {
                page,
                pages: 0,
                y_ratio: 0.0,
                zoom: p.pdf_zoom,
            }
            .sanitized()
        });
    }

    pub fn persisted(&self, tid: TerminalId) -> Option<PersistedViewer> {
        self.per_terminal.get(&tid).map(|s| PersistedViewer {
            path: s.path.clone(),
            mode: match s.mode {
                ViewMode::Preview => PersistedViewMode::Preview,
                ViewMode::Raw => PersistedViewMode::Raw,
            },
            scroll: s.scroll,
            pdf_page: s.pdf_view.map(|v| v.page),
            pdf_zoom: s.pdf_view.and_then(|v| v.zoom),
        })
    }
}

#[cfg(test)]
mod flash_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn updated_alpha_is_full_then_fades_then_zero() {
        let t0 = Instant::now();
        assert_eq!(updated_alpha(None, t0), 0.0);
        assert_eq!(updated_alpha(Some(t0), t0), 1.0);
        assert_eq!(
            updated_alpha(Some(t0), t0 + Duration::from_millis(1700)),
            1.0
        );
        let mid = updated_alpha(Some(t0), t0 + Duration::from_millis(1850));
        assert!((mid - 0.5).abs() < 0.01, "{mid}");
        assert_eq!(updated_alpha(Some(t0), t0 + VIEWER_UPDATED_FLASH), 0.0);
    }

    #[test]
    fn flash_active_follows_the_flash_window_plus_slack() {
        let mut hub = ViewerHub::default();
        let tid = TerminalId::new();
        hub.open(tid, PathBuf::from("/w/a.md"), true);
        let t0 = Instant::now();
        assert!(!hub.flash_active(t0, Duration::ZERO));
        hub.get_mut(tid).unwrap().updated_at = Some(t0);
        assert!(hub.flash_active(t0 + Duration::from_secs(1), Duration::ZERO));
        let after = t0 + VIEWER_UPDATED_FLASH + Duration::from_millis(100);
        assert!(!hub.flash_active(after, Duration::ZERO));
        assert!(hub.flash_active(after, Duration::from_millis(500)));
    }
}

#[cfg(test)]
mod nav_tests {
    use super::*;

    #[test]
    fn jumps_and_page_requests_take_increasing_seqs_and_open_clears_them() {
        let mut hub = ViewerHub::default();
        let tid = TerminalId::new();
        assert_eq!(hub.set_jump(tid, JumpTarget::Page { page: 1 }), None);
        assert_eq!(hub.set_page_request(tid, PageRequestKind::Outline), None);
        hub.open(tid, PathBuf::from("/w/a.pdf"), true);
        let a = hub.set_jump(tid, JumpTarget::Page { page: 1 }).unwrap();
        let b = hub.set_page_request(tid, PageRequestKind::Outline).unwrap();
        assert!(b > a);
        assert_eq!(hub.get(tid).unwrap().jump.as_ref().unwrap().seq, a);
        hub.open(tid, PathBuf::from("/w/b.pdf"), true);
        let s = hub.get(tid).unwrap();
        assert!(
            s.jump.is_none()
                && s.page_request.is_none()
                && s.find.is_none()
                && s.lines_on_screen.is_none()
        );
    }
}
