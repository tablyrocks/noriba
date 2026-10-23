//! `ModalForm::OpenExternal` (Issue #3): the confirmation shown before a link
//! or file leaves the viewer. Constructor, texts and size; the wrapping of
//! the target is `noriba_gallery::target_wrap`, shared with the gallery.

use noriba_gallery::target_wrap::{confirm_height, wrap_modal_target};
use noriba_viewer::link::ExternalKind;

use super::*;

impl Modal {
    pub fn open_external(kind: ExternalKind, target: String) -> Self {
        Self {
            form: ModalForm::OpenExternal { kind, target },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: false,
            focused_ordinal: 0,
        }
    }
}

pub(super) fn title(kind: ExternalKind) -> &'static str {
    match kind {
        ExternalKind::Url => "Open this link?",
        ExternalKind::Folder => "Open this folder?",
        ExternalKind::Image | ExternalKind::File => "Open this file?",
    }
}

fn intro(kind: ExternalKind) -> &'static str {
    match kind {
        ExternalKind::Url => "Your default browser will open:",
        ExternalKind::Folder if cfg!(target_os = "macos") => "Finder will open:",
        ExternalKind::Folder => "File Explorer will open:",
        ExternalKind::Image | ExternalKind::File => "Your default app will open:",
    }
}

/// The intro line, then the whole target wrapped (head + `…` + tail when long).
pub(super) fn body_lines(kind: ExternalKind, target: &str) -> Vec<String> {
    let mut lines = vec![intro(kind).to_string()];
    lines.extend(wrap_modal_target(target));
    lines
}

/// Tall enough for the intro and the wrapped target (at least 200 DIP).
pub(super) fn desired_height(kind: ExternalKind, target: &str) -> f32 {
    confirm_height(body_lines(kind, target).len())
}
