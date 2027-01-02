use super::sidebar::terminal_row_to_item;
use super::*;
use crate::state::ids::TerminalId;
use crate::widget_tree::node::RailTileRow;
use noriba_gallery::primitives::TruncateMode;

fn fixture_tree() -> WidgetTree {
    let root_rect = Rect::new(0.0, 0.0, 1200.0, 800.0);
    WidgetTree {
        root_rect,
        nodes: vec![
            WidgetNode::Sidebar {
                rect: Rect::new(0.0, 0.0, 288.0, 800.0),
                collapsed: false,
                tiles: vec![RailTileRow {
                    pid: crate::state::ids::ProjectId::new(),
                    rect: Rect::new(8.0, 8.0, 32.0, 32.0),
                    name: "General".into(),
                    active: true,
                    waiting: 0,
                    running: false,
                    agent_idle: false,
                    process: false,
                    done: 0,
                    errors: 0,
                    appeal: false,
                    needs_attention: false,
                }],
                rail_scroll_y: 0.0,
                current: vec![TerminalRow {
                    tid: TerminalId::new(),
                    rect: Rect::new(57.0, 32.0, 223.0, 34.0),
                    name: "PowerShell".into(),
                    secondary: Some("~/projects/noriba".into()),
                    secondary_truncate: TruncateMode::Start,
                    trailing: Some("2m".into()),
                    active: true,
                    has_unread_bell: false,
                    has_unread_failure: false,
                    is_dead: false,
                    is_running: false,
                    is_agent_idle: false,
                    is_process: false,
                    is_waiting: false,
                    attention: None,
                    has_unseen_viewer: false,
                    messaging_badge: None,
                    remote: None,
                    appeal: false,
                }],
                elsewhere: Vec::new(),
                panel_scroll_y: 0.0,
                current_heading: Some("GENERAL · 1".into()),
                current_attention: None,
                elsewhere_heading: None,
                drag: None,
                list: None,
            },
            WidgetNode::Splitter {
                rect: Rect::new(288.0, 0.0, 6.0, 800.0),
            },
            WidgetNode::ProjectHeaderBar {
                rect: Rect::new(294.0, 0.0, 906.0, 50.0),
                pid: Some(crate::state::ids::ProjectId::new()),
                project_name: Some("General".into()),
                is_default: true,
            },
            WidgetNode::PreviewCarousel {
                rect: Rect::new(294.0, 50.0, 906.0, 112.0),
                viewport_rect: Rect::new(322.0, 50.0, 850.0, 112.0),
                prev_rect: Rect::new(294.0, 50.0, 28.0, 112.0),
                next_rect: Rect::new(1172.0, 50.0, 28.0, 112.0),
                cards: Vec::new(),
                prev_enabled: false,
                next_enabled: false,
            },
            WidgetNode::MainTerminalContainer {
                rect: Rect::new(294.0, 162.0, 906.0, 638.0),
                active_terminal: Some(TerminalId::new()),
                session_name: Some("PowerShell".into()),
                status_label: None,
                header_action: noriba_gallery::widgets::HeaderAction::Close,
                reply_open: false,
                previews_button: None,
                held: None,
            },
            WidgetNode::Empty {
                rect: Rect::new(294.0, 0.0, 906.0, 800.0),
            },
        ],
    }
}

/// `walk_and_draw` needs the full set of backend-built resources a real
/// frame carries (baked phase shadows, a `GridPainter` and live sessions)
/// — so this test walks the fixture tree itself and
/// asserts every `WidgetNode` variant is present exactly once. The
/// match is exhaustive (a new variant is a compile error, not a
/// silent miss); this pins the fixture so it can't quietly drift out
/// of sync with the variant set `walk_and_draw` dispatches over.
#[test]
fn walks_1_node_per_variant() {
    let tree = fixture_tree();
    assert_eq!(tree.nodes.len(), 6);

    let mut seen = [false; 6];
    for node in &tree.nodes {
        let idx = match node {
            WidgetNode::Sidebar { .. } => 0,
            WidgetNode::Splitter { .. } => 1,
            WidgetNode::ProjectHeaderBar { .. } => 2,
            WidgetNode::PreviewCarousel { .. } => 3,
            WidgetNode::MainTerminalContainer { .. } => 4,
            WidgetNode::Empty { .. } => 5,
            WidgetNode::Scrim { .. }
            | WidgetNode::Modal { .. }
            | WidgetNode::ViewerSplitter { .. }
            | WidgetNode::ViewerContainer { .. }
            | WidgetNode::BrowserContainer { .. }
            | WidgetNode::RemoteInputPanel { .. }
            | WidgetNode::Tooltip { .. } => {
                unreachable!(
                    "fixture_tree does not emit Scrim/Modal/Viewer/Browser/RemoteInputPanel/Tooltip nodes"
                )
            }
        };
        assert!(!seen[idx], "variant at index {idx} appeared twice");
        seen[idx] = true;
    }
    assert!(seen.iter().all(|&s| s), "not every variant was visited");
}

