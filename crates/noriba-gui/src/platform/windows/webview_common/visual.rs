//! The page's DirectComposition visual and its geometry, colour and
//! visibility, shared by every visually hosted WebView2.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Graphics::DirectComposition::IDCompositionVisual;
use windows::core::Interface;

/// Hang a new visual for the page under the window's root visual, at the
/// bottom (insertAbove = false, no reference: the bottom child), and hide the
/// page. A failure after the visual was added unhooks it again (the caller
/// then closes the controller): a controller released without `Close()` stays
/// alive until process teardown, which raises the exit exception (spike 2).
///
/// `fail_after_add` is the caller's own test seam (the viewer and the
/// browser each have one): when it returns `true` the attach fails right
/// after the visual was added, to exercise the cleanup below.
pub(in crate::platform::windows) fn hook_visual(
    fail_after_add: impl FnOnce() -> bool,
    composition: &ICoreWebView2CompositionController,
    controller: &ICoreWebView2Controller,
    dcomp: &noriba_render::d2d::Composition,
) -> Result<IDCompositionVisual, String> {
    fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
        move |err| format!("{what}: {err}")
    }
    unsafe {
        let visual = dcomp.device.CreateVisual().map_err(e("CreateVisual"))?;
        let hooked = (|| -> Result<(), String> {
            dcomp
                .root
                .AddVisual(&visual, false, None::<&IDCompositionVisual>)
                .map_err(e("AddVisual"))?;
            if fail_after_add() {
                return Err("injected: attach failed after AddVisual".into());
            }
            composition
                .SetRootVisualTarget(&visual)
                .map_err(e("SetRootVisualTarget"))?;
            controller.SetIsVisible(false).map_err(e("SetIsVisible"))?;
            dcomp.device.Commit().map_err(e("Commit"))?;
            Ok(())
        })();
        if let Err(err) = hooked {
            unhook_visual(composition, &visual, dcomp);
            return Err(err);
        }
        Ok(visual)
    }
}

/// Detach the page's visual: `SetRootVisualTarget(None)`, `RemoveVisual`,
/// `Commit`, in that order.
pub(in crate::platform::windows) fn unhook_visual(
    composition: &ICoreWebView2CompositionController,
    visual: &IDCompositionVisual,
    dcomp: &noriba_render::d2d::Composition,
) {
    unsafe {
        let _ = composition.SetRootVisualTarget(None::<&windows::core::IUnknown>);
        let _ = dcomp.root.RemoveVisual(visual);
        let _ = dcomp.device.Commit();
    }
}

/// Position and clip the page (spike 2: bounds and the visual offset must
/// agree for mouse and IME positions). `px` = (l, t, r, b) client pixels.
/// `who` names the caller in the log ("viewer" / "browser").
pub(in crate::platform::windows) fn set_bounds(
    controller: &ICoreWebView2Controller,
    visual: &IDCompositionVisual,
    dcomp: &noriba_render::d2d::Composition,
    px: (i32, i32, i32, i32),
    scale: f32,
    who: &'static str,
) {
    let (l, t, r, b) = px;
    let (w, h) = ((r - l) as f32, (b - t) as f32);
    let radius = noriba_gallery::widgets::ViewerContainer::BODY_RADIUS_PX * scale;
    unsafe {
        let bounds = windows::Win32::Foundation::RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        };
        if let Err(e) = controller.SetBounds(bounds) {
            tracing::debug!(error = %e, "{who}: SetBounds failed");
        }
        let _ = visual.SetOffsetX2(l as f32);
        let _ = visual.SetOffsetY2(t as f32);
        if let Ok(clip) = dcomp.device.CreateRectangleClip() {
            let _ = clip.SetLeft2(0.0);
            let _ = clip.SetTop2(0.0);
            let _ = clip.SetRight2(w);
            let _ = clip.SetBottom2(h);
            let _ = clip.SetBottomLeftRadiusX2(radius);
            let _ = clip.SetBottomLeftRadiusY2(radius);
            let _ = clip.SetBottomRightRadiusX2(radius);
            let _ = clip.SetBottomRightRadiusY2(radius);
            let _ = visual.SetClip(&clip);
        }
        let _ = dcomp.device.Commit();
    }
}

/// The colour shown before the page paints (and behind it on overscroll).
pub(in crate::platform::windows) fn set_background(
    controller: &ICoreWebView2Controller,
    rgb: (u8, u8, u8),
) {
    if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
        let color = COREWEBVIEW2_COLOR {
            A: 255,
            R: rgb.0,
            G: rgb.1,
            B: rgb.2,
        };
        unsafe {
            let _ = c2.SetDefaultBackgroundColor(color);
        }
    }
}

/// The colour `set_background` left on the controller, read back from it.
pub(in crate::platform::windows) fn default_background(
    controller: &ICoreWebView2Controller,
) -> Option<(u8, u8, u8)> {
    let c2 = controller.cast::<ICoreWebView2Controller2>().ok()?;
    let mut color = COREWEBVIEW2_COLOR::default();
    unsafe { c2.DefaultBackgroundColor(&mut color) }.ok()?;
    Some((color.R, color.G, color.B))
}

pub(in crate::platform::windows) fn set_visible(
    controller: &ICoreWebView2Controller,
    visible: bool,
) {
    if let Err(e) = unsafe { controller.SetIsVisible(visible) } {
        tracing::debug!(error = %e, "SetIsVisible failed");
    }
}
