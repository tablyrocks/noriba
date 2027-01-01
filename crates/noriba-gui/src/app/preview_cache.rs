//! v0.5.10 (spec §3 B): whether each preview card redraws its scaled grid
//! this frame or shows the image the backend kept of it.
//!
//! `PreviewCardCache` is pure: a card refreshes on its first frame and
//! whenever its version changed at least `PREVIEW_REFRESH_MIN` after its
//! last refresh; a change sooner than that shows the kept image and reports
//! when the held-back refresh is due. A card whose pixel size or DPI
//! changed is always redrawn by the backend, so the plan ignores sizes.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use noriba_render::{LayerRequest, RenderBackend};

use super::App;
use super::frame_deadlines::AMBIENT_SNAP_SLACK;
use crate::state::ids::TerminalId;
use crate::widget_tree::WidgetTree;
use crate::widget_tree::node::WidgetNode;

/// The shortest time between two refreshes of one card.
pub const PREVIEW_REFRESH_MIN: Duration = Duration::from_millis(100);

/// What one card does this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardPlan {
    pub request: LayerRequest,
    /// When a held-back refresh is due (`None` when nothing waits).
    pub refresh_due: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
struct CardEntry {
    /// The version drawn at the last refresh.
    last_version: u64,
    last_refresh: Instant,
    planned: bool,
}

/// Per-terminal refresh bookkeeping of the preview cards (pure).
#[derive(Debug, Default)]
pub struct PreviewCardCache {
    cards: HashMap<TerminalId, CardEntry>,
}

impl PreviewCardCache {
    /// Plan `tid`'s card for a frame at `now`. `version` is `card_version`
    /// of what the card would show now.
    pub fn plan(&mut self, tid: TerminalId, version: u64, now: Instant) -> CardPlan {
        let id = layer_id(tid);
        let reuse = |refresh_due| CardPlan {
            request: LayerRequest {
                id,
                version,
                allow_stale: true,
            },
            refresh_due,
        };
        if let Some(entry) = self.cards.get_mut(&tid) {
            entry.planned = true;
            if entry.last_version == version {
                return reuse(None);
            }
            let due = entry.last_refresh + PREVIEW_REFRESH_MIN;
            if now + AMBIENT_SNAP_SLACK < due {
                return reuse(Some(due));
            }
        }
        self.cards.insert(
            tid,
            CardEntry {
                last_version: version,
                last_refresh: now,
                planned: true,
            },
        );
        CardPlan {
            request: LayerRequest {
                id,
                version,
                allow_stale: false,
            },
            refresh_due: None,
        }
    }

    /// The frame these plans were for was not presented: a refresh it
    /// recorded never reached the backend's kept image, so forget every
    /// card and let each refresh on the next frame instead of reusing a
    /// stale image as if it were current.
    pub fn frame_failed(&mut self) {
        self.cards.clear();
    }

    /// Forget terminals that were not planned in this frame.
    pub fn retain_planned(&mut self) {
        self.cards.retain(|_, entry| entry.planned);
        for entry in self.cards.values_mut() {
            entry.planned = false;
        }
    }
}

/// The version of a card's grid image: everything it is drawn from that
/// the backend's layer store does not key on itself (the store keys only
/// on the pixel size and DPI). `render_epoch` covers the theme, terminal
/// font and colour scheme. Never persisted, so `DefaultHasher` will do.
pub fn card_version(content_generation: u64, render_epoch: u64, cols: u16, rows: u16) -> u64 {
    let mut h = DefaultHasher::new();
    (content_generation, render_epoch, cols, rows).hash(&mut h);
    h.finish()
}

/// The layer-store id of `tid`'s card (one image per terminal).
fn layer_id(tid: TerminalId) -> u64 {
    let mut h = DefaultHasher::new();
    tid.hash(&mut h);
    h.finish()
}

impl App {
    /// Plan every preview card of `tree` into `preview_layers` (read by the
    /// card draw) and forget the cards it no longer has. Returns the
    /// earliest held-back refresh, for a `PreviewRefresh` deadline, only
    /// when the backend shows kept images (one that draws every layer
    /// fresh already shows the change this frame).
    pub(super) fn plan_preview_cards(
        &mut self,
        tree: &WidgetTree,
        now: Instant,
    ) -> Option<Instant> {
        self.preview_layers.clear();
        let mut earliest: Option<Instant> = None;
        let cards = tree.nodes.iter().map(|node| match node {
            // #476: also the floating card of a drag; its own may be scrolled away.
            WidgetNode::PreviewCarousel { cards, drag, .. } => {
                (cards.as_slice(), drag.as_ref().map(|d| &d.card))
            }
            _ => (&[][..], None),
        });
        let cards = cards.flat_map(|(cards, floating)| cards.iter().chain(floating));
        for card in cards {
            // One plan per terminal and frame: a second one would take back the
            // refresh the first one asked for.
            if self.preview_layers.contains_key(&card.tid) {
                continue;
            }
            let Some(session) = self.sessions.get(&card.tid) else {
                continue;
            };
            let version = card_version(
                session.content_generation(),
                self.render_epoch,
                session.cols(),
                session.rows(),
            );
            let plan = self.preview_cache.plan(card.tid, version, now);
            self.preview_layers.insert(card.tid, plan.request);
            if let Some(due) = plan.refresh_due {
                earliest = Some(earliest.map_or(due, |e| e.min(due)));
            }
        }
        self.preview_cache.retain_planned();
        earliest.filter(|_| self.backend.caches_layers())
    }

