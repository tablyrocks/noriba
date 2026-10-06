//! The page origin's resources (spec §7.2): the shell files and images
//! under the shown document's folder, nothing else. Pure; the platform
//! answers its WebView's requests with these.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageResource {
    Shell(String),
    DocAsset(String),
    Unknown,
}

#[derive(Debug)]
pub struct Served {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

/// `origin` ends in `/`. Query and fragment are dropped.
pub fn classify(uri: &str, origin: &str) -> PageResource {
    let Some(rest) = uri.strip_prefix(origin) else {
        return PageResource::Unknown;
    };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    match path.strip_prefix("doc/") {
        Some(rel) if !rel.is_empty() => PageResource::DocAsset(rel.to_string()),
        Some(_) => PageResource::Unknown,
        None => PageResource::Shell(path.to_string()),
    }
}

pub fn serve_shell(path: &str, origin: &str) -> Option<Served> {
    noriba_viewer::shell::shell_asset(path, origin).map(|(bytes, mime)| Served { bytes, mime })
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
        bytes,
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
}
