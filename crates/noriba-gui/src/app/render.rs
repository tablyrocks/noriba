//! The per-frame render pipeline: pump sessions, sync titles/cwd/bell,
//! build the widget tree, resize sessions to the active layout, and
//! walk-and-draw. Also hosts every geometry query derived from the
//! most recent frame's widget tree (`hit_test_at`, `main_terminal_*`,
//! `cursor_pixel_pos`, `pixel_to_cell`) since they all read
//! `self.last_tree`.

use std::time::Instant;

use noriba_gallery::primitives::Rect;
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gallery::widgets::MainTerminalContainer;

use super::PlatformBackend;
use super::badges::{apply_session_badges, tree_has_status_label, tree_has_tooltip};
use noriba_render::{Affine, Bounds, Canvas, ClipShape, Color, RenderBackend, RenderFrame};

use crate::animation::AnimationState;
use crate::hit_test::HitTestMap;
use crate::shadows::PhaseShadows;
use crate::widget_id::WidgetId;
use crate::widget_tree::build::build_widget_tree_at;
use crate::widget_tree::draw::{GridDrawContext, walk_and_draw};
use crate::widget_tree::{WidgetNode, WidgetTree};

use super::sync::should_skip_paint;
use super::{App, AppError, WINDOW_PADDING_DIP};

/// Convert client-area pixel coordinates — which the OS delivers in
/// *physical* client pixels — to a `(col, screen_row)` cell address.
/// `cell_w` / `cell_h` are DIPs, so the caller passes `present_scale()`
/// as `scale`: the factor that takes DIPs to physical pixels. Kept as
/// a free function so unit tests can drive it with arbitrary cell
/// metrics and scale without spinning up a Direct2D device.
pub(super) fn pixel_to_cell_math(
    x: i32,
    y: i32,
    cell_w: f32,
    cell_h: f32,
    scale: f32,
    cols: u16,
    rows: u16,
) -> (u16, u16) {
    let effective_w = (cell_w * scale).max(1.0);
    let effective_h = (cell_h * scale).max(1.0);
    let col = if x <= 0 {
        0
    } else {
        let c = (x as f32 / effective_w).floor() as i32;
        c.clamp(0, cols as i32 - 1) as u16
    };
    let row = if y <= 0 {
        0
    } else {
        let r = (y as f32 / effective_h).floor() as i32;
        r.clamp(0, rows as i32 - 1) as u16
    };
    (col, row)
}

/// Whether `tree` lays out a viewer card (the active terminal's).
fn tree_has_viewer(tree: &WidgetTree) -> bool {
    tree.nodes
        .iter()
        .any(|node| matches!(node, WidgetNode::ViewerContainer { .. }))
}

/// #169: whether `tree` lays out a browser card (the active terminal's).
fn tree_has_browser(tree: &WidgetTree) -> bool {
    tree.nodes
        .iter()
        .any(|node| matches!(node, WidgetNode::BrowserContainer { .. }))
}

/// Whether `tree` shows a viewer `✨ Updated` flash. It fades by time
/// alone, so a frame that drew one forces the next frame full.
fn tree_has_viewer_flash(tree: &WidgetTree) -> bool {
    tree.nodes.iter().any(|node| {
        matches!(
            node,
            WidgetNode::ViewerContainer { view, .. } if view.updated_alpha > 0.0
        )
    })
}

/// Viewport rect for the widget-tree layout, in DIPs, for a surface of
/// `size_px` physical pixels at DPI `scale`. See `App::viewport_rect_dip`
/// for the rationale behind the division and the `WINDOW_PADDING_DIP`
/// inset; kept free so the snapshot harness can lay out an offscreen
/// target whose size differs from the swap chain's.
pub(super) fn viewport_rect_for(size_px: (u32, u32), scale: f32) -> Rect {
    let (w, h) = size_px;
    let pad = WINDOW_PADDING_DIP;
    let inner_w = ((w as f32 / scale) - pad * 2.0).max(0.0);
    let inner_h = ((h as f32 / scale) - pad * 2.0).max(0.0);
    Rect::new(pad, pad, inner_w, inner_h)
}

/// Everything `draw_scene` reads besides the canvas, borrowed disjointly
/// from `App` by `split_for_draw` so the render backend (which produces
/// the canvas) and the painter can be borrowed at the same time.
pub(super) struct SceneInputs<'a> {
    pub palette: &'a Palette,
    pub fonts: &'a UiFonts,
    pub shadows: &'a PhaseShadows,
    pub animations: &'a AnimationState,
    pub grid: GridDrawContext<'a>,
    pub modal_active: bool,
}

impl SceneInputs<'_> {
    /// A shorter-lived copy for one `draw_scene` call: shared refs are
    /// copied and the painter is reborrowed mutably, so one
    /// `split_for_draw` can feed several draws (the snapshot harness
    /// draws each scene repeatedly to time it). Sole caller is
    /// `test_render_offscreen` (the pixel snapshot harness).
    pub(super) fn reborrow(&mut self) -> SceneInputs<'_> {
        SceneInputs {
            palette: self.palette,
            fonts: self.fonts,
            shadows: self.shadows,
            animations: self.animations,
            grid: GridDrawContext {
                painter: &mut *self.grid.painter,
                sessions: self.grid.sessions,
                blink_visible: self.grid.blink_visible,
                cursor_blinking: self.grid.cursor_blinking,
                composition: self.grid.composition,
                window_focused: self.grid.window_focused,
                preview_layers: self.grid.preview_layers,
                remote: self.grid.remote,
                link_underline: self.grid.link_underline,
            },
            modal_active: self.modal_active,
        }
    }
}