    /// Something every preview image is drawn from changed (theme,
    /// terminal font or colour scheme, DPI): no kept image may be shown
    /// again, and every card refreshes on its next frame instead of
    /// waiting out its throttle.
    pub(super) fn bump_render_epoch(&mut self) {
        self.render_epoch = self.render_epoch.wrapping_add(1);
        self.preview_cache = PreviewCardCache::default();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{PREVIEW_REFRESH_MIN, PreviewCardCache};
    use crate::state::ids::TerminalId;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn first_plan_refreshes() {
        let mut cache = PreviewCardCache::default();
        let plan = cache.plan(TerminalId::new(), 7, Instant::now());
        assert!(!plan.request.allow_stale);
        assert_eq!(plan.request.version, 7);
        assert_eq!(plan.refresh_due, None);
    }

    #[test]
    fn unchanged_version_reuses_without_a_deadline() {
        let mut cache = PreviewCardCache::default();
        let (tid, t0) = (TerminalId::new(), Instant::now());
        cache.plan(tid, 7, t0);
        let plan = cache.plan(tid, 7, t0 + ms(500));
        assert!(plan.request.allow_stale);
        assert_eq!(plan.refresh_due, None);
    }

    #[test]
    fn a_change_within_100ms_waits_and_reports_the_deadline() {
        let mut cache = PreviewCardCache::default();
        let (tid, t0) = (TerminalId::new(), Instant::now());
        cache.plan(tid, 7, t0);
        let plan = cache.plan(tid, 8, t0 + ms(30));
        assert!(plan.request.allow_stale);
        assert_eq!(plan.request.version, 8);
        assert_eq!(plan.refresh_due, Some(t0 + PREVIEW_REFRESH_MIN));
        // Still waiting a little later, with the same deadline.
        let plan = cache.plan(tid, 9, t0 + ms(70));
        assert!(plan.request.allow_stale);
        assert_eq!(plan.refresh_due, Some(t0 + ms(100)));
    }

    #[test]
    fn a_change_after_100ms_refreshes_now() {
        let mut cache = PreviewCardCache::default();
        let (tid, t0) = (TerminalId::new(), Instant::now());
        cache.plan(tid, 7, t0);
        cache.plan(tid, 8, t0 + ms(30));
        let plan = cache.plan(tid, 8, t0 + ms(100));
        assert!(!plan.request.allow_stale);
        assert_eq!(plan.refresh_due, None);
        // The refresh restarts the throttle window.
        let plan = cache.plan(tid, 9, t0 + ms(150));
        assert!(plan.request.allow_stale);
        assert_eq!(plan.refresh_due, Some(t0 + ms(200)));
    }

    #[test]
    fn a_wake_up_a_few_ms_early_of_the_throttle_still_refreshes() {
        let mut cache = PreviewCardCache::default();
        let (tid, t0) = (TerminalId::new(), Instant::now());
        cache.plan(tid, 7, t0);
        let plan = cache.plan(tid, 8, t0 + ms(50));
        assert!(plan.request.allow_stale, "50 ms is too soon");
        let plan = cache.plan(tid, 8, t0 + ms(100) - ms(10));
        assert!(
            !plan.request.allow_stale,
            "within the slack of the due time"
        );
        assert_eq!(plan.refresh_due, None);
    }

    #[test]
    fn a_failed_frame_makes_the_next_frame_refresh() {
        let mut cache = PreviewCardCache::default();
        let (tid, t0) = (TerminalId::new(), Instant::now());
        cache.plan(tid, 7, t0);
        cache.retain_planned();
        // The next version is planned as a refresh, but the frame fails
        // before the card is drawn.
        assert!(!cache.plan(tid, 8, t0 + ms(200)).request.allow_stale);
        cache.frame_failed();
        // The next frame must not reuse the image kept of version 7.
        let plan = cache.plan(tid, 8, t0 + ms(210));
        assert!(!plan.request.allow_stale);
        assert_eq!(plan.refresh_due, None);
    }

    #[test]
    fn retain_planned_forgets_closed_terminals() {
        let mut cache = PreviewCardCache::default();
        let (kept, closed, t0) = (TerminalId::new(), TerminalId::new(), Instant::now());
        cache.plan(kept, 1, t0);
        cache.plan(closed, 1, t0);
        cache.retain_planned();
        // Next frame: only `kept` is still shown.
        cache.plan(kept, 2, t0 + ms(10));
        cache.retain_planned();
        // `closed` is a first plan again (refresh now); `kept` is remembered.
        assert!(!cache.plan(closed, 1, t0 + ms(20)).request.allow_stale);
        assert!(cache.plan(kept, 2, t0 + ms(20)).request.allow_stale);
    }

    #[test]
    fn each_terminal_gets_its_own_layer_id() {
        let mut cache = PreviewCardCache::default();
        let (a, b, t0) = (TerminalId::new(), TerminalId::new(), Instant::now());
        let (pa, pb) = (cache.plan(a, 1, t0), cache.plan(b, 1, t0));
        assert_ne!(pa.request.id, pb.request.id);
        assert_eq!(cache.plan(a, 1, t0).request.id, pa.request.id);
    }

    #[test]
    fn the_version_follows_every_input() {
        let base = super::card_version(1, 1, 80, 24);
        assert_eq!(super::card_version(1, 1, 80, 24), base);
        for other in [
            super::card_version(2, 1, 80, 24),
            super::card_version(1, 2, 80, 24),
            super::card_version(1, 1, 81, 24),
            super::card_version(1, 1, 80, 25),
        ] {
            assert_ne!(other, base);
        }
    }
}
