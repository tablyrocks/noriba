//! OS-neutral drawing value types shared by every render backend
//! (spec §4.1). Pure data; compiled on every target.

/// Axis-aligned rectangle in DIPs, origin top-left, y down. Layout type;
/// drawing ops take `Bounds` (see D17 in the mac.1b spec).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    /// Builds a rect of `(w, h)` centered on `center`. v0.4.6: used by
    /// `Spinner::bounding_box` since a spinner is defined by its center
    /// and radius, not a top-left origin.
    pub fn from_center_size(center: (f32, f32), w: f32, h: f32) -> Self {
        Self {
            x: center.0 - w / 2.0,
            y: center.1 - h / 2.0,
            width: w,
            height: h,
        }
    }
    pub fn right(&self) -> f32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }
    pub fn width(&self) -> f32 {
        self.width
    }
    pub fn height(&self) -> f32 {
        self.height
    }
    /// True iff the point (x, y) is inside this rect (right / bottom
    /// edges exclusive). This is a deliberately simpler convention than
    /// `HitTestMap`'s click hit-test (which is inclusive on right/bottom):
    /// drop-zone gating and other same-shape geometry checks are the
    /// intended use.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn contains_point(&self, point: (f32, f32)) -> bool {
        point.0 >= self.x
            && point.0 <= self.right()
            && point.1 >= self.y
            && point.1 <= self.bottom()
    }
    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.right() <= self.right()
            && other.y >= self.y
            && other.bottom() <= self.bottom()
    }
}

/// LTRB rectangle taken by every `Canvas` op. `From<Rect>` computes
/// `right = x + width` / `bottom = y + height` — the same f32 operations
/// as `Rect::right()` / `bottom()` — so converting never moves an edge.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounds {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Bounds {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

impl From<Rect> for Bounds {
    fn from(r: Rect) -> Self {
        Self {
            left: r.x,
            top: r.y,
            right: r.right(),
            bottom: r.bottom(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Straight (non-premultiplied) alpha, 0.0..=1.0 — the D2D1_COLOR_F convention.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// `channel as f32 / 255.0`, alpha 1 — GridPainter's historical `rgb()`.
    pub fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }
}

/// Row-vector 2D affine; same field layout as D2D's `Matrix3x2`
/// (`dx`/`dy` = `M31`/`M32`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub dx: f32,
    pub dy: f32,
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
        dx: 0.0,
        dy: 0.0,
    };

    /// Scale by `s`, then translate by `(tx, ty)` (translation unscaled).
    pub const fn scale_translate(s: f32, tx: f32, ty: f32) -> Self {
        Self {
            m11: s,
            m12: 0.0,
            m21: 0.0,
            m22: s,
            dx: tx,
            dy: ty,
        }
    }

    /// Multiply `self * other` (row-vector convention: apply `self` then `other`).
    pub fn then(&self, other: &Self) -> Self {
        Self {
            m11: self.m11 * other.m11 + self.m12 * other.m21,
            m12: self.m11 * other.m12 + self.m12 * other.m22,
            m21: self.m21 * other.m11 + self.m22 * other.m21,
            m22: self.m21 * other.m12 + self.m22 * other.m22,
            dx: self.dx * other.m11 + self.dy * other.m21 + other.dx,
            dy: self.dx * other.m12 + self.dy * other.m22 + other.dy,
        }
    }

    /// Create a transform that scales horizontally by `sx` around `anchor_x`.
    pub fn horizontal_scale_around(sx: f32, anchor_x: f32) -> Self {
        Self {
            m11: sx,
            m12: 0.0,
            m21: 0.0,
            m22: 1.0,
            dx: (1.0 - sx) * anchor_x,
            dy: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(Color),
    LinearGradient {
        start: Point,
        end: Point,
        stops: Vec<GradientStop>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClipShape {
    /// `antialiased: false` = ALIASED (gui update-rect clip), `true` = PER_PRIMITIVE.
    Rect { bounds: Bounds, antialiased: bool },
    /// Flat top edge, `radius`-rounded bottom corners (the old `push_body_clip`).
    BottomRounded { bounds: Bounds, radius: f32 },
}

impl ClipShape {
    pub const fn bounds(&self) -> Bounds {
        match *self {
            Self::Rect { bounds, .. } => bounds,
            Self::BottomRounded { bounds, .. } => bounds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_from_rect_uses_rect_right_arithmetic() {
        // 0.1 + 0.2 is the classic non-exact sum: the conversion must use
        // the same `x + width` expression as Rect::right().
        let r = Rect::new(0.1, 0.2, 0.2, 0.7);
        let b = Bounds::from(r);
        assert_eq!(b.left.to_bits(), r.x.to_bits());
        assert_eq!(b.right.to_bits(), r.right().to_bits());
        assert_eq!(b.bottom.to_bits(), r.bottom().to_bits());
    }

    #[test]
    fn color_from_rgb8_matches_div_255() {
        let c = Color::from_rgb8(12, 128, 255);
        assert_eq!(c.r.to_bits(), (12_f32 / 255.0).to_bits());
        assert_eq!(c.g.to_bits(), (128_f32 / 255.0).to_bits());
        assert_eq!(c.a, 1.0);
    }

    #[test]
    fn affine_identity_and_scale_translate() {
        assert_eq!(
            Affine::IDENTITY,
            Affine {
                m11: 1.0,
                m12: 0.0,
                m21: 0.0,
                m22: 1.0,
                dx: 0.0,
                dy: 0.0
            }
        );
        let t = Affine::scale_translate(0.5, 10.0, 20.0);
        assert_eq!(
            (t.m11, t.m22, t.dx, t.dy, t.m12, t.m21),
            (0.5, 0.5, 10.0, 20.0, 0.0, 0.0)
        );
    }

    #[test]
    fn rect_helpers_match_gallery_semantics() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert!(r.contains(10.0, 20.0));
        assert!(!r.contains(110.0, 70.0)); // exclusive
        assert!(r.contains_point((110.0, 70.0))); // inclusive
        assert_eq!(
            Rect::from_center_size((10.0, 10.0), 16.0, 16.0),
            Rect::new(2.0, 2.0, 16.0, 16.0)
        );
    }

    #[test]
    fn clip_shape_bounds_returns_underlying_bounds() {
        let b = Bounds::new(1.0, 2.0, 3.0, 4.0);
        let rect_clip = ClipShape::Rect {
            bounds: b,
            antialiased: false,
        };
        assert_eq!(rect_clip.bounds(), b);

        let rounded_clip = ClipShape::BottomRounded {
            bounds: b,
            radius: 8.0,
        };
        assert_eq!(rounded_clip.bounds(), b);
    }
}
