//! Third-party notices: the hand-written list of bundled assets and the assembly of
//! `THIRD-PARTY-NOTICES.md` (#363).

mod assets;
mod render;

pub use assets::{Asset, AssetList, parse_assets, validate_assets};
pub use render::render;
