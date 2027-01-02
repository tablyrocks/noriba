//! Host PC side of fitting a remote terminal to the PC that is using it (#479).

use std::time::Instant;

use super::App;

impl App {
    /// Phase A: drain every host's fits. No size follows them yet; they are only counted into the trace log.
    pub(crate) fn sync_remote_fit(&mut self, now: Instant) {
        for host in self.messaging.values() {
            let fits = host.take_remote_fits(now);
            if !fits.is_empty() {
                tracing::trace!("mirror: {} viewer fits taken", fits.len());
            }
        }
    }
}

/// The smallest grid a viewer's wish can shrink a terminal to, as (columns, rows).
pub(crate) const MIN_FIT: (u16, u16) = (40, 10);

/// The size of a terminal whose layout is `layout` while `wish` is in force (`None`: nobody's).
pub(crate) fn decide(layout: (u16, u16), wish: Option<(u16, u16)>) -> (u16, u16) {
    // Never above the layout, which wins when it is itself below the minimum.
    let axis = |layout: u16, wish: u16, min: u16| wish.max(min).min(layout);
    match wish {
        None => layout,
        Some((cols, rows)) => (
            axis(layout.0, cols, MIN_FIT.0),
            axis(layout.1, rows, MIN_FIT.1),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_keeps_the_wish_within_the_layout_and_the_minimum() {
        assert_eq!(decide((400, 100), None), (400, 100));
        assert_eq!(decide((400, 100), Some((160, 45))), (160, 45));
        assert_eq!(decide((160, 45), Some((400, 100))), (160, 45)); // never larger
        assert_eq!(decide((400, 40), Some((160, 60))), (160, 40)); // each axis on its own
        assert_eq!(decide((400, 100), Some((5, 2))), (40, 10));
        assert_eq!(decide((400, 100), Some((0, 0))), (40, 10));
        assert_eq!(decide((30, 8), Some((5, 2))), (30, 8)); // the layout is below the minimum
    }
}
