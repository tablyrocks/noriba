//! Spec §4 [navigable URLs]: what the page may navigate to. The outermost
//! document is limited to `http`, `https` and `about:blank`; an iframe may
//! also hold `about:srcdoc`, `blob:` and `data:` (pages build frames that
//! way). Everything else (`file:`, `javascript:`, `edge:` / `chrome:`,
//! app schemes such as `mailto:` / `ms-settings:`, `view-source:`) is
//! blocked and reported as a notice.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    TopLevel,
    Frame,
}

pub fn navigation_allowed(uri: &str, frame: FrameKind) -> bool {
    let lower = uri.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower == "about:blank" {
        return true;
    }
    frame == FrameKind::Frame
        && (lower == "about:srcdoc" || lower.starts_with("blob:") || lower.starts_with("data:"))
}