/// #239: the node's drag reaches the gallery rail, so `draw_sidebar` draws it.
#[test]
fn the_node_drag_reaches_the_gallery_rail() {
    let mut tree = fixture_tree();
    let plain = gallery_sidebar_from_node(&tree.nodes[0], None, None).expect("a sidebar");
    assert_eq!(plain.rail.drag, None);
    let view = noriba_gallery::widgets::RailDragView {
        source: 0,
        pointer_y: 60.0,
        grab_dy: 10.0,
    };
    tree.set_rail_drag(Some(view));
    let dragged = gallery_sidebar_from_node(&tree.nodes[0], None, None).expect("a sidebar");
    assert_eq!(dragged.rail.drag, Some(view));
}

#[test]
fn terminal_row_to_item_carries_the_secondary_and_trailing_text() {
    let tree = fixture_tree();
    let WidgetNode::Sidebar { current, .. } = &tree.nodes[0] else {
        unreachable!("fixture's first node is Sidebar");
    };
    let item = terminal_row_to_item(&current[0], None);
    assert_eq!(item.name, "PowerShell");
    assert_eq!(item.secondary.as_deref(), Some("~/projects/noriba"));
    assert_eq!(item.secondary_truncate, TruncateMode::Start);
    assert_eq!(item.trailing.as_deref(), Some("2m"));
    assert_eq!(item.state, InteractionState::Active);
}

#[test]
fn draw_preview_carousel_clip_expands_horizontally_by_nav_gap() {
    use noriba_gallery::widgets::PreviewCarousel;
    use noriba_render::{
        ClipShape, DrawCmd, FakeFontLoader, RecordingCanvas, RenderError, ShadowFactory, ShadowId,
        ShadowSpec,
    };
    use std::rc::Rc;
    struct DummyShadowFactory;
    impl ShadowFactory for DummyShadowFactory {
        fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
            Ok(ShadowId(1))
        }
    }
    let mut factory = DummyShadowFactory;
    let palette = Palette::cool_dark();
    let shadows = crate::shadows::bake_all(&mut factory, &palette).expect("shadows");
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let animations = AnimationState::default();
    let mut hits = HitTestMap::default();
    let mut canvas = RecordingCanvas::new(1.0);
    let rect = Rect::new(0.0, 0.0, 1000.0, 112.0);
    let viewport = Rect::new(36.0, 0.0, 928.0, 112.0);
    let prev_rect = Rect::new(0.0, 42.0, 28.0, 28.0);
    let next_rect = Rect::new(972.0, 42.0, 28.0, 28.0);
    draw_preview_carousel(
        &mut canvas,
        &fonts,
        &palette,
        &shadows,
        &animations,
        Instant::now(),
        &mut hits,
        None,
        rect,
        viewport,
        prev_rect,
        next_rect,
        &[],
        false,
        false,
    );
    let clip_cmd = canvas
        .cmds
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::PushClip(ClipShape::Rect { bounds, .. }) => Some(*bounds),
            _ => None,
        })
        .expect("PushClip");
    assert_eq!(clip_cmd.left, viewport.x - PreviewCarousel::NAV_GAP_PX);
    assert_eq!(
        clip_cmd.right,
        viewport.right() + PreviewCarousel::NAV_GAP_PX
    );
    assert_eq!(clip_cmd.top, viewport.y - 24.0);
    assert_eq!(clip_cmd.bottom, viewport.bottom() + 24.0);
}

