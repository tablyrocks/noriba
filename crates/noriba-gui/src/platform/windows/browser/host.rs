//! `BrowserHost`: one environment and one WebView per terminal for a window.
//! It applies the App's latest declaration and queued commands (from the
//! window's `BrowserSlot`) and turns callback results into App-facing events.
//! Only the declared terminal's view is shown; the others are hidden.

use std::collections::HashMap;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Environment,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::SetCursor;

use super::view::BrowserView;
use super::{BrowserHostConfig, Internal, ProcessKind};
use crate::browser::event::{BrowserCommand, BrowserEvent};
use crate::browser::focus::{BrowserGotFocus, browser_got_focus};
use crate::browser::surface::BrowserSurfaceSpec;
use crate::state::ids::TerminalId;
use crate::viewer::mouse::{ViewerMouse, ViewerMouseKind};

pub(super) enum ViewSlot {
    /// Waiting for the environment (`requested` false) or the controller.
    Creating {
        generation: u64,
        url: String,
        requested: bool,
    },
    Ready(Box<BrowserView>),
}

/// The controller made only to clear the profile when no page is open: never
/// shown, closed once the clear finished (or the host goes away).
enum Throwaway {
    Idle,
    /// Asked for, not made yet.
    Creating,
    /// The controller and the removers of its deny-only guards.
    Clearing(
        webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CompositionController,
        Vec<Box<dyn FnOnce()>>,
    ),
}

impl Drop for Throwaway {
    fn drop(&mut self) {
        if let Throwaway::Clearing(cc, guards) = self {
            // Guards come off before the controller closes (as for a view).
            for remove in std::mem::take(guards) {
                remove();
            }
            crate::platform::windows::webview_common::close_unattached(cc, "browser");
        }
    }
}

/// A closed view whose controller stays open (hidden, detached) until every
/// profile clear started through it has completed: WebView2 never calls the
/// completion of a clear whose controller was closed.
struct ParkedView {
    controller: ICoreWebView2Controller,
    /// The guard registrations, kept (deny-only) while parked and removed just
    /// before the controller is closed.
    guards: Vec<Box<dyn FnOnce()>>,
    /// Ids of this view's clears not completed yet.
    waiting: std::collections::BTreeSet<u64>,
}

impl Drop for ParkedView {
    fn drop(&mut self) {
        for remove in std::mem::take(&mut self.guards) {
            remove();
        }
        if let Err(e) = unsafe { self.controller.Close() } {
            tracing::debug!(error = %e, "browser: closing a parked controller failed");
        }
    }
}

pub(super) struct BrowserHost {
    /// First, so the views close before the environment is released.
    pub(super) views: HashMap<TerminalId, ViewSlot>,
    /// Right after `views`: closed before the environment is released too.
    parked: Vec<ParkedView>,
    env: Option<ICoreWebView2Environment>,
    env_requested: bool,
    hwnd: HWND,
    cfg: BrowserHostConfig,
    /// Why no browser can be made any more (the body shows it); set once.
    unavailable: Option<String>,
    pub(super) minimized: bool,
    declared: Option<BrowserSurfaceSpec>,
    /// Pages that must not be made again from the declaration still in the
    /// slot: one whose view was closed (the App's next frame stops declaring
    /// it) or whose browser process died. A newer generation or a `Reload`
    /// makes it again.
    suppressed: Vec<(TerminalId, u64)>,
    evals: HashMap<u64, Option<String>>,
    next_eval: u64,
    /// Times focus was handed back to the window (tests read it).
    handbacks: u32,
    /// The declaration in hand was made after the App saw every focus
    /// report. A `GotFocus` clears it: until the App has drawn again, a
    /// `focus: false` is only the old declaration (a click into the page
    /// focuses it before the App re-renders), not a request to hand back.
    pub(super) focus_settled: bool,
    /// A confirmed "Clear browser data" has not been started yet. It is
    /// cleared when the throwaway controller is launched (or a clear starts
    /// through a ready view) and kept only while a view (or the environment)
    /// is being made, so the profile is cleared before any page can load with
    /// the old cookies. A second request that arrives during the throwaway is
    /// dropped if the throwaway fails; the single "Couldn't clear browser
    /// data" notice covers it.
    clear_pending: bool,
    /// The profile clears started and not completed yet, by unique id (every
    /// `ClearVia`). A view made while any is running holds its first page.
    clears: super::profile::ClearLedger,
    /// Declared after `env`, so dropped after it: harmless (it only holds a
    /// controller, closed in `Drop`), unlike the views' first-in-the-struct rule.
    throwaway: Throwaway,
}

