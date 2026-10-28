//! #144: the tray status item (menu bar extra) and its popup on macOS (spec §5.2). This file
//! starts with the `Window` contract and the headless recorder; the `NSStatusItem` and the popup
//! panel of AppKit windows are added below it.

use std::sync::PoisonError;

use noriba_gallery::widgets::status_popup::POPUP_WIDTH_DIP;
use noriba_render::{Canvas, RecordingCanvas};

use super::window::{Inner, Window};
use crate::status_item::StatusItemView;

/// The height cap of a headless popup (the stand-in for 70% of the work area).
const HEADLESS_POPUP_MAX_HEIGHT: f32 = 600.0;

/// What a headless window records instead of a status item and a popup panel.
#[derive(Default)]
pub(super) struct HeadlessStatusItem {
    view: Option<StatusItemView>,
    pushes: usize,
    /// The content height of the open popup; `None` while closed.
    popup_height: Option<f32>,
}

impl Window {
    fn with_headless_status_item<R>(
        &self,
        f: impl FnOnce(&mut HeadlessStatusItem) -> R,
    ) -> Option<R> {
        match self.inner() {
            Inner::Headless { status_item, .. } => Some(f(&mut status_item
                .lock()
                .unwrap_or_else(PoisonError::into_inner))),
            Inner::AppKit { .. } => None,
        }
    }

    /// Show `view` in the menu bar; `None` removes the item. The AppKit call is deferred off the
    /// App borrow.
    pub fn set_status_item(&self, view: Option<StatusItemView>) {
        // AppKit windows get their status item with the menu bar host.
        let _ = self.with_headless_status_item(move |s| {
            s.view = view;
            s.pushes += 1;
        });
    }

    /// Open the popup, or resize it when open, for content `content_height_dip` tall; the height
    /// is capped by the work area.
    pub fn show_status_popup(&self, content_height_dip: f32) {
        let _ = self.with_headless_status_item(|s| s.popup_height = Some(content_height_dip));
    }

    pub fn hide_status_popup(&self) {
        let _ = self.with_headless_status_item(|s| s.popup_height = None);
    }

    /// Draw one frame of the open popup: `f` gets its canvas and size in DIPs. `false` when
    /// there is no popup surface.
    pub fn draw_status_popup(&self, f: impl FnOnce(&mut dyn Canvas, (f32, f32))) -> bool {
        // Read the height first: `f` must not run under the recorder lock.
        let Some(Some(height)) = self.with_headless_status_item(|s| s.popup_height) else {
            return false;
        };
        let mut canvas = RecordingCanvas::new(1.0);
        f(
            &mut canvas,
            (POPUP_WIDTH_DIP, height.min(HEADLESS_POPUP_MAX_HEIGHT)),
        );
        true
    }

    /// Test-only: the view last pushed to a headless window.
    #[doc(hidden)]
    pub fn test_status_item(&self) -> Option<StatusItemView> {
        self.with_headless_status_item(|s| s.view.clone()).flatten()
    }

    /// Test-only: how many times `set_status_item` was called on a headless window.
    #[doc(hidden)]
    pub fn test_status_item_pushes(&self) -> usize {
        self.with_headless_status_item(|s| s.pushes).unwrap_or(0)
    }

    /// Test-only: whether a headless window's popup is open.
    #[doc(hidden)]
    pub fn test_status_popup_open(&self) -> bool {
        self.with_headless_status_item(|s| s.popup_height.is_some())
            .unwrap_or(false)
    }
}
