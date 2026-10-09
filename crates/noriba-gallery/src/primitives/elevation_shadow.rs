//! Elevation shadow primitive.
//!
//! Renders spec §6.4 shadow tokens (Level1 / Level2 / TerminalGlow)
//! from pre-baked bitmaps. Baking happens once per (level, radius)
//! combination via `new_baked`, which hands the token layers to the
//! backend's `ShadowFactory`; subsequent draws are one
//! `Canvas::draw_shadow` (a stretched-bake blit per layer in the Direct2D
//! backend, `noriba_render::d2d::shadow`).
//!
//! Why pre-baking: spec v2 §3-7 profiled per-frame D2D Gaussian blur
//! and found it cost too much when 5+ preview cards each want their
//! own drop shadow. Pre-baking amortises the blur to startup.

use crate::primitives::Rect;
use crate::tokens::{Elevation, Palette};
use noriba_render::{
    Bounds, Canvas, Point, RenderError, ShadowFactory, ShadowId, ShadowLayerSpec, ShadowSpec,
};

pub struct ElevationShadow {
    pub level: Elevation,
    /// Corner radius the source rect was baked with (spec: match to the
    /// card's Radius token). Same radius must be used at draw time or
    /// the shadow will misalign with the card outline.
    pub corner_radius: f32,
    id: ShadowId,
}

impl ElevationShadow {
    /// Bakes `level`'s token layers at `corner_radius` through `factory`.
    /// `ShadowFactory` dedupes by spec, so re-baking the same level and
    /// radius (e.g. on every DPI change) returns the existing bitmaps.
    pub fn new_baked(
        factory: &mut dyn ShadowFactory,
        level: Elevation,
        corner_radius: f32,
        palette: &Palette,
    ) -> Result<Self, RenderError> {
        let spec = ShadowSpec {
            layers: level
                .shadow_layers(palette)
                .iter()
                .map(|l| ShadowLayerSpec {
                    color: l.color.with_alpha(l.alpha),
                    offset: Point::new(l.offset_x, l.offset_y),
                    blur_radius: l.blur_radius,
                    spread: l.spread,
                })
                .collect(),
            corner_radius,
        };
        let id = factory.create_shadow(&spec)?;
        Ok(Self {
            level,
            corner_radius,
            id,
        })
    }

    /// Draw the pre-baked shadow behind `target`. The backend stretches
    /// the whole baked source into the destination, so the shadow adapts
    /// to any target size.
    pub fn draw(&self, canvas: &mut dyn Canvas, target: Rect) {
        canvas.draw_shadow(self.id, Bounds::from(target));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_render::{DrawCmd, RecordingCanvas};

    /// Records every spec it is asked to bake and hands out sequential ids.
    #[derive(Default)]
    struct RecordingFactory {
        specs: Vec<ShadowSpec>,
    }

    impl ShadowFactory for RecordingFactory {
        fn create_shadow(&mut self, spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
            self.specs.push(spec.clone());
            Ok(ShadowId(self.specs.len() as u32 + 40))
        }
    }

    struct FailingFactory;

    impl ShadowFactory for FailingFactory {
        fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
            Err(RenderError::Hr("bake failed".into()))
        }
    }

    #[test]
    fn new_baked_sends_one_spec_carrying_every_token_layer() {
        for level in [
            Elevation::Level1,
            Elevation::Level2,
            Elevation::TerminalGlow,
        ] {
            let palette = Palette::for_theme(noriba_config::AppTheme::default());
            let mut factory = RecordingFactory::default();
            let shadow =
                ElevationShadow::new_baked(&mut factory, level, 20.0, &palette).expect("bake");
            assert_eq!(shadow.level, level);
            assert_eq!(shadow.corner_radius, 20.0);
            assert_eq!(factory.specs.len(), 1, "{level:?}");
            let spec = &factory.specs[0];
            assert_eq!(spec.corner_radius, 20.0);
            let tokens = level.shadow_layers(&palette);
            assert!(!tokens.is_empty(), "{level:?}");
            assert_eq!(spec.layers.len(), tokens.len(), "{level:?}");
            for (got, l) in spec.layers.iter().zip(&tokens) {
                assert_eq!(got.color, l.color.with_alpha(l.alpha));
                assert_eq!(got.offset, Point::new(l.offset_x, l.offset_y));
                assert_eq!(got.blur_radius, l.blur_radius);
                assert_eq!(got.spread, l.spread);
            }
        }
    }

    #[test]
    fn new_baked_propagates_a_factory_error() {
        assert!(
            ElevationShadow::new_baked(
                &mut FailingFactory,
                Elevation::Level1,
                20.0,
                &Palette::for_theme(noriba_config::AppTheme::default())
            )
            .is_err()
        );
    }

    #[test]
    fn draw_emits_one_draw_shadow_with_the_target_bounds() {
        let mut factory = RecordingFactory::default();
        let shadow = ElevationShadow::new_baked(
            &mut factory,
            Elevation::Level2,
            20.0,
            &Palette::for_theme(noriba_config::AppTheme::default()),
        )
        .expect("bake");
        let target = Rect::new(10.5, 20.0, 300.0, 120.25);
        let mut canvas = RecordingCanvas::new(1.0);
        shadow.draw(&mut canvas, target);
        assert_eq!(
            canvas.cmds,
            vec![DrawCmd::DrawShadow {
                shadow: ShadowId(41),
                bounds: Bounds::from(target),
            }]
        );
    }
}
