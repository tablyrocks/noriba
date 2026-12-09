//! `MacHost`: the shared `App` + `InputRouter` + `MacInputHost`, and how
//! each `PendingInput` is applied to them.

use crate::app::{App, InputRouter, KeyRouted};
use crate::composition::MarkedDecoration;
use crate::platform::macos::ime::marked_attrs_and_cursor;
use crate::platform::macos::input::{
    MOD_ALT, MOD_CMD, MOD_CTRL, option_meta_applies, wheel_delta_to_raw,
};

use super::{ImeSnapshot, KeyDownInput, MacInputHost, PendingInput};

/// The shared `App` plus the router and platform services that drive it —
/// the macOS counterpart of the Windows bin's `Runner`.
pub struct MacHost {
    pub app: App,
    pub router: InputRouter,
    pub host: MacInputHost,
    /// Sub-unit remainder of precise scroll deltas (`wheel_delta_to_raw`).
    pub(crate) wheel_carry: f64,
}

impl MacHost {
    pub fn new(app: App, host: MacInputHost) -> Self {
        Self {
            app,
            router: InputRouter::new(),
            host,
            wheel_carry: 0.0,
        }
    }

    /// Render one frame; a `SyncPending` skip arms the sync watchdog.
    pub fn render(&mut self) {
        self.router.render_frame(&mut self.app, &mut self.host);
    }

    /// Apply one event. Resize / backing changes do not request a redraw:
    /// their callers render synchronously right after (live resize must
    /// not lag a main-queue turn), and a re-entrant caller whose render
    /// finds the host busy requests one itself.
    pub fn apply(&mut self, input: PendingInput) {
        match input {
            PendingInput::Resize => self.resize_to_view(),
            PendingInput::BackingChanged(scale) => {
                self.host.scale = scale;
                self.app.rescale(scale as f32);
                self.resize_to_view();
            }
            PendingInput::Focus(focused) => {
                // #15: Cmd-Tab away never delivers the Command release.
                if !focused {
                    self.router.on_focus_lost(&mut self.app);
                }
                self.app.set_window_focus(focused)
            }
            PendingInput::Minimized(minimized) => self.app.set_window_minimized(minimized),
            PendingInput::Occluded(occluded) => self.app.set_window_occluded(occluded),
            PendingInput::PowerSource(src) => self.app.set_power_source(src),
            PendingInput::LowPowerMode(on) => self.app.set_window_low_power_mode(on),
            PendingInput::CloseRequest => {
                self.app.on_close_request();
                self.app.window().invalidate();
            }
            PendingInput::GeometryChanged => self.app.mark_settings_dirty(),
            PendingInput::ScreenChanged => self.app.mark_settings_dirty(),
            PendingInput::ScreenParametersChanged => {
                self.app.mark_settings_dirty();
                // Spec §3-3: the crash reports' monitor list follows the
                // new screen set. Safe under the host borrow — NSScreen /
                // MTLCreateSystemDefaultDevice queries never re-enter the
                // view or its delegates.
                crate::crash::refresh_prepared_context();
            }
            PendingInput::ModalSurfacesChanged => self.app.on_modal_surfaces_changed(),
            PendingInput::AnimTick => self.router.on_anim_tick(&mut self.app),
            PendingInput::BlinkTick => self.router.on_blink_tick(&mut self.app),
            PendingInput::MouseDown { button, x, y, mods } => {
                self.router
                    .on_mouse_down(&mut self.app, &mut self.host, button, x, y, mods)
            }
            PendingInput::MouseMove {
                x,
                y,
                buttons,
                mods,
            } => self
                .router
                .on_mouse_move(&mut self.app, &mut self.host, x, y, buttons, mods),
            PendingInput::MouseUp { button, x, y } => {
                self.router
                    .on_mouse_up(&mut self.app, &mut self.host, button, x, y)
            }
            PendingInput::MouseLeave => self.router.on_mouse_leave(&mut self.app, &mut self.host),
            PendingInput::Wheel {
                delta_y,
                precise,
                x,
                y,
                mods,
            } => {
                let raw = wheel_delta_to_raw(
                    delta_y,
                    precise,
                    self.app.cell_size_dip().1,
                    self.app.scroll_lines(),
                    &mut self.wheel_carry,
                );
                if raw != 0 {
                    self.router
                        .on_wheel(&mut self.app, &mut self.host, raw, x, y, mods);
                }
            }
            PendingInput::Key(input) => {
                let _ = self.key_down(input);
            }
            PendingInput::KeyUp(vk) => self.router.on_key_up(&mut self.app, vk),
            PendingInput::ModifiersChanged(mods) => {
                self.router
                    .on_modifiers_changed(&mut self.app, &mut self.host, mods)
            }
            PendingInput::ImeSetMarked { text, selected } => self.set_marked_text(text, selected),
            PendingInput::ImeSetMarkedDecorated {
                text,
                selected,
                decoration,
            } => self.set_marked_text_decorated(text, selected, decoration),
            PendingInput::ImeInsert(text) => self.insert_text(text),
            PendingInput::ImeUnmark => self.commit_marked_text(),
            PendingInput::Menu(cmd) => self.app.dispatch_menu(cmd),
            PendingInput::DropFiles { paths, x, y } => self.app.on_drop_files(paths, x, y),
            PendingInput::ViewerCreated => self.app.on_viewer_webview_created(),
            PendingInput::ViewerUnavailable(msg) => self.app.set_viewer_platform_error(Some(msg)),
            PendingInput::ViewerMessage(json) => self.app.on_viewer_message(&json),
            PendingInput::ViewerFocus(f) => self.app.on_viewer_platform_focus(f),
            PendingInput::OsNotificationClicked(key) => {
                self.app.on_os_notification_key_clicked(key)
            }
            // A frame re-reads the availability (the planner, Phase A).
            PendingInput::OsNotifyStatusChanged => self.app.window().invalidate(),
            PendingInput::StatusItem(input) => self.app.on_status_item_input(input),
            PendingInput::OsAppearanceChanged => self.app.on_os_appearance_changed(),
            PendingInput::Browser {
                tid,
                generation,
                event,
            } => self.app.on_browser_event(tid, generation, event),
        }
    }

