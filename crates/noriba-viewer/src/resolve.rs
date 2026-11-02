//! Path rules (spec §6.4, §7.2): what may be shown, asset lookup confined
//! to the document folder, WSL path translation and CLI argument
//! absolutisation.

use std::path::{Component, Path, PathBuf};

pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// v0.5.8 (spec D8): PDFs may be larger than Markdown files.
pub const MAX_PDF_BYTES: u64 = 50 * 1024 * 1024;

/// What the viewer can show (spec v0.5.8 §2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Markdown,
    Pdf,
    /// v0.5.13: any other text file (shown with line numbers).
    Code,
    /// v0.5.26: a PNG / JPEG / GIF / WebP / SVG file (shown as an image).
    Image,
    /// v0.5.33: a Mermaid diagram (.mmd / .mermaid file).
    Mermaid,
}

impl DocumentKind {
    pub fn max_bytes(self) -> u64 {
        match self {
            DocumentKind::Markdown
            | DocumentKind::Code
            | DocumentKind::Image
            | DocumentKind::Mermaid => MAX_FILE_BYTES,
            DocumentKind::Pdf => MAX_PDF_BYTES,
        }
    }

    /// Whether a place in the document is a line (Markdown / Code).
    pub fn has_lines(self) -> bool {
        matches!(self, DocumentKind::Markdown | DocumentKind::Code)
    }

    /// Whether a place in the document is a page (PDF).
    pub fn has_pages(self) -> bool {
        self == DocumentKind::Pdf
    }

    /// The name shown in the header and `view status`; an image is named by
    /// its extension (case-insensitive), code by its language.
    pub fn label(self, path: &Path) -> &'static str {
        match self {
            DocumentKind::Markdown => "Markdown",
            DocumentKind::Pdf => "PDF",
            DocumentKind::Code => crate::code::language_for(path).name,
            DocumentKind::Mermaid => "Mermaid",
            DocumentKind::Image => {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                match ext.to_ascii_lowercase().as_str() {
                    "png" => "PNG",
                    "jpg" | "jpeg" => "JPEG",
                    "gif" => "GIF",
                    "webp" => "WebP",
                    _ => "SVG",
                }
            }
        }
    }
}

/// The kind from the extension (case-insensitive): `md` / `markdown` ->
/// Markdown, `pdf` -> PDF, `mmd` / `mermaid` -> Mermaid, an image extension
/// (including `.svg`, which the page shows as an image, never handing it to
/// a default app) -> Image, anything else (including no extension) -> Code.
pub fn document_kind(path: &Path) -> DocumentKind {
    let ext = path.extension().and_then(|e| e.to_str());
    match ext {
        Some(e) if e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown") => {
            DocumentKind::Markdown
        }
        Some(e) if e.eq_ignore_ascii_case("pdf") => DocumentKind::Pdf,
        Some(e) if e.eq_ignore_ascii_case("mmd") || e.eq_ignore_ascii_case("mermaid") => {
            DocumentKind::Mermaid
        }
        Some(e) if IMAGE_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)) => {
            DocumentKind::Image
        }
        _ => DocumentKind::Code,
    }
}
const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "svg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetError {
    NotAllowedType,
    OutsideDocument,
    NotFound,
    TooLarge,
}

pub fn is_markdown(path: &Path) -> bool {
    document_kind(path) == DocumentKind::Markdown
}

pub fn resolve_asset(doc_dir: &Path, url_path: &str) -> Result<PathBuf, AssetError> {
    let decoded = percent_decode(url_path).ok_or(AssetError::OutsideDocument)?;
    let rel = Path::new(&decoded);
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AssetError::OutsideDocument);
    }
    let ext_ok = rel
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)));
    if !ext_ok {
        return Err(AssetError::NotAllowedType);
    }
    let root = doc_dir.canonicalize().map_err(|_| AssetError::NotFound)?;
    let full = doc_dir
        .join(rel)
        .canonicalize()
        .map_err(|_| AssetError::NotFound)?;
    if !full.starts_with(&root) {
        return Err(AssetError::OutsideDocument);
    }
    let len = std::fs::metadata(&full)
        .map_err(|_| AssetError::NotFound)?
        .len();
    if len > MAX_FILE_BYTES {
        return Err(AssetError::TooLarge);
    }
    Ok(full)
}

