//! v0.5.19 (#3): the one-line notice toast, through a headless test `App`.
//! Runs on both OSes.

use noriba_gui::app::App;
use noriba_gui::dispatch::{ClickCtx, MouseButton, WidgetAction, widget_id_to_action};
use noriba_gui::state::app_state::ToastItem;
use noriba_gui::widget_id::WidgetId;

fn notice_count(app: &App) -> usize {
    app.state()
        .toasts
        .iter()
        .filter(|t| matches!(t, ToastItem::Notice { .. }))
        .count()
}

#[test]
fn notice_toast_is_dismissed_by_its_button() {
    let mut app = App::new_test_app().expect("test app");
    app.state_mut()
        .push_notice("File not found: C:/nope/a.md".into());
    app.render().expect("render");

    let (x, y) = (0..1600)
        .step_by(2)
        .flat_map(|x| (0..1200).step_by(2).map(move |y| (x, y)))
        .find(|&(x, y)| {
            matches!(
                app.hit_test_at(x as f32, y as f32),
                Some(WidgetId::NoticeToastDismissButton { .. })
            )
        })
        .expect("the notice's dismiss button is in the hit map");
    let widget = app.hit_test_at(x as f32, y as f32).expect("hit");
    let ctx = ClickCtx {
        button: MouseButton::Left,
        click_count: 1,
        mods: 0,
    };
    let action = widget_id_to_action(widget, 0.0, 0.0, None, &ctx).expect("an action");
    assert!(matches!(action, WidgetAction::NoticeToastDismiss { .. }));

    app.dispatch(action);
    assert_eq!(notice_count(&app), 0);
}
