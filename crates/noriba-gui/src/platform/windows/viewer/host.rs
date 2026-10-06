use std::collections::HashMap;

use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{HCURSOR, SetCursor};

use super::webview::WebView;
use super::{Internal, ViewerEvent, ViewerHostConfig};
use crate::viewer::mouse::{ViewerMouse, ViewerMouseKind};
use crate::viewer::page_sync::PageSync;
use crate::viewer::surface::ViewerSurfaceSpec;

pub(super) enum Phase {
    Idle,
    Creating,
    Ready(Box<WebView>),
    Failed(String),
}

pub(super) struct ViewerHost {
    pub(super) hwnd: HWND,
    pub(super) cfg: ViewerHostConfig,
    pub(super) phase: Phase,
    pub(super) declared: Option<ViewerSurfaceSpec>,
    /// What `SetIsVisible` last received.
    pub(super) visible: Option<bool>,
    /// The client-pixel rect `SetBounds` last received.
    pub(super) bounds: Option<(i32, i32, i32, i32)>,
    /// The `--bg` value the WebView's default background was last set from.
    pub(super) background: Option<String>,
    /// The window is minimized (the WebView stops rendering).
    pub(super) minimized: bool,
    /// The environment between its creation and the controller's.
    pub(super) pending_env: Option<ICoreWebView2Environment>,
    /// The shell page posted `ready` since its last navigation.
    pub(super) page_ready: bool,
    /// What the page already has (theme, document, mode, ...).
    pub(super) sync: PageSync,
    /// The cursor the page last asked for (`CursorChanged`).
    pub(super) cursor: Option<HCURSOR>,
    /// A `Move` reached the page and no `Leave` has followed it.
    pub(super) pointer_inside: bool,
    /// The declared `focus` last applied to real focus (`MoveFocus` /
    /// `SetFocus`); `None` before the first one.
    pub(super) focus_applied: Option<bool>,
    /// The page holds real focus (`GotFocus` since the last `LostFocus`).
    pub(super) page_has_focus: bool,
    /// Test evaluations: `None` until the script's result arrives.
    pub(super) evals: HashMap<u64, Option<String>>,
    pub(super) next_eval: u64,
    /// The page was reloaded after a crash and has not been ready since.
    pub(super) reloaded_after_crash: bool,
}

impl ViewerHost {
    pub(super) fn new(hwnd: HWND, cfg: ViewerHostConfig) -> Self {
        Self {
            hwnd,
            cfg,
            phase: Phase::Idle,
            declared: None,
            visible: None,
            bounds: None,
            background: None,
            minimized: false,
            pending_env: None,
            page_ready: false,
            sync: PageSync::default(),
            cursor: None,
            pointer_inside: false,
            focus_applied: None,
            page_has_focus: false,
            evals: HashMap::new(),
            next_eval: 1,
            reloaded_after_crash: false,
        }
    }

    /// The environment of the ready WebView (resource responses).
    pub(super) fn environment(&self) -> Option<ICoreWebView2Environment> {
        match &self.phase {
            Phase::Ready(wv) => Some(wv.env.clone()),
            _ => None,
        }
    }

    /// A ready page is on screen and can take pointer input.
    pub(super) fn page_shown(&self) -> bool {
        matches!(self.phase, Phase::Ready(_)) && self.visible == Some(true) && self.page_ready
    }

    /// Forward one pointer event to the page, relative to its bounds.
    pub(super) fn send_mouse(&mut self, ev: &ViewerMouse) {
        let (Phase::Ready(wv), Some((l, t, _, _))) = (&self.phase, self.bounds) else {
            return;
        };
        super::input::send(self.hwnd, &wv.composition, (l, t), ev);
        match ev.kind {
            ViewerMouseKind::Move => self.pointer_inside = true,
            ViewerMouseKind::Leave => self.pointer_inside = false,
            _ => {}
        }
    }

    /// Test-only: run `js` in the page; its result is kept under the id.
    pub(super) fn eval_start(&mut self, js: &str) -> Option<u64> {
        let Phase::Ready(wv) = &self.phase else {
            return None;
        };
        let id = self.next_eval;
        self.next_eval += 1;
        self.evals.insert(id, None);
        wv.execute(js, Some(id));
        Some(id)
    }