impl BrowserHost {
    pub(super) fn new(hwnd: HWND, cfg: BrowserHostConfig) -> Self {
        // Folders a clear renamed away and an exit or error kept: gone now.
        super::profile::sweep_tombstones_in_background(hwnd, cfg.data_dir.clone(), false);
        Self {
            views: HashMap::new(),
            parked: Vec::new(),
            env: None,
            env_requested: false,
            hwnd,
            cfg,
            unavailable: None,
            minimized: false,
            declared: None,
            suppressed: Vec::new(),
            evals: HashMap::new(),
            next_eval: 1,
            handbacks: 0,
            focus_settled: true,
            clear_pending: false,
            clears: super::profile::ClearLedger::default(),
            throwaway: Throwaway::Idle,
        }
    }

    pub(super) fn clears_in_flight(&self) -> usize {
        self.clears.len()
    }

    /// The page address each parked controller shows now (tests).
    pub(super) fn parked_sources(&self) -> Vec<String> {
        self.parked
            .iter()
            .map(|p| {
                let mut src = windows::core::PWSTR::null();
                unsafe { p.controller.CoreWebView2().and_then(|w| w.Source(&mut src)) }
                    .map(|()| webview2_com::take_pwstr(src))
                    .unwrap_or_default()
            })
            .collect()
    }

    /// Closed views whose controllers wait for their clears (tests read it).
    pub(super) fn parked_views(&self) -> usize {
        self.parked.len()
    }

    /// Start a profile clear through `webview`. `make` builds the `ClearVia`
    /// from the clear's unique id; the id is counted until its completion.
    fn begin_clear(
        &mut self,
        webview: &ICoreWebView2,
        make: impl FnOnce(u64) -> super::profile::ClearVia,
    ) -> u64 {
        let id = self.clears.begin();
        super::profile::start_clear(self.hwnd, webview, make(id));
        id
    }

    /// Remove the view of `tid`. A clear started through it can only complete
    /// while its controller lives, so a view with clears still running is
    /// parked (hidden, detached) until each of its own completions arrived.
    fn remove_view(&mut self, tid: TerminalId) {
        let Some(ViewSlot::Ready(mut v)) = self.views.remove(&tid) else {
            return;
        };
        // The page is about to go away with keyboard focus: hand it back
        // first (like `fail`). A GotFocus whose `PageFocus` is still queued
        // would otherwise leave the focus in a hidden, parked controller, so
        // the view the App declared focused counts too.
        let declared_focus = self
            .declared
            .as_ref()
            .is_some_and(|s| s.terminal == tid && s.focus);
        if v.page_has_focus || declared_focus {
            self.hand_focus_back();
        }
        let waiting: std::collections::BTreeSet<u64> = v
            .clears
            .iter()
            .copied()
            .filter(|id| self.clears.contains(*id))
            .collect();
        if waiting.is_empty() {
            return;
        }
        if let Some((controller, guards)) = v.park() {
            self.parked.push(ParkedView {
                controller,
                guards,
                waiting,
            });
        }
    }

    pub(super) fn clear_pending(&self) -> bool {
        self.clear_pending
    }

    pub(super) fn handbacks(&self) -> u32 {
        self.handbacks
    }

    pub(super) fn is_unavailable(&self) -> bool {
        self.unavailable.is_some()
    }

    pub(super) fn is_creating(&self) -> bool {
        self.unavailable.is_none()
            && (self.env_requested && self.env.is_none()
                || matches!(self.throwaway, Throwaway::Creating)
                || self.views.values().any(|v| {
                    matches!(
                        v,
                        ViewSlot::Creating {
                            requested: true,
                            ..
                        }
                    )
                }))
    }

    fn ready(&self, tid: TerminalId) -> Option<&BrowserView> {
        match self.views.get(&tid) {
            Some(ViewSlot::Ready(v)) => Some(v),
            _ => None,
        }
    }

