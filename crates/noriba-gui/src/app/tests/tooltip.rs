//! #238: the rail / header tooltip is armed by a hover, shows after the
//! delay, and goes away on a click, scroll, key, focus loss, modal or leave.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::{PreviewsButton, ProjectHeader, ProjectRail, TooltipSide};

use crate::app::input::router::{CursorShape, InputHost, InputRouter};
use crate::app::{App, DeadlineKind};
use crate::shortcut::ShortcutScheme;
use crate::state::modal::Modal;
use crate::widget_id::WidgetId;
use crate::widget_tree::draw::{new_terminal_label, previews_label};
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
            new_terminal_label(ShortcutScheme::current()).to_string(),
            TooltipSide::Below
        ))
    );
    f.hover(&WidgetId::MainTerminalPreviews);
    let shown = f.shown().expect("previews tooltip");
    assert_eq!(shown.1, TooltipSide::Below);
    // Two terminals with the carousel shown: the button offers Hide.
    assert_eq!(shown.0, previews_label(Some(PreviewsButton::Hide)));
    f.app.toggle_previews();
    f.router.render_frame(&mut f.app, &mut f.host);
    // A same-id hover is a no-op, so hover another target first.
    f.hover(&WidgetId::NewTerminalButton);
    f.hover(&WidgetId::MainTerminalPreviews);
    let shown = f.shown().expect("previews tooltip after the toggle");
    assert_eq!(shown.1, TooltipSide::Below);
    assert_eq!(shown.0, previews_label(Some(PreviewsButton::Show)));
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
fn the_collapsed_rail_expand_button_shows_its_label_to_the_right() {
    let mut f = fx();
    f.app.toggle_sidebar();
    f.router.render_frame(&mut f.app, &mut f.host);
    f.hover(&WidgetId::SidebarExpandButton);
    assert_eq!(
        f.shown(),
        Some((ProjectRail::EXPAND_LABEL.to_string(), TooltipSide::Right))
    );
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

/// Full-window invalidations so far (Windows test windows count them).
#[cfg(target_os = "windows")]
fn invalidations(app: &App) -> Option<u32> {
    Some(app.window().test_invalidation_counts().0)
}

#[cfg(not(target_os = "windows"))]
fn invalidations(_app: &App) -> Option<u32> {
    None
}

/// Hover `id` for real, then make its tooltip really visible by seeding the
/// state with a hover that began 600 ms ago.
fn visible_then(f: &mut Fx, id: &WidgetId) {
    f.hover(id);
    f.app.test_state_mut().tooltip = Default::default();
    f.app.sync_tooltip_hover(
        &Some(id.clone()),
        Instant::now() - Duration::from_millis(600),
    );
    assert!(
        f.app
            .test_state_mut()
            .tooltip
            .visible_at(Instant::now())
            .is_some(),
        "{id:?} should be showing"
    );
}

/// Run `act` on a visible tooltip: it must be gone afterwards and, where the
/// window counts them, a full-window invalidation must have been requested.
fn assert_hides(what: &str, act: impl FnOnce(&mut Fx, (i32, i32))) {
    let id = WidgetId::NewProjectButton;
    let mut f = fx();
    visible_then(&mut f, &id);
    let pos = f.center(&id);
    let before = invalidations(&f.app);
    act(&mut f, pos);
    assert!(
        f.app
            .test_state_mut()
            .tooltip
            .visible_at(Instant::now())
            .is_none(),
        "{what}: hidden"
    );
    if let (Some(b), Some(a)) = (before, invalidations(&f.app)) {
        assert!(a > b, "{what}: full-window invalidation");
    }
}

#[test]
fn every_hide_of_a_visible_tooltip_hides_it_and_invalidates() {
    assert_hides("mouse down", |f, (x, y)| {
        f.router
            .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    });
    assert_hides("key", |f, _| {
        let _ = f
            .router
            .route_key(&mut f.app, &mut f.host, 0x41, 0, false, 1);
    });
    assert_hides("word motion", |f, _| {
        let _ = f.router.route_word_motion(&mut f.app, &mut f.host, 0x25, 0);
    });
    assert_hides("wheel", |f, (x, y)| {
        f.router.on_wheel(&mut f.app, &mut f.host, 120, x, y, 0);
    });
    assert_hides("focus loss", |f, _| f.app.set_window_focus(false));
    assert_hides("minimise", |f, _| f.app.set_window_minimized(true));
    assert_hides("resize", |f, _| f.app.resize(1500, 800));
    assert_hides("modal", |f, _| f.app.push_modal(Modal::exit_app(0)));
    assert_hides("leave", |f, _| {
        f.router.on_mouse_leave(&mut f.app, &mut f.host);
    });
    assert_hides("dismiss", |f, _| f.app.dismiss_tooltip());
    assert_hides("clear", |f, _| f.app.clear_tooltip());
}

#[test]
fn a_click_that_swaps_the_button_under_the_pointer_keeps_the_tooltip_hidden() {
    let mut f = fx();
    let collapse = WidgetId::SidebarCollapseButton;
    visible_then(&mut f, &collapse);
    let (x, y) = f.center(&collapse);
    f.router
        .on_mouse_down(&mut f.app, &mut f.host, MouseButton::Left, x, y, 0);
    f.router
        .on_mouse_up(&mut f.app, &mut f.host, MouseButton::Left, x, y);
    f.router.render_frame(&mut f.app, &mut f.host);
    // One pixel inside the same spot: the hover is now the Expand button.
    assert!(
        f.app.test_state_mut().sidebar_collapsed,
        "the click toggled"
    );
    let (l, t, r, b) = f
        .app
        .test_widget_rect_px(&WidgetId::SidebarExpandButton)
        .expect("the Expand button is laid out");
    assert!(
        (l..r).contains(&(x + 1)) && (t..b).contains(&y),
        "Expand sits under the moved pointer"
    );
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x + 1, y, 0, 0);
    let now = Instant::now();
    let tooltip = &f.app.test_state_mut().tooltip;
    assert!(tooltip.visible_at(now).is_none(), "hidden now");
    assert!(
        tooltip
            .visible_at(now + Duration::from_millis(600))
            .is_none(),
        "hidden after the delay"
    );
}

