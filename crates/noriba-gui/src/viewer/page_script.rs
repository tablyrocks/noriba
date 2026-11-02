//! JavaScript that calls the shell's `window.noriba` (viewer.js). Every
//! argument goes through serde_json, so document text can never break
//! out of the call.

use serde_json::json;

use noriba_viewer::protocol::JumpTarget;

use crate::viewer::state::ViewMode;
use crate::viewer::surface::PageTheme;

/// v0.5.14: scroll the page to a line range / page / PDF match.
pub fn jump_to(seq: u64, version: u64, target: &JumpTarget) -> String {
    let arg = json!({ "seq": seq, "version": version, "target": target });
    format!("window.noriba.jumpTo({arg});")
}

/// v0.5.14: search the shown PDF; the page answers with `req`.
pub fn find_in_pdf(req: u64, version: u64, query: &str) -> String {
    let arg = json!({ "req": req, "version": version, "query": query });
    format!("window.noriba.findInPdf({arg});")
}

/// v0.5.14: ask the page for the shown PDF's outline.
pub fn request_outline(req: u64, version: u64) -> String {
    let arg = json!({ "req": req, "version": version });
    format!("window.noriba.requestOutline({arg});")
}

fn mode_str(m: ViewMode) -> &'static str {
    match m {
        ViewMode::Preview => "preview",
        ViewMode::Raw => "raw",
    }
}

/// `version` is the document version the page echoes in its scroll
/// messages (`None` for the empty page shown while a document loads, whose
/// scroll position means nothing).
pub fn set_document(
    html: &str,
    raw: &str,
    mode: ViewMode,
    scroll: Option<f32>,
    version: Option<u64>,
) -> String {
    let arg = json!({
        "html": html,
        "raw": raw,
        "mode": mode_str(mode),
        "scroll": scroll,
        "version": version,
    });
    format!("window.noriba.setDocument({arg});")
}

/// v0.5.8: a PDF document; `position` restores a page / ratio / zoom
/// (terminal switch, restart), `None` keeps the page's own.
pub fn set_pdf_document(version: u64, position: Option<crate::viewer::state::PdfView>) -> String {
    let position = position
        .map(|p| json!({ "page": p.page, "pages": p.pages, "y_ratio": p.y_ratio, "zoom": p.zoom }));
    let arg = json!({ "kind": "pdf", "position": position, "scroll": null, "version": version });
    format!("window.noriba.setDocument({arg});")
}

/// v0.5.26: an image document; `position` restores the zoom and scroll
/// (terminal switch, restart), `None` keeps the page's own (a reload).
pub fn set_image_document(
    version: u64,
    mime: &str,
    position: Option<crate::viewer::state::ImageView>,
) -> String {
    let position =
        position.map(|p| json!({ "x_ratio": p.x_ratio, "y_ratio": p.y_ratio, "zoom": p.zoom }));
    let arg = json!({ "kind": "image", "mime": mime, "position": position, "scroll": null, "version": version });
    format!("window.noriba.setDocument({arg});")
}

/// v0.5.34: a Mermaid diagram document; rendered to SVG on the page and
/// passed to noribaImage (shares ImageView position for zoom / pan).
pub fn set_mermaid_document(
    text: &str,
    position: Option<crate::viewer::state::ImageView>,
    version: Option<u64>,
) -> String {
    let position =
        position.map(|p| json!({ "x_ratio": p.x_ratio, "y_ratio": p.y_ratio, "zoom": p.zoom }));
    let arg = json!({ "kind": "mermaid", "text": text, "position": position, "scroll": null, "version": version });
    format!("window.noriba.setDocument({arg});")
}

/// v0.5.13: a source file; `highlight` is false for files too large to
/// colour. `scroll` follows the Markdown rule (`None` keeps the page's own).
pub fn set_code_document(
    text: &str,
    language: &str,
    highlight: bool,
    scroll: Option<f32>,
    version: Option<u64>,
) -> String {
    // serde_json's `json!` map sorts keys, so the object is written out by
    // hand to keep the documented key order; every value is still JSON.
    // Pinned by the test `code_document_call_is_json`.
    format!(
        "window.noriba.setDocument({{\"kind\":\"code\",\"text\":{},\"language\":{},\"highlight\":{},\"scroll\":{},\"version\":{}}});",
        json!(text),
        json!(language),
        json!(highlight),
        json!(scroll),
        json!(version),
    )
}

pub fn set_theme(theme: &PageTheme) -> String {
    let map: serde_json::Map<String, serde_json::Value> = theme
        .vars
        .iter()
        .map(|(k, v)| ((*k).to_string(), serde_json::Value::String(v.clone())))
        .collect();
    format!(
        "window.noriba.setTheme({});",
        serde_json::Value::Object(map)
    )
}

pub fn set_mode(mode: ViewMode) -> String {
    format!("window.noriba.setMode({});", json!(mode_str(mode)))
}

pub fn set_status(text: Option<&str>) -> String {
    format!("window.noriba.setStatus({});", json!(text.unwrap_or("")))
}