/// The frame's drawing, in production order: full-surface clear, optional
/// update-region clip (ALIASED), widget walk, clip pop, identity transform.
/// Shared by `App::render` and the pixel-snapshot harness so the snapshot
/// covers the real draw order (spec §6.3 / §7.2).
pub(super) fn draw_scene(
    canvas: &mut dyn Canvas,
    tree: &WidgetTree,
    mut inputs: SceneInputs<'_>,
    now: Instant,
    update_clip: Option<Bounds>,
    bell_flash_alpha: Option<f32>,
) -> HitTestMap {
    // Clearing the whole surface is the frame's job, not any single
    // widget's. No explicit transform is set here — the canvas sits at
    // identity (`ScaledTerminalRenderer` is the only widget that touches
    // the transform and always resets itself), and the identity
    // `set_transform` at the end of this function reasserts it in case a
    // future widget forgets.
    let [r, g, b, a] = inputs.palette.canvas.to_rgba_f32(1.0);
    canvas.clear(Color { r, g, b, a });

    // v0.4.7: bracket walk_and_draw with an ALIASED axis-aligned clip
    // when the current update region is smaller than the full client
    // area (the caller passes `None` for full repaints).
    if let Some(bounds) = update_clip {
        canvas.push_clip(ClipShape::Rect {
            bounds,
            antialiased: false,
        });
    }

    let mut hits = HitTestMap::new();
    // Draw errors are deferred into the canvas (the frame then ends
    // without presenting), so the walk always runs to completion and the
    // clip above is always popped.
    walk_and_draw(
        tree,
        canvas,
        now,
        inputs.palette,
        inputs.fonts,
        inputs.shadows,
        inputs.animations,
        Some(&mut inputs.grid),
        &mut hits,
        inputs.modal_active,
        bell_flash_alpha,
    );

    if update_clip.is_some() {
        canvas.pop_clip();
    }

    // Identity, same as the old `frame.reset_transform()`.
    canvas.set_transform(Affine::IDENTITY);
    hits
}

impl App {
    /// Viewport rect for the widget-tree layout, in DIPs. The client
    /// area (`self.backend.size()`) is physical pixels; dividing by
    /// `present_scale()` (= DPI, the same factor `pixel_to_cell_math`
    /// uses) undoes the DPI scaling D2D's device context applies.
    ///
    /// Inset by `WINDOW_PADDING_DIP` on every side so the widget tree
    /// does not sit flush with the window's client-area edge — the
    /// leftover strip is filled by `App::render`'s `Clear` with the
    /// canvas background, giving the whole app a soft margin.
    /// Downstream (layout engine → widget tree → hit map → pixel_to_cell)
    /// treats this rect as authoritative, so the inset propagates
    /// consistently without touching any other call site.
    fn viewport_rect_dip(&self) -> Rect {
        viewport_rect_for(self.backend.size(), self.present_scale())
    }

    /// Disjoint field borrows for one frame's drawing: the render backend
    /// (which produces the frame's canvas) alongside every input
    /// `draw_scene` reads, including the mutably borrowed grid painter.
    /// Shared by `render` and the offscreen snapshot harness
    /// (`test_render_offscreen`) so both draw from identical inputs.
    pub(super) fn split_for_draw(&mut self) -> (&mut PlatformBackend, SceneInputs<'_>) {
        // A modal gates all foreground input while it's open, so the
        // terminal caret reads as inactive too — force the "off" blink
        // phase rather than let a stale phase happen to show it lit.
        let blink_visible = if self.state.modal_stack.is_empty() {
            self.blink.visible()
        } else {
            false
        };
        let window_focused = self.grid_window_focused();
        let inputs = SceneInputs {
            palette: &self.palette,
            fonts: &self.fonts,
            shadows: &self.shadows,
            animations: &self.animations,
            grid: GridDrawContext {
                painter: &mut self.painter,
                sessions: &self.sessions,
                blink_visible,
                cursor_blinking: self.cursor_blinking,
                composition: self.composition.as_ref(),
                window_focused,
                preview_layers: &self.preview_layers,
                remote: &self.state.remote,
                link_underline: self.link_hover_state.spans_for(self.state.active_terminal),
            },
            modal_active: !self.state.modal_stack.is_empty(),
        };
        (&mut self.backend, inputs)
    }

