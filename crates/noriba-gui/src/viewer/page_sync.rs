//! What to send to the page for a declaration (spec §3.4, §5.3): pure,
//! shared by both platforms. `reset` after a (re)load of the shell page.

use crate::state::ids::TerminalId;
use crate::viewer::page_script;
use crate::viewer::state::{DocContent, ViewMode};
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
}

impl PageSync {
    pub fn reset(&mut self) {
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
                    let scroll = (switched || self.scroll_pending).then_some(spec.scroll);
                    match &**c {
                        DocContent::Markdown { html, raw } => out.push(page_script::set_document(
                            html,
                            raw,
                            spec.mode,
                            scroll,
                            Some(spec.doc_version),
                        )),
                        DocContent::Pdf { .. } => {
                            // Task 3 pushes the PDF to the page; until then it stays blank.
                            out.push(page_script::set_document(
                                "",
                                "",
                                spec.mode,
                                scroll,
                                Some(spec.doc_version),
                            ))
                        }
                    }
                    self.scroll_pending = false;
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
                    self.doc = Some(key);
                    self.mode = Some(spec.mode);
                }
            }
            // `setDocument` hides the status line: whatever status the
            // page showed is gone, so a status still declared is resent.
            self.status = Some(None);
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
            scale: 1.0,
        }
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
        sp.status_text = Some("削除されました".into());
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
            .position(|c| *c == crate::viewer::page_script::set_status(Some("削除されました")))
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
        sp.status_text = Some("削除されました".into());
        assert_eq!(
            s.plan(&sp),
            vec![crate::viewer::page_script::set_status(Some(
                "削除されました"
            ))]
        );
    }
}
