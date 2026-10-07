use std::collections::HashMap;
use std::time::{Duration, Instant};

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
    /// The declaration was made after the App saw every focus event: a
    /// `focus: false` then answers a `GotFocus` (refused or not yet
    /// declared), and the page's focus can be handed back (`declare`).
    pub(super) focus_settled: bool,
    /// We called `MoveFocus` and its `GotFocus` has not arrived yet.
    pub(super) move_focus_pending: bool,
    /// Test evaluations: `None` until the script's result arrives.
    pub(super) evals: HashMap<u64, Option<String>>,
    pub(super) next_eval: u64,
    /// When the page was last reloaded after a crash (see `crash_gives_up`).
    pub(super) crash_reloaded_at: Option<Instant>,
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
            focus_settled: true,
            move_focus_pending: false,
            evals: HashMap::new(),
            next_eval: 1,
            crash_reloaded_at: None,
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
                    // `ready` arrives before the document is pushed again, so
                    // it says nothing about whether the document crashes.
                    self.page_ready = true;
                    self.sync.reset();
                }
                super::send_event(self.hwnd, ViewerEvent::PageMessage(s));
            }
            Internal::ScriptResult { id, json } => {
                self.evals.insert(id, Some(json));
            }
            Internal::ProcessFailed => {
                let now = Instant::now();
                if !matches!(self.phase, Phase::Ready(_)) {
                    // Already given up (or not created): nothing to reload.
                } else if crash_gives_up(self.crash_reloaded_at, now) {
                    self.fail("page process failed again".into(), super::CRASHED);
                } else if let Phase::Ready(wv) = &self.phase {
                    tracing::warn!("viewer page process failed, reloading once");
                    self.crash_reloaded_at = Some(now);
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
                let move_pending = std::mem::take(&mut self.move_focus_pending);
                let still_wanted = self.declared.as_ref().is_some_and(|s| s.focus);
                if focused && on_got_focus(move_pending, still_wanted) == GotFocus::HandBack {
                    // The LostFocus this causes is reported as usual.
                    self.page_has_focus = true;
                    unsafe {
                        let _ =
                            windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(self.hwnd));
                    }
                    return;
                }
                self.page_has_focus = focused;
                if focused {
                    // Until the App has seen this and declared again, a
                    // `focus: false` is only the old declaration (a click
                    // into the page focuses it before the App re-renders).
                    self.focus_settled = false;
                }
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
        // The page is about to go away with keyboard focus: hand it back to
        // the window first (outside any App borrow, like every host call).
        // The focus events are unregistered with the WebView, so the App
        // learns it from `Unavailable` instead.
        if self.page_has_focus {
            unsafe {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(self.hwnd));
            }
        }
        self.phase = Phase::Failed(log);
        self.visible = None;
        self.bounds = None;
        self.page_ready = false;
        self.pointer_inside = false;
        self.focus_applied = None;
        self.page_has_focus = false;
        self.move_focus_pending = false;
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
            self.move_focus_pending = !self.page_has_focus;
        } else if !want_focus {
            // Hand keyboard focus back to the window only while the page
            // still holds it: after a `LostFocus` (the window was
            // deactivated) `SetFocus` would activate it from the background.
            // Besides the declared true -> false change, this also answers
            // a `GotFocus` the App refused (a late one after a terminal
            // switch), once a declaration made after it says `false`.
            let declared_off = self.focus_applied == Some(true) || self.focus_settled;
            if self.page_has_focus && declared_off {
                unsafe {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(self.hwnd));
                }
            }
            self.focus_applied = Some(false);
        }
    }
}

/// A reloaded page gets this long to show its document again before a
/// crash counts as a new one (and earns another reload).
const CRASH_STABLE: Duration = Duration::from_secs(30);

/// Spec 7.4: a crashed page is reloaded once; if it crashes again within
/// `CRASH_STABLE` of that reload (the same document crashing it again) the
/// viewer gives up. The shell's `ready` is no signal here: it is posted
/// before the document is pushed, so it would re-arm the reload forever.
fn crash_gives_up(reloaded_at: Option<Instant>, now: Instant) -> bool {
    reloaded_at.is_some_and(|t| now.saturating_duration_since(t) < CRASH_STABLE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GotFocus {
    /// Tell the App (it decides whether the page may hold focus).
    Report,
    /// Give focus straight back to the window, unreported.
    HandBack,
}

/// What to do with a `GotFocus`. One that answers our own `MoveFocus`
/// (`move_pending`) after `focus: false` was declared (`still_wanted` is
/// false) is late: the user already asked for the terminal again (e.g.
/// Ctrl+Shift+E twice quickly), so reporting it would pull focus back into
/// the page. Every other `GotFocus` (a click) is the user's choice.
pub(super) fn on_got_focus(move_pending: bool, still_wanted: bool) -> GotFocus {
    if move_pending && !still_wanted {
        GotFocus::HandBack
    } else {
        GotFocus::Report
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
    use super::{CRASH_STABLE, crash_gives_up, parse_hex_rgb};
    use std::time::{Duration, Instant};

    #[test]
    fn a_first_crash_reloads_and_a_quick_second_one_gives_up() {
        let t0 = Instant::now();
        assert!(!crash_gives_up(None, t0));
        assert!(crash_gives_up(Some(t0), t0 + Duration::from_secs(2)));
        assert!(crash_gives_up(
            Some(t0),
            t0 + CRASH_STABLE - Duration::from_millis(1)
        ));
    }

    #[test]
    fn a_crash_long_after_the_reload_reloads_again() {
        let t0 = Instant::now();
        assert!(!crash_gives_up(Some(t0), t0 + CRASH_STABLE));
        assert!(!crash_gives_up(Some(t0), t0 + CRASH_STABLE * 4));
    }

    /// Ctrl+Shift+E pressed twice quickly: the `GotFocus` answering the
    /// first `MoveFocus` arrives after `focus: false` was declared. It must
    /// be handed back, not reported (the App would accept it and pull focus
    /// back into the page). Any other `GotFocus` reaches the App.
    #[test]
    fn a_late_answer_to_our_own_move_focus_is_handed_back() {
        use super::{GotFocus, on_got_focus};
        assert_eq!(on_got_focus(true, false), GotFocus::HandBack);
        assert_eq!(on_got_focus(true, true), GotFocus::Report);
        // A click into the page (no MoveFocus pending) is the user's choice.
        assert_eq!(on_got_focus(false, false), GotFocus::Report);
        assert_eq!(on_got_focus(false, true), GotFocus::Report);
    }

    #[test]
    fn hex_colors_parse_and_names_do_not() {
        assert_eq!(parse_hex_rgb("#1e1f29"), Some((0x1e, 0x1f, 0x29)));
        assert_eq!(parse_hex_rgb("red"), None);
        assert_eq!(parse_hex_rgb("#12345"), None);
    }
}