#[test]
fn a_wheel_notch_that_puts_another_tile_under_the_pointer_shows_its_tooltip() {
    let mut f = fx();
    for i in 0..30 {
        f.app.test_state_mut().add_project(format!("project {i}"));
    }
    f.router.render_frame(&mut f.app, &mut f.host);
    let first = f.app.test_state_mut().projects[0].id;
    let tile = WidgetId::SidebarProject(first);
    visible_then(&mut f, &tile);
    let (x, y) = f.center(&tile);
    let before = f.app.test_widget_rect_px(&tile);
    f.router.on_wheel(&mut f.app, &mut f.host, -120, x, y, 0);
    f.router.render_frame(&mut f.app, &mut f.host);
    f.router
        .on_mouse_move(&mut f.app, &mut f.host, x + 1, y, 0, 0);
    let later = Instant::now() + Duration::from_millis(600);
    let shown = f.app.test_state_mut().tooltip.visible_at(later).cloned();
    let shown = shown.expect("the tile now under the pointer shows its name");
    assert_ne!(shown.id, tile, "a different tile is under the pointer");
    // One notch lands the new tile on exactly the old tile's rect, so this
    // exercises the same-anchor path that must not carry the dismissal over.
    assert_eq!(f.app.test_widget_rect_px(&shown.id), before);
}

#[test]
fn a_same_size_resize_keeps_a_visible_tooltip() {
    let id = WidgetId::NewProjectButton;
    let mut f = fx();
    visible_then(&mut f, &id);
    let (w, h) = f.app.backend.size();
    f.app.resize(w, h);
    assert!(
        f.app
            .test_state_mut()
            .tooltip
            .visible_at(Instant::now())
            .is_some()
    );
}

#[test]
fn a_warm_show_invalidates() {
    let mut f = fx();
    visible_then(&mut f, &WidgetId::NewProjectButton);
    f.hover(&WidgetId::SidebarSettingsButton);
    let before = invalidations(&f.app);
    f.app
        .sync_tooltip_hover(&Some(WidgetId::SidebarCollapseButton), Instant::now());
    assert!(f.shown().is_some());
    if let (Some(b), Some(a)) = (before, invalidations(&f.app)) {
        assert!(a > b, "warm show: full-window invalidation");
    }
}

#[test]
fn a_second_cold_target_gets_its_own_deadline() {
    let mut f = fx();
    let t0 = Instant::now();
    f.app
        .sync_tooltip_hover(&Some(WidgetId::NewProjectButton), t0);
    f.app.sync_tooltip_hover(
        &Some(WidgetId::SidebarSettingsButton),
        t0 + Duration::from_millis(300),
    );
    assert_eq!(
        f.app.frame_deadlines.deadline_of(DeadlineKind::Tooltip),
        Some(t0 + Duration::from_millis(800))
    );
}