    /// Resize every live session belonging to the active project to
    /// `MainTerminalContainer`'s body-rect cell dimensions — not to each
    /// session's own `PreviewCard` rect, which is a scaled-down miniature
    /// rather than a second independent grid size. Every session renders
    /// at "main terminal grid size" so a `PreviewCard`'s `ScaledTerminalRenderer`
    /// always downscales from a consistent, correctly-proportioned source;
    /// letting background sessions drift to whatever `(cols, rows)` they
    /// were last active at would otherwise skew their preview aspect and
    /// overflow the card body (bounded by `ScaledTerminalRenderer`'s own
    /// clip, but still visibly wrong). `Session::resize` itself no-ops
    /// when `(cols, rows)` is unchanged, so no extra delta bookkeeping is
    /// needed to debounce sub-cell layout churn (e.g. during a splitter
    /// drag). #479: a terminal sized for a viewing PC gets `fitted_size`
    /// instead, in whatever project it is.
    pub(super) fn resize_all_project_sessions_to_layout(&mut self, tree: &WidgetTree) {
        let (cw, ch) = self.painter.cell_size();
        let Some((cols, rows)) = tree.nodes.iter().find_map(|node| match node {
            WidgetNode::MainTerminalContainer { rect, .. } => {
                let area = MainTerminalContainer::new(*rect, "").grid_area_rect();
                let cols = (area.width / cw).floor().max(1.0) as u16;
                let rows = (area.height / ch).floor().max(1.0) as u16;
                Some((cols, rows))
            }
            _ => None,
        }) else {
            return;
        };
        // #479: recorded before the active project is looked at; fitted terminals keep their viewer's size.
        self.remote_fits.layout = Some((cols, rows));
        self.resize_fitted_sessions();

        let Some(pid) = self.state.active_project else {
            return;
        };
        let Some(project) = self.state.projects.iter().find(|p| p.id == pid) else {
            return;
        };
        let tids: Vec<_> = project.terminals.iter().map(|t| t.id).collect();
        for tid in tids {
            let (cols, rows) = self.fitted_size(tid, (cols, rows));
            if let Some(session) = self.sessions.get_mut(&tid)
                && let Err(err) = session.resize(cols, rows)
            {
                tracing::warn!(?err, ?tid, "failed to resize session to its layout rect");
            }
        }
    }

    /// Record one frame of `kind` and emit the periodic debug line.
    pub(super) fn note_frame(&mut self, kind: super::frame_stats::FrameKind, now: Instant) {
        self.frame_stats.record(kind);
        if let Some(c) = self.frame_stats.take_if_due(now) {
            tracing::info!(
                target: "noriba_gui::render",
                full = c.full,
                partial = c.partial,
                skipped_hidden = c.skipped_hidden,
                skipped_echo_wait = c.skipped_echo_wait,
                skipped_ambient = c.skipped_ambient,
                skipped_device_retry = c.skipped_device_retry,
                "frame stats (last 10 s)"
            );
        }
    }

