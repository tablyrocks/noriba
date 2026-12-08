//! v0.4.20 native modal sheets (macOS, spec §3). `App` declares the modal
//! surfaces it wants through `Window::set_modal_surfaces`; this module
//! keeps them. Headless windows (tests) only record the declaration and
//! answer "not native" unless a test opted in. An AppKit window answers
//! "native" from the declaration on and attaches one sheet per modal on a
//! later main-queue turn ([`Window::apply_sheets`]), each with its own
//! `NSWindow`, [`ModalView`], `MetalBackend` and `RedrawScheduler`; a
//! sheet on top of another modal is attached to the sheet below. Nothing
//! native happens while `App` is borrowed, except [`Window::end_all_sheets`]
//! from `App`'s drop (spec §3.4).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, MainThreadOnly, Message};
use objc2_app_kit::{NSBackingStoreType, NSColor, NSWindow, NSWindowStyleMask};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};

use noriba_render::coretext::CoreTextFontLoader;
use noriba_render::metal::MetalBackend;
use noriba_render::{Canvas, RenderBackend, RenderError, RenderFrame};

use crate::modal_surface::{LiveSurface, ModalSurfaceSpec, SurfaceStep, next_surface_step};

use super::event_loop::{ModalView, OffscreenWindow, PendingInput, TerminalView};
use super::geometry::physical_size;
use super::os_state;
use super::redraw::RedrawScheduler;
use super::side_effects::{self, SideEffect};
use super::window::{Inner, Window};

/// Which key-window notification arrived (v0.4.20 spec §3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::enum_variant_names,
    reason = "each name reads as the AppKit notification it stands for"
)]
pub enum KeyNotice {
    MainBecameKey,
    MainResignedKey,
    SheetBecameKey,
    SheetResignedKey,
}

/// What to report to `App` (`Some(focused)`) or `None` to report nothing.
/// Key moving between the main window and its own sheets is not a focus
/// change. `sheet_declared_or_attached`: the main window has a sheet, or
/// one is declared and about to attach. `key_window_is_ours`: read on a
/// later main-queue turn for a sheet's resign (at notification time the
/// new key window is not set yet).
pub fn focus_report(
    notice: KeyNotice,
    sheet_declared_or_attached: bool,
    key_window_is_ours: bool,
) -> Option<bool> {
    match notice {
        KeyNotice::MainBecameKey | KeyNotice::SheetBecameKey => Some(true),
        KeyNotice::MainResignedKey if sheet_declared_or_attached => None,
        KeyNotice::MainResignedKey => Some(false),
        KeyNotice::SheetResignedKey if key_window_is_ours => None,
        KeyNotice::SheetResignedKey => Some(false),
    }
}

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

/// The sheets of one AppKit main window (spec §3). Main thread only;
/// never borrowed across an AppKit call.
#[derive(Default)]
pub(crate) struct SheetHost {
    /// The last declaration (bottom to top).
    desired: Vec<ModalSurfaceSpec>,
    /// The attached sheets (bottom to top), a prefix of `desired` by id.
    live: Vec<Sheet>,
    /// A sheet could not be created: the stack is drawn inline until the
    /// declaration empties (spec §6.1).
    fallback: bool,
    /// The main backend's font loader, declared with the surfaces.
    fonts: Option<Rc<CoreTextFontLoader>>,
    /// An apply is already queued on the main queue.
    apply_queued: bool,
    /// `test_fail_next_modal_surface`: fail the next creation.
    fail_next: bool,
    /// When each declared but not yet drawn sheet was declared (spec
    /// §5.5 open-time measurement; read only by tests).
    open_started: Vec<(u64, Instant)>,
    /// The last sheet's id and its declaration-to-first-frame time.
    last_open: Option<(u64, Duration)>,
}

/// One attached sheet.
struct Sheet {
    id: u64,
    window: Retained<NSWindow>,
    view: Retained<ModalView>,
    backend: MetalBackend,
    size_dip: (f32, f32),
    scale: f32,
}

/// The window at the bottom of `window`'s sheet chain (the main window).
fn root_window(window: &NSWindow) -> Retained<NSWindow> {
    let mut root = window.retain();
    while let Some(parent) = root.sheetParent() {
        root = parent;
    }
    root
}

