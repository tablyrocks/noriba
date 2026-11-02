//! What to send to the page for a declaration (spec §3.4, §5.3): pure,
//! shared by both platforms. `reset` after a (re)load of the shell page.

use std::collections::HashMap;

use crate::state::ids::TerminalId;
use crate::viewer::page_script;
use crate::viewer::state::{DocContent, ImageView, PageRequestKind, PdfView, ViewMode};
use crate::viewer::surface::{PageTheme, ViewerSurfaceSpec};

#[derive(Debug, Default)]
pub struct PageSync {
    doc: Option<(TerminalId, u64)>,
    theme: Option<PageTheme>,
    mode: Option<ViewMode>,
    status: Option<Option<String>>,
    copy_request: Option<u64>,
    /// An empty document was sent for a terminal still loading; its real
    /// content opens at the saved scroll instead of the page's position.
    scroll_pending: bool,
    /// The last document pushed was a PDF or an image (`release` empties the page).
    bytes_shown: bool,
    /// v0.5.14: the last jump seq / page-request req pushed per terminal.
    jumps: HashMap<TerminalId, u64>,
    page_requests: HashMap<TerminalId, u64>,
}

/// Where a PDF opens on a switch or a restore when its terminal has no
/// saved view yet (opened in the background, never shown): page 1,
/// fit-width. Never `null`, which the page reads as "a reload: keep the
/// shown document's page and zoom" (another terminal's).
const PDF_START: PdfView = PdfView {
    page: 1,
    pages: 0,
    y_ratio: 0.0,
    zoom: None,
};

/// The image twin of `PDF_START`: fit, scrolled to the top-left.
const IMAGE_START: ImageView = ImageView {
    width: 0,
    height: 0,
    zoom: None,
    x_ratio: 0.0,
    y_ratio: 0.0,
};

impl PageSync {
    pub fn reset(&mut self) {
        // `jumps` / `page_requests` are cleared with the rest: a reloaded
        // shell page gets the declared jump again.
        let copy = self.copy_request;
        *self = Self {
            copy_request: copy,
            ..Self::default()
        };
    }

    pub fn plan(&mut self, spec: &ViewerSurfaceSpec) -> Vec<String> {
        let mut out = Vec::new();
        if self.theme.as_ref() != Some(&spec.theme) {
            out.push(page_script::set_theme(&spec.theme));
            self.theme = Some(spec.theme.clone());
        }
        let key = (spec.terminal, spec.doc_version);
        let switched = self.doc.map(|(t, _)| t) != Some(spec.terminal);
        if self.doc != Some(key) {
            match &spec.content {
                Some(c) => {
                    let restore = switched || self.scroll_pending;
                    match &**c {
                        DocContent::Markdown { html, raw } => out.push(page_script::set_document(
                            html,
                            raw,
                            spec.mode,
                            restore.then_some(spec.scroll),
                            Some(spec.doc_version),
                        )),
                        DocContent::Code {
                            text,
                            language,
                            highlight,
                        } => out.push(page_script::set_code_document(
                            text,
                            language,
                            *highlight,
                            restore.then_some(spec.scroll),
                            Some(spec.doc_version),
                        )),
                        DocContent::Pdf { .. } => {
                            // Switch / restore: always a position (spec
                            // §3.2); a reload in this terminal: null.
                            out.push(page_script::set_pdf_document(
                                spec.doc_version,
                                restore.then(|| spec.pdf_view.unwrap_or(PDF_START)),
                            ));
                        }
                        // Same rule as a PDF: a position on a switch, null on a reload.
                        DocContent::Image { mime, .. } => {
                            out.push(page_script::set_image_document(
                                spec.doc_version,
                                mime,
                                restore.then(|| spec.image_view.unwrap_or(IMAGE_START)),
                            ));
                        }
                        DocContent::Mermaid { text } => {
                            out.push(page_script::set_mermaid_document(
                                text,
                                restore.then(|| spec.image_view.unwrap_or(IMAGE_START)),
                                Some(spec.doc_version),
                            ));
                        }
                    }
                    self.scroll_pending = false;
                    self.bytes_shown = c.has_bytes();
                    self.doc = Some(key);
                    self.mode = Some(spec.mode);
                }
                // A new document still loading (another terminal, or another
                // file opened in this one): never leave the previous one up.
                None => {
                    out.push(page_script::set_document(
                        "",
                        "",
                        spec.mode,
                        Some(0.0),
                        None,
                    ));
                    self.scroll_pending = true;
                    self.bytes_shown = false;
                    self.doc = Some(key);
                    self.mode = Some(spec.mode);
                }
            }
            // `setDocument` hides the status line: whatever status the
            // page showed is gone, so a status still declared is resent.
            self.status = Some(None);
        }
        // A jump / request is pushed only once the content is there (it
        // needs the document), once per seq / req: a reload or a terminal
        // switch never replays it.
        if spec.content.is_some() {
            if let Some(j) = &spec.jump
                && self.jumps.get(&spec.terminal) != Some(&j.seq)
            {
                out.push(page_script::jump_to(j.seq, spec.doc_version, &j.target));
                self.jumps.insert(spec.terminal, j.seq);
            }
            if let Some(r) = &spec.page_request
                && self.page_requests.get(&spec.terminal) != Some(&r.req)
            {
                out.push(match &r.kind {
                    PageRequestKind::FindInPdf { query } => {
                        page_script::find_in_pdf(r.req, spec.doc_version, query)
                    }
                    PageRequestKind::Outline => {
                        page_script::request_outline(r.req, spec.doc_version)
                    }
                });
                self.page_requests.insert(spec.terminal, r.req);
            }
        }
        if self.mode != Some(spec.mode) {
            out.push(page_script::set_mode(spec.mode));
            self.mode = Some(spec.mode);
        }
        if self.status.as_ref() != Some(&spec.status_text) {
            out.push(page_script::set_status(spec.status_text.as_deref()));
            self.status = Some(spec.status_text.clone());
        }
        if let Some(last) = self.copy_request
            && spec.copy_request > last
        {
            out.push(page_script::request_copy());
        }
        self.copy_request = Some(spec.copy_request);
        out
    }

