//! The page origin's resources (spec §7.2): the shell files and images
//! under the shown document's folder, nothing else. Pure; the platform
//! answers its WebView's requests with these.

use std::path::Path;
use std::sync::Arc;

use crate::viewer::state::DocContent;
use crate::viewer::surface::PdfBytes;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageResource {
    Shell(String),
    DocAsset(String),
    /// v0.5.8: `pdf/<version>`, the declared PDF's bytes.
    PdfBytes(u64),
    /// v0.5.26: `image/<version>`, the declared image's bytes.
    ImageBytes(u64),
    Unknown,
}

/// The body of an answer: owned, a bundled file, or the declared PDF
/// (shared with the App's state; no copy until the OS stream is built).
#[derive(Debug)]
pub enum ServedBytes {
    Owned(Vec<u8>),
    Static(&'static [u8]),
    Pdf(Arc<DocContent>),
}

impl ServedBytes {
    pub fn as_slice(&self) -> &[u8] {
        match self {
            ServedBytes::Owned(v) => v,
            ServedBytes::Static(s) => s,
            ServedBytes::Pdf(c) => match &**c {
                DocContent::Pdf { bytes, .. } | DocContent::Image { bytes, .. } => bytes,
                DocContent::Markdown { .. }
                | DocContent::Code { .. }
                | DocContent::Mermaid { .. } => &[],
            },
        }
    }

    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug)]
pub struct Served {
    pub bytes: ServedBytes,
    pub mime: &'static str,
}

/// `origin` ends in `/`. Query and fragment are dropped.
pub fn classify(uri: &str, origin: &str) -> PageResource {
    let Some(rest) = uri.strip_prefix(origin) else {
        return PageResource::Unknown;
    };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    if let Some(v) = path.strip_prefix("pdf/") {
        return match v.parse::<u64>() {
            Ok(v) => PageResource::PdfBytes(v),
            Err(_) => PageResource::Unknown,
        };
    }
    if let Some(v) = path.strip_prefix("image/") {
        return match v.parse::<u64>() {
            Ok(v) => PageResource::ImageBytes(v),
            Err(_) => PageResource::Unknown,
        };
    }
    match path.strip_prefix("doc/") {
        Some(rel) if !rel.is_empty() => PageResource::DocAsset(rel.to_string()),
        Some(_) => PageResource::Unknown,
        None => PageResource::Shell(path.to_string()),
    }
}

pub fn serve_shell(path: &str, origin: &str) -> Option<Served> {
    if let Some(rel) = path.strip_prefix("pdfjs/") {
        let (bytes, mime) = noriba_viewer::shell::pdfjs_asset(rel)?;
        return Some(Served {
            bytes: ServedBytes::Static(bytes),
            mime,
        });
    }
    noriba_viewer::shell::shell_asset(path, origin).map(|(bytes, mime)| Served {
        bytes: ServedBytes::Owned(bytes),
        mime,
    })
}

/// `pdf/<version>` (spec §2.2): only the declared version, from memory.
pub fn serve_pdf(declared: Option<&PdfBytes>, version: u64) -> Result<Served, u16> {
    match declared {
        Some(d) if d.version == version && d.content.is_pdf() => Ok(Served {
            bytes: ServedBytes::Pdf(d.content.clone()),
            mime: "application/pdf",
        }),
        _ => Err(404),
    }
}

/// `image/<version>` (spec §2.4): only the declared version of an image, from memory.
pub fn serve_image(declared: Option<&PdfBytes>, version: u64) -> Result<Served, u16> {
    match declared {
        Some(d) if d.version == version => match &*d.content {
            DocContent::Image { mime, .. } => Ok(Served {
                bytes: ServedBytes::Pdf(d.content.clone()),
                mime,
            }),
            _ => Err(404),
        },
        _ => Err(404),
    }
}