/// Decode `%XX` escapes as UTF-8; `None` for a malformed escape or invalid UTF-8.
pub fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `/mnt/<d>/...` -> `<D>:\...`; any other absolute path ->
/// `\\wsl.localhost\<distro>\...`; relative paths -> `None`.
pub fn wsl_to_windows(path: &str, distro: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    if let Some(after) = rest.strip_prefix("mnt/") {
        let mut it = after.splitn(2, '/');
        let drive = it.next()?;
        if drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic() {
            let tail = it.next().unwrap_or("").replace('/', "\\");
            return Some(format!("{}:\\{tail}", drive.to_ascii_uppercase()));
        }
    }
    Some(format!(
        r"\\wsl.localhost\{distro}\{}",
        rest.replace('/', "\\")
    ))
}

/// Absolute path for a CLI argument. With `wsl_distro` (running as
/// `noriba-cli.exe` from WSL) an absolute Linux path is translated first.
pub fn absolutize(arg: &str, cwd: &Path, wsl_distro: Option<&str>) -> PathBuf {
    if let Some(distro) = wsl_distro {
        if let Some(win) = wsl_to_windows(arg, distro) {
            return PathBuf::from(win);
        }
        let rel = arg.replace('/', "\\");
        let cwd_str = cwd.to_string_lossy();
        let joined = if cwd_str.ends_with('\\') {
            format!("{cwd_str}{rel}")
        } else {
            format!("{cwd_str}\\{rel}")
        };
        return PathBuf::from(joined);
    }
    let p = Path::new(arg);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn markdown_extensions_ignore_case() {
        assert!(is_markdown(Path::new("a.md")));
        assert!(is_markdown(Path::new("A.MarkDown")));
        assert!(!is_markdown(Path::new("a.txt")));
        assert!(!is_markdown(Path::new("md")));
    }

    #[test]
    fn source_and_unknown_files_are_code_and_images_are_images() {
        for p in ["a.rs", "Cargo.toml", ".gitignore", "Makefile", "a.xyz"] {
            assert_eq!(document_kind(Path::new(p)), DocumentKind::Code, "{p}");
        }
        for p in [
            "a.png", "a.PNG", "a.jpg", "a.JPEG", "a.gif", "a.webp", "a.svg", "a.SVG",
        ] {
            assert_eq!(document_kind(Path::new(p)), DocumentKind::Image, "{p}");
        }
        assert_eq!(DocumentKind::Image.max_bytes(), MAX_FILE_BYTES);
    }

    #[test]
    fn image_kinds_have_no_lines_or_pages_and_a_label() {
        assert!(!DocumentKind::Image.has_lines() && !DocumentKind::Image.has_pages());
        assert!(DocumentKind::Markdown.has_lines() && DocumentKind::Code.has_lines());
        assert!(DocumentKind::Pdf.has_pages() && !DocumentKind::Pdf.has_lines());
        for (p, label) in [
            ("a.png", "PNG"),
            ("a.jpg", "JPEG"),
            ("a.JPEG", "JPEG"),
            ("a.gif", "GIF"),
            ("a.webp", "WebP"),
            ("a.svg", "SVG"),
            ("a.md", "Markdown"),
            ("a.pdf", "PDF"),
            ("a.rs", "Rust"),
        ] {
            assert_eq!(
                document_kind(Path::new(p)).label(Path::new(p)),
                label,
                "{p}"
            );
        }
    }

    #[test]
    fn document_kind_comes_from_the_extension() {
        assert_eq!(document_kind(Path::new("a.md")), DocumentKind::Markdown);
        assert_eq!(
            document_kind(Path::new("A.MarkDown")),
            DocumentKind::Markdown
        );
        assert_eq!(document_kind(Path::new("report.PDF")), DocumentKind::Pdf);
        assert_eq!(document_kind(Path::new("pdf")), DocumentKind::Code);
        assert_eq!(MAX_PDF_BYTES, 50 * 1024 * 1024);
        assert_eq!(MAX_FILE_BYTES, 10 * 1024 * 1024);
    }

    #[test]
    fn mermaid_extension_detection() {
        for p in ["a.mmd", "A.MMD", "diagram.mermaid", "DIAGRAM.MERMAID"] {
            assert_eq!(document_kind(Path::new(p)), DocumentKind::Mermaid, "{p}");
        }
        assert_eq!(
            document_kind(Path::new("a.mmd")).label(Path::new("a.mmd")),
            "Mermaid"
        );
        assert!(!DocumentKind::Mermaid.has_lines());
        assert!(!DocumentKind::Mermaid.has_pages());
        assert_eq!(DocumentKind::Mermaid.max_bytes(), MAX_FILE_BYTES);
    }

    #[test]
    fn asset_inside_the_document_folder_resolves() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("img")).unwrap();
        fs::write(dir.path().join("img").join("a b.png"), b"png").unwrap();
        let p = resolve_asset(dir.path(), "img/a%20b.png").unwrap();
        assert!(p.ends_with("a b.png"));
    }

    #[test]
    fn dot_dot_escape_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let doc = root.path().join("doc");
        fs::create_dir(&doc).unwrap();
        fs::write(root.path().join("secret.png"), b"x").unwrap();
        assert_eq!(
            resolve_asset(&doc, "../secret.png"),
            Err(AssetError::OutsideDocument)
        );
        assert_eq!(
            resolve_asset(&doc, "%2E%2E/secret.png"),
            Err(AssetError::OutsideDocument)
        );
    }

    #[test]
    fn non_image_types_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("x.html"), b"x").unwrap();
        assert_eq!(
            resolve_asset(dir.path(), "x.html"),
            Err(AssetError::NotAllowedType)
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_out_of_the_folder_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let doc = root.path().join("doc");
        fs::create_dir(&doc).unwrap();
        fs::write(root.path().join("s.png"), b"x").unwrap();
        std::os::unix::fs::symlink(root.path().join("s.png"), doc.join("l.png")).unwrap();
        assert_eq!(
            resolve_asset(&doc, "l.png"),
            Err(AssetError::OutsideDocument)
        );
    }

    #[test]
    fn wsl_paths_translate() {
        assert_eq!(
            wsl_to_windows("/mnt/c/Users/u/a.md", "Ubuntu").as_deref(),
            Some(r"C:\Users\u\a.md")
        );
        assert_eq!(
            wsl_to_windows("/home/u/a b.md", "Ubuntu").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu\home\u\a b.md")
        );
        assert_eq!(wsl_to_windows("relative.md", "Ubuntu"), None);
    }

    #[test]
    fn absolutize_joins_relative_args_with_cwd() {
        let cwd = Path::new("/w");
        assert_eq!(
            absolutize("docs/a.md", cwd, None),
            Path::new("/w/docs/a.md")
        );
        assert_eq!(absolutize("/x/a.md", cwd, None), Path::new("/x/a.md"));
    }

    #[cfg(windows)]
    #[test]
    fn absolutize_translates_wsl_absolute_paths_on_windows() {
        let cwd = Path::new(r"\\wsl.localhost\Ubuntu\home\u");
        assert_eq!(
            absolutize("/home/u/a.md", cwd, Some("Ubuntu")),
            Path::new(r"\\wsl.localhost\Ubuntu\home\u\a.md")
        );
        assert_eq!(
            absolutize("a.md", cwd, Some("Ubuntu")),
            Path::new(r"\\wsl.localhost\Ubuntu\home\u\a.md")
        );
    }
}