    /// Nothing is declared (the viewer closed, or the active terminal has
    /// none) while the hidden page may still hold a PDF or an image: push the empty
    /// document so pdf.js lets go of it (worker data, canvases, text
    /// layers). The next declaration pushes its document again, as after a
    /// switch. Markdown is left alone (nothing heavy to release).
    pub fn release(&mut self) -> Vec<String> {
        if !self.bytes_shown {
            return Vec::new();
        }
        self.bytes_shown = false;
        self.doc = None;
        self.scroll_pending = false;
        self.mode = Some(ViewMode::Preview);
        self.status = Some(None);
        vec![page_script::set_document(
            "",
            "",
            ViewMode::Preview,
            Some(0.0),
            None,
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ids::TerminalId;
    use crate::viewer::surface::{PageTheme, ViewerSurfaceSpec};
    use std::sync::Arc;

    /// Another file opened in the same terminal: while it loads the page
    /// must not keep showing the previous file, and once it arrives it is
    /// pushed (a new document key, never "already pushed").
    #[test]
    fn opening_another_file_in_the_same_terminal_clears_then_shows_it() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        s.plan(&spec(t, 1, Some("<h1>A</h1>")));
        let loading = s.plan(&spec(t, 2, None));
        let doc = loading
            .iter()
            .find(|c| c.starts_with("window.noriba.setDocument("))
            .expect("the page is cleared while the new file loads");
        assert!(doc.contains("\"html\":\"\""), "{doc}");
        let ready = s.plan(&spec(t, 3, Some("<h1>B</h1>")));
        let doc = ready
            .iter()
            .find(|c| c.starts_with("window.noriba.setDocument("))
            .expect("the new file is pushed");
        assert!(doc.contains("<h1>B</h1>"), "{doc}");
    }

    fn spec(t: TerminalId, version: u64, html: Option<&str>) -> ViewerSurfaceSpec {
        ViewerSurfaceSpec {
            body_rect_dip: noriba_render::Rect::new(0.0, 0.0, 100.0, 100.0),
            terminal: t,
            doc_version: version,
            content: html.map(|h| {
                Arc::new(DocContent::Markdown {
                    html: h.into(),
                    raw: h.into(),
                })
            }),
            mode: ViewMode::Preview,
            theme: PageTheme {
                dark: true,
                vars: vec![("--bg", "#000".into())],
            },
            scroll: 0.5,
            status_text: None,
            copy_request: 0,
            visible: true,
            focus: false,
            doc_dir: None,
            pdf: None,
            pdf_view: None,
            image_view: None,
            jump: None,
            page_request: None,
            scale: 1.0,
        }
    }

    fn pdf_spec(t: TerminalId, version: u64) -> ViewerSurfaceSpec {
        let content = Arc::new(DocContent::Pdf {
            bytes: vec![1, 2, 3],
            digest: 42,
        });
        ViewerSurfaceSpec {
            content: Some(content.clone()),
            pdf: Some(crate::viewer::surface::PdfBytes { version, content }),
            pdf_view: Some(crate::viewer::state::PdfView {
                page: 2,
                pages: 5,
                y_ratio: 0.5,
                zoom: Some(1.25),
            }),
            ..spec(t, version, None)
        }
    }

    fn image_spec(t: TerminalId, version: u64) -> ViewerSurfaceSpec {
        let content = Arc::new(DocContent::Image {
            bytes: b"\x89PNG".to_vec(),
            mime: "image/png",
            digest: version,
        });
        ViewerSurfaceSpec {
            content: Some(content.clone()),
            pdf: Some(crate::viewer::surface::PdfBytes { version, content }),
            image_view: None,
            ..spec(t, version, None)
        }
    }

    #[test]
    fn an_image_is_pushed_with_a_start_view_on_a_switch_and_null_on_a_reload() {
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let mut s = PageSync::default();
        let first = s.plan(&image_spec(a, 1));
        assert!(
            doc_call(&first).contains("\"kind\":\"image\"")
                && doc_call(&first)
                    .contains("\"position\":{\"x_ratio\":0.0,\"y_ratio\":0.0,\"zoom\":null}")
        );
        let reload = s.plan(&image_spec(a, 2));
        assert!(doc_call(&reload).contains("\"position\":null"));
        let mut b_spec = image_spec(b, 3);
        b_spec.image_view = Some(ImageView {
            width: 10,
            height: 5,
            zoom: Some(2.0),
            x_ratio: 0.5,
            y_ratio: 0.25,
        });
        assert!(
            doc_call(&s.plan(&b_spec))
                .contains("\"position\":{\"x_ratio\":0.5,\"y_ratio\":0.25,\"zoom\":2.0}")
        );
        let back = s.plan(&image_spec(a, 2));
        assert!(
            doc_call(&back)
                .contains("\"position\":{\"x_ratio\":0.0,\"y_ratio\":0.0,\"zoom\":null}"),
            "A gets its own start view, not B's"
        );
    }

    fn code_spec(t: TerminalId, version: u64, text: &str) -> ViewerSurfaceSpec {
        ViewerSurfaceSpec {
            content: Some(Arc::new(DocContent::Code {
                text: text.into(),
                language: "rust",
                highlight: true,
            })),
            ..spec(t, version, None)
        }
    }

    #[test]
    fn a_code_document_is_pushed_with_its_language_and_the_scroll_rules_of_markdown() {
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let mut s = PageSync::default();
        let first = s.plan(&code_spec(a, 1, "fn a() {}"));
        let doc = doc_call(&first);
        assert!(
            doc.contains("\"kind\":\"code\"")
                && doc.contains("\"language\":\"rust\"")
                && doc.contains("\"scroll\":0.5"),
            "{doc}"
        );
        let reload = s.plan(&code_spec(a, 2, "fn b() {}"));
        assert!(
            doc_call(&reload).contains("\"scroll\":null"),
            "a reload keeps the page's own scroll"
        );
        s.plan(&spec(b, 3, Some("<p>x</p>")));
        let back = s.plan(&code_spec(a, 2, "fn b() {}"));
        assert!(
            doc_call(&back).contains("\"scroll\":0.5"),
            "back on A: its saved scroll"
        );
    }

    #[test]
    fn switching_markdown_code_and_pdf_never_leaves_the_previous_document() {
        let a = TerminalId::new();
        let mut s = PageSync::default();
        let count = |calls: &[String]| {
            calls
                .iter()
                .filter(|c| c.starts_with("window.noriba.setDocument("))
                .count()
        };
        assert_eq!(count(&s.plan(&spec(a, 1, Some("<p>m</p>")))), 1);
        assert!(!s.bytes_shown);
        assert_eq!(count(&s.plan(&code_spec(a, 2, "fn a() {}"))), 1);
        assert!(!s.bytes_shown);
        assert_eq!(count(&s.plan(&pdf_spec(a, 3))), 1);
        assert!(s.bytes_shown);
        assert_eq!(count(&s.plan(&code_spec(a, 4, "fn b() {}"))), 1);
        assert!(!s.bytes_shown, "the code push replaced the PDF");
        assert_eq!(count(&s.plan(&image_spec(a, 5))), 1);
        assert_eq!(count(&s.plan(&spec(a, 6, Some("<p>n</p>")))), 1);
    }

    #[test]
    fn plan_sends_position_on_a_terminal_switch_and_null_on_a_reload() {
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let mut s = PageSync::default();
        let first = s.plan(&pdf_spec(a, 1));
        let doc = first
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .expect("pdf pushed");
        assert!(
            doc.contains("\"position\":{\"page\":2"),
            "a first push carries the position: {doc}"
        );
        let reload = s.plan(&pdf_spec(a, 2));
        let doc = reload
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .expect("new version pushed");
        assert!(
            doc.contains("\"position\":null"),
            "a reload keeps the page's own position: {doc}"
        );
        let switched = s.plan(&pdf_spec(b, 3));
        let doc = switched
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .unwrap();
        assert!(doc.contains("\"position\":{\"page\":2"), "{doc}");
        assert!(
            s.plan(&pdf_spec(b, 3))
                .iter()
                .all(|c| !c.contains("setDocument")),
            "unchanged: nothing"
        );
    }

    /// I1 (final review): a switch to a terminal whose PDF has no saved
    /// view yet still sends a position (page 1, fit-width), never `null`,
    /// which the page would read as a reload of the previous terminal's
    /// document and keep its page and zoom.
    #[test]
    fn a_switch_or_restore_without_a_saved_view_sends_page_one_fit_width() {
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let start = "\"position\":{\"page\":1,\"pages\":0,\"y_ratio\":0.0,\"zoom\":null}";
        let unseen = |t, v| ViewerSurfaceSpec {
            pdf_view: None,
            ..pdf_spec(t, v)
        };
        let mut s = PageSync::default();
        let first = s.plan(&unseen(a, 1));
        let doc = first
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .unwrap();
        assert!(doc.contains(start), "a first push (restore): {doc}");
        s.plan(&pdf_spec(b, 2));
        let back = s.plan(&unseen(a, 1));
        let doc = back
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .unwrap();
        assert!(doc.contains(start), "a switch: {doc}");
        let reload = s.plan(&unseen(a, 3));
        let doc = reload
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .unwrap();
        assert!(
            doc.contains("\"position\":null"),
            "a reload stays null: {doc}"
        );
        s.reset();
        let reloaded_shell = s.plan(&unseen(a, 3));
        let doc = reloaded_shell
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .unwrap();
        assert!(doc.contains(start), "after a shell reload: {doc}");
    }

    /// M1 (final review): with nothing declared, a PDF left in the hidden
    /// page is released once; the next declaration pushes it again with
    /// its position.
    #[test]
    fn release_empties_a_pdf_page_once_and_the_next_plan_pushes_it_again() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        s.plan(&pdf_spec(t, 1));
        let released = s.release();
        assert_eq!(released.len(), 1, "{released:?}");
        assert!(
            released[0].starts_with("window.noriba.setDocument(")
                && released[0].contains("\"html\":\"\"")
                && !released[0].contains("\"kind\":\"pdf\""),
            "{released:?}"
        );
        assert!(s.release().is_empty(), "once");
        let again = s.plan(&pdf_spec(t, 1));
        let doc = again
            .iter()
            .find(|c| c.contains("\"kind\":\"pdf\""))
            .expect("the same version is pushed again");
        assert!(doc.contains("\"position\":{\"page\":2"), "{doc}");
    }

    #[test]
    fn release_empties_an_image_page_once_and_the_next_plan_pushes_it_again() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        s.plan(&image_spec(t, 1));
        let released = s.release();
        assert_eq!(released.len(), 1, "{released:?}");
        assert!(
            released[0].starts_with("window.noriba.setDocument(")
                && released[0].contains("\"html\":\"\"")
                && !released[0].contains("\"kind\":\"image\""),
            "{released:?}"
        );
        assert!(s.release().is_empty(), "once");
        let again = s.plan(&image_spec(t, 1));
        assert!(
            again.iter().any(|c| c.contains("\"kind\":\"image\"")),
            "the same version is pushed again"
        );
    }

