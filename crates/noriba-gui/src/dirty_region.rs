//! What a pending redraw has to repaint (v0.5.0-mac.5b spec §2-2). Pure
//! and OS-neutral. "No record" (`Clean`) is treated as a full repaint by
//! the consumer, so only a render that *only* partial requests asked for
//! can be partial.

use noriba_render::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum DirtyRegion {
    #[default]
    Clean,
    /// Union (DIP) of every partial request since the last take.
    Partial(Rect),
    Full,
}

impl DirtyRegion {
    /// `Full` absorbs everything; two partials union; `Clean` is neutral.
    pub fn merge(self, other: DirtyRegion) -> DirtyRegion {
        match (self, other) {
            (DirtyRegion::Full, _) | (_, DirtyRegion::Full) => DirtyRegion::Full,
            (DirtyRegion::Clean, x) | (x, DirtyRegion::Clean) => x,
            (DirtyRegion::Partial(a), DirtyRegion::Partial(b)) => DirtyRegion::Partial(union(a, b)),
        }
    }

    /// The rect a render may limit itself to: `Some` only for `Partial`.
    pub fn partial_rect(&self) -> Option<Rect> {
        match self {
            DirtyRegion::Partial(r) => Some(*r),
            DirtyRegion::Clean | DirtyRegion::Full => None,
        }
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = a.right().max(b.right());
    let bottom = a.bottom().max(b.bottom());
    Rect::new(left, top, right - left, bottom - top)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Rect = Rect::new(10.0, 10.0, 5.0, 5.0);
    const B: Rect = Rect::new(20.0, 0.0, 5.0, 5.0);

    #[test]
    fn clean_is_neutral() {
        assert_eq!(
            DirtyRegion::Clean.merge(DirtyRegion::Partial(A)),
            DirtyRegion::Partial(A)
        );
        assert_eq!(
            DirtyRegion::Partial(A).merge(DirtyRegion::Clean),
            DirtyRegion::Partial(A)
        );
        assert_eq!(
            DirtyRegion::Clean.merge(DirtyRegion::Clean),
            DirtyRegion::Clean
        );
    }

    #[test]
    fn full_absorbs_everything() {
        assert_eq!(
            DirtyRegion::Partial(A).merge(DirtyRegion::Full),
            DirtyRegion::Full
        );
        assert_eq!(
            DirtyRegion::Full.merge(DirtyRegion::Partial(A)),
            DirtyRegion::Full
        );
        assert_eq!(
            DirtyRegion::Clean.merge(DirtyRegion::Full),
            DirtyRegion::Full
        );
    }

    #[test]
    fn partials_union() {
        assert_eq!(
            DirtyRegion::Partial(A).merge(DirtyRegion::Partial(B)),
            DirtyRegion::Partial(Rect::new(10.0, 0.0, 15.0, 15.0))
        );
    }

    #[test]
    fn only_partial_yields_a_rect() {
        assert_eq!(DirtyRegion::Partial(A).partial_rect(), Some(A));
        assert_eq!(DirtyRegion::Full.partial_rect(), None);
        assert_eq!(DirtyRegion::Clean.partial_rect(), None);
    }
}
