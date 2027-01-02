//! Mouse press of the shared `InputRouter`: click counting, the page, widget actions and the pre-widget-tree
//! fallback. Split out of `router.rs` to keep it under ~1,000 lines (#77).

use std::time::Instant;

use crate::dispatch;
use crate::viewer::mouse::ViewerMouseKind;
use crate::window::MouseButton;

use super::super::{App, ClickRoute, mode_for_click_count};
use super::links;
use super::router::{InputHost, InputRouter, button_idx, gui_to_dispatch_button};

impl InputRouter {
    pub fn on_mouse_down(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        button: MouseButton,
        x: i32,
        y: i32,
        mods: u32,
    ) {
        app.dismiss_tooltip();
        // Consecutive clicks within the OS's double-click interval AND
        // within its spatial slop count up (1 → single, 2 → word, 3+ →
        // line). A miss on either resets to 1. Recomputed up front (P3
        // Task 14) so the hit-test/dispatch block below always sees the
        // count for *this* click rather than the stale pre-click value.
        if button == MouseButton::Left {
            let now = Instant::now();
            let within_time = self
                .last_click_at
                .map(|t| now.duration_since(t) <= host.double_click_interval())
                .unwrap_or(false);
            let (slop_x, slop_y) = host.double_click_slop();
            let within_slop = (x - self.last_click_xy.0).abs() <= slop_x
                && (y - self.last_click_xy.1).abs() <= slop_y;
            self.click_count = if within_time && within_slop {
                self.click_count + 1
            } else {
                1
            };
            self.last_click_at = Some(now);
            self.last_click_xy = (x, y);
            // A new left press means a link press's release was lost.
            self.link_pressed = false;
            // #239: a new left press means a rail drag's release was lost.
            if app.is_rail_dragging() {
                app.cancel_rail_drag();
            }
        }

        // v0.4.15 (spec §4.1): a non-left button never acts while a
        // left-button gesture (selection, splitter, scrollbar) is in flight.
        if button != MouseButton::Left && self.noriba_drag_active(app) {
            self.pressed_route[button_idx(button)] = None;
            return;
        }

        // v0.5.17: a press outside the reply panel closes it, then acts.
        let (dip_x, dip_y) = Self::physical_to_dip(app, x, y);
        app.close_remote_input_on_press_outside(dip_x, dip_y);

        // v0.5.0: a new press of a button the page still holds means its
        // release was lost; the page's claim on it ends here.
        self.viewer_pressed[button_idx(button)] = false;
        // v0.5.0: a press on the shown page goes to the page (its second
        // quick left press as a double click: the window has no
        // CS_DBLCLKS, plan 2 ruling R1).
        if !self.noriba_drag_active(app)
            && self.pressed_route.iter().all(Option::is_none)
            && Self::over_page(app, host, x, y)
        {
            let kind = if button == MouseButton::Left && self.click_count == 2 {
                ViewerMouseKind::DoubleClick(button)
            } else {
                ViewerMouseKind::Down(button)
            };
            Self::forward_page_mouse(host, kind, x, y);
            self.viewer_pressed[button_idx(button)] = true;
            if host.browser_page_shown() {
                app.browser_focus_body();
            } else {
                app.set_viewer_focused(true);
            }
            return;
        }

        if let Some(widget) = app.hit_test_at(dip_x, dip_y) {
            let rail_pid = Self::rail_tile_pid(&widget);
            let ctx = dispatch::ClickCtx {
                button: gui_to_dispatch_button(button),
                click_count: self.click_count,
                mods,
            };
            let body_rect = app.main_terminal_body_rect();
            if let Some(action) =
                dispatch::widget_id_to_action(widget, dip_x, dip_y, body_rect, &ctx)
            {
                let is_main_terminal_body =
                    matches!(action, dispatch::WidgetAction::MainTerminalBody { .. });
                // v0.4.15 (spec §4.1): widget actions ignore the button, so
                // only the terminal body may see a non-left press.
                if button != MouseButton::Left && !is_main_terminal_body {
                    self.pressed_route[button_idx(button)] = None;
                    return;
                }
                // #479: the text moves, so this press only takes the size back.
                if is_main_terminal_body && app.take_back_active_size() {
                    self.pressed_route[button_idx(button)] = None;
                    self.dragging = false;
                    self.last_click_at = None;
                    app.invalidate();
                    return;
                }
                // #479: a press on a remote terminal is a person using it.
                if is_main_terminal_body {
                    app.press_viewer_fit();
                }
                // #3: Ctrl / Cmd + left on a link opens it; nothing of this
                // click selects or reaches the PTY.
                if is_main_terminal_body
                    && button == MouseButton::Left
                    && links::try_take_click(app, self.scheme, x, y, mods)
                {
                    self.pressed_route[0] = None;
                    self.dragging = false;
                    self.link_pressed = true;
                    self.last_click_at = None;
                    return;
                }
                let route = app.dispatch(action);
                app.invalidate();
                // #239: a single left press on a rail tile may become a drag.
                if let Some(pid) =
                    rail_pid.filter(|_| button == MouseButton::Left && self.click_count == 1)
                {
                    app.rail_drag_press(pid, (dip_x, dip_y));
                }
                if is_main_terminal_body {
                    // `App::dispatch` already routed the click (PTY bytes
                    // sent, or `begin_selection` called) — mirror its
                    // route decision into the router-owned drag/release
                    // bookkeeping that `on_mouse_move` / `on_mouse_up`
                    // read. `route` is `None` when there was no active
                    // terminal to click into.
                    self.pressed_route[button_idx(button)] = route;
                    if button == MouseButton::Left {
                        self.dragging = route == Some(ClickRoute::Selection);
                    }
                }
                return;
            }
            // #13: a widget with no action of its own (the sidebar
            // background, `ProjectHeader`, `PreviewCarousel`) is a hit, not
            // a miss; its press does nothing and never reaches the PTY.
            self.pressed_route[button_idx(button)] = None;
            return;
        }
        // A hit-test miss (before the first frame has rendered) falls back
        // to the pre-widget-tree click routing.
        // v0.4.15 (spec §4.1): the pre-widget-tree fallback is left-only.
        // v0.4.19: and never runs under a modal, which owns every click
        // (a miss before the modal's first frame must not reach the
        // terminal behind it).
        if button != MouseButton::Left || !app.modal_stack().is_empty() {
            self.pressed_route[button_idx(button)] = None;
            return;
        }
        let route = app.handle_mouse_click(button, x, y, mods);
        self.pressed_route[button_idx(button)] = Some(route);
        if route == ClickRoute::Pty {
            // Bytes sent to PTY; child will drive repaint. No selection
            // state change and no local invalidate.
            return;
        }
        self.dragging = true;
        app.begin_selection(x, y, mode_for_click_count(self.click_count));
        app.invalidate();
    }
}