    pub fn render(&mut self) -> Result<(), AppError> {
        // #354: safety net so the IME state never drifts from the focus.
        self.sync_ime_off();
        // === Phase A: state updates (always runs, even while minimized) ===
        // #148: sampled before Phase A, which may arm the ambient tick itself.
        let deadline_due = self.frame_deadlines.due(Instant::now());
        // Advance the top modal's open/close animation before anything
        // else reads `AppState::modal_stack` this frame — `build_widget_tree`
        // (below) shapes `WidgetNode::Modal`'s alpha/scale from
        // `Modal::animation`, so a transition decided here must land
        // before that read, not after.
        self.drive_modal_animation();

        // Always pump PTY bytes into every session's Terminal state —
        // never let the OS buffer fill just because we're waiting for an
        // ESU on the active one, or because the window is minimized.
        // Background OSC 133 completion notifications, crash notifications, bell
        // taskbar flashes, and dead-session detection all keep firing.
        // Forward any host-response bytes each session queued while parsing
        // that feed (DSR/CPR replies, later DA/DECRQM) back into its PTY.
        // Drained right after `pump` — for EVERY session, not just the
        // active one — and before the minimized gate / `SyncPending` early
        // return below, so a background session's shell integration hook
        // (e.g. zsh's PROMPT_SP emitting `ESC[6n` every prompt) never
        // stalls waiting for a reply just because it's inactive, the
        // window is minimized, or the active session is mid-ESU (D19).
        //
        // v0.5.0-mac.5b final review C1: bytes fed here were announced by
        // a wake whose Full request an earlier frame may already have
        // taken, so feeding any forces this frame full (`FramePolicy`).
        // A session that used its whole pump budget may have more queued
        // with no wake left to announce it: the active one re-requests a
        // frame (v0.5.10: one that survives Windows' post-paint
        // `ValidateRect`), a background one a wake-only frame (#148).
        let mut fed = false;
        let mut backlog = false;
        let mut background_backlog = false;
        let mut change = noriba_terminal::FedChange::Nothing;
        // #148: whether the active terminal or only background ones changed.
        let mut fed_summary = super::ambient::FedSummary::default();
        let active = self.state.active_terminal;
        // #288: a gated delivery queue waits for its terminal to go quiet; an
        // ordinary frame with no queue pays only this `is_empty()` check.
        let track_output =
            !self.deliveries.is_empty() && self.deliveries.values().any(|q| q.is_gated());
        let mut printed: Vec<crate::state::ids::TerminalId> = Vec::new();
        for (tid, session) in self.sessions.iter_mut() {
            let pumped = session.pump();
            fed |= pumped.bytes_fed > 0;
            if track_output && pumped.bytes_fed > 0 {
                printed.push(*tid);
            }
            // #148: a background backlog drains on wake-only frames, drawn on the tick.
            if Some(*tid) == active {
                backlog |= pumped.hit_budget;
            } else {
                background_backlog |= pumped.hit_budget;
            }
            change = change.max(pumped.change);
            fed_summary.note_local(Some(*tid) == active, pumped.change);
            let response = session.drain_terminal_out();
            if !response.is_empty()
                && let Err(err) = session.send(&response)
            {
                tracing::warn!(?err, ?tid, "failed to forward terminal response to pty");
            }
        }
        self.frame_policy.note_changes(fed, false);
        if !printed.is_empty() {
            let printed_at = Instant::now();
            for tid in printed {
                self.note_delivery_output(tid, printed_at);
            }
        }
        // The re-requests below concern the main window only, so they do
        // not repaint a native modal window (v0.4.19).
        if backlog {
            self.window().request_frame_after_render();
        }
        if background_backlog {
            self.request_background_backlog_frame();
        }

        // Reap any session whose shell has exited since the last frame (v0.4.2).
        let reaped = self.reap_exited_sessions();
        fed_summary.active |= reaped;

        // Mirror each session's live OSC 0/2 title into its `TerminalSpec.name`
        // so the sidebar / PreviewCard / MainTerminalContainer widgets — which
        // only ever read `TerminalSpec.name` — pick it up without their own
        // Session lookups.
        // Sync order matters: sync_terminal_cwds runs AFTER sync_terminal_names so a
        // same-frame cwd change wins over an unchanged title (Last-Change-Wins by call
        // order; see spec §4.1). Reversing this order would let fixed prompt titles
        // clobber cwd-derived names.
        self.sync_terminal_names();
        self.sync_terminal_cwds();
        fed_summary = fed_summary.merge(self.sync_remote_terminals(Instant::now()));
        // v0.5.17: whether the blink tick may run depends on the active terminal
        // being remote or local (and the reply panel), and every path that
        // switches it - click, cycle, notification, restore - ends in a frame.
        self.refresh_blink_tick_awake();
        self.run_notification_syncs();
        self.sync_passcode_store();
        self.sync_shell_probe();
        self.flush_pending_notices();
        let colliding = self.state.colliding_project_ids();
        self.sync_messaging_hosts_in(&colliding);
        self.sync_messaging_notices(Instant::now());
        self.sync_name_collision_notices_in(&colliding);
        self.sync_stored_passcode_notices_in(&colliding);
        self.sync_viewer_requests();
        self.sync_messaging_incoming();
        self.sync_named_status_modal();
        self.sync_project_peers_modal();
        self.sync_viewer_fit(Instant::now());
        self.sync_remote_fit(Instant::now());
        self.sync_remote_input();
        self.sync_deliveries(Instant::now());
        self.sync_remote_seen();
        self.sync_mirror_publish(Instant::now());
        self.sync_viewer_activation();
        self.sync_browser_events();
        self.sync_viewer_documents();
        self.sync_link_probes();
        self.sync_status_item(Instant::now());
        // v0.4.6 kept the Running elapsed-second counter live by invalidating
        // in Phase B (66 ms, v0.4.7: 500 ms deferred). #158 (R9): an
        // invalidate during render queued a second full macOS frame, so the
        // header label's next visible change is a deadline instead
        // (`status_label_tick`), disarmed here while the window is hidden.
        self.sync_status_label_deadline(Instant::now());
        // #239: a drag held near the rail's edge scrolls it one step per
        // deadline frame; the deadline's wake-up repaints (no invalidate here).
        self.step_rail_autoscroll(Instant::now());

        // === Gate 1: hidden bypass (minimized, or occluded on macOS) ===
        // v0.4.7: Phase A (above) must run so background OSC 133 completion
        // notifications, crash notifications, bell taskbar flashes, and dead-session
        // detection all keep firing while the window is iconified.
        // Phase B (widget tree + GPU) is skipped — a minimized or occluded
        // window can't display anything anyway.
        if self.state.window_state.is_hidden() {
            // #397: the restore's WM_PAINT retries a lost device itself.
            self.frame_deadlines
                .disarm(super::DeadlineKind::DeviceRecovery);
            self.note_frame(super::frame_stats::FrameKind::SkippedHidden, Instant::now());
            return Ok(());
        }

        // === Phase B: GPU rendering pipeline ===
        self.sync_device_generation();

        // Sync watchdog (existing behavior).
        let now = Instant::now();
        let sync_pending = self
            .state
            .active_terminal
            .and_then(|tid| self.sessions.get(&tid))
            .is_some_and(|session| should_skip_paint(session, now));
        if sync_pending {
            // Ask the caller to re-invalidate after a short delay so the
            // 150ms watchdog eventually forces a flush even if ESU never
            // arrives. `InputRouter::render_frame` arms the actual OS
            // timer via `InputHost::arm_sync_watchdog`.
            return Err(AppError::SyncPending);
        }
        // v0.5.10 (Task 13): a cursor-hide-only chunk in a key's echo wait
        // draws nothing; the echo or the armed deadline paints.
        let fed_change = (fed && !reaped).then_some(change);
        if self.frame_deadlines.may_skip_frame(fed_change, now) {
            self.note_frame(super::frame_stats::FrameKind::SkippedEchoWait, now);
            return Ok(());
        }
        // #148: a frame only a wake asked for, with nothing new in the active terminal, waits for the ambient tick.
        if self.defer_ambient_frame(fed_summary, deadline_due, now) {
            return Ok(());
        }

        let viewport = self.viewport_rect_dip();
        let cell_metrics = self.painter.cell_size();
        self.refresh_modal_presentation();
        self.sync_previews_hidden();
        self.feed_modal_live();
        let mut tree = build_widget_tree_at(
            &mut self.state,
            viewport,
            cell_metrics,
            now,
            self.home_dir.as_deref(),
        );
        tree.set_rail_drag(self.rail_drag_view());
        apply_session_badges(
            &mut tree,
            &self.state,
            &self.sessions,
            &self.state.attention,
            &self.messaging,
            &self.state.remote,
        );
        self.mark_peer_attention(&mut tree);
        self.mark_held_deliveries(&mut tree);
        self.mark_remote_fit(&mut tree);
        self.resize_all_project_sessions_to_layout(&tree);
        self.sync_viewer_fit(now);

        // A page this frame cannot show must not keep the keys: drop its
        // focus before drawing, so this frame already declares it unfocused.
        self.drop_viewer_focus_if_hidden(tree_has_viewer(&tree));
        self.drop_browser_focus_if_hidden(tree_has_browser(&tree));

        // The `✨ Updated` flash fades by time alone: keep the anim tick
        // awake and frames coming while it shows, and re-evaluate the tick
        // once more shortly after it ended so it can go back to sleep.
        let viewer_flash = tree_has_viewer_flash(&tree);
        if viewer_flash {
            self.window().request_frame_after_render();
        }
        if self
            .state
            .viewer
            .flash_active(now, std::time::Duration::from_millis(500))
        {
            self.refresh_anim_tick_awake();
        }

        let bell_flash_alpha = if let Some(anim) = self.bell_flash {
            let alpha = anim.alpha_at(now);
            if alpha.is_some() {
                self.refresh_anim_tick_awake();
                self.window().request_frame_after_render();
            } else {
                self.bell_flash = None;
                self.refresh_anim_tick_awake();
            }
            alpha
        } else {
            None
        };

        // v0.4.7: bracket walk_and_draw with a PushAxisAlignedClip when the
        // current update region is smaller than the full client area. Full
        // repaints (WM_NORIBA_WAKE / resize / focus recovery) leave the
        // update region full and get None here — no clip pushed, walk runs
        // normally. Computed before `split_for_draw` below borrows
        // `self.painter` mutably.
        let clip_dip = self
            .window()
            .get_update_rect(self.present_scale())
            .map(|r| Bounds {
                left: r.x,
                top: r.y,
                right: r.x + r.width,
                bottom: r.y + r.height,
            });
        // The backend's own DPI, not `self.dpi_scale`: the backend is the
        // one that draws, and it records a new scale even while its device
        // is lost (`rescale` then adopts it too), so the two agree.
        let scale = self.backend.dpi_scale();
        self.sync_sidebar_age_deadline(&tree, now);
        self.sync_status_motion_deadline(&tree, now);
        // v0.5.0-mac.5b final review: the dirt above is still taken (so it
        // cannot leak into a later frame), but a frame whose Phase A or
        // predecessor changed something no request covered is full. Only
        // a backend with real partial frames (macOS) applies it; Windows'
        // update-region clip (v0.4.7) stays exactly as it was.
        let force_full =
            self.window().supports_partial_redraw() && self.frame_policy.must_be_full();
        let clip_dip = clip_dip.filter(|_| !force_full);
        let partial = clip_dip.is_some();
        let drew_time_driven = bell_flash_alpha.is_some()
            || self.animations.is_active_at(now)
            || self.is_modal_animating()
            || tree_has_status_label(&tree)
            || tree_has_tooltip(&tree)
            || viewer_flash;
        if let Some(at) = self.plan_preview_cards(&tree, now) {
            self.arm_ambient_deadline(super::DeadlineKind::PreviewRefresh, at);
        }
        // #397: a frame between retries holds the GPU draw (the retry paces the attempts).
        if self.device_retry_pending(now) {
            self.hold_frame_for_device_retry(now);
            return Ok(());
        }
        let generation_before = noriba_render::RenderBackend::device_generation(&self.backend);
        let drawn = self.draw_frame(&tree, now, scale, clip_dip, bell_flash_alpha);
        self.on_frame_result_device(&drawn, now);
        match drawn {
            Ok(hits) => {
                self.after_presented_frame_device(generation_before);
                self.frame_policy.frame_presented(partial, drew_time_driven);
                self.last_tree = Some(tree);
                self.hits = hits;
                let surface = self.viewer_surface();
                self.note_viewer_declared(surface.as_ref());
                self.window().set_viewer_surface(surface);
                // Both sides are declared every frame; the one not in front
                // is `None`, which hides its view.
                let browser = self.browser_surface();
                self.note_browser_declared(browser.as_ref());
                self.window().set_browser_surface(browser);
                self.note_frame(super::frame_stats::FrameKind::presented(partial), now);
                self.finish_frame_deadlines(now);
                self.window().end_render();
                Ok(())
            }
            Err(err) => {
                // The dirt is gone and nothing reached the screen.
                self.frame_policy.frame_failed();
                self.preview_cache.frame_failed();
                self.window().end_render();
                Err(err)
            }
        }
    }

