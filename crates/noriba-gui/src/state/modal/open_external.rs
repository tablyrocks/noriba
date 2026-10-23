//! `ModalForm::OpenExternal` (Issue #3): the confirmation shown before a link
//! or file leaves the viewer. Constructor, texts and size; the wrapping of
//! the target is `noriba_gallery::target_wrap`, shared with the gallery.

use noriba_gallery::target_wrap::{OpenTarget, confirm_height, open_body_lines, open_title};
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

fn open_target(kind: ExternalKind) -> OpenTarget {
    match kind {
        ExternalKind::Url => OpenTarget::Url,
        ExternalKind::Folder => OpenTarget::Folder,
        ExternalKind::Image | ExternalKind::File => OpenTarget::File,
    }
}

pub(super) fn title(kind: ExternalKind) -> &'static str {
    open_title(open_target(kind))
}

/// The intro line, then the whole target wrapped (head + `…` + tail when long).
pub(super) fn body_lines(kind: ExternalKind, target: &str) -> Vec<String> {
    open_body_lines(open_target(kind), cfg!(target_os = "macos"), target)
}

/// Tall enough for the intro and the wrapped target (at least 200 DIP).
pub(super) fn desired_height(kind: ExternalKind, target: &str) -> f32 {
    confirm_height(body_lines(kind, target).len())
}
