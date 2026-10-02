#[cfg(target_os = "windows")]
mod tests {
    use noriba_gallery::primitives::Rect;
    use noriba_gallery::tokens::Palette;
    use noriba_gallery::ui_fonts::UiFonts;
    use noriba_gui::animation::AnimationState;
    use noriba_gui::hit_test::HitTestMap;
    use noriba_gui::platform::windows::modal::{ModalRenderTarget, ModalWindow};
    use noriba_gui::shadows::bake_all;
    use noriba_gui::state::modal::Modal;
    use noriba_gui::widget_tree::draw::{
        draw_modal_window, modal_title_for_window, modal_window_origin, walk_and_draw,
    };
    use noriba_gui::widget_tree::{WidgetNode, WidgetTree};
    use noriba_render::{
        Bounds, DrawCmd, FakeFontLoader, RecordingCanvas, RenderError, ShadowFactory, ShadowId,
        ShadowSpec,
    };
    use std::rc::Rc;

    struct TestShadowFactory;
    impl ShadowFactory for TestShadowFactory {
        fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
            Ok(ShadowId(1))
        }
    }

    #[test]
    fn test_modal_draw_bounds_origin_is_zero() {
        let (x, y) = modal_window_origin();
        assert_eq!((x, y), (0.0, 0.0));
    }

    #[test]
    fn test_modal_title_for_window() {
        let mut modal = Modal::new_project();
        let viewport = Rect::new(0.0, 0.0, 480.0, 160.0);
        let form_view = modal.build_form_view(&[], viewport);
        assert_eq!(modal_title_for_window(&form_view), "New project");
    }

    #[test]
    fn test_draw_modal_window_origin_and_no_elevation_shadow() {
        let mut modal = Modal::new_project();
        let (w, h) = modal.desired_size();
        let viewport = Rect::new(0.0, 0.0, w, h);
        let form_view = modal.build_form_view(&[], viewport);

        let fonts =
            UiFonts::new(Rc::new(FakeFontLoader::new())).expect("FakeFontLoader should register");
        let palette = Palette::mint_and_sky_studio_light();
        let mut canvas = RecordingCanvas::new(1.0);

        draw_modal_window(&mut canvas, &fonts, &palette, &form_view, w, h);

        // Verify the first command is FillRect covering Rect(0.0, 0.0, w, h)
        let first_cmd = canvas.cmds.first().expect("must record commands");
        match first_cmd {
            DrawCmd::FillRect { bounds, .. } => {
                assert_eq!(bounds, &Bounds::from(Rect::new(0.0, 0.0, w, h)));
            }
            other => panic!("expected FillRect for modal window background, got {other:?}"),
        }

        // Verify no DrawShadow command is issued (DWM provides native drop shadow)
        let has_shadow = canvas
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::DrawShadow { .. }));
        assert!(
            !has_shadow,
            "modal window drawing should skip external ElevationShadow"
        );
    }

    #[test]
    fn test_modal_window_render_target_lifecycle() {
        use windows::Win32::Foundation::HWND;
        let modal = ModalWindow::create(HWND::default(), "Test Modal", 400.0, 300.0, 1.0)
            .expect("ModalWindow::create should succeed");

        assert!(!modal.hwnd().0.is_null());
        if let Some(rt) = modal.render_target() {
            assert_eq!(rt.size(), (400, 300));
        }

        let rt = ModalRenderTarget::create(modal.hwnd(), 400, 300)
            .expect("ModalRenderTarget::create should succeed");
        assert_eq!(rt.size(), (400, 300));

        rt.begin_draw();
        let end_res = rt.end_draw();
        assert!(end_res.is_ok());

        let draw_res = rt.draw(|_target| {});
        assert!(draw_res.is_ok());
    }

    #[test]
    fn test_walk_and_draw_removes_main_window_scrim() {
        let shadows = bake_all(&mut TestShadowFactory).expect("shadows bake");
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("fonts");
        let palette = Palette::mint_and_sky_studio_light();
        let animations = AnimationState::default();
        let mut hits = HitTestMap::new();
        let mut canvas = RecordingCanvas::new(1.0);

        let tree = WidgetTree {
            root_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            nodes: vec![WidgetNode::Scrim {
                rect: Rect::new(0.0, 0.0, 800.0, 600.0),
                opacity: 1.0,
                close_on_click: true,
            }],
        };

        walk_and_draw(
            &tree,
            &mut canvas,
            std::time::Instant::now(),
            &palette,
            &fonts,
            &shadows,
            &animations,
            None,
            &mut hits,
            true,
            None,
        );

        // Scrim drawing was removed: no FillRect recorded on canvas
        assert!(
            canvas.cmds.is_empty(),
            "scrim draw should produce no canvas commands"
        );
    }
}
