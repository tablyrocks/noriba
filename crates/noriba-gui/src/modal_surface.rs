//! Native modal surfaces, OS-neutral part (v0.4.19 Windows, v0.4.20
//! macOS). `App` declares one `ModalSurfaceSpec` per modal (bottom to top)
//! and the platform layer reconciles its live windows with that list one
//! step at a time through `next_surface_step`.

/// One modal `App` wants on screen: its id (stable for the modal's
/// lifetime, assigned by `App::push_modal`) and its client size in DIPs.
/// `background_rgb` is the palette's card colour: macOS paints it behind a
/// sheet's first frame (a blank slide-in shows the card, not the default
/// window background); Windows ignores it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModalSurfaceSpec {
    pub id: u64,
    pub width_dip: f32,
    pub height_dip: f32,
    pub background_rgb: (u8, u8, u8),
}

/// A live surface as the platform layer reports it to `next_surface_step`:
/// its id and the client size (DIPs) it was created or last resized with.
pub type LiveSurface = (u64, f32, f32);

/// Two sizes closer than this (DIPs) count as equal, so rounding noise never
/// resizes a window.
const SIZE_EPSILON_DIP: f32 = 0.5;

/// The next change that brings the live surfaces closer to the declared
/// ones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SurfaceStep {
    /// Tear down the topmost live surface.
    DestroyTop,
    /// The live surface at stack position `index` has the id of its desired
    /// spec but another size: bring its window to `spec`'s size.
    Resize {
        index: usize,
        spec: ModalSurfaceSpec,
    },
    /// Create the surface for `spec` at stack position `index` (always
    /// `live.len()`).
    Create {
        index: usize,
        spec: ModalSurfaceSpec,
    },
}

/// `live` (bottom to top) must stay a prefix of `desired` matched by id;
/// anything above the first mismatch is torn down top-first, then the lowest
/// kept surface whose size differs from its spec is resized, then the
/// missing ones are created bottom-first. While `fallback` is set (a
/// creation failed) nothing native may exist and nothing is created.
pub fn next_surface_step(
    live: &[LiveSurface],
    desired: &[ModalSurfaceSpec],
    fallback: bool,
) -> Option<SurfaceStep> {
    let keep = if fallback {
        0
    } else {
        live.iter()
            .zip(desired)
            .take_while(|((id, _, _), spec)| *id == spec.id)
            .count()
    };
    if live.len() > keep {
        return Some(SurfaceStep::DestroyTop);
    }
    if let Some(index) = live.iter().zip(desired).position(|(&(_, w, h), spec)| {
        (w - spec.width_dip).abs() > SIZE_EPSILON_DIP
            || (h - spec.height_dip).abs() > SIZE_EPSILON_DIP
    }) {
        return Some(SurfaceStep::Resize {
            index,
            spec: desired[index],
        });
    }
    if !fallback && live.len() < desired.len() {
        let index = live.len();
        return Some(SurfaceStep::Create {
            index,
            spec: desired[index],
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A live surface of the default test size.
    fn live(id: u64) -> LiveSurface {
        (id, 420.0, 200.0)
    }

    fn spec(id: u64) -> ModalSurfaceSpec {
        ModalSurfaceSpec {
            id,
            width_dip: 420.0,
            height_dip: 200.0,
            background_rgb: (255, 255, 255),
        }
    }

    #[test]
    fn nothing_to_do_when_live_matches_desired() {
        assert_eq!(
            next_surface_step(&[live(1), live(2)], &[spec(1), spec(2)], false),
            None
        );
    }

    #[test]
    fn creates_the_lowest_missing_surface_first() {
        assert_eq!(
            next_surface_step(&[live(1)], &[spec(1), spec(2), spec(3)], false),
            Some(SurfaceStep::Create {
                index: 1,
                spec: spec(2)
            })
        );
    }

    #[test]
    fn destroys_from_the_top_above_the_first_mismatch() {
        // Same depth, another modal (id 3 replaced 2): tear 2 down, then create 3.
        assert_eq!(
            next_surface_step(&[live(1), live(2)], &[spec(1), spec(3)], false),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(
            next_surface_step(&[live(1)], &[spec(1), spec(3)], false),
            Some(SurfaceStep::Create {
                index: 1,
                spec: spec(3)
            })
        );
    }

    #[test]
    fn an_emptied_declaration_destroys_everything_top_first() {
        assert_eq!(
            next_surface_step(&[live(1), live(2)], &[], false),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(
            next_surface_step(&[live(1)], &[], false),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(next_surface_step(&[], &[], false), None);
    }

    #[test]
    fn fallback_destroys_everything_and_creates_nothing() {
        assert_eq!(
            next_surface_step(&[live(1)], &[spec(1)], true),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(next_surface_step(&[], &[spec(1)], true), None);
    }

    fn tall(id: u64, height_dip: f32) -> ModalSurfaceSpec {
        ModalSurfaceSpec {
            height_dip,
            ..spec(id)
        }
    }

    #[test]
    fn resizes_a_live_surface_whose_declared_size_changed() {
        assert_eq!(
            next_surface_step(&[live(1)], &[tall(1, 224.0)], false),
            Some(SurfaceStep::Resize {
                index: 0,
                spec: tall(1, 224.0)
            })
        );
        // The width counts too.
        let wide = ModalSurfaceSpec {
            width_dip: 480.0,
            ..spec(1)
        };
        assert_eq!(
            next_surface_step(&[live(1)], &[wide], false),
            Some(SurfaceStep::Resize {
                index: 0,
                spec: wide
            })
        );
    }

    #[test]
    fn no_resize_when_the_size_is_equal_or_within_the_epsilon() {
        assert_eq!(next_surface_step(&[live(1)], &[spec(1)], false), None);
        assert_eq!(
            next_surface_step(&[live(1)], &[tall(1, 200.4)], false),
            None
        );
        assert_eq!(
            next_surface_step(&[live(1)], &[tall(1, 199.6)], false),
            None
        );
    }

    #[test]
    fn resizes_the_lowest_mismatching_surface_first() {
        assert_eq!(
            next_surface_step(
                &[live(1), live(2)],
                &[tall(1, 250.0), tall(2, 300.0)],
                false
            ),
            Some(SurfaceStep::Resize {
                index: 0,
                spec: tall(1, 250.0)
            })
        );
    }

    #[test]
    fn destroys_before_it_resizes() {
        // Id 3 replaced 2, and id 1 also changed size: the top goes first.
        assert_eq!(
            next_surface_step(&[live(1), live(2)], &[tall(1, 250.0), spec(3)], false),
            Some(SurfaceStep::DestroyTop)
        );
    }

    #[test]
    fn resizes_before_it_creates() {
        assert_eq!(
            next_surface_step(&[live(1)], &[tall(1, 250.0), spec(2)], false),
            Some(SurfaceStep::Resize {
                index: 0,
                spec: tall(1, 250.0)
            })
        );
    }

    #[test]
    fn fallback_never_resizes() {
        assert_eq!(next_surface_step(&[], &[tall(1, 250.0)], true), None);
    }
}