    /// Open, draw and present one frame: partial when `clip_dip` is set
    /// (macOS blink-only frames; D2D treats both alike), full otherwise.
    fn draw_frame(
        &mut self,
        tree: &WidgetTree,
        now: Instant,
        scale: f32,
        clip_dip: Option<Bounds>,
        bell_flash_alpha: Option<f32>,
    ) -> Result<HitTestMap, AppError> {
        let (backend, inputs) = self.split_for_draw();
        let mut frame = match clip_dip {
            Some(b) => backend.begin_partial_frame(
                scale,
                Rect::new(b.left, b.top, b.right - b.left, b.bottom - b.top),
            )?,
            None => backend.begin_frame(scale)?,
        };
        let hits = draw_scene(
            frame.canvas(),
            tree,
            inputs,
            now,
            clip_dip,
            bell_flash_alpha,
        );
        frame.end_frame()?;
        Ok(hits)
    }

    /// Which widget, if any, covers client-area point `(x, y)`.
    ///
    /// The widget tree's rects (and therefore the hit-test map built from
    /// them) are in DIPs, so callers must convert Win32's physical client
    /// pixels via `present_scale()` before querying (see
    /// `Runner::physical_to_dip` in `platform/windows/runner.rs`). Queries the hit-test map
    /// built during the most recent successful `render`; `None` before
    /// the first frame or when the point misses every widget.
    pub fn hit_test_at(&self, x: f32, y: f32) -> Option<WidgetId> {
        // v0.4.19: while a native modal window is up, every pointer event
        // comes from it (its owner is disabled), in its client DIPs.
        // A miss (a corner outside the frame's rounded hit rect, or a click
        // before the window's first paint) still lands on the modal, never
        // on the terminal behind it: there is no scrim to catch it.
        if self.modal_is_native() {
            return self.modal_hits.query(x, y).or(Some(WidgetId::ModalFrame));
        }
        self.hits.query(x, y)
    }

