//! The page shell (spec §2, §7.1): embedded files served from memory by the
//! platform's resource handler, with a CSP that allows nothing but the
//! shell's own origin and `data:` images.

pub const WINDOWS_ORIGIN: &str = "https://noriba.viewer/";
pub const MACOS_ORIGIN: &str = "noriba-viewer://app/";

const INDEX: &str = include_str!("../assets/index.html");
const CSS: &[u8] = include_bytes!("../assets/viewer.css");
const JS: &[u8] = include_bytes!("../assets/viewer.js");
const CODE_VIEW_JS: &[u8] = include_bytes!("../assets/code-view.js");
const IMAGE_VIEW_JS: &[u8] = include_bytes!("../assets/image-view.js");
const NAV_JS: &[u8] = include_bytes!("../assets/nav.js");
const HLJS: &[u8] = include_bytes!("../assets/highlight.min.js");
const MERMAID_JS: &[u8] = include_bytes!("../assets/mermaid.min.js");

const PDF_VIEW_JS: &[u8] = include_bytes!("../assets/pdf-view.js");

mod generated {
    include!(concat!(env!("OUT_DIR"), "/pdfjs_assets.rs"));
}
pub use generated::PDFJS_FILE_COUNT;

/// v0.5.8 (spec §2.4): the shell's own origin for scripts, workers and
/// fetches; `'wasm-unsafe-eval'` for pdf.js's image decoders. Nothing else.
pub fn csp(origin: &str) -> String {
    format!(
        "default-src 'none'; script-src {origin} 'wasm-unsafe-eval'; worker-src {origin}; connect-src {origin}; style-src {origin} 'unsafe-inline'; img-src {origin} data:"
    )
}

/// A file of the bundled pdf.js runtime (`pdfjs/<path>` on the page), with
/// its MIME type; `None` for anything not in the generated table.
pub fn pdfjs_asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    let (_, bytes) = generated::PDFJS_ASSETS.iter().find(|(p, _)| *p == path)?;
    Some((bytes, pdfjs_mime(path)))
}