    /// Route one keydown (spec §4.2 step 3, mac.4 §1-3 / §1-4).
    ///
    /// - Command chords (from `performKeyEquivalent:`) are the router's
    ///   alone: no control-character or swallow fallback, so an unbound
    ///   ⌃⌘F / ⌘H / ⌘Q stays `NotConsumed` and reaches AppKit.
    /// - Option+←/→ (without Control) are word motion, whatever the
    ///   Option-as-Meta setting.
    /// - Any other Option key is Meta only when `option_meta_applies`
    ///   and no modal is open and the remote reply field has no focus; otherwise its `MOD_ALT` is stripped so the key behaves exactly as
    ///   in mac.3 (AppKit composes the character).
    /// - A `Ctrl+<char>` the router leaves unconsumed (modal `Ignore`
    ///   included) becomes its control character through `on_scalar`
    ///   (ESC-prefixed through `on_meta_scalar` under Meta), standing in
    ///   for the WM_CHAR Windows would deliver; an unconsumed Meta key
    ///   sends `ESC` + its unmodified character; any other unconsumed
    ///   Control / Meta key is swallowed, as Windows produces no WM_CHAR
    ///   for it (AppKit would insert the bare "1" / "-"). `NotConsumed`
    ///   tells `keyDown:` to fall through to `interpretKeyEvents:`.
    ///
    /// The Meta decision lives here rather than in the router because it
    /// is modifier translation, not shortcut logic (Q10): which physical
    /// Option key is down is only visible in the device-dependent
    /// `NX_DEVICE{L,R}ALTKEYMASK` bits of this platform's event, and the
    /// outcome is just whether `MOD_ALT` reaches the router. The `ESC`
    /// prefix itself is still produced by the router's shared encoder.
    pub fn key_down(&mut self, input: KeyDownInput) -> KeyRouted {
        const VK_LEFT: u32 = 0x25;
        const VK_RIGHT: u32 = 0x27;
        if input.mods & MOD_CMD != 0 {
            return self.route_translated_key(input);
        }
        let mut mods = input.mods;
        if mods & MOD_ALT != 0 {
            if mods & MOD_CTRL == 0
                && let Some(vk @ (VK_LEFT | VK_RIGHT)) = input.vk
            {
                return self
                    .router
                    .route_word_motion(&mut self.app, &mut self.host, vk, mods);
            }
            // A modal's text field takes composed characters (e.g. the
            // Option+E dead key) from `interpretKeyEvents:`, so Option is
            // never Meta while a modal is open; the remote reply field is
            // the same kind of text field.
            let meta = !input.meta_exempt
                && self.app.modal_stack().is_empty()
                && !self.app.remote_input_has_focus()
                && option_meta_applies(input.modifier_flags, self.app.option_as_meta());
            if !meta {
                mods &= !MOD_ALT;
            }
        }
        let meta = mods & MOD_ALT != 0;
        let routed = self.route_translated_key(KeyDownInput { mods, ..input });
        if routed == KeyRouted::Consumed {
            return routed;
        }
        let fallback = input
            .ctrl_char
            .or(if meta { input.base_char } else { None });
        if let Some(ch) = fallback {
            if meta {
                self.router.on_meta_scalar(&mut self.app, ch);
            } else {
                self.router.on_scalar(&mut self.app, ch);
            }
            return KeyRouted::Consumed;
        }
        if mods & MOD_CTRL != 0 || meta {
            return KeyRouted::Consumed;
        }
        KeyRouted::NotConsumed
    }