    fn ready_mut(&mut self, tid: TerminalId) -> Option<&mut BrowserView> {
        match self.views.get_mut(&tid) {
            Some(ViewSlot::Ready(v)) => Some(v),
            _ => None,
        }
    }

    /// The declared terminal's ready view.
    fn shown_view(&self) -> Option<&BrowserView> {
        self.ready(self.declared.as_ref()?.terminal)
    }

    pub(super) fn page_shown(&self) -> bool {
        self.shown_view().is_some_and(|v| v.visible == Some(true))
    }

    pub(super) fn page_cursor(&self) -> Option<windows::Win32::UI::WindowsAndMessaging::HCURSOR> {
        self.shown_view()?.cursor
    }

    /// Forward one pointer event to the shown page, relative to its bounds.
    /// A press is the user's action for the focus that follows it.
    pub(super) fn send_mouse(&mut self, ev: &ViewerMouse) {
        let Some(tid) = self.declared.as_ref().map(|s| s.terminal) else {
            return;
        };
        let hwnd = self.hwnd;
        let Some(view) = self.ready_mut(tid) else {
            return;
        };
        let Some((l, t, _, _)) = view.bounds else {
            return;
        };
        if matches!(
            ev.kind,
            ViewerMouseKind::Down(_) | ViewerMouseKind::DoubleClick(_)
        ) {
            view.note_user_action();
        }
        crate::platform::windows::webview_common::input::send_with_leave_tracking(
            hwnd,
            &view.composition,
            (l, t),
            ev,
            "browser",
        );
        match ev.kind {
            ViewerMouseKind::Move => view.pointer_inside = true,
            ViewerMouseKind::Leave => view.pointer_inside = false,
            _ => {}
        }
    }

    /// Test-only: run `js` in `tid`'s page; its result is kept under the id.
    pub(super) fn eval_start(&mut self, tid: TerminalId, js: &str) -> Option<u64> {
        let id = self.next_eval;
        let view = self.ready(tid)?;
        view.execute(js, Some(id));
        self.next_eval += 1;
        self.evals.insert(id, None);
        Some(id)
    }

    pub(super) fn eval_result(&self, id: u64) -> Option<String> {
        self.evals.get(&id).cloned().flatten()
    }

    fn event(&self, tid: TerminalId, generation: u64, ev: BrowserEvent) {
        super::send_event(self.hwnd, tid, generation, ev);
    }

