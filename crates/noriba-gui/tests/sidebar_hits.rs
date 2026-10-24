//! v0.5.16 (#90): the app's sidebar hit targets after a real frame — rail
//! tiles, the three bottom buttons and the panel rows of both sections, all
//! inside the card; scrolled-out tiles and collapsed panels give no target.
#![cfg(target_os = "windows")]

use std::time::Instant;

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::ProjectRail;
use noriba_gui::app::App;
use noriba_gui::attention::{Attention, AttentionSource};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::WidgetNode;

fn frame(app: &mut App) {
    app.render().expect("a frame");
}

fn rect(app: &App, id: &WidgetId) -> Option<(i32, i32, i32, i32)> {
    app.test_widget_rect_px(id)
}

fn inside(outer: (i32, i32, i32, i32), inner: (i32, i32, i32, i32)) -> bool {
    inner.0 >= outer.0 && inner.1 >= outer.1 && inner.2 <= outer.2 && inner.3 <= outer.3
}

#[test]
fn every_sidebar_hit_target_is_inside_the_card_and_scrolled_out_tiles_are_not_targets() {
    let mut app = App::new_test_app().expect("test app");
    for i in 0..25 {
        app.state_mut().add_project(format!("p{i}"));
    }
    frame(&mut app);
    let card = rect(&app, &WidgetId::Sidebar).expect("the card");
    let pids: Vec<_> = app.state().projects.iter().map(|p| p.id).collect();
    let mut missing = 0;
    for pid in &pids {
        match rect(&app, &WidgetId::SidebarProject(*pid)) {
            Some(r) => assert!(inside(card, r), "{r:?} inside {card:?}"),
            None => missing += 1,
        }
    }
    assert!(missing > 0, "26 tiles do not fit a 600px rail");
    assert!(
        rect(&app, &WidgetId::SidebarProject(*pids.last().unwrap())).is_none(),
        "the last tile is scrolled out"
    );
    let scale = app.present_scale();
    let band_h = ProjectRail::new(Rect::new(0.0, 0.0, 48.0, 1_000.0))
        .button_area()
        .height;
    let bottom_band = card.3 - (band_h * scale).ceil() as i32;
    for id in [
        WidgetId::NewProjectButton,
        WidgetId::SidebarSettingsButton,
        WidgetId::SidebarCollapseButton,
    ] {
        let r = rect(&app, &id).unwrap_or_else(|| panic!("{id:?}"));
        assert!(inside(card, r), "{id:?} inside the card");
        assert!(r.1 >= bottom_band, "{id:?} sits in the bottom band");
    }
}

#[test]
fn expanded_rows_have_hits_and_collapsed_has_none() {
    let mut app = App::new_test_app().expect("test app");
    let (tid, _fake) = app.test_seed_fake_session();
    frame(&mut app);
    let card = rect(&app, &WidgetId::Sidebar).expect("the card");
    let row = rect(&app, &WidgetId::TerminalListItem(tid)).expect("a row");
    assert!(inside(card, row));
    assert!(rect(&app, &WidgetId::SidebarExpandButton).is_none());

    app.toggle_sidebar();
    frame(&mut app);
    assert!(rect(&app, &WidgetId::TerminalListItem(tid)).is_none());
    assert!(rect(&app, &WidgetId::SidebarExpandButton).is_some());
    assert!(rect(&app, &WidgetId::SidebarCollapseButton).is_none());
}

#[test]
fn an_elsewhere_row_is_a_terminal_list_item_hit() {
    let mut app = App::new_test_app().expect("test app");
    let (local, _fake) = app.test_seed_fake_session();
    let general = app.state().active_project.expect("General");
    let (_other, b_tid, _b_fake) = app.test_add_project_with_fake_terminal();
    assert_eq!(app.state().active_project, Some(general));
    app.state_mut().attention.insert(
        b_tid,
        Attention::Waiting {
            since: Instant::now(),
            source: AttentionSource::Title,
            kind: noriba_gallery::widgets::WaitKind::Permission,
        },
    );
    frame(&mut app);
    let card = rect(&app, &WidgetId::Sidebar).expect("the card");
    let row = rect(&app, &WidgetId::TerminalListItem(b_tid)).expect("an ELSEWHERE row");
    let scale = app.present_scale();
    assert!(inside(card, row));
    assert!(
        row.0 > card.0 + (ProjectRail::WIDTH_PX * scale) as i32,
        "in the panel, right of the rail"
    );
    let current = rect(&app, &WidgetId::TerminalListItem(local)).expect("a current row");
    assert!(row.1 > current.3, "ELSEWHERE sits below the current rows");
    let (x, y) = ((row.0 + row.2) / 2, (row.1 + row.3) / 2);
    assert_eq!(
        app.hit_test_at(x as f32, y as f32),
        Some(WidgetId::TerminalListItem(b_tid))
    );
}

#[test]
fn an_empty_project_shows_a_tile_and_an_empty_panel() {
    let mut app = App::new_test_app().expect("test app");
    let general = app.state().active_project.expect("General");
    frame(&mut app);
    assert!(rect(&app, &WidgetId::SidebarProject(general)).is_some());
    for id in [
        WidgetId::NewProjectButton,
        WidgetId::SidebarSettingsButton,
        WidgetId::SidebarCollapseButton,
    ] {
        assert!(rect(&app, &id).is_some(), "{id:?}");
    }
    let card = rect(&app, &WidgetId::Sidebar).expect("the card");
    for y in (card.1..card.3).step_by(4) {
        for x in (card.0..card.2).step_by(4) {
            assert!(
                !matches!(
                    app.hit_test_at(x as f32, y as f32),
                    Some(WidgetId::TerminalListItem(_))
                ),
                "no row at ({x}, {y})"
            );
        }
    }
    let tree = app.test_build_widget_tree();
    let WidgetNode::Sidebar {
        current,
        elsewhere,
        current_heading,
        elsewhere_heading,
        ..
    } = &tree.nodes[0]
    else {
        panic!("the sidebar comes first");
    };
    assert!(current.is_empty() && elsewhere.is_empty());
    assert_eq!(current_heading, &None);
    assert_eq!(elsewhere_heading, &None);
}