    /// `InputRouter::route_key` for a translated key, with no fallback;
    /// `NotConsumed` when no VK is derivable.
    fn route_translated_key(&mut self, input: KeyDownInput) -> KeyRouted {
        match input.vk {
            Some(vk) => {
                self.router
                    .route_key(&mut self.app, &mut self.host, vk, input.mods, false, 1)
            }
            None => KeyRouted::NotConsumed,
        }
    }

    /// What the `NSTextInputClient` queries should answer right now.
    pub fn ime_snapshot(&self) -> ImeSnapshot {
        ImeSnapshot {
            marked_len_utf16: self.app.ime_marked_utf16_len(),
            caret_rect_px: self.app.ime_caret_rect_px(),
        }
    }

    /// `setMarkedText:` with a plain string: `set_marked_text_decorated`
    /// with no decoration (no thick runs, no clause table), so the target
    /// comes from `selectedRange` alone.
    fn set_marked_text(&mut self, text: String, selected: (usize, usize)) {
        self.set_marked_text_decorated(text, selected, MarkedDecoration::default());
    }

    /// `set_marked_text` with the attributed-string decoration: thick
    /// runs override the `selectedRange` target estimate and the clause
    /// table feeds the clause gaps (spec §5-3). The caret always comes
    /// from `selectedRange`. The first update calls `begin_composition`;
    /// an empty string is AppKit's "remove the marked text" and ends the
    /// composition.
    fn set_marked_text_decorated(
        &mut self,
        text: String,
        (location, length): (usize, usize),
        decoration: MarkedDecoration,
    ) {
        if text.is_empty() {
            self.cancel_marked_text();
            return;
        }
        if self.app.ime_marked_utf16_len().is_none() {
            self.app.begin_composition();
        }
        let (estimated, cursor) =
            marked_attrs_and_cursor(text.encode_utf16().count(), location, length);
        let attrs = decoration.attrs.unwrap_or(estimated);
        self.app
            .on_widget_ime_composition_with_clauses(text, attrs, decoration.clauses, cursor);
        self.app.invalidate();
    }

    /// `insertText:` → a commit while composing, otherwise typed text
    /// scalar by scalar (the Windows `WM_CHAR` path, spec §4.3).
    fn insert_text(&mut self, text: String) {
        if self.app.ime_marked_utf16_len().is_some() {
            self.app.on_widget_ime_result(text);
            self.app.invalidate();
            return;
        }
        for ch in text.chars() {
            self.router.on_scalar(&mut self.app, ch);
        }
    }

    /// An emptied preedit (`setMarkedText:""`) → `on_widget_ime_end`
    /// (a cancel). Skipped when nothing is composing: in a modal whose
    /// focus is not a `TextField`, `on_widget_ime_end` calls
    /// `discardMarkedText`, which may re-enter `unmarkText` /
    /// `setMarkedText:` — without this check they would chase each other
    /// through the pending queue forever.
    fn cancel_marked_text(&mut self) {
        if self.app.ime_marked_utf16_len().is_none() && self.app.composition().is_none() {
            return;
        }
        self.app.on_widget_ime_end();
        self.app.invalidate();
    }

    /// `unmarkText` → commit the current preedit via
    /// `on_widget_ime_result` (Apple: "accept the marked text as if it had
    /// been inserted normally"), e.g. on an input-source switch that never
    /// sends `insertText:`. A no-op when nothing is composing, which also
    /// breaks the `discardMarkedText` re-entry loop: the only commit arm
    /// that calls `discardMarkedText` (a modal focused off its
    /// `TextField`) never has a preedit to commit, since
    /// `begin_composition` refuses to start one under a modal.
    fn commit_marked_text(&mut self) {
        let Some(text) = self.marked_text() else {
            return;
        };
        self.app.on_widget_ime_result(text);
        self.app.invalidate();
    }

    /// The preedit of whichever widget the IME is composing into
    /// (mirrors `App::ime_marked_utf16_len`'s routing): the focused text
    /// field (a modal's or the v0.5.17 reply field), else the terminal.
    fn marked_text(&self) -> Option<String> {
        if let Some(tf) = self.app.focused_text_field() {
            return tf.ime.as_ref().map(|ime| ime.text.clone());
        }
        self.app.composition().map(|c| c.text.clone())
    }

    fn resize_to_view(&mut self) {
        let (w, h) = self.app.window().client_size();
        self.app.resize(w, h);
        // #148: mark the synchronous frame explicit (no redraw request, so the doc of `apply` holds).
        self.app.window().note_explicit_frame();
    }
}