    /// The main terminal's body rect (below its header) in DIPs, from
    /// the most recent successful `render`. `None` before the first
    /// frame or when the current layout has no `MainTerminalContainer`
    /// node (e.g. the active project has no terminals — spec §4.1's
    /// `Empty` state). Used by `Runner::on_mouse_down` to translate a
    /// `WidgetId::MainTerminal` hit into body-local coordinates for
    /// `WidgetAction::MainTerminalBody`.
    pub fn main_terminal_body_rect(&self) -> Option<Rect> {
        let tree = self.last_tree.as_ref()?;
        tree.nodes.iter().find_map(|node| match node {
            WidgetNode::MainTerminalContainer { rect, .. } => {
                Some(MainTerminalContainer::new(*rect, "").body_rect())
            }
            _ => None,
        })
    }

    /// Alias of `main_terminal_body_rect` for the v0.3.5 file-drop path
    /// (see `crate::drop`), which rejects a drop that lands outside the
    /// terminal body. Kept as a distinct, private accessor so the drop
    /// gate's call site reads self-documenting without implying it
    /// shares `main_terminal_body_rect`'s public click-routing contract.
    pub(super) fn main_terminal_body_rect_dip(&self) -> Option<Rect> {
        self.main_terminal_body_rect()
    }

    /// v0.4.7: full-area invalidate for cursor blink.
    ///
    /// Originally implemented as a partial invalidate restricted to the
    /// MainTerminal `body_rect`, on the assumption that the D2D clip
    /// bracket in `render` would let the GPU skip rasterizing the
    /// clipped-out regions cheaply. That assumption is wrong for our
    /// swap chain: `RenderSurface` uses `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`
    /// (see `crates/noriba-render/src/swapchain.rs`), which preserves
    /// back-buffer contents *within the queue* but does not composite
    /// unchanged pixels from the previously-presented buffer unless
    /// `Present1` is called with `pDirtyRects`. With a queue depth of
    /// two and plain `Present()`, a partial-region blink invalidate
    /// leaves the Sidebar / PreviewCarousel / Splitter / ProjectHeaderBar
    /// regions of the next backbuffer holding stale content
    /// from N frames ago — which manifests as "everything but the main
    /// terminal disappears until you wiggle the mouse" (mouse hover
    /// invalidates full-area).
    ///
    /// Correct partial-invalidation is deferred to a future revision
    /// that migrates to `Present1 + pDirtyRects`; until then, fall
    /// back to a full-area invalidate so every blink frame refreshes
    /// the whole backbuffer.
    ///
    /// v0.5.0-mac.5b: a backend with real partial frames (macOS Metal,
    /// `Window::supports_partial_redraw`) repaints only the cursor cell,
    /// widening to the MainTerminal body and then to a full invalidate
    /// when the cursor rect is unknown (spec §3-2). Windows keeps the
    /// full-area invalidate above.
    pub fn invalidate_for_blink(&self) {
        let window = self.window();
        if !window.supports_partial_redraw() {
            self.invalidate();
            return;
        }
        match self
            .blink_dirty_rect()
            .or_else(|| self.main_terminal_body_rect())
        {
            Some(rect) => window.invalidate_body_rect(rect, self.present_scale()),
            None => self.invalidate(),
        }
    }

