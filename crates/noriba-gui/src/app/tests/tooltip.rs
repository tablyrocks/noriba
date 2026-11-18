//! #238: the rail / header tooltip is armed by a hover, shows after the
//! delay, and goes away on a click, scroll, key, focus loss, modal or leave.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{ProjectHeader, ProjectRail, TooltipSide};

use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::app::{App, DeadlineKind};
use crate::shortcut::ShortcutScheme;
use crate::state::modal::Modal;
use crate::widget_id::WidgetId;
use crate::widget_tree::draw::previews_label;
use crate::window::MouseButton;

#[derive(Default)]
struct Rec;

impl InputHost for Rec {
    fn set_cursor(&mut self, _shape: CursorShape) {}
    fn double_click_interval(&self) -> Duration {
        Duration::from_millis(500)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

struct Fx {
    app: App,
    router: InputRouter,
    host: Rec,
}

/// Two terminals so the previews button exists.
fn fx() -> Fx {
    let mut app = App::new_test_app().unwrap();
    let _ = app.test_seed_fake_session();
    let _ = app.test_seed_fake_session_inactive();
    let mut host = Rec;
    let mut router = InputRouter::with_scheme(ShortcutScheme::Windows);
    router.render_frame(&mut app, &mut host);
    Fx { app, router, host }
}

impl Fx {
    fn center(&self, id: &WidgetId) -> (i32, i32) {
        let (l, t, r, b) = self
            .app
            .test_widget_rect_px(id)
            .unwrap_or_else(|| panic!("{id:?} is laid out"));
        ((l + r) / 2, (t + b) / 2)
    }
    fn hover(&mut self, id: &WidgetId) {
        let (x, y) = self.center(id);
        self.router
            .on_mouse_move(&mut self.app, &mut self.host, x, y, 0, 0);
    }
    /// The tooltip target as drawn a second after `Instant::now()`.
    fn shown(&mut self) -> Option<(String, TooltipSide)> {
        let later = Instant::now() + Duration::from_secs(1);
        self.app
            .test_state_mut()
            .tooltip
            .visible_at(later)
            .map(|t| (t.text.clone(), t.side))
    }
}

#[test]
fn hovering_a_rail_tile_arms_the_delay_and_records_the_full_name() {
    let mut f = fx();
    let (pid, name) = {
        let p = &f.app.test_state_mut().projects[0];
        (p.id, p.name.clone())
    };
    let before = Instant::now();
    f.hover(&WidgetId::SidebarProject(pid));
    let at = f
        .app
        .frame_deadlines
        .deadline_of(DeadlineKind::Tooltip)
        .expect("a deadline");
    let ahead = at.duration_since(before);
    assert!(
        ahead >= Duration::from_millis(490) && ahead <= Duration::from_millis(900),
        "{ahead:?}"
    );
    assert_eq!(f.shown(), Some((name, TooltipSide::Right)));
}

#[test]
fn header_and_previews_buttons_show_below_and_rail_buttons_to_the_right() {
    let mut f = fx();
    f.hover(&WidgetId::NewTerminalButton);
    assert_eq!(
        f.shown(),
        Some((
            ProjectHeader::NEW_TERMINAL_LABEL.to_string(),
            TooltipSide::Below
        ))
    );
    f.hover(&WidgetId::MainTerminalPreviews);
    let shown = f.shown().expect("previews tooltip");
    assert_eq!(shown.1, TooltipSide::Below);
    // The button reads Show or Hide; the label must be one of the two.
    let labels = [
        previews_label(Some(noriba_gallery::widgets::PreviewsButton::Show)),
        previews_label(Some(noriba_gallery::widgets::PreviewsButton::Hide)),
    ];
    assert!(labels.contains(&shown.0.as_str()), "{}", shown.0);
    for (id, label) in [
        (WidgetId::NewProjectButton, ProjectRail::NEW_PROJECT_LABEL),
        (WidgetId::SidebarSettingsButton, ProjectRail::SETTINGS_LABEL),
        (WidgetId::SidebarCollapseButton, ProjectRail::COLLAPSE_LABEL),
    ] {
        f.hover(&id);
        assert_eq!(
            f.shown(),
            Some((label.to_string(), TooltipSide::Right)),
            "{id:?}"
        );
    }
}

#[test]
fn an_unlabelled_button_records_no_target() {
    let mut f = fx();
    f.hover(&WidgetId::MainTerminalClose);
    assert_eq!(f.shown(), None);
    assert!(
        f.app
            .frame_deadlines
            .deadline_of(DeadlineKind::Tooltip)
            .is_none()
    );
}

fn visible_then(f: &mut Fx, id: &WidgetId) {
    f.hover(id);
    // The pointer has rested past the delay: ask for the state a second on.
    assert!(f.shown().is_some(), "{id:?} should be showing");
}

#[test]
fn a_mouse_down_a_key_and_a_wheel_event_each_hide_it() {
    let id = WidgetId::NewProjectButton;
    let mut f = fx();
    visible_then(&mut f, &id);
    let (x, y) = f.center(&id);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    assert_eq!(f.shown(), None, "mouse down");

    let mut f = fx();
    visible_then(&mut f, &id);
    let _ = f
        .router
        .route_key(&mut f.app, &mut f.host, 0x41, 0, false, 1);
    assert_eq!(f.shown(), None, "key");

    let mut f = fx();
    visible_then(&mut f, &id);
    let (x, y) = f.center(&id);
    f.router.on_wheel(&mut f.app, &mut f.host, 120, x, y, 0);
    assert_eq!(f.shown(), None, "wheel");
}

#[test]
fn losing_focus_clears_the_target_and_an_unfocused_hover_records_none() {
    let mut f = fx();
    visible_then(&mut f, &WidgetId::NewProjectButton);
    f.app.set_window_focus(false);
    assert_eq!(f.shown(), None);
    f.hover(&WidgetId::SidebarSettingsButton);
    assert_eq!(f.shown(), None);
    assert!(
        f.app
            .frame_deadlines
            .deadline_of(DeadlineKind::Tooltip)
            .is_none()
    );
}

#[test]
fn minimising_clears_the_target() {
    let mut f = fx();
    visible_then(&mut f, &WidgetId::NewProjectButton);
    f.app.set_window_minimized(true);
    assert_eq!(f.shown(), None);
}

#[test]
fn leaving_the_window_clears_the_target() {
    let mut f = fx();
    visible_then(&mut f, &WidgetId::NewProjectButton);
    f.router.on_mouse_leave(&mut f.app, &mut f.host);
    assert_eq!(f.shown(), None);
}

#[test]
fn a_modal_pushed_while_it_shows_clears_it() {
    let mut f = fx();
    visible_then(&mut f, &WidgetId::NewProjectButton);
    f.app.push_modal(Modal::exit_app(0));
    assert_eq!(f.shown(), None);
    // The full-frame request cannot be read back from the headless window,
    // so only the cleared state is asserted here.
}
