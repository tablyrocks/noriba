//! Design tokens: the palette of each app theme, typography, radii and
//! elevation (spec §6).
//!
//! Every widget must read colors / typography / radii / elevation from
//! here — no hardcoded values are allowed anywhere else in the crate.
//!
//! Pure data — no D2D dependency — so unit tests run on any platform.

pub mod elevation;
pub mod palette;
pub mod radius;
pub mod themes;
pub mod typography;

pub use elevation::{Elevation, ShadowLayer};
pub use palette::{BRAND_WINDOWS, Palette, Rgb};
pub use radius::Radius;
pub use typography::{FontFamily, TextStyle};
