//! v0.4.20 native modal sheets (macOS, spec §3). `App` declares the modal
//! surfaces it wants through `Window::set_modal_surfaces`; this module
//! keeps them. Headless windows (tests) only record the declaration and
//! answer "not native" unless a test opted in; the AppKit side attaches
//! one sheet per modal on a later main-queue turn (until it does, an
//! AppKit window answers "not native" and `App` draws modals inline).

use std::rc::Rc;
use std::sync::PoisonError;

use noriba_render::Canvas;
use noriba_render::RenderError;
use noriba_render::coretext::CoreTextFontLoader;

use crate::modal_surface::ModalSurfaceSpec;

use super::window::{Inner, Window};

/// What a headless window remembers about the declared modals.
#[derive(Debug, Default)]
pub(crate) struct HeadlessModals {
    /// The last declaration (bottom to top).
    pub(crate) desired: Vec<ModalSurfaceSpec>,
    /// `test_set_headless_native_modals`: answer "native" for a non-empty
    /// declaration.
    pub(crate) native: bool,
    /// A (simulated) creation failure switched the stack to inline until
    /// it empties (spec §6.1).
    pub(crate) fallback: bool,
    /// `test_fail_next_modal_surface`: fail the next creation.
    pub(crate) fail_next: bool,
}

impl Window {
    /// Declare the native modal surfaces `App` wants, bottom to top. Never
    /// calls AppKit synchronously: `App` is borrowed here (spec §3.2).
    pub fn set_modal_surfaces(
        &self,
        specs: Vec<ModalSurfaceSpec>,
        _fonts: Option<Rc<CoreTextFontLoader>>,
    ) {
        match self.inner() {
            Inner::Headless { modals, .. } => {
                let mut m = modals.lock().unwrap_or_else(PoisonError::into_inner);
                if specs.is_empty() {
                    m.fallback = false;
                } else if m.native
                    && specs.len() > m.desired.len()
                    && std::mem::take(&mut m.fail_next)
                {
                    tracing::error!("native modal sheet failed (test); drawing modals inline");
                    m.fallback = true;
                }
                m.desired = specs;
            }
            Inner::AppKit { .. } => {}
        }
    }

    /// Whether the top modal is shown natively: declared, and no creation
    /// failure since the stack was last empty. True from the declaration
    /// on, before the sheet exists (spec §3.2).
    pub fn modal_surface_is_native(&self) -> bool {
        match self.inner() {
            Inner::Headless { modals, .. } => {
                let m = modals.lock().unwrap_or_else(PoisonError::into_inner);
                m.native && !m.desired.is_empty() && !m.fallback
            }
            Inner::AppKit { .. } => false,
        }
    }

    /// Live native surfaces (always 0 headless: nothing is ever created).
    pub fn modal_surface_count(&self) -> usize {
        0
    }

    /// Backing scale of the top sheet (`None` headless / no sheet).
    pub fn modal_surface_scale(&self) -> Option<f32> {
        None
    }

    /// Request a redraw of every sheet (no-op headless).
    pub fn invalidate_modal_surfaces(&self) {}

    /// Draw one frame into the sheet at `index`; `Ok(false)` when it does
    /// not exist (always headless).
    pub fn draw_modal_surface(
        &self,
        _index: usize,
        _f: impl FnOnce(&mut dyn Canvas, (f32, f32)),
    ) -> Result<bool, RenderError> {
        Ok(false)
    }

    /// Test-only: make a headless window answer "native" for a non-empty
    /// declaration.
    #[doc(hidden)]
    pub fn test_set_headless_native_modals(&self, on: bool) {
        if let Inner::Headless { modals, .. } = self.inner() {
            modals.lock().unwrap_or_else(PoisonError::into_inner).native = on;
        }
    }

    /// Test-only: make the next sheet creation on this window fail, to
    /// exercise the inline fallback.
    #[doc(hidden)]
    pub fn test_fail_next_modal_surface(&self) {
        if let Inner::Headless { modals, .. } = self.inner() {
            modals
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .fail_next = true;
        }
    }
}