    /// Hand keyboard focus back to the window (the page that has it is about
    /// to go away or must not keep it).
    fn hand_focus_back(&mut self) {
        self.handbacks += 1;
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    pub(super) fn on_internal(&mut self, item: Internal) {
        match item {
            Internal::EnvironmentCreated(Ok(env)) => {
                self.env = Some(env);
                self.progress_creation();
            }
            Internal::EnvironmentCreated(Err(e)) => {
                self.env_requested = false;
                self.fail_declared(e, super::CREATE_FAILED);
            }
            Internal::ControllerCreated(tid, Ok(cc)) if tid == super::THROWAWAY_TID => {
                self.on_throwaway(cc)
            }
            Internal::ControllerCreated(tid, Err(e)) if tid == super::THROWAWAY_TID => {
                self.throwaway = Throwaway::Idle;
                self.clear_pending = false;
                super::report_clear_failure(
                    self.hwnd,
                    format!("could not create a controller: {e}"),
                );
            }
            Internal::ClearCompleted(via, result) => {
                if let Some((via, result)) = super::test_seams::held_clear(self.hwnd, via, result) {
                    self.on_clear_completed(via, result);
                }
            }
            Internal::ControllerCreated(tid, Ok(cc)) => self.on_controller(tid, cc),
            Internal::ControllerCreated(tid, Err(e)) => {
                if let Some(ViewSlot::Creating { generation, .. }) = self.views.get(&tid) {
                    let generation = *generation;
                    self.fail(tid, generation, e, super::CREATE_FAILED);
                }
            }
            Internal::ScriptResult { id, json } => {
                self.evals.insert(id, Some(json));
            }
            Internal::Cursor(tid, hc) => {
                let declared = self.declared.as_ref().map(|s| s.terminal);
                if let Some(view) = self.ready_mut(tid) {
                    view.cursor = Some(hc);
                    if view.pointer_inside && declared == Some(tid) {
                        unsafe {
                            let _ = SetCursor(Some(hc));
                        }
                    }
                }
            }
            Internal::PageFocus(tid, focused) => self.on_page_focus(tid, focused),
            Internal::ProcessFailed(tid, kind) => self.on_process_failed(tid, kind),
        }
    }

    fn on_controller(
        &mut self,
        tid: TerminalId,
        cc: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CompositionController,
    ) {
        let Some(ViewSlot::Creating {
            generation, url, ..
        }) = self.views.get(&tid)
        else {
            // Closed (or failed) while it was being made.
            return crate::platform::windows::webview_common::close_unattached(&cc, "browser");
        };
        let (generation, url) = (*generation, url.clone());
        match BrowserView::attach(self.hwnd, tid, cc, &self.cfg.composition, generation) {
            Ok(mut view) => {
                // Any clear started and not completed (a throwaway, a ready
                // view's, one whose view is closed) holds this first page.
                let clearing = !self.clears.is_empty();
                if std::mem::take(&mut self.clear_pending) || clearing {
                    // The profile is cleared before this page's first load.
                    view.pending_url = Some(url);
                    let webview = view.webview.clone();
                    let id = self.begin_clear(&webview, super::profile::ClearVia::FirstLoad);
                    view.clears.push(id);
                } else {
                    view.navigate(&url);
                }
                self.views.insert(tid, ViewSlot::Ready(Box::new(view)));
                self.event(tid, generation, BrowserEvent::Created);
            }
            Err(f) => {
                let shown = if f.update_runtime {
                    super::UPDATE_RUNTIME
                } else {
                    super::CREATE_FAILED
                };
                self.fail(tid, generation, f.log, shown);
            }
        }
    }

    /// Test-only: whether the throwaway controller (if one is alive) was
    /// locked down like a page's view, and how many guards it has.
    pub(super) fn throwaway_probe(&self) -> Option<(bool, usize)> {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
        use windows::core::{BOOL, Interface};
        let Throwaway::Clearing(cc, guards) = &self.throwaway else {
            return None;
        };
        let controller = cc.cast::<ICoreWebView2Controller>().ok()?;
        let settings = unsafe { controller.CoreWebView2().ok()?.Settings().ok()? };
        let (mut host_objects, mut web_message) = (BOOL(1), BOOL(1));
        unsafe {
            settings.AreHostObjectsAllowed(&mut host_objects).ok()?;
            settings.IsWebMessageEnabled(&mut web_message).ok()?;
        }
        Some((
            !host_objects.as_bool() && !web_message.as_bool(),
            guards.len(),
        ))
    }

    /// The throwaway controller arrived: clear the profile through it.
    fn on_throwaway(
        &mut self,
        cc: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CompositionController,
    ) {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
        use windows::core::Interface;
        if !matches!(self.throwaway, Throwaway::Creating) {
            return crate::platform::windows::webview_common::close_unattached(&cc, "browser");
        }
        // The same lock-down and guards as a page's view: it is never
        // navigated, but a controller of this profile should not be a
        // softer one.
        let made = (|| -> Result<_, String> {
            let controller = cc
                .cast::<ICoreWebView2Controller>()
                .map_err(|e| e.to_string())?;
            let wv = unsafe { controller.CoreWebView2() }.map_err(|e| e.to_string())?;
            super::view::configure_webview(&wv, &controller)?;
            let mut guards = Vec::new();
            let ctx = super::events::Ctx::deny_only(self.hwnd, super::THROWAWAY_TID);
            super::guards::register_guard_handlers(&wv, &ctx, &mut guards)?;
            Ok((wv, guards))
        })();
        match made {
            Ok((wv, guards)) => {
                self.begin_clear(&wv, super::profile::ClearVia::Throwaway);
                self.throwaway = Throwaway::Clearing(cc, guards);
            }
            Err(e) => {
                crate::platform::windows::webview_common::close_unattached(&cc, "browser");
                self.throwaway = Throwaway::Idle;
                self.clear_pending = false;
                super::report_clear_failure(self.hwnd, format!("controller unusable: {e}"));
            }
        }
    }

    /// A profile clear finished: tell the user if it failed, release the
    /// throwaway controller, let a held-back first page load.
    fn on_clear_completed(&mut self, via: super::profile::ClearVia, result: Result<(), String>) {
        // Every start queues exactly one completion, success or failure,
        // and it removes exactly its own clear, whatever became of its view.
        let id = via.id();
        self.clears.complete(id);
        for slot in self.views.values_mut() {
            if let ViewSlot::Ready(v) = slot {
                v.clears.retain(|c| *c != id);
            }
        }
        for p in &mut self.parked {
            p.waiting.remove(&id);
        }
        // A parked controller whose clears all arrived is closed for real.
        self.parked.retain(|p| !p.waiting.is_empty());
        let cleared = result.is_ok();
        if let Err(e) = result {
            super::report_clear_failure(self.hwnd, e);
        }
        // The user expects to be signed out: a page that is still running keeps
        // its document, script state and in-memory tokens, and could write its
        // cookies back at once. Reload every page that already loaded (one
        // that still waits for its first load loads after the clear anyway).
        if cleared && !matches!(via, super::profile::ClearVia::FirstLoad(_)) {
            for slot in self.views.values() {
                if let ViewSlot::Ready(v) = slot
                    && v.pending_url.is_none()
                    && v.clears.is_empty()
                {
                    v.reload_after_clear();
                }
            }
        }
        if via.ends_throwaway() {
            self.throwaway = Throwaway::Idle;
        }
        // A held first page loads once no clear is in flight at all, not
        // when its own clear arrives: the profile finishes two clears in
        // either order, and an older one that arrived after the page had
        // started would reload it in the middle of its first navigation,
        // which leaves the page blank (#282).
        if self.clears.is_empty() {
            for slot in self.views.values_mut() {
                if let ViewSlot::Ready(v) = slot
                    && v.clears.is_empty()
                    && let Some(url) = v.pending_url.take()
                {
                    v.navigate(&url);
                }
            }
        }
    }

    fn on_page_focus(&mut self, tid: TerminalId, focused: bool) {
        let declared = self.declared.clone();
        let hwnd = self.hwnd;
        let Some(view) = self.ready_mut(tid) else {
            return;
        };
        let generation = view.generation.load(std::sync::atomic::Ordering::Acquire);
        if !focused {
            view.page_has_focus = false;
            view.drop_user_action();
            return self.event(tid, generation, BrowserEvent::Focus(false));
        }
        let user_action = view.take_user_action();
        let move_pending = std::mem::take(&mut view.move_focus_pending);
        let still_wanted = declared
            .as_ref()
            .is_some_and(|s| s.terminal == tid && s.focus);
        view.page_has_focus = true;
        view.got_focus_count += 1;
        match browser_got_focus(user_action, move_pending, still_wanted) {
            BrowserGotFocus::Report => {
                // Until the App has seen this and declared again, a
                // `focus: false` is only the old declaration.
                self.focus_settled = false;
                self.event(tid, generation, BrowserEvent::Focus(true));
            }
            BrowserGotFocus::Absorb => {}
            BrowserGotFocus::HandBack => unsafe {
                // The `LostFocus` this causes is reported as usual. (`apply`
                // hands focus back too, on the same flush: a second layer.)
                let _ = SetFocus(Some(hwnd));
            },
        }
    }

    fn on_process_failed(&mut self, tid: TerminalId, kind: ProcessKind) {
        match kind {
            ProcessKind::Render => {
                if let Some(v) = self.ready(tid) {
                    let g = v.generation.load(std::sync::atomic::Ordering::Acquire);
                    self.event(tid, g, BrowserEvent::Crashed);
                }
            }
            ProcessKind::Browser => {
                // Every controller of this environment is dead: drop them and
                // the environment, tell each page, and make them again only
                // when the user opens or reloads one.
                if self.views.values().any(|v| match v {
                    ViewSlot::Ready(v) => v.page_has_focus,
                    ViewSlot::Creating { .. } => false,
                }) {
                    self.hand_focus_back();
                }
                let told: Vec<(TerminalId, u64)> = self
                    .views
                    .iter()
                    .map(|(t, v)| match v {
                        ViewSlot::Ready(v) => {
                            (*t, v.generation.load(std::sync::atomic::Ordering::Acquire))
                        }
                        ViewSlot::Creating { generation, .. } => (*t, *generation),
                    })
                    .collect();
                self.views.clear();
                self.env = None;
                self.env_requested = false;
                self.throwaway = Throwaway::Idle;
                // The browser process is gone: no clear can complete, and a
                // parked controller has nothing left to wait for.
                self.clears.reset();
                self.parked.clear();
                for (t, g) in &told {
                    self.suppress(*t, *g);
                }
                for (t, g) in told {
                    self.event(t, g, BrowserEvent::BrowserProcessExited);
                }
            }
        }
    }

    fn suppress(&mut self, tid: TerminalId, generation: u64) {
        self.suppressed.push((tid, generation));
        let excess = self.suppressed.len().saturating_sub(16);
        self.suppressed.drain(..excess);
    }

    /// Give up on the browser for good: `log` is for the log, `shown` is what
    /// the body says. Every view is closed (a page that has focus gives it
    /// back first, outside any App borrow like every host call).
    fn fail(&mut self, tid: TerminalId, generation: u64, log: String, shown: &str) {
        tracing::warn!(error = %log, "browser WebView2 unavailable");
        if self.views.values().any(|v| match v {
            ViewSlot::Ready(v) => v.page_has_focus,
            ViewSlot::Creating { .. } => false,
        }) {
            self.hand_focus_back();
        }
        self.views.clear();
        self.env = None;
        self.env_requested = false;
        self.throwaway = Throwaway::Idle;
        self.clears.reset();
        self.parked.clear();
        if std::mem::take(&mut self.clear_pending) {
            super::report_clear_failure(self.hwnd, format!("the browser is unavailable: {shown}"));
        }
        self.unavailable = Some(shown.to_string());
        self.event(
            tid,
            generation,
            BrowserEvent::Unavailable(shown.to_string()),
        );
    }

    /// `fail` for the declared page (an environment belongs to no terminal).
    fn fail_declared(&mut self, log: String, shown: &str) {
        let (tid, generation) = match &self.declared {
            Some(s) => (s.terminal, s.generation),
            None => match self.views.iter().next() {
                Some((t, ViewSlot::Creating { generation, .. })) => (*t, *generation),
                _ => return,
            },
        };
        self.fail(tid, generation, log, shown);
    }

    /// The environment, then each controller that is still to be asked for.
    fn progress_creation(&mut self) {
        if self.unavailable.is_some() {
            return;
        }
        if !self.views.values().any(|v| {
            matches!(
                v,
                ViewSlot::Creating {
                    requested: false,
                    ..
                }
            )
        }) {
            return;
        }
        let Some(env) = self.env.clone() else {
            if !self.env_requested {
                self.env_requested = true;
                let made = crate::platform::windows::webview_common::ensure_com()
                    .and_then(|()| super::environment::create(self.hwnd, &self.cfg.data_dir));
                if let Err(e) = made {
                    self.env_requested = false;
                    self.fail_declared(e, super::CREATE_FAILED);
                }
            }
            return;
        };
        let wanted: Vec<TerminalId> = self
            .views
            .iter()
            .filter_map(|(t, v)| match v {
                ViewSlot::Creating {
                    requested: false, ..
                } => Some(*t),
                _ => None,
            })
            .collect();
        for tid in wanted {
            if let Some(ViewSlot::Creating {
                requested,
                generation,
                ..
            }) = self.views.get_mut(&tid)
            {
                *requested = true;
                let generation = *generation;
                if let Err(e) = super::environment::create_controller(self.hwnd, tid, &env) {
                    return self.fail(tid, generation, e, super::CREATE_FAILED);
                }
            }
        }
    }

    fn run_commands(&mut self) {
        for (tid, cmd, declared) in super::api::of(self.hwnd).take_commands_declared() {
            match cmd {
                BrowserCommand::Back => self.ready(tid).iter().for_each(|v| v.go_back()),
                BrowserCommand::Forward => self.ready(tid).iter().for_each(|v| v.go_forward()),
                BrowserCommand::Stop => self.ready(tid).iter().for_each(|v| v.stop()),
                // Who asked for the reload makes no difference here.
                BrowserCommand::Reload | BrowserCommand::ReloadAfterCrash => {
                    self.suppressed.retain(|(t, _)| *t != tid);
                    self.ready(tid).iter().for_each(|v| v.reload());
                }
                // The page and its history go away with the view; a pending
                // dialog or download is answered first (`BrowserView::close`).
                BrowserCommand::Close => {
                    // A slot still being created counts too: the App has not
                    // declared its absence yet, so without the mark the next
                    // `apply` would make the page again and it would live on,
                    // hidden, with no state in the App to ever close it.
                    let closing = match self.views.get(&tid) {
                        Some(ViewSlot::Ready(v)) => {
                            Some(v.generation.load(std::sync::atomic::Ordering::Acquire))
                        }
                        Some(ViewSlot::Creating { generation, .. }) => Some(*generation),
                        None => None,
                    };
                    if let Some(g) = closing {
                        self.suppress(tid, g);
                    }
                    // The declaration that named `tid` when the Close was queued
                    // may be newer than the slot (an `OpenUrl` right after the
                    // first open): it must not be turned into a view by the
                    // next `apply`. One declared after the Close is a re-open
                    // and stays allowed.
                    if let Some(g) = declared {
                        self.suppress(tid, g);
                    }
                    // `remove_view` hands the keyboard focus back when the page
                    // had it (once, whether the view is closed or parked).
                    self.remove_view(tid);
                }
                BrowserCommand::AnswerDialog { request, answer } => {
                    if !super::dialogs::answer(self.hwnd, request, &answer) {
                        tracing::debug!("browser: an answer for a dialog that is gone");
                    }
                }
                BrowserCommand::ResolveDownload { request, keep } => {
                    if !super::downloads::resolve(self.hwnd, request, keep) {
                        tracing::debug!("browser: an answer for a download that is gone");
                    }
                }
            }
        }
    }

    /// A confirmed "Clear browser data" (window-level: no terminal needed).
    /// It stays pending only while a view (or the environment) is being made;
    /// once the throwaway controller is launched the request is cleared, and a
    /// second request that arrives during the throwaway is dropped if the
    /// throwaway fails (the single "Couldn't clear browser data" notice
    /// covers it).
    fn run_clear_data(&mut self) {
        if super::api::of(self.hwnd).take_clear_data() {
            self.clear_pending = true;
        }
        if !self.clear_pending {
            return;
        }
        let ready = self.views.iter().find_map(|(t, v)| match v {
            ViewSlot::Ready(v) => Some((*t, v.webview.clone())),
            ViewSlot::Creating { .. } => None,
        });
        let pending = self
            .views
            .values()
            .any(|v| matches!(v, ViewSlot::Creating { .. }))
            || !matches!(self.throwaway, Throwaway::Idle)
            || (self.env_requested && self.env.is_none());
        let made = self.env.is_some() || self.env_requested;
        match super::profile::clear_plan(ready.is_some(), pending, made) {
            super::profile::ClearPlan::Profile => {
                self.clear_pending = false;
                if let Some((tid, wv)) = ready {
                    let id = self.begin_clear(&wv, super::profile::ClearVia::Ready);
                    if let Some(ViewSlot::Ready(v)) = self.views.get_mut(&tid) {
                        v.clears.push(id);
                    }
                }
            }
            super::profile::ClearPlan::Wait => {}
            super::profile::ClearPlan::Throwaway => {
                let Some(env) = self.env.clone() else { return };
                self.throwaway = Throwaway::Creating;
                // The request is in flight now; a view made meanwhile waits
                // for it (`on_controller`), one made later asks again.
                self.clear_pending = false;
                if let Err(e) =
                    super::environment::create_controller(self.hwnd, super::THROWAWAY_TID, &env)
                {
                    self.throwaway = Throwaway::Idle;
                    super::report_clear_failure(self.hwnd, e);
                }
            }
            super::profile::ClearPlan::DeleteFolder => {
                self.clear_pending = false;
                // Renamed away on this thread (the folder is gone for every
                // later user at once), deleted on a worker: a big profile
                // must not freeze the window.
                match super::profile::tombstone_folder(&self.cfg.data_dir) {
                    // The sweep deletes this tombstone and any an exit or a
                    // failure left behind (they still hold the old logins).
                    Ok(_) => super::profile::sweep_tombstones_in_background(
                        self.hwnd,
                        self.cfg.data_dir.clone(),
                        true,
                    ),
                    Err(e) => super::report_clear_failure(
                        self.hwnd,
                        format!("could not delete the browser data folder: {e}"),
                    ),
                }
            }
        }
    }

    /// Apply queued commands and the latest declaration.
    pub(super) fn apply(&mut self) {
        self.run_commands();
        self.run_clear_data();
        let slot = super::api::of(self.hwnd);
        let declared = slot.last();
        let want = !self.minimized && declared.as_ref().is_some_and(|s| s.visible);
        self.declared = declared.clone();
        if let Some(spec) = declared.as_ref().filter(|_| want)
            && self.unavailable.is_none()
            && !self.views.contains_key(&spec.terminal)
            && !self.suppressed.contains(&(spec.terminal, spec.generation))
        {
            if !crate::platform::windows::webview_common::runtime_available() {
                return self.fail(
                    spec.terminal,
                    spec.generation,
                    "WebView2 Runtime not found".into(),
                    crate::platform::windows::viewer::RUNTIME_MISSING,
                );
            }
            self.views.insert(
                spec.terminal,
                ViewSlot::Creating {
                    generation: spec.generation,
                    url: spec.url.as_str().to_owned(),
                    requested: false,
                },
            );
        }
        // A slot still being created follows a newer declaration (an `OpenUrl`
        // while the controller is on its way): the page that arrives is the
        // newest one, not the first.
        if let Some(spec) = declared.as_ref().filter(|_| want)
            && let Some(ViewSlot::Creating {
                generation, url, ..
            }) = self.views.get_mut(&spec.terminal)
            && spec.generation > *generation
        {
            *generation = spec.generation;
            *url = spec.url.as_str().to_owned();
        }
        self.progress_creation();
        let shown_tid = declared.as_ref().map(|s| s.terminal);
        let hwnd = self.hwnd;
        let focus_settled = self.focus_settled;
        for (tid, slot) in self.views.iter_mut() {
            let ViewSlot::Ready(view) = slot else {
                continue;
            };
            let is_shown = shown_tid == Some(*tid);
            let show = is_shown && want;
            if let Some(spec) = declared.as_ref().filter(|_| is_shown) {
                if spec.generation > view.generation.load(std::sync::atomic::Ordering::Acquire) {
                    view.generation
                        .store(spec.generation, std::sync::atomic::Ordering::Release);
                    // The old page's open dialogs / downloads belong to a
                    // page that is going away: answer them now.
                    super::dialogs::complete_all(hwnd, *tid);
                    super::downloads::complete_all(hwnd, *tid);
                    // A page still held back by a profile clear is replaced,
                    // not loaded: the old first URL must not come back when
                    // the clear finishes, nor the new one load before it.
                    match view.pending_url.as_mut() {
                        Some(held) => *held = spec.url.as_str().to_owned(),
                        None => {
                            view.navigate(spec.url.as_str());
                        }
                    }
                }
                let px = crate::viewer::surface::body_rect_px(spec.body_rect_dip, spec.scale);
                if view.bounds != Some(px) {
                    view.set_bounds(px, spec.scale);
                    view.bounds = Some(px);
                }
            }
            if view.visible != Some(show) {
                view.set_visible(show);
                view.visible = Some(show);
            }
            // The declared focus becomes real focus, once per change. A
            // `GotFocus` / `LostFocus` only reaches the App (which then
            // declares the same value), so it never starts a loop.
            let want_focus = show && declared.as_ref().is_some_and(|s| s.focus);
            if want_focus && view.focus_applied != Some(true) {
                view.move_focus();
                view.focus_applied = Some(true);
                view.move_focus_pending = !view.page_has_focus;
            } else if !want_focus {
                // Hand focus back to the window only while the page still
                // holds it, and only once the App has seen its `GotFocus`
                // and declared again (`focus_settled`: a click's report may
                // still be on its way, or the App may not have drawn since):
                // after a `LostFocus` (the window was deactivated)
                // `SetFocus` would activate it from the background.
                let answered = view.focus_applied == Some(true) || focus_settled || !is_shown;
                if view.page_has_focus && answered {
                    unsafe {
                        let _ = SetFocus(Some(hwnd));
                    }
                }
                view.focus_applied = Some(false);
            }
        }
    }
}