    #[test]
    fn release_leaves_a_markdown_page_alone() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        assert!(s.release().is_empty(), "nothing pushed yet");
        s.plan(&spec(t, 1, Some("<p>a</p>")));
        assert!(s.release().is_empty());
        s.plan(&pdf_spec(t, 2));
        s.plan(&spec(t, 3, Some("<p>b</p>")));
        assert!(s.release().is_empty(), "the PDF was already torn down");
        assert!(
            s.plan(&spec(t, 3, Some("<p>b</p>"))).is_empty(),
            "the Markdown page is not pushed again"
        );
    }

    fn doc_call(calls: &[String]) -> &String {
        calls
            .iter()
            .find(|c| c.starts_with("window.noriba.setDocument("))
            .unwrap()
    }

    #[test]
    fn the_first_plan_sends_theme_document_with_scroll_and_status_once() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        let calls = s.plan(&spec(t, 1, Some("<h1>A</h1>")));
        assert!(
            calls
                .iter()
                .any(|c| c.starts_with("window.noriba.setTheme("))
        );
        let doc = doc_call(&calls);
        assert!(doc.contains("\"scroll\":0.5"), "{doc}");
        assert!(
            s.plan(&spec(t, 1, Some("<h1>A</h1>"))).is_empty(),
            "nothing changed"
        );
    }

    #[test]
    fn a_new_version_on_the_same_terminal_keeps_the_page_scroll() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        s.plan(&spec(t, 1, Some("a")));
        let calls = s.plan(&spec(t, 2, Some("b")));
        let doc = doc_call(&calls);
        assert!(doc.contains("\"scroll\":null"), "{doc}");
    }

    #[test]
    fn switching_to_a_terminal_whose_document_is_still_loading_clears_the_page() {
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let mut s = PageSync::default();
        s.plan(&spec(a, 3, Some("<h1>A</h1>")));
        let calls = s.plan(&spec(b, 0, None));
        let doc = doc_call(&calls);
        assert!(
            doc.contains("\"html\":\"\""),
            "the previous terminal's page must not stay: {doc}"
        );
        let back = s.plan(&spec(a, 3, Some("<h1>A</h1>")));
        let doc = doc_call(&back);
        assert!(
            doc.contains("\"scroll\":0.5"),
            "back on A, its own scroll: {doc}"
        );
    }

    #[test]
    fn a_document_that_finishes_loading_after_a_switch_opens_at_its_saved_scroll() {
        let (a, b) = (TerminalId::new(), TerminalId::new());
        let mut s = PageSync::default();
        s.plan(&spec(a, 1, Some("a")));
        s.plan(&spec(b, 0, None));
        let calls = s.plan(&spec(b, 1, Some("b")));
        let doc = doc_call(&calls);
        assert!(doc.contains("\"scroll\":0.5"), "{doc}");
        let later = s.plan(&spec(b, 2, Some("c")));
        assert!(doc_call(&later).contains("\"scroll\":null"));
    }

    #[test]
    fn copy_requests_are_edge_triggered_and_a_reset_resends_everything() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        let mut sp = spec(t, 1, Some("a"));
        sp.copy_request = 7; // a counter that was already non-zero
        assert!(!s.plan(&sp).iter().any(|c| c.contains("requestCopy")));
        sp.copy_request = 8;
        assert_eq!(
            s.plan(&sp),
            vec![crate::viewer::page_script::request_copy()]
        );
        s.reset();
        let again = s.plan(&sp);
        assert!(
            again
                .iter()
                .any(|c| c.starts_with("window.noriba.setDocument("))
        );
        assert!(
            !again.iter().any(|c| c.contains("requestCopy")),
            "a reset is not a copy"
        );
    }

    /// `setDocument` hides the page's status line, so a status declared
    /// across a new document is shown again.
    #[test]
    fn a_status_is_resent_after_a_document_push_hides_it() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        let mut sp = spec(t, 1, Some("a"));
        sp.status_text = Some("Deleted".into());
        s.plan(&sp);
        sp.doc_version = 2;
        sp.content = Some(Arc::new(DocContent::Markdown {
            html: "b".into(),
            raw: "b".into(),
        }));
        let calls = s.plan(&sp);
        let doc = calls
            .iter()
            .position(|c| c.starts_with("window.noriba.setDocument("))
            .expect("the new document");
        let status = calls
            .iter()
            .position(|c| *c == crate::viewer::page_script::set_status(Some("Deleted")))
            .expect("the status is resent");
        assert!(status > doc, "after the push that hid it: {calls:?}");
    }

    /// The page echoes the version in its scroll messages; the empty page
    /// shown while a document loads carries none.
    #[test]
    fn a_document_push_carries_its_version_and_the_loading_page_none() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        let loading = s.plan(&spec(t, 4, None));
        assert!(doc_call(&loading).contains("\"version\":null"));
        let ready = s.plan(&spec(t, 5, Some("a")));
        assert!(doc_call(&ready).contains("\"version\":5"));
    }

    #[test]
    fn mode_and_status_changes_without_a_new_document() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        let mut sp = spec(t, 1, Some("a"));
        s.plan(&sp);
        sp.mode = ViewMode::Raw;
        assert_eq!(
            s.plan(&sp),
            vec![crate::viewer::page_script::set_mode(ViewMode::Raw)]
        );
        sp.status_text = Some("Deleted".into());
        assert_eq!(
            s.plan(&sp),
            vec![crate::viewer::page_script::set_status(Some("Deleted"))]
        );
    }

    fn with_jump(mut s: ViewerSurfaceSpec, seq: u64) -> ViewerSurfaceSpec {
        s.jump = Some(crate::viewer::state::Jump {
            seq,
            target: noriba_viewer::protocol::JumpTarget::Lines {
                first: 12,
                last: 12,
                text: None,
            },
        });
        s
    }

    #[test]
    fn a_jump_is_pushed_once_after_the_document_and_not_again_on_a_reload() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        let a = with_jump(spec(t, 1, Some("<p>x</p>")), 1);
        let calls = s.plan(&a);
        let doc = calls
            .iter()
            .position(|c| c.starts_with("window.noriba.setDocument("))
            .unwrap();
        let jump = calls
            .iter()
            .position(|c| c.starts_with("window.noriba.jumpTo("))
            .unwrap();
        assert!(jump > doc, "{calls:?}");
        assert!(calls[jump].contains("\"seq\":1") && calls[jump].contains("\"first\":12"));
        assert!(
            !s.plan(&a).iter().any(|c| c.contains("jumpTo")),
            "same seq twice"
        );
        let mut reload = a.clone();
        reload.doc_version += 1;
        let calls = s.plan(&reload);
        assert!(
            calls
                .iter()
                .any(|c| c.starts_with("window.noriba.setDocument("))
        );
        assert!(
            !calls.iter().any(|c| c.contains("jumpTo")),
            "a reload keeps the old jump off"
        );
        let again = with_jump(reload, 2);
        assert!(s.plan(&again).iter().any(|c| c.contains("\"seq\":2")));
    }

    #[test]
    fn a_jump_waits_for_content_and_survives_a_terminal_switch() {
        let t = TerminalId::new();
        let mut s = PageSync::default();
        let mut loading = with_jump(spec(t, 1, Some("<p>x</p>")), 1);
        loading.content = None;
        assert!(!s.plan(&loading).iter().any(|c| c.contains("jumpTo")));
        let a = with_jump(spec(t, 1, Some("<p>x</p>")), 1);
        assert!(
            s.plan(&a).iter().any(|c| c.contains("jumpTo")),
            "pushed once the content is there"
        );
        let b = spec(TerminalId::new(), 50, Some("<p>y</p>"));
        assert!(!s.plan(&b).iter().any(|c| c.contains("jumpTo")));
        assert!(
            !s.plan(&a).iter().any(|c| c.contains("jumpTo")),
            "back to A: not again"
        );
        s.reset();
        assert!(
            s.plan(&a).iter().any(|c| c.contains("jumpTo")),
            "a reloaded shell gets it again"
        );
    }

    #[test]
    fn a_page_request_is_pushed_like_a_jump() {
        use crate::viewer::state::{PageRequest, PageRequestKind};
        let mut s = PageSync::default();
        let mut p = pdf_spec(TerminalId::new(), 1);
        p.page_request = Some(PageRequest {
            req: 3,
            kind: PageRequestKind::FindInPdf {
                query: "fox".into(),
            },
        });
        let calls = s.plan(&p);
        let i = calls
            .iter()
            .position(|c| c.starts_with("window.noriba.findInPdf("))
            .unwrap();
        assert!(calls[i].contains("\"req\":3") && calls[i].contains("\"query\":\"fox\""));
        assert!(
            i > calls
                .iter()
                .position(|c| c.starts_with("window.noriba.setDocument("))
                .unwrap()
        );
        assert!(!s.plan(&p).iter().any(|c| c.contains("findInPdf")));
        p.page_request = Some(PageRequest {
            req: 4,
            kind: PageRequestKind::Outline,
        });
        assert!(s.plan(&p).iter().any(|c| {
            c.starts_with("window.noriba.requestOutline(") && c.contains("\"req\":4")
        }));
    }
}