impl Sheet {
    /// Build the sheet window, its view and Metal backend, then attach it
    /// to `parent`. Runs with no host or sheet-host borrow alive:
    /// `beginSheet:` can call delegates synchronously.
    fn open(
        mtm: MainThreadMarker,
        main: &TerminalView,
        parent: &NSWindow,
        index: usize,
        spec: &ModalSurfaceSpec,
        fonts: Rc<CoreTextFontLoader>,
    ) -> Result<Sheet, String> {
        let size = NSSize::new(f64::from(spec.width_dip), f64::from(spec.height_dip));
        // Titled: a window without a title bar cannot become key (no keys,
        // no IME). AppKit hides the title bar of a sheet (spec §3.3).
        let style = NSWindowStyleMask::Titled;
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), size);
        // The window class follows the parent's (`WindowClass`): tests get
        // `OffscreenWindow` (a pass-through `constrainFrameRect:toScreen:`).
        let offscreen = parent.isKindOfClass(OffscreenWindow::class());
        let window: Retained<NSWindow> = if offscreen {
            // SAFETY: freshly allocated subclass, valid style mask.
            unsafe { OffscreenWindow::new_with(mtm, rect, style, NSBackingStoreType::Buffered) }
                .into_super()
        } else {
            // SAFETY: freshly allocated NSWindow, valid style mask.
            unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    rect,
                    style,
                    NSBackingStoreType::Buffered,
                    false,
                )
            }
        };
        // SAFETY: the window's lifetime is managed by `Sheet`, not by
        // release-on-close.
        unsafe { window.setReleasedWhenClosed(false) };
        let redraw = RedrawScheduler::new();
        let view = ModalView::new(mtm, rect, main, index, redraw);
        window.setContentView(Some(&view));
        window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
        let scale = parent.backingScaleFactor();
        let layer = view.metal_layer();
        layer.setContentsScale(scale);
        // R16: a blank slide-in shows the card colour, not the default
        // window background.
        let (r, g, b) = spec.background_rgb;
        let card = NSColor::colorWithSRGBRed_green_blue_alpha(
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
            1.0,
        );
        window.setBackgroundColor(Some(&card));
        layer.setBackgroundColor(Some(&card.CGColor()));
        let mut backend = MetalBackend::new_with_fonts(layer, fonts)
            .map_err(|e| format!("sheet MetalBackend: {e:?}"))?;
        let (w, h) = physical_size(size.width, size.height, scale);
        backend
            .resize(w, h)
            .map_err(|e| format!("sheet resize: {e:?}"))?;
        backend
            .set_dpi(scale as f32)
            .map_err(|e| format!("sheet dpi: {e:?}"))?;
        view.install_render_callback(mtm);
        window.makeFirstResponder(Some(&view));
        // `beginSheet:` pulls an off-screen root window (the harness's
        // `OffscreenWindow`) onto a screen and places the sheet under its
        // title bar; a sheet's own `setFrameOrigin:` is ignored, but it
        // follows its parent, so the harness moves the root back (R8).
        let root = root_window(parent);
        let root_origin = root.frame().origin;
        parent.beginSheet_completionHandler(&window, None);
        // Recorded for ordering in tests; never suppresses the attach.
        let _ = side_effects::note(SideEffect::SheetAttached { id: spec.id });
        if offscreen {
            // Ruling R4 (as measured): put the harness window back where no
            // screen shows it, taking the sheet along, so a test never puts
            // a window on the user's screens.
            root.setFrameOrigin(root_origin);
        }
        view.request_redraw();
        Ok(Sheet {
            id: spec.id,
            window,
            view,
            backend,
            size_dip: (spec.width_dip, spec.height_dip),
            scale: scale as f32,
        })
    }

    /// End the sheet (`endSheet:` also orders it out; spec §3.4).
    fn close(self, mtm: MainThreadMarker) {
        self.view.clear_render_callback(mtm);
        match self.window.sheetParent() {
            Some(parent) => parent.endSheet(&self.window),
            None => self.window.orderOut(None),
        }
    }
}

