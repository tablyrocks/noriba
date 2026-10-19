//! JavaScript that calls the shell's `window.noriba` (viewer.js). Every
//! argument goes through serde_json, so document text can never break
//! out of the call.

use serde_json::json;

use crate::viewer::state::ViewMode;
use crate::viewer::surface::PageTheme;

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
            set_status(Some("見つかりません")),
            "window.noriba.setStatus(\"見つかりません\");"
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
}