pub fn request_copy() -> String {
    "window.noriba.requestCopy();".to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn pdf_document_calls() {
        let js = set_pdf_document(
            9,
            Some(crate::viewer::state::PdfView {
                page: 3,
                pages: 12,
                y_ratio: 0.25,
                zoom: None,
            }),
        );
        assert_eq!(
            js,
            "window.noriba.setDocument({\"kind\":\"pdf\",\"position\":{\"page\":3,\"pages\":12,\"y_ratio\":0.25,\"zoom\":null},\"scroll\":null,\"version\":9});"
        );
        assert_eq!(
            set_pdf_document(9, None),
            "window.noriba.setDocument({\"kind\":\"pdf\",\"position\":null,\"scroll\":null,\"version\":9});"
        );
    }

    use super::*;

    #[test]
    fn image_document_call_is_json() {
        use crate::viewer::state::ImageView;
        let v = ImageView {
            width: 0,
            height: 0,
            zoom: None,
            x_ratio: 0.0,
            y_ratio: 0.0,
        };
        assert_eq!(
            set_image_document(7, "image/png", Some(v)),
            "window.noriba.setDocument({\"kind\":\"image\",\"mime\":\"image/png\",\"position\":{\"x_ratio\":0.0,\"y_ratio\":0.0,\"zoom\":null},\"scroll\":null,\"version\":7});"
        );
        assert_eq!(
            set_image_document(7, "image/svg+xml", None),
            "window.noriba.setDocument({\"kind\":\"image\",\"mime\":\"image/svg+xml\",\"position\":null,\"scroll\":null,\"version\":7});"
        );
    }

    #[test]
    fn code_document_call_is_json() {
        let js = set_code_document("fn a() {}\n</script>", "rust", true, Some(0.5), Some(7));
        assert_eq!(
            js,
            "window.noriba.setDocument({\"kind\":\"code\",\"text\":\"fn a() {}\\n</script>\",\"language\":\"rust\",\"highlight\":true,\"scroll\":0.5,\"version\":7});"
        );
        assert!(
            set_code_document("", "plaintext", false, None, None)
                .contains("\"scroll\":null,\"version\":null")
        );
    }

    #[test]
    fn document_arguments_are_json_so_any_text_is_safe() {
        let js = set_document(
            "<p>a</p>",
            "a\"b\u{2028}</script>",
            ViewMode::Raw,
            Some(0.25),
            Some(9),
        );
        assert!(js.starts_with("window.noriba.setDocument("), "{js}");
        let arg = js
            .trim_start_matches("window.noriba.setDocument(")
            .trim_end_matches(");");
        let v: serde_json::Value = serde_json::from_str(arg).unwrap();
        assert_eq!(v["raw"], "a\"b\u{2028}</script>");
        assert_eq!(v["mode"], "raw");
        assert_eq!(v["scroll"], 0.25);
        assert_eq!(v["version"], 9);
        let keep = set_document(
            "<p>a</p>",
            "a\"b\u{2028}</script>",
            ViewMode::Preview,
            None,
            None,
        );
        assert!(keep.contains("\"scroll\":null"), "{keep}");
        assert!(keep.contains("\"version\":null"), "{keep}");
    }

    #[test]
    fn status_and_mode_calls() {
        assert_eq!(
            set_mode(ViewMode::Preview),
            "window.noriba.setMode(\"preview\");"
        );
        assert_eq!(set_status(None), "window.noriba.setStatus(\"\");");
        assert_eq!(
            set_status(Some("Not found")),
            "window.noriba.setStatus(\"Not found\");"
        );
        assert_eq!(request_copy(), "window.noriba.requestCopy();");
    }

    #[test]
    fn theme_is_an_object_of_css_variables() {
        let t = PageTheme {
            dark: true,
            vars: vec![("--bg", "#000000".into())],
        };
        assert_eq!(
            set_theme(&t),
            "window.noriba.setTheme({\"--bg\":\"#000000\"});"
        );
    }

    #[test]
    fn navigation_calls_are_json() {
        let js = jump_to(
            5,
            9,
            &JumpTarget::Lines {
                first: 1,
                last: 2,
                text: Some("a\"b</script>".into()),
            },
        );
        let arg: serde_json::Value = serde_json::from_str(
            js.trim_start_matches("window.noriba.jumpTo(")
                .trim_end_matches(");"),
        )
        .unwrap();
        assert_eq!(arg["seq"], 5);
        assert_eq!(arg["version"], 9);
        assert_eq!(arg["target"]["kind"], "lines");
        assert_eq!(arg["target"]["text"], "a\"b</script>");
        let js = find_in_pdf(7, 9, "fox\u{2028}");
        let arg: serde_json::Value = serde_json::from_str(
            js.trim_start_matches("window.noriba.findInPdf(")
                .trim_end_matches(");"),
        )
        .unwrap();
        assert_eq!(arg["query"], "fox\u{2028}");
        assert_eq!(arg["req"], 7);
        assert_eq!(
            request_outline(8, 9),
            "window.noriba.requestOutline({\"req\":8,\"version\":9});"
        );
    }
}