fn pdfjs_mime(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext {
        "mjs" | "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

pub fn shell_asset(path: &str, origin: &str) -> Option<(Vec<u8>, &'static str)> {
    match path {
        "index.html" => Some((
            INDEX.replace("{{CSP}}", &csp(origin)).into_bytes(),
            "text/html; charset=utf-8",
        )),
        "viewer.css" => Some((CSS.to_vec(), "text/css; charset=utf-8")),
        "viewer.js" => Some((JS.to_vec(), "text/javascript; charset=utf-8")),
        "highlight.min.js" => Some((HLJS.to_vec(), "text/javascript; charset=utf-8")),
        "code-view.js" => Some((CODE_VIEW_JS.to_vec(), "text/javascript; charset=utf-8")),
        "image-view.js" => Some((IMAGE_VIEW_JS.to_vec(), "text/javascript; charset=utf-8")),
        "nav.js" => Some((NAV_JS.to_vec(), "text/javascript; charset=utf-8")),
        "pdf-view.js" => Some((PDF_VIEW_JS.to_vec(), "text/javascript; charset=utf-8")),
        "mermaid.min.js" => Some((MERMAID_JS.to_vec(), "text/javascript; charset=utf-8")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_carries_a_csp_for_the_origin() {
        let (bytes, mime) = shell_asset("index.html", WINDOWS_ORIGIN).unwrap();
        let html = String::from_utf8(bytes).unwrap();
        assert_eq!(mime, "text/html; charset=utf-8");
        assert!(html.contains("default-src 'none'"), "{html}");
        assert!(html.contains("script-src https://noriba.viewer/"), "{html}");
        assert!(
            html.contains("img-src https://noriba.viewer/ data:"),
            "{html}"
        );
        assert!(!html.contains("{{CSP}}"));
    }

    #[test]
    fn csp_allows_only_the_shell_origin_plus_workers_and_wasm() {
        let c = csp(MACOS_ORIGIN);
        assert_eq!(
            c,
            "default-src 'none'; script-src noriba-viewer://app/ 'wasm-unsafe-eval'; worker-src noriba-viewer://app/; connect-src noriba-viewer://app/; style-src noriba-viewer://app/ 'unsafe-inline'; img-src noriba-viewer://app/ data:"
        );
        assert!(!c.contains("blob:"), "{c}");
        assert!(!c.contains("https://"), "{c}");
    }

    #[test]
    fn pdfjs_runtime_files_are_served_with_their_mime() {
        for (path, mime) in [
            ("pdf.mjs", "text/javascript; charset=utf-8"),
            ("pdf.worker.mjs", "text/javascript; charset=utf-8"),
            ("cmaps/UniJIS-UTF16-H.bcmap", "application/octet-stream"),
            ("wasm/openjpeg.wasm", "application/wasm"),
            (
                "wasm/openjpeg_nowasm_fallback.js",
                "text/javascript; charset=utf-8",
            ),
            ("images/annotation-note.svg", "image/svg+xml"),
            ("pdf-layers.css", "text/css; charset=utf-8"),
        ] {
            let (bytes, got) = pdfjs_asset(path).unwrap_or_else(|| panic!("{path} missing"));
            assert!(!bytes.is_empty(), "{path}");
            assert_eq!(got, mime, "{path}");
        }
        assert!(pdfjs_asset("../Cargo.toml").is_none());
        assert!(
            pdfjs_asset("wasm/quickjs-eval.wasm").is_none(),
            "PDF scripting is never shipped"
        );
        assert!(pdfjs_asset("pdf.sandbox.mjs").is_none());
    }

    #[test]
    fn the_generated_table_matches_the_asset_folder() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("pdfjs");
        fn count(dir: &std::path::Path) -> usize {
            std::fs::read_dir(dir)
                .unwrap()
                .map(|e| {
                    let p = e.unwrap().path();
                    if p.is_dir() { count(&p) } else { 1 }
                })
                .sum()
        }
        assert_eq!(PDFJS_FILE_COUNT, count(&root));
        // cmaps alone are 169 files.
        const { assert!(PDFJS_FILE_COUNT > 180) };
    }

    #[test]
    fn known_assets_are_served_and_others_are_not() {
        assert_eq!(
            shell_asset("viewer.js", WINDOWS_ORIGIN).unwrap().1,
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            shell_asset("viewer.css", WINDOWS_ORIGIN).unwrap().1,
            "text/css; charset=utf-8"
        );
        assert_eq!(
            shell_asset("code-view.js", WINDOWS_ORIGIN).unwrap().1,
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            shell_asset("nav.js", WINDOWS_ORIGIN).unwrap().1,
            "text/javascript; charset=utf-8"
        );
        assert!(shell_asset("highlight.min.js", WINDOWS_ORIGIN).is_some());
        assert!(shell_asset("../Cargo.toml", WINDOWS_ORIGIN).is_none());
        assert!(shell_asset("LICENSE-highlightjs", WINDOWS_ORIGIN).is_none());
    }

    #[test]
    fn image_view_js_is_served_as_a_script() {
        assert_eq!(
            shell_asset("image-view.js", WINDOWS_ORIGIN).unwrap().1,
            "text/javascript; charset=utf-8"
        );
        assert!(
            shell_asset("index.html", WINDOWS_ORIGIN)
                .map(|(b, _)| String::from_utf8(b).unwrap())
                .unwrap()
                .contains("<script src=\"image-view.js\">")
        );
    }

    #[test]
    fn mermaid_min_js_is_served_as_a_script() {
        let (bytes, mime) = shell_asset("mermaid.min.js", WINDOWS_ORIGIN).unwrap();
        assert_eq!(mime, "text/javascript; charset=utf-8");
        assert!(!bytes.is_empty());
        assert!(shell_asset("LICENSE-mermaid", WINDOWS_ORIGIN).is_none());
    }

    #[test]
    fn mermaid_expansion_styling_and_script_logic() {
        let (css_bytes, _) = shell_asset("viewer.css", WINDOWS_ORIGIN).unwrap();
        let css = String::from_utf8(css_bytes).unwrap();
        assert!(css.contains(".mermaid-diagram.expanded"));
        assert!(css.contains("var(--natural-width"));
        // Never allow `width: auto` on expanded svg, which causes 0px collapse in max-content container.
        assert!(!css.contains(".mermaid-diagram.expanded svg { max-width:none; width:auto;"));

        let (js_bytes, _) = shell_asset("viewer.js", WINDOWS_ORIGIN).unwrap();
        let js = String::from_utf8(js_bytes).unwrap();
        assert!(js.contains("--natural-width"));
        assert!(js.contains("div.classList.toggle('expanded')"));
    }

    #[test]
    fn link_clicks_carry_their_text_and_source() {
        let (js, _) = shell_asset("viewer.js", WINDOWS_ORIGIN).unwrap();
        let js = String::from_utf8(js).unwrap();
        // A Markdown link names its text and source; a PDF link annotation
        // names its source (its URL sits in a data attribute, no href).
        assert!(js.contains("source: 'markdown'"));
        assert!(js.contains("source: 'pdf'"));
        assert!(js.contains("a[data-noriba-url]"));
        // The cut is by code points (a lone surrogate would make the whole
        // message undecodable).
        assert!(js.contains(".trim()).slice(0, 2048).join('')"));
        assert!(js.contains("Array.from(a.textContent"));
        let (pdf, _) = shell_asset("pdf-view.js", WINDOWS_ORIGIN).unwrap();
        let pdf = String::from_utf8(pdf).unwrap();
        assert!(pdf.contains("link.dataset.noribaUrl = url"));
        assert!(pdf.contains("externalLinkEnabled: false"));
    }

    #[test]
    fn markdown_raw_view_highlight_assets() {
        let (js_bytes, _) = shell_asset("viewer.js", WINDOWS_ORIGIN).unwrap();
        let js = String::from_utf8(js_bytes).unwrap();
        assert!(
            js.contains("noribaCode.render($('raw'), raw, 'markdown', true);"),
            "viewer.js should render raw markdown with syntax highlighting"
        );

        let (css_bytes, _) = shell_asset("viewer.css", WINDOWS_ORIGIN).unwrap();
        let css = String::from_utf8(css_bytes).unwrap();
        assert!(
            css.contains("#raw, #code"),
            "viewer.css should unify #raw and #code layout styles"
        );
        assert!(
            css.contains(".hljs-bullet"),
            "viewer.css should include markdown-specific hljs token classes"
        );
    }
}