pub fn image_mime(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// Read `rel` (percent-encoded, relative to `doc_dir`); the error is the
/// HTTP status to answer with.
pub fn load_doc_asset(doc_dir: &Path, rel: &str) -> Result<Served, u16> {
    use noriba_viewer::resolve::{AssetError, resolve_asset};
    let full = resolve_asset(doc_dir, rel).map_err(|e| -> u16 {
        match e {
            AssetError::NotAllowedType | AssetError::OutsideDocument => 403,
            AssetError::NotFound => 404,
            AssetError::TooLarge => 413,
        }
    })?;
    let bytes = std::fs::read(&full).map_err(|_| 404_u16)?;
    Ok(Served {
        bytes: ServedBytes::Owned(bytes),
        mime: image_mime(&full),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const O: &str = "https://noriba.viewer/";

    #[test]
    fn shell_and_doc_urls_are_told_apart() {
        assert_eq!(
            classify("https://noriba.viewer/index.html", O),
            PageResource::Shell("index.html".into())
        );
        assert_eq!(
            classify("https://noriba.viewer/viewer.js?x=1#y", O),
            PageResource::Shell("viewer.js".into())
        );
        assert_eq!(
            classify("https://noriba.viewer/doc/img/a%20b.png", O),
            PageResource::DocAsset("img/a%20b.png".into())
        );
        assert_eq!(
            classify("https://example.com/index.html", O),
            PageResource::Unknown
        );
        assert_eq!(
            classify("https://noriba.viewer.evil/index.html", O),
            PageResource::Unknown
        );
    }

    #[test]
    fn doc_assets_are_read_only_inside_the_folder_and_only_images() {
        let tmp = tempfile::tempdir().unwrap();
        let doc = tmp.path().join("doc");
        std::fs::create_dir_all(doc.join("img")).unwrap();
        std::fs::write(doc.join("img").join("a b.png"), b"\x89PNG").unwrap();
        std::fs::write(tmp.path().join("secret.png"), b"x").unwrap();
        std::fs::write(doc.join("notes.txt"), b"x").unwrap();
        let ok = load_doc_asset(&doc, "img/a%20b.png").unwrap();
        assert_eq!(
            (ok.bytes.as_slice(), ok.mime),
            (&b"\x89PNG"[..], "image/png")
        );
        assert_eq!(load_doc_asset(&doc, "../secret.png").unwrap_err(), 403);
        assert_eq!(load_doc_asset(&doc, "notes.txt").unwrap_err(), 403);
        assert_eq!(load_doc_asset(&doc, "img/missing.png").unwrap_err(), 404);
    }

    #[test]
    fn svg_is_served_as_an_image_type() {
        assert_eq!(image_mime(std::path::Path::new("a.SVG")), "image/svg+xml");
        assert_eq!(image_mime(std::path::Path::new("a.jpeg")), "image/jpeg");
    }

    #[test]
    fn classify_pdf_versions() {
        assert_eq!(
            classify("https://noriba.viewer/pdf/12", O),
            PageResource::PdfBytes(12)
        );
        assert_eq!(
            classify("https://noriba.viewer/pdf/12?x=1", O),
            PageResource::PdfBytes(12)
        );
        assert_eq!(
            classify("https://noriba.viewer/pdf/", O),
            PageResource::Unknown
        );
        assert_eq!(
            classify("https://noriba.viewer/pdf/x", O),
            PageResource::Unknown
        );
        assert_eq!(
            classify("https://noriba.viewer/pdfjs/pdf.mjs", O),
            PageResource::Shell("pdfjs/pdf.mjs".into())
        );
    }

    #[test]
    fn the_declared_pdf_version_is_served_and_others_are_refused() {
        use crate::viewer::state::DocContent;
        use crate::viewer::surface::PdfBytes;
        let content = std::sync::Arc::new(DocContent::Pdf {
            bytes: b"%PDF".to_vec(),
            digest: 1,
        });
        let declared = PdfBytes {
            version: 4,
            content: content.clone(),
        };
        let ok = serve_pdf(Some(&declared), 4).unwrap();
        assert_eq!(
            (ok.bytes.as_slice(), ok.mime),
            (&b"%PDF"[..], "application/pdf")
        );
        assert!(
            matches!(ok.bytes, ServedBytes::Pdf(ref c) if std::sync::Arc::ptr_eq(c, &content)),
            "no copy"
        );
        assert_eq!(serve_pdf(Some(&declared), 5).unwrap_err(), 404);
        assert_eq!(serve_pdf(None, 4).unwrap_err(), 404);
    }

    #[test]
    fn classify_image_versions() {
        assert_eq!(
            classify("https://noriba.viewer/image/12", O),
            PageResource::ImageBytes(12)
        );
        assert_eq!(
            classify("https://noriba.viewer/image/", O),
            PageResource::Unknown
        );
        assert_eq!(
            classify("https://noriba.viewer/image/x", O),
            PageResource::Unknown
        );
    }

    #[test]
    fn the_declared_image_version_is_served_with_its_mime_and_others_are_refused() {
        use crate::viewer::state::DocContent;
        use crate::viewer::surface::PdfBytes;
        let content = std::sync::Arc::new(DocContent::Image {
            bytes: b"<svg/>".to_vec(),
            mime: "image/svg+xml",
            digest: 1,
        });
        let declared = PdfBytes {
            version: 4,
            content: content.clone(),
        };
        let ok = serve_image(Some(&declared), 4).unwrap();
        assert_eq!(
            (ok.bytes.as_slice(), ok.mime),
            (&b"<svg/>"[..], "image/svg+xml")
        );
        assert!(
            matches!(ok.bytes, ServedBytes::Pdf(ref c) if std::sync::Arc::ptr_eq(c, &content)),
            "no copy"
        );
        assert_eq!(serve_image(Some(&declared), 5).unwrap_err(), 404);
        assert_eq!(serve_image(None, 4).unwrap_err(), 404);
        assert_eq!(serve_pdf(Some(&declared), 4).unwrap_err(), 404);
        let pdf = PdfBytes {
            version: 4,
            content: std::sync::Arc::new(DocContent::Pdf {
                bytes: b"%PDF".to_vec(),
                digest: 1,
            }),
        };
        assert_eq!(serve_image(Some(&pdf), 4).unwrap_err(), 404);
    }

    #[test]
    fn pdfjs_runtime_files_come_from_the_static_table() {
        let s = serve_shell("pdfjs/pdf.mjs", O).unwrap();
        assert!(matches!(s.bytes, ServedBytes::Static(_)));
        assert_eq!(s.mime, "text/javascript; charset=utf-8");
        assert!(serve_shell("pdfjs/../Cargo.toml", O).is_none());
    }
}