impl Window {
    /// Declare the native modal surfaces `App` wants, bottom to top. Never
    /// calls AppKit synchronously: `App` is borrowed here (spec §3.2).
    ///
    /// `App`'s drop is the only caller that passes no font loader, always
    /// with an empty list; no main-queue turn may follow it (tests drop the
    /// harness), so its sheets end at once. A delegate callback that
    /// triggers reaches `TerminalView::dispatch`, which only queues while
    /// the host is borrowed, so nothing re-enters `App`.
    pub fn set_modal_surfaces(
        &self,
        specs: Vec<ModalSurfaceSpec>,
        fonts: Option<Rc<CoreTextFontLoader>>,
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
            Inner::AppKit { .. } => {
                let app_dropping = specs.is_empty() && fonts.is_none();
                self.set_sheets(specs, fonts);
                if app_dropping {
                    self.end_all_sheets();
                }
            }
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
            Inner::AppKit { .. } => self
                .with_sheets(|host| !host.desired.is_empty() && !host.fallback)
                .unwrap_or(false),
        }
    }

    /// Live native surfaces (always 0 headless: nothing is ever created).
    pub fn modal_surface_count(&self) -> usize {
        self.with_sheets(|host| host.live.len()).unwrap_or(0)
    }

    /// Backing scale of the top sheet (`None` headless / no sheet).
    pub fn modal_surface_scale(&self) -> Option<f32> {
        self.with_sheets(|host| host.live.last().map(|s| s.scale))
            .flatten()
    }

    /// Request a redraw of every sheet (no-op headless). Each request is
    /// a coalesced main-queue block, never a synchronous AppKit call.
    pub fn invalidate_modal_surfaces(&self) {
        let views = self
            .with_sheets(|host| host.live.iter().map(|s| s.view.clone()).collect::<Vec<_>>())
            .unwrap_or_default();
        for view in views {
            view.request_redraw();
        }
    }

    /// Draw one frame into the sheet at `index`; `Ok(false)` when it does
    /// not exist (always headless). The sheet host stays borrowed while
    /// drawing: Metal never re-enters AppKit.
    pub fn draw_modal_surface(
        &self,
        index: usize,
        f: impl FnOnce(&mut dyn Canvas, (f32, f32)),
    ) -> Result<bool, RenderError> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Ok(false);
        };
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return Ok(false);
        };
        let Ok(mut host) = sheets.get(mtm).try_borrow_mut() else {
            return Ok(false);
        };
        let Some(sheet) = host.live.get_mut(index) else {
            return Ok(false);
        };
        let (id, size_dip, scale) = (sheet.id, sheet.size_dip, sheet.scale);
        let mut frame = sheet.backend.begin_frame(scale)?;
        f(frame.canvas(), size_dip);
        frame.end_frame()?;
        if let Some(pos) = host.open_started.iter().position(|(i, _)| *i == id) {
            let (_, declared) = host.open_started.swap_remove(pos);
            host.last_open = Some((id, declared.elapsed()));
        }
        Ok(true)
    }

    /// `viewDidChangeBackingProperties` of the sheet at `index` (spec §5.4):
    /// follow its window's backing scale with the layer, the stored scale
    /// and the Metal drawable. The AppKit reads happen before the sheet
    /// host is borrowed; Metal never re-enters AppKit.
    pub(crate) fn on_sheet_backing_changed(&self, index: usize) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return;
        };
        let Some((window, view)) = self
            .with_sheets(|host| {
                host.live
                    .get(index)
                    .map(|s| (s.window.clone(), s.view.clone()))
            })
            .flatten()
        else {
            return;
        };
        let scale = window.backingScaleFactor();
        view.metal_layer().setContentsScale(scale);
        let Ok(mut host) = sheets.get(mtm).try_borrow_mut() else {
            tracing::debug!(index, "sheet backing change skipped: sheet host is busy");
            return;
        };
        let Some(sheet) = host.live.get_mut(index) else {
            return;
        };
        let (w, h) = physical_size(
            f64::from(sheet.size_dip.0),
            f64::from(sheet.size_dip.1),
            scale,
        );
        if let Err(err) = sheet.backend.resize(w, h) {
            tracing::error!(?err, "sheet resize after a backing change");
        }
        if let Err(err) = sheet.backend.set_dpi(scale as f32) {
            tracing::error!(?err, "sheet set_dpi after a backing change");
        }
        sheet.scale = scale as f32;
    }

    /// Whether NSApp's key window is the main window or one of its sheets
    /// (through `os_state`, so tests can override).
    pub(crate) fn key_window_is_ours(&self) -> bool {
        let main = self.terminal_view().and_then(|v| v.window());
        main.into_iter()
            .chain(self.sheet_windows())
            .any(|w| os_state::is_key_window(&w))
    }

    /// The attached sheet windows, bottom to top (empty headless).
    pub fn sheet_windows(&self) -> Vec<Retained<NSWindow>> {
        self.with_sheets(|host| host.live.iter().map(|s| s.window.clone()).collect())
            .unwrap_or_default()
    }

    /// The top sheet's content view, if a sheet is attached.
    pub fn top_sheet_view(&self) -> Option<Retained<ModalView>> {
        self.with_sheets(|host| host.live.last().map(|s| s.view.clone()))
            .flatten()
    }

    /// Run `f` with the AppKit sheet host borrowed (released on return;
    /// `f` must not call AppKit). `None` headless, off the main thread or
    /// while the host is borrowed.
    fn with_sheets<R>(&self, f: impl FnOnce(&SheetHost) -> R) -> Option<R> {
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return None;
        };
        let mtm = MainThreadMarker::new()?;
        let host = sheets.get(mtm).try_borrow().ok()?;
        Some(f(&host))
    }

    /// AppKit: store the declaration and queue one apply on the main
    /// queue; nothing native happens while `App` is borrowed (spec §3.2).
    fn set_sheets(&self, specs: Vec<ModalSurfaceSpec>, fonts: Option<Rc<CoreTextFontLoader>>) {
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::error!("set_modal_surfaces called off the main thread");
            return;
        };
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return;
        };
        let queue_apply = {
            let mut host = sheets.get(mtm).borrow_mut();
            if specs.is_empty() {
                host.fallback = false;
            }
            // F1: a live sheet whose modal is no longer declared (outside the
            // matching prefix) is retired now, before its `endSheet:` runs.
            let keep = host
                .live
                .iter()
                .zip(&specs)
                .take_while(|(s, spec)| s.id == spec.id)
                .count();
            for sheet in &host.live[keep..] {
                sheet.view.retire();
            }
            let now = Instant::now();
            let new_ids: Vec<u64> = specs
                .iter()
                .map(|s| s.id)
                .filter(|id| !host.desired.iter().any(|d| d.id == *id))
                .collect();
            host.open_started
                .retain(|(id, _)| specs.iter().any(|s| s.id == *id));
            host.open_started
                .extend(new_ids.into_iter().map(|id| (id, now)));
            host.desired = specs;
            if fonts.is_some() {
                host.fonts = fonts;
            }
            !std::mem::replace(&mut host.apply_queued, true)
        };
        if queue_apply {
            let window = self.clone();
            DispatchQueue::main().exec_async(move || window.apply_sheets());
        }
    }

    /// Bring the attached sheets in line with the declaration, one step at
    /// a time, with no sheet-host borrow held across an AppKit call. Runs
    /// on its own main-queue turn, outside any host borrow; tells `App`
    /// through `PendingInput::ModalSurfacesChanged` when anything changed.
    pub(crate) fn apply_sheets(&self) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return;
        };
        let sheets: &RefCell<SheetHost> = sheets.get(mtm);
        sheets.borrow_mut().apply_queued = false;
        let main = self.terminal_view();
        let Some((main, main_window)) = main.and_then(|m| m.window().map(|w| (m, w))) else {
            // Nothing to attach to: never leave a "native" declaration
            // drawn nowhere; draw inline and tell `App` if it can hear.
            let main = self.terminal_view();
            sheets.borrow_mut().fallback = true;
            if let Some(main) = main {
                main.dispatch(PendingInput::ModalSurfacesChanged);
            }
            return;
        };
        let mut changed = false;
        loop {
            let step = {
                let host = sheets.borrow();
                let live: Vec<LiveSurface> = host
                    .live
                    .iter()
                    .map(|s| (s.id, s.size_dip.0, s.size_dip.1))
                    .collect();
                next_surface_step(&live, &host.desired, host.fallback)
            };
            let Some(step) = step else {
                break;
            };
            changed = true;
            match step {
                SurfaceStep::DestroyTop => {
                    let sheet = sheets.borrow_mut().live.pop();
                    if let Some(sheet) = sheet {
                        sheet.close(mtm);
                    }
                }
                SurfaceStep::Resize { index, spec } => {
                    // The window and scale are copied out: `setContentSize:`
                    // can call delegates, so no host borrow may be alive.
                    let target = {
                        let host = sheets.borrow();
                        host.live
                            .get(index)
                            .map(|s| (s.window.clone(), s.view.clone(), s.scale))
                    };
                    let Some((window, view, scale)) = target else {
                        // Unreachable today; `continue` would recompute the same step forever.
                        break;
                    };
                    let size = NSSize::new(f64::from(spec.width_dip), f64::from(spec.height_dip));
                    window.setContentSize(size);
                    let (w, h) = physical_size(size.width, size.height, f64::from(scale));
                    let mut host = sheets.borrow_mut();
                    if let Some(sheet) = host.live.get_mut(index) {
                        sheet.size_dip = (spec.width_dip, spec.height_dip);
                        if let Err(err) = sheet.backend.resize(w, h) {
                            tracing::warn!(?err, "sheet resize failed");
                        }
                    }
                    drop(host);
                    view.request_redraw();
                }
                SurfaceStep::Create { index, spec } => {
                    let (parent, fonts, fail) = {
                        let mut host = sheets.borrow_mut();
                        let parent = host
                            .live
                            .last()
                            .map_or_else(|| main_window.clone(), |s| s.window.clone());
                        (
                            parent,
                            host.fonts.clone(),
                            std::mem::take(&mut host.fail_next),
                        )
                    };
                    let result = match (fail, fonts) {
                        (true, _) => Err("test: forced failure".to_string()),
                        (false, None) => Err("no font loader declared".to_string()),
                        (false, Some(fonts)) => {
                            Sheet::open(mtm, &main, &parent, index, &spec, fonts)
                        }
                    };
                    let mut host = sheets.borrow_mut();
                    match result {
                        Ok(sheet) => host.live.push(sheet),
                        Err(err) => {
                            tracing::error!(%err, "native modal sheet failed; drawing modals inline");
                            host.fallback = true;
                        }
                    }
                }
            }
        }
        if changed {
            main.dispatch(PendingInput::ModalSurfacesChanged);
        }
    }

    /// End every sheet at once, top first (`App`'s drop and the test
    /// harness teardown; spec §3.4 / §6.4). Safe while `App` is borrowed:
    /// it calls no `App` code, and a callback it triggers only queues.
    fn end_all_sheets(&self) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return;
        };
        let live: Vec<Sheet> = std::mem::take(&mut sheets.get(mtm).borrow_mut().live);
        for sheet in live.into_iter().rev() {
            sheet.close(mtm);
        }
    }

    /// Test-only: end every attached sheet now (harness teardown).
    #[doc(hidden)]
    pub fn test_end_all_sheets(&self) {
        self.end_all_sheets();
    }

    /// Test-only: the last sheet that drew its first frame, with the time
    /// from its declaration (`set_modal_surfaces`) to that first
    /// successful `draw_modal_surface` (spec §5.5). Taken: a second call
    /// answers `None` until another sheet opens.
    #[doc(hidden)]
    pub fn test_take_last_sheet_open_time(&self) -> Option<(u64, Duration)> {
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return None;
        };
        let mtm = MainThreadMarker::new()?;
        sheets.get(mtm).try_borrow_mut().ok()?.last_open.take()
    }

    /// Test-only: frames presented by the sheet at `index`, if attached.
    #[doc(hidden)]
    pub fn test_modal_present_count(&self, index: usize) -> Option<u64> {
        self.with_sheets(|host| host.live.get(index).map(|s| s.backend.present_count()))
            .flatten()
    }

    /// Test-only: overwrite the stored backing scale of the sheet at
    /// `index` (a stale scale, as after a move to another screen).
    #[doc(hidden)]
    pub fn test_set_modal_surface_scale(&self, index: usize, scale: f32) {
        let Inner::AppKit { sheets, .. } = self.inner() else {
            return;
        };
        if let Some(mtm) = MainThreadMarker::new()
            && let Some(sheet) = sheets.get(mtm).borrow_mut().live.get_mut(index)
        {
            sheet.scale = scale;
        }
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
        match self.inner() {
            Inner::Headless { modals, .. } => {
                modals
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .fail_next = true;
            }
            Inner::AppKit { sheets, .. } => {
                if let Some(mtm) = MainThreadMarker::new() {
                    sheets.get(mtm).borrow_mut().fail_next = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod focus_tests {
    use super::{KeyNotice::*, focus_report};

    #[test]
    fn main_becoming_key_is_focus() {
        assert_eq!(focus_report(MainBecameKey, false, true), Some(true));
    }

    #[test]
    fn main_resigning_to_its_own_sheet_is_not_a_focus_change() {
        assert_eq!(focus_report(MainResignedKey, true, false), None);
    }

    #[test]
    fn main_resigning_without_a_sheet_is_a_focus_loss() {
        assert_eq!(focus_report(MainResignedKey, false, false), Some(false));
    }

    #[test]
    fn a_sheet_becoming_key_is_focus() {
        assert_eq!(focus_report(SheetBecameKey, true, true), Some(true));
    }

    #[test]
    fn a_sheet_resigning_is_decided_by_the_later_key_window() {
        assert_eq!(focus_report(SheetResignedKey, true, true), None);
        assert_eq!(focus_report(SheetResignedKey, true, false), Some(false));
    }
}