    /// `body_rect` shrunk by `MainTerminalContainer::BODY_PADDING_PX`
    /// on every side — the safe zone the terminal grid actually paints
    /// into. Distinct from `main_terminal_body_rect` because that one
    /// is still what `WidgetAction::MainTerminalBody` uses for its
    /// body-local coordinate translation (a click in the padding strip
    /// should still route into the terminal, just clamped to the
    /// nearest cell by `pixel_to_cell`).
    fn main_terminal_grid_area_rect(&self) -> Option<Rect> {
        let tree = self.last_tree.as_ref()?;
        tree.nodes.iter().find_map(|node| match node {
            WidgetNode::MainTerminalContainer { rect, .. } => {
                Some(MainTerminalContainer::new(*rect, "").grid_area_rect())
            }
            _ => None,
        })
    }

    /// The active session's grid origin (in DIPs) inside the main
    /// terminal container: `main_terminal_body_rect` shifted so the
    /// `(cols × cell_w, lines × cell_h)` painted extent is centred on
    /// the body. Keeps click math and cursor placement aligned with
    /// what the user actually sees — `paint_active_grid` paints at
    /// this same origin, so a click hit-test that resolved to
    /// `WidgetId::MainTerminal` lands on the cell under the cursor
    /// even in the centred layout, not on the top-left-aligned one
    /// the old floor-remainder-goes-to-bottom-right code assumed.
    /// `None` before the first frame or without an active session.
    pub(super) fn main_terminal_grid_origin_dip(&self) -> Option<(f32, f32)> {
        let area = self.main_terminal_grid_area_rect()?;
        let session = self.active_session()?;
        let (cw, ch) = self.painter.cell_size();
        let grid_w = session.cols() as f32 * cw;
        let grid_h = session.rows() as f32 * ch;
        let hpad = ((area.width - grid_w) / 2.0).max(0.0);
        let vpad = ((area.height - grid_h) / 2.0).max(0.0);
        Some((area.x + hpad, area.y + vpad))
    }

    /// Test-only: the physical client pixel at the centre of main-terminal
    /// grid cell `(col, row)`. `None` until a frame has been laid out.
    #[doc(hidden)]
    pub fn test_cell_center_px(&self, col: u16, row: u16) -> Option<(i32, i32)> {
        let (ox, oy) = self.main_terminal_grid_origin_dip()?;
        let (cw, ch) = self.cell_size_dip();
        let s = self.present_scale();
        let x = (ox + (f32::from(col) + 0.5) * cw) * s;
        let y = (oy + (f32::from(row) + 0.5) * ch) * s;
        Some((x as i32, y as i32))
    }

    /// Test-only: `id`'s hit rect from the last frame as physical client px
    /// `(left, top, right, bottom)`, so tests click real widgets instead of
    /// hard-coded coordinates. `None` before a frame or when `id` is absent.
    #[doc(hidden)]
    pub fn test_widget_rect_px(&self, id: &WidgetId) -> Option<(i32, i32, i32, i32)> {
        let r = self.hits.rect_of(id)?;
        let s = self.present_scale();
        Some((
            (r.x * s) as i32,
            (r.y * s) as i32,
            ((r.x + r.width) * s) as i32,
            ((r.y + r.height) * s) as i32,
        ))
    }

    /// Called from the WM_SIZE path. Resizes only the swapchain
    /// backbuffer so Direct2D can paint into the new physical client
    /// extent; the widget-tree layout picks up the new viewport rect on
    /// the next `render` via `viewport_rect_dip`, which reads
    /// `self.backend.size()` fresh every frame.
    pub fn resize(&mut self, width: u32, height: u32) {
        // Minimize fires WM_SIZE(0, 0); mark_settings_dirty happens via the
        // accompanying WM_MOVE path instead.
        if width == 0 || height == 0 {
            return;
        }
        let changed = self.backend.size() != (width, height);
        if let Err(e) = self.backend.resize(width, height) {
            tracing::warn!(error = %e, width, height, "surface resize failed");
        }
        // #238: a same-size WM_SIZE must not hide a visible tooltip.
        if changed {
            self.clear_tooltip();
        }
        self.mark_settings_dirty();
    }

