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

/// The next change that brings the live surfaces closer to the declared
/// ones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SurfaceStep {
    /// Tear down the topmost live surface.
    DestroyTop,
    /// Create the surface for `spec` at stack position `index` (always
    /// `live.len()`).
    Create {
        index: usize,
        spec: ModalSurfaceSpec,
    },
}

/// `live` (ids, bottom to top) must stay a prefix of `desired` matched by
/// id; anything above the first mismatch is torn down top-first, then the
/// missing ones are created bottom-first. While `fallback` is set (a
/// creation failed) nothing native may exist and nothing is created.
pub fn next_surface_step(
    live: &[u64],
    desired: &[ModalSurfaceSpec],
    fallback: bool,
) -> Option<SurfaceStep> {
    let keep = if fallback {
        0
    } else {
        live.iter()
            .zip(desired)
            .take_while(|(id, spec)| **id == spec.id)
            .count()
    };
    if live.len() > keep {
        return Some(SurfaceStep::DestroyTop);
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
        assert_eq!(next_surface_step(&[1, 2], &[spec(1), spec(2)], false), None);
    }

    #[test]
    fn creates_the_lowest_missing_surface_first() {
        assert_eq!(
            next_surface_step(&[1], &[spec(1), spec(2), spec(3)], false),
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
            next_surface_step(&[1, 2], &[spec(1), spec(3)], false),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(
            next_surface_step(&[1], &[spec(1), spec(3)], false),
            Some(SurfaceStep::Create {
                index: 1,
                spec: spec(3)
            })
        );
    }

    #[test]
    fn an_emptied_declaration_destroys_everything_top_first() {
        assert_eq!(
            next_surface_step(&[1, 2], &[], false),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(
            next_surface_step(&[1], &[], false),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(next_surface_step(&[], &[], false), None);
    }

    #[test]
    fn fallback_destroys_everything_and_creates_nothing() {
        assert_eq!(
            next_surface_step(&[1], &[spec(1)], true),
            Some(SurfaceStep::DestroyTop)
        );
        assert_eq!(next_surface_step(&[], &[spec(1)], true), None);
    }
}