    pub(super) fn on_internal(&mut self, item: Internal) {
        match item {
            Internal::EnvironmentCreated(Ok(env)) => {
                if let Err(e) = WebView::create_controller(self.hwnd, &env) {
                    self.fail(e, super::CREATE_FAILED);
                } else {
                    self.pending_env = Some(env);
                }
            }
            Internal::EnvironmentCreated(Err(e)) | Internal::ControllerCreated(Err(e)) => {
                self.fail(e, super::CREATE_FAILED)
            }
            Internal::ControllerCreated(Ok(cc)) => {
                let Some(env) = self.pending_env.take() else {
                    return self.fail(
                        "controller without an environment".into(),
                        super::CREATE_FAILED,
                    );
                };
                match WebView::attach(self.hwnd, env, cc, &self.cfg.composition) {
                    Ok(wv) => {
                        self.page_ready = false;
                        self.sync.reset();
                        wv.navigate_shell();
                        self.phase = Phase::Ready(Box::new(wv));
                        super::send_event(self.hwnd, ViewerEvent::Created);
                    }
                    Err(e) => self.fail(e, super::CREATE_FAILED),
                }
            }
            Internal::WebMessage(s) => {
                if let Ok(noriba_viewer::protocol::PageMessage::Ready) =
                    noriba_viewer::protocol::decode_page_message(&s)
                {
                    self.page_ready = true;
                    self.reloaded_after_crash = false;
                    self.sync.reset();
                }
                super::send_event(self.hwnd, ViewerEvent::PageMessage(s));
            }
            Internal::ScriptResult { id, json } => {
                self.evals.insert(id, Some(json));
            }
            Internal::ProcessFailed => {
                if !matches!(self.phase, Phase::Ready(_)) {
                    // Already given up (or not created): nothing to reload.
                } else if self.reloaded_after_crash {
                    self.fail("page process failed again".into(), super::CRASHED);
                } else if let Phase::Ready(wv) = &self.phase {
                    tracing::warn!("viewer page process failed, reloading once");
                    self.reloaded_after_crash = true;
                    self.page_ready = false;
                    self.sync.reset();
                    wv.navigate_shell();
                }
            }
            Internal::BrowserFailed => {
                if matches!(self.phase, Phase::Ready(_)) {
                    self.fail("browser process exited".into(), super::CRASHED);
                }
            }
            Internal::PageFocus(focused) => {
                self.page_has_focus = focused;
                super::send_event(self.hwnd, ViewerEvent::Focus(focused));
            }
            Internal::Cursor(hc) => {
                self.cursor = Some(hc);
                if self.pointer_inside {
                    unsafe {
                        let _ = SetCursor(Some(hc));
                    }
                }
            }
        }
    }

    /// Give up on the WebView: `log` is for the log (and the test seam),
    /// `shown` is what the body says. Replacing a ready phase drops (and so
    /// closes) its WebView.
    fn fail(&mut self, log: String, shown: &str) {
        tracing::warn!(error = %log, "viewer WebView2 unavailable");
        self.phase = Phase::Failed(log);
        self.visible = None;
        self.bounds = None;
        self.page_ready = false;
        self.pointer_inside = false;
        self.focus_applied = None;
        self.page_has_focus = false;
        super::send_event(self.hwnd, ViewerEvent::Unavailable(shown.to_string()));
    }

    /// Start creating on the first visible declaration; apply visibility.
    pub(super) fn apply(&mut self) {
        let want = !self.minimized && self.declared.as_ref().is_some_and(|s| s.visible);
        if matches!(self.phase, Phase::Idle) && want {
            match super::test_seams::take_injected_failure(self.hwnd) {
                Some(super::ViewerFailure::RuntimeMissing) => {
                    return self.fail("injected: runtime missing".into(), super::RUNTIME_MISSING);
                }
                Some(super::ViewerFailure::CreateFailed) => {
                    return self.fail("injected: create failed".into(), super::CREATE_FAILED);
                }
                None => {}
            }
            if !WebView::runtime_available() {
                return self.fail("WebView2 Runtime not found".into(), super::RUNTIME_MISSING);
            }
            self.phase = Phase::Creating;
            if let Err(e) = super::ensure_com()
                .and_then(|()| WebView::create_environment(self.hwnd, &self.cfg.data_dir))
            {
                self.fail(e, super::CREATE_FAILED);
            }
            return;
        }
        let Phase::Ready(wv) = &mut self.phase else {
            return;
        };
        if let Some(spec) = &self.declared {
            let px = crate::viewer::surface::body_rect_px(spec.body_rect_dip, spec.scale);
            if self.bounds != Some(px) {
                wv.set_bounds(px, spec.scale);
                self.bounds = Some(px);
            }
            let bg = spec
                .theme
                .vars
                .iter()
                .find(|(k, _)| *k == "--bg")
                .map(|(_, v)| v.clone());
            if bg != self.background {
                if let Some(rgb) = bg.as_deref().and_then(parse_hex_rgb) {
                    wv.set_background(rgb);
                }
                self.background = bg;
            }
        }
        if self.visible != Some(want) {
            wv.set_visible(want);
            self.visible = Some(want);
        }
        if self.page_ready
            && let Some(spec) = self.declared.as_ref().filter(|s| s.visible)
        {
            for js in self.sync.plan(spec) {
                wv.execute(&js, None);
            }
        }
        // The declared focus becomes real focus, once per change. A
        // `GotFocus` / `LostFocus` only reaches the App (which then
        // declares the same value), so it never starts a loop.
        let want_focus = self.visible == Some(true)
            && self.page_ready
            && self.declared.as_ref().is_some_and(|s| s.focus);
        if want_focus && self.focus_applied != Some(true) {
            wv.move_focus();
            self.focus_applied = Some(true);
        } else if !want_focus && self.focus_applied == Some(true) {
            // Hand keyboard focus back to the window only while the page
            // still holds it: after a `LostFocus` (the window was
            // deactivated) `SetFocus` would activate it from the background.
            if self.page_has_focus {
                unsafe {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(self.hwnd));
                }
            }
            self.focus_applied = Some(false);
        }
    }
}

/// `#rrggbb` (the shape `viewer::surface::css_hex` produces).
fn parse_hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some((p(0)?, p(2)?, p(4)?))
}

#[cfg(test)]
mod tests {
    use super::parse_hex_rgb;

    #[test]
    fn hex_colors_parse_and_names_do_not() {
        assert_eq!(parse_hex_rgb("#1e1f29"), Some((0x1e, 0x1f, 0x29)));
        assert_eq!(parse_hex_rgb("red"), None);
        assert_eq!(parse_hex_rgb("#12345"), None);
    }
}
