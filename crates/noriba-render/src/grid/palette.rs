//! The 256-colour xterm palette the grid painter resolves `Indexed`
//! colours against.

use noriba_config::RgbColor;

/// Full 256-colour xterm palette assembled from the user-configurable
/// 16-colour theme:
///
/// - 0..=15   : `theme.palette` (config-driven; theme = ANSI 8+8)
/// - 16..=231 : a 6x6x6 RGB cube using the standard xterm ramp
///   (0, 95, 135, 175, 215, 255)
/// - 232..=255: 24 grey levels from 8/8/8 up to 238/238/238 in steps of 10
///
/// Only the first 16 slots are theme-controlled because standard themes
/// (Solarized, Gruvbox, One Dark, …) define the base 16 and inherit the
/// xterm ramp for the rest; asking users to enumerate 240 extra colours
/// would be needless friction.
pub(crate) fn build_256_palette(theme_16: &[RgbColor; 16]) -> Vec<(u8, u8, u8)> {
    let mut out = Vec::with_capacity(256);
    for c in theme_16 {
        out.push((c.0, c.1, c.2));
    }
    const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    for &r in &CUBE_LEVELS {
        for &g in &CUBE_LEVELS {
            for &b in &CUBE_LEVELS {
                out.push((r, g, b));
            }
        }
    }
    for i in 0..24u8 {
        let v = 8 + i * 10;
        out.push((v, v, v));
    }
    out
}