#[test]
fn leaving_every_target_drops_the_pending_deadline() {
    let mut f = fx();
    f.app
        .sync_tooltip_hover(&Some(WidgetId::NewProjectButton), Instant::now());
    assert!(
        f.app
            .frame_deadlines
            .deadline_of(DeadlineKind::Tooltip)
            .is_some()
    );
    f.app.sync_tooltip_hover(&None, Instant::now());
    assert!(
        f.app
            .frame_deadlines
            .deadline_of(DeadlineKind::Tooltip)
            .is_none()
    );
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
fn no_tooltip_target_while_a_rail_tile_is_dragged() {
    let mut f = fx();
    let pid = f.app.test_state_mut().projects[0].id;
    // Control: the same hover arms the delay when nothing is dragged.
    f.hover(&WidgetId::SidebarProject(pid));
    assert!(f.shown().is_some());
    f.app.clear_tooltip();
    f.app.rail_drag_press(pid, (20.0, 20.0));
    assert!(f.app.rail_drag_move((20.0, 40.0)));
    f.app
        .sync_tooltip_hover(&Some(WidgetId::SidebarProject(pid)), Instant::now());
    assert_eq!(f.shown(), None);
    assert!(
        f.app
            .frame_deadlines
            .deadline_of(DeadlineKind::Tooltip)
            .is_none()
    );
}

#[test]
fn new_terminal_label_names_the_platform_shortcut() {
    // #241: macOS opens a terminal with ⌘T, so its tooltip must not name
    // the Windows chord.
    assert_eq!(
        new_terminal_label(ShortcutScheme::Windows),
        ProjectHeader::NEW_TERMINAL_LABEL
    );
    assert_eq!(
        new_terminal_label(ShortcutScheme::Windows),
        "New Terminal (Ctrl+Shift+T)"
    );
    assert_eq!(new_terminal_label(ShortcutScheme::Mac), "New Terminal (⌘T)");
}

#[test]
fn a_list_row_shows_its_full_label() {
    let mut f = fx();
    let tid = f.app.state().active_terminal.expect("active terminal");
    let full_label = "Issue #298: a very long label that will be elided in the sidebar pane";
    f.app.state_mut().lists.set(
        tid,
        Some("Issues".into()),
        vec![noriba_viewer::list::ListRow {
            label: full_label.into(),
            open: Some(noriba_viewer::list::ListOpen::Url {
                url: "https://example.com/issues/298".into(),
            }),
            insert: "#298".into(),
        }],
    );
    f.app.render().unwrap();
    let rev = f.app.state().lists.get(tid).unwrap().rev;
    f.hover(&WidgetId::SidebarListRow(rev, 0));
    let shown = f.shown().expect("tooltip for list row");
    assert_eq!(shown.0, full_label);
    assert!(!shown.0.contains("https://"));
}

#[test]
fn a_plain_text_list_row_still_shows_its_full_label() {
    let mut f = fx();
    let tid = f.app.state().active_terminal.expect("active terminal");
    let full_label = "Mode  LastWriteTime  Length Name  and a tail long enough to be elided";
    f.app.state_mut().lists.set(
        tid,
        Some("Files".into()),
        vec![noriba_viewer::list::ListRow {
            label: full_label.into(),
            open: None,
            insert: full_label.into(),
        }],
    );
    f.app.render().unwrap();
    let rev = f.app.state().lists.get(tid).unwrap().rev;
    f.hover(&WidgetId::SidebarListRow(rev, 0));
    assert_eq!(
        f.shown().expect("tooltip for a plain-text row").0,
        full_label
    );
}

#[test]
fn the_buttons_name_what_they_do() {
    let mut f = fx();
    let tid = f.app.state().active_terminal.expect("active terminal");
    f.app.state_mut().lists.set(
        tid,
        Some("Issues".into()),
        vec![noriba_viewer::list::ListRow {
            label: "First".into(),
            open: Some(noriba_viewer::list::ListOpen::Url {
                url: "https://example.com/1".into(),
            }),
            insert: "1".into(),
        }],
    );
    f.app.render().unwrap();
    let rev = f.app.state().lists.get(tid).unwrap().rev;

    f.hover(&WidgetId::SidebarListInsert(rev, 0));
    assert_eq!(
        f.shown().as_ref().map(|(s, _)| s.as_str()),
        Some(noriba_gallery::widgets::SidebarListPane::INSERT_LABEL)
    );

    f.hover(&WidgetId::SidebarListClose(rev));
    assert_eq!(
        f.shown().as_ref().map(|(s, _)| s.as_str()),
        Some(noriba_gallery::widgets::SidebarListPane::CLOSE_LABEL)
    );
}

#[test]
fn a_stale_row_id_has_no_tooltip() {
    let mut f = fx();
    let tid = f.app.state().active_terminal.expect("active terminal");
    f.app.state_mut().lists.set(
        tid,
        Some("Issues".into()),
        vec![noriba_viewer::list::ListRow {
            label: "First".into(),
            open: Some(noriba_viewer::list::ListOpen::Url {
                url: "https://example.com/1".into(),
            }),
            insert: "1".into(),
        }],
    );
    f.app.render().unwrap();
    let rev = f.app.state().lists.get(tid).unwrap().rev;
    // Replace the list without rendering so `hits` still holds `rev`.
    f.app.state_mut().lists.set(
        tid,
        Some("Issues".into()),
        vec![noriba_viewer::list::ListRow {
            label: "Second".into(),
            open: Some(noriba_viewer::list::ListOpen::Url {
                url: "https://example.com/2".into(),
            }),
            insert: "2".into(),
        }],
    );

    f.hover(&WidgetId::SidebarListRow(rev, 0));
    assert_eq!(f.shown(), None);
    f.hover(&WidgetId::SidebarListInsert(rev, 0));
    assert_eq!(f.shown(), None);
    f.hover(&WidgetId::SidebarListClose(rev));
    assert_eq!(f.shown(), None);
}