    /// Adopt a new DPI scale: push it into the surface (which is what
    /// actually scales what reaches the screen) and into the painter
    /// (which only needs it as a pixel-snapping basis). Window sizing
    /// on DPI change is Windows' job — the `WM_DPICHANGED` handler in
    /// `window.rs` already applies the OS-supplied suggested rect via
    /// `SetWindowPos`, which preserves the perceived (DIP) window size
    /// across the monitor change. `App` deliberately does NOT compute
    /// a follow-up size from the old grid dimensions here: doing that
    /// in P3 composition — where cols/rows are derived from the
    /// container, not user-fixed — collapses the window to `cols × cell
    /// × new_dpi` of the OLD grid, shrinking it dramatically when
    /// moving 150% → 100% (and blowing it up 100% → 150%). That was
    /// the v0.2.0 fixed-grid contract; P3 keeps the physical size and
    /// lets `resize_all_project_sessions_to_layout` reflow the grid.
    pub fn rescale(&mut self, scale: f32) {
        self.dpi_scale = scale.max(0.1);
        match self.backend.set_dpi(self.dpi_scale) {
            Ok(()) => {}
            // The backend records the scale before it tries the rebuild, so
            // the scale is adopted: the painter and the shadow specs follow
            // and the next frame retries the device.
            Err(e @ noriba_render::RenderError::DeviceLost(_)) => {
                tracing::warn!(error = %e, scale, "DPI adopted while the graphics device is lost");
            }
            Err(e) => {
                tracing::warn!(error = %e, scale, "surface DPI update failed");
                return;
            }
        }
        self.painter.set_dpi(self.dpi_scale);
        self.rebake_shadows();
        self.bump_render_epoch();
        tracing::info!(scale, "DPI scale changed");
    }

    /// Physical client-area pixel position where an IME composition
    /// window should anchor: the top-left of the current cursor cell,
    /// expressed in the shell's live-viewport coordinates (via
    /// `Terminal::cursor`, not `viewport_cursor`). Using the live position
    /// keeps the IME preview parked where the shell thinks the caret is
    /// even when the user has scrolled back into history — the actual
    /// typing goes to the shell regardless of what they're looking at, so
    /// the composition window should follow.
    ///
    /// The grid is painted at `body_rect.origin * present_scale` inside
    /// `MainTerminalContainer`, so cell (0, 0) is offset from client
    /// (0, 0) by the sidebar+splitter+header. We add that body origin
    /// (in physical pixels) so the returned point is client-area
    /// physical, matching what Win32 IME APIs (`ImmSetCandidateWindow`,
    /// `CompositionForm`) expect.
    pub fn cursor_pixel_pos(&self) -> (i32, i32) {
        let Some(session) = self.active_session() else {
            return (0, 0);
        };
        let cur = session.terminal().cursor();
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (grid_ox, grid_oy) = match self.main_terminal_grid_origin_dip() {
            Some((x, y)) => ((x * z) as i32, (y * z) as i32),
            None => (0, 0),
        };
        let x = grid_ox + (cur.col as f32 * cw * z) as i32;
        let y = grid_oy + (cur.row as f32 * ch * z) as i32;
        (x, y)
    }

    /// Convert client-area pixels to a `(col, screen_row)` cell address,
    /// clamped to the terminal's current dimensions. Negative pixel
    /// values (which happen when the mouse is captured outside the
    /// window during a drag) round down to `(0, 0)`; values past the
    /// right / bottom edge snap to the last cell.
    ///
    /// The terminal grid is painted at `body_rect.origin * present_scale`
    /// (see `widget_tree::draw::paint_active_grid`), not at client (0, 0),
    /// so cell (0, 0) sits below the sidebar+splitter+header offset. We
    /// subtract the body origin (in physical pixels) here so callers can
    /// keep handing us raw client-area pixels and `pixel_to_cell_math`
    /// stays a pure divide-by-effective-cell operation.
    pub(super) fn pixel_to_cell(&self, x: i32, y: i32) -> (u16, u16) {
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (grid_ox, grid_oy) = match self.main_terminal_grid_origin_dip() {
            Some((x, y)) => ((x * z) as i32, (y * z) as i32),
            None => (0, 0),
        };
        let (cols, rows) = self
            .active_session()
            .map(|s| (s.cols(), s.rows()))
            .unwrap_or((1, 1));
        pixel_to_cell_math(x - grid_ox, y - grid_oy, cw, ch, z, cols, rows)
    }

    /// `pixel_to_cell` without the clamping: `None` off the active session's
    /// grid (#3 link hit-testing), with the same origin and cell math.
    pub(super) fn pixel_to_cell_checked(&self, x: i32, y: i32) -> Option<(u16, u16)> {
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (ox, oy) = self.main_terminal_grid_origin_dip()?;
        let (dx, dy) = (x - (ox * z) as i32, y - (oy * z) as i32);
        let session = self.active_session()?;
        let (cols, rows) = (session.cols(), session.rows());
        if dx < 0 || dy < 0 {
            return None;
        }
        // One spare cell each way: a clamped result there means off the grid.
        let (col, row) = pixel_to_cell_math(
            dx,
            dy,
            cw,
            ch,
            z,
            cols.saturating_add(1),
            rows.saturating_add(1),
        );
        (col < cols && row < rows).then_some((col, row))
    }
}