#[test]
fn the_tooltip_pushes_no_hit_and_draws_its_text() {
    use crate::state::tooltip::TooltipTarget;
    use noriba_gallery::widgets::{Tooltip, TooltipSide};
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas, RenderError, ShadowFactory};
    use noriba_render::{ShadowId, ShadowSpec};
    use std::rc::Rc;
    struct DummyShadowFactory;
    impl ShadowFactory for DummyShadowFactory {
        fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
            Ok(ShadowId(1))
        }
    }
    let palette = Palette::cool_dark();
    let shadows = crate::shadows::bake_all(&mut DummyShadowFactory, &palette).expect("shadows");
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
    // A hit-testable splitter that the tooltip box lies entirely over.
    let under = Rect::new(100.0, 0.0, 600.0, 600.0);
    let target = TooltipTarget {
        id: WidgetId::NewProjectButton,
        anchor: Rect::new(110.0, 100.0, 32.0, 32.0),
        side: TooltipSide::Right,
        text: "New project".to_string(),
    };
    let tip = Tooltip::build(
        &target.text,
        target.anchor,
        target.side,
        window,
        &[],
        &fonts,
    )
    .expect("the tooltip fits");
    let centre = (
        tip.rect.x + tip.rect.width / 2.0,
        tip.rect.y + tip.rect.height / 2.0,
    );
    let tree = WidgetTree {
        root_rect: window,
        nodes: vec![
            WidgetNode::Splitter { rect: under },
            WidgetNode::Tooltip {
                target,
                avoid: Vec::new(),
            },
        ],
    };
    let mut hits = HitTestMap::default();
    let mut canvas = RecordingCanvas::new(1.0);
    walk_and_draw(
        &tree,
        &mut canvas,
        Instant::now(),
        &palette,
        &fonts,
        &shadows,
        &AnimationState::default(),
        None,
        &mut hits,
        false,
        None,
    );
    assert_eq!(hits.query(centre.0, centre.1), Some(WidgetId::Splitter));
    assert!(
        canvas
            .cmds
            .iter()
            .any(|c| matches!(c, DrawCmd::Text { text, .. } if text == "New project"))
    );
}

#[test]
fn greyed_edit_keys_are_drawn_grey_and_take_no_hover_highlight() {
    use crate::widget_tree::node::RemoteInputPanelView;
    use noriba_gallery::primitives::TextField;
    use noriba_gallery::widgets::{REMOTE_INPUT_KEY_LABELS, RemoteInputPanelLayout};
    use noriba_messaging::mirror::InputKey;
    use noriba_render::{Bounds, DrawCmd, FakeFontLoader, Paint, RecordingCanvas};
    use noriba_render::{RenderError, ShadowFactory, ShadowId, ShadowSpec};
    use std::rc::Rc;
    use std::time::Duration;
    struct DummyShadowFactory;
    impl ShadowFactory for DummyShadowFactory {
        fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
            Ok(ShadowId(1))
        }
    }
    let palette = Palette::cool_dark();
    let shadows = crate::shadows::bake_all(&mut DummyShadowFactory, &palette).expect("shadows");
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
    let layout = RemoteInputPanelLayout::new(Rect::new(1100.0, 8.0, 84.0, 28.0), window);
    let tree = WidgetTree {
        root_rect: window,
        nodes: vec![WidgetNode::RemoteInputPanel {
            view: Box::new(RemoteInputPanelView {
                layout,
                field: TextField::new(layout.field, ""),
                tid: crate::state::ids::TerminalId::new(),
                keys_enabled: true,
                edit_keys_enabled: false,
                send_enabled: false,
                status: None,
            }),
        }],
    };
    let started = Instant::now();
    let later = started + Duration::from_secs(1);
    let draw = |hovered: Option<InputKey>| {
        let mut animations = AnimationState::default();
        if let Some(key) = hovered {
            animations.start_hover_in(WidgetId::RemoteInputKey(key), started);
        }
        let mut canvas = RecordingCanvas::new(1.0);
        walk_and_draw(
            &tree,
            &mut canvas,
            later,
            &palette,
            &fonts,
            &shadows,
            &animations,
            None,
            &mut HitTestMap::default(),
            false,
            None,
        );
        canvas.cmds
    };

    let cmds = draw(None);
    for (key, label) in InputKey::ALL.into_iter().zip(REMOTE_INPUT_KEY_LABELS) {
        let alpha = cmds
            .iter()
            .find_map(|c| match c {
                DrawCmd::Text { text, color, .. } if text == label => Some(color.a),
                _ => None,
            })
            .expect(label);
        assert_eq!(alpha > 0.9, !key.is_edit(), "{label}: alpha {alpha}");
    }

    let highlighted = |key: InputKey| {
        let at = InputKey::ALL.iter().position(|k| *k == key).expect("key");
        let wash = Paint::Solid(palette.surface_subtle.with_alpha(0.7));
        draw(Some(key)).iter().any(|c| {
            matches!(c, DrawCmd::FillRoundedRect { bounds, paint, .. }
                if *bounds == Bounds::from(layout.keys[at]) && *paint == wash)
        })
    };
    assert!(
        highlighted(InputKey::Down),
        "an enabled key shows its hover"
    );
    assert!(
        !highlighted(InputKey::Backspace),
        "a greyed edit key shows no hover"
    );
}

#[test]
fn card_scale_fits_both_axes() {
    let area = Rect::new(0.0, 0.0, 800.0, 400.0);
    // 160 x 20 cells: the height alone would give 1.0, the width holds half.
    assert_eq!(super::preview::card_scale(area, 160, 20, (10.0, 20.0)), 0.5);
    assert_eq!(super::preview::card_scale(area, 80, 40, (10.0, 20.0)), 0.5);
}
