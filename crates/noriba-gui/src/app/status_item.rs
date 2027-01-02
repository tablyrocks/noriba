//! #144 (spec §4.1, §4.3, §5.3): App drives the tray status item and its popup. Phase A builds
//! the view from `AppState`, the sessions and the wait texts, so the tray follows the terminals
//! while the window is hidden; the popup draws whether or not the main window is hidden.

use std::time::{Duration, Instant};

use noriba_gallery::widgets::status_popup::{
    POPUP_WIDTH_DIP, PopupInteraction, PopupItem, StatusPopup, clamp_scroll, move_selection,
    scroll_to_reveal,
};

use super::{App, DeadlineKind};
use crate::state::ids::TerminalId;
use crate::status_item::summary::{SummaryInput, build_status_summary};
use crate::status_item::{PopupKey, StatusItemInput, StatusItemView};

const MINUTE: Duration = Duration::from_secs(60);

impl App {
    /// Phase A: build the tray view and push it to the window only when it changed; while
    /// something waits, ask for a frame when the next wait age changes.
    pub fn sync_status_item(&mut self, now: Instant) {
        let summary = build_status_summary(
            &SummaryInput {
                state: &self.state,
                sessions: &self.sessions,
                wait_texts: &self.last_wait_text,
                hide_body: self.settings.notification.os_notifications_hide_body,
            },
            now,
        );
        // Kept every frame: a row may name another terminal while the view stays equal.
        let tids: Vec<TerminalId> = summary.rows().map(|r| r.tid).collect();
        let old_tids = std::mem::replace(&mut self.status_item_tids, tids);
        let followed =
            old_tids != self.status_item_tids && self.follow_status_popup_rows(&old_tids);
        // Every wait row shows an age: waiting, error and done (an unread failure has none).
        let waiting: Vec<TerminalId> = summary
            .waiting
            .iter()
            .chain(&summary.error)
            .chain(&summary.done)
            .map(|r| r.tid)
            .collect();
        self.sync_status_item_age_deadline(&waiting, now);

        let view = StatusItemView::from_summary(&summary);
        if self.status_item_last.as_ref() == Some(&view) {
            if followed {
                self.render_status_popup();
            }
            return;
        }
        self.window().set_status_item(Some(view.clone()));
        self.status_item_last = Some(view);
        if self.status_popup.is_some() {
            self.reshow_status_popup();
        }
    }

    /// The OS switched between light and dark (#158, #50): push the last view again, even though it
    /// did not change, so the platform recomposes the icon / title in the new appearance's colours.
    /// Also notifies the app theme of OS appearance change for dynamic theme switching.
    pub fn on_os_appearance_changed(&mut self) {
        let is_dark = self.window().os_apps_use_dark();
        self.on_os_theme_changed(is_dark);
        if let Some(view) = self.status_item_last.clone() {
            self.window().refresh_status_item(view);
        }
    }

    /// Arm `StatusItemAge` at the earliest next whole minute of a wait (when a shown age turns
    /// over), or disarm it when nothing waits. Its frame only needs Phase A.
    fn sync_status_item_age_deadline(&mut self, waiting: &[TerminalId], now: Instant) {
        let next = waiting
            .iter()
            .filter_map(|tid| self.state.attention.get(tid)?.waiting_since())
            .map(|since| {
                let minutes = now.saturating_duration_since(since).as_secs() / 60 + 1;
                since + MINUTE * minutes as u32
            })
            .min();
        match next {
            // Ask for this deadline itself, not the earliest: while the window is hidden a past
            // deadline of another kind stays armed (only Phase B clears it).
            Some(at) => {
                if self
                    .frame_deadlines
                    .arm(DeadlineKind::StatusItemAge, at, now)
                    .is_some()
                {
                    self.window().request_frame_at(at);
                }
            }
            None => self.frame_deadlines.disarm(DeadlineKind::StatusItemAge),
        }
    }

    /// `on_deadline` while the window is hidden: no frame is presented (a minimized Windows
    /// window gets no `WM_PAINT`), so run Phase A for a due tray age, a due publish deadline
    /// (#154), a due delivery step (#288), a due messaging notice (#357) or a due remote fit (#479) through a wake-up and keep a
    /// pending tray age asked for. `true` when the wake-up was handled here.
    pub(super) fn wake_hidden_for_phase_a_deadlines(&mut self, now: Instant) -> bool {
        // #154: Phase A re-arms the publish deadline while the throttle still holds a screen back;
        // one not due yet is asked for itself, as a stale deadline of another kind may have fired this wake-up.
        let mirror = self.frame_deadlines.deadline_of(DeadlineKind::Mirror);
        let mirror_due = mirror.is_some_and(|at| at <= now);
        if mirror_due {
            self.frame_deadlines.disarm(DeadlineKind::Mirror);
        } else if let Some(at) = mirror {
            self.window().request_frame_at(at);
        }
        // #288: a queued delivery step is served like the publish deadline; Phase A re-arms it.
        let delivery = self.frame_deadlines.deadline_of(DeadlineKind::Delivery);
        let delivery_due = delivery.is_some_and(|at| at <= now);
        if delivery_due {
            self.frame_deadlines.disarm(DeadlineKind::Delivery);
        } else if let Some(at) = delivery {
            self.window().request_frame_at(at);
        }
        // #357: a mismatch notice the 30 minute interval held back; Phase A takes it and re-arms the next.
        let notice = self
            .frame_deadlines
            .deadline_of(DeadlineKind::MessagingNotice);
        let notice_due = notice.is_some_and(|at| at <= now);
        if notice_due {
            self.frame_deadlines.disarm(DeadlineKind::MessagingNotice);
        } else if let Some(at) = notice {
            self.window().request_frame_at(at);
        }
        // #479: a held-back remote fit or the end of a lost viewer's grace; Phase A applies it and re-arms the next.
        let fit = self.frame_deadlines.deadline_of(DeadlineKind::RemoteFit);
        let fit_due = fit.is_some_and(|at| at <= now);
        if fit_due {
            self.frame_deadlines.disarm(DeadlineKind::RemoteFit);
        } else if let Some(at) = fit {
            self.window().request_frame_at(at);
        }
        let age = self
            .frame_deadlines
            .deadline_of(DeadlineKind::StatusItemAge);
        let age_due = age.is_some_and(|at| at <= now);
        if let Some(at) = age.filter(|_| !age_due) {
            self.window().request_frame_at(at);
        }
        if mirror_due || delivery_due || notice_due || fit_due || age_due {
            self.window().request_frame_after_render();
            return true;
        }
        false
    }

    /// The platform reports a tray icon or popup event (spec §4.3).
    pub fn on_status_item_input(&mut self, input: StatusItemInput) {
        if input == StatusItemInput::IconClicked {
            if self.status_popup.is_some() {
                self.close_status_popup();
            } else {
                self.open_status_popup();
            }
            return;
        }
        if self.status_popup.is_none() {
            return;
        }
        match input {
            StatusItemInput::IconClicked => {}
            StatusItemInput::Dismissed | StatusItemInput::Key(PopupKey::Esc) => {
                self.close_status_popup();
            }
            StatusItemInput::Click { x, y } => {
                if let Some(item) = self.status_popup_hit(x, y) {
                    self.activate_status_popup_item(item);
                }
            }
            StatusItemInput::Key(PopupKey::Enter) => {
                if let Some(item) = self.status_popup.and_then(|ui| ui.selected) {
                    self.activate_status_popup_item(item);
                }
            }
            StatusItemInput::Hover { x, y } => {
                let hover = self.status_popup_hit(x, y);
                self.update_status_popup(|ui, _, _| ui.hover = hover);
            }
            StatusItemInput::Leave => self.update_status_popup(|ui, _, _| ui.hover = None),
            StatusItemInput::Wheel { dy } => self.update_status_popup(|ui, popup, size| {
                ui.scroll = clamp_scroll(popup, size.1, ui.scroll + dy);
            }),
            StatusItemInput::Key(key @ (PopupKey::Up | PopupKey::Down)) => {
                let delta = if key == PopupKey::Up { -1 } else { 1 };
                self.update_status_popup(|ui, popup, size| {
                    ui.selected = move_selection(ui.selected, popup.row_count(), delta);
                    if let Some(item) = ui.selected {
                        ui.scroll = scroll_to_reveal(popup, size, ui.scroll, item);
                    }
                });
            }
        }
    }

    /// Draw the open popup into its platform surface (also the platform's paint path).
    pub fn render_status_popup(&mut self) {
        let Some(mut ui) = self.status_popup else {
            return;
        };
        let empty = StatusPopup::default();
        let popup = self.status_item_last.as_ref().map_or(&empty, |v| &v.popup);
        let (fonts, palette) = (&self.fonts, &self.palette);
        let mut drawn = None;
        self.window().draw_status_popup(|canvas, size| {
            // The platform may have capped or resized the surface since the scroll was set.
            ui.scroll = clamp_scroll(popup, size.1, ui.scroll);
            popup.draw(canvas, fonts, palette, size, &ui);
            drawn = Some(size);
        });
        if let Some(size) = drawn {
            self.status_popup = Some(ui);
            self.status_popup_size = Some(size);
        }
    }

    fn open_status_popup(&mut self) {
        let height = self.status_popup_content().content_height();
        self.status_popup = Some(PopupInteraction::default());
        self.status_popup_size = None;
        self.window().show_status_popup(height);
        self.render_status_popup();
    }

    fn close_status_popup(&mut self) {
        self.status_popup = None;
        self.status_popup_size = None;
        self.window().hide_status_popup();
    }

    /// The rows changed while the popup is open: point the selected and hovered rows at the same
    /// terminals as before (`old_tids` names the previous rows), dropping one whose terminal is
    /// no longer listed. `true` when either moved.
    fn follow_status_popup_rows(&mut self, old_tids: &[TerminalId]) -> bool {
        let Some(mut ui) = self.status_popup else {
            return false;
        };
        let tids = &self.status_item_tids;
        let follow = |item: Option<PopupItem>| match item {
            Some(PopupItem::Row(i)) => old_tids
                .get(i)
                .and_then(|tid| tids.iter().position(|t| t == tid))
                .map(PopupItem::Row),
            other => other,
        };
        let before = ui;
        ui.selected = follow(ui.selected);
        ui.hover = follow(ui.hover);
        self.status_popup = Some(ui);
        ui != before
    }

    /// The view changed while the popup is open: resize it and keep the scroll within the new
    /// content (hover and selection already follow their terminals).
    fn reshow_status_popup(&mut self) {
        let Some(mut ui) = self.status_popup else {
            return;
        };
        let popup = self.status_popup_content();
        let content = popup.content_height();
        let viewport = self
            .status_popup_size
            .map_or(content, |(_, h)| h.min(content));
        ui.scroll = clamp_scroll(&popup, viewport, ui.scroll);
        self.status_popup = Some(ui);
        self.window().show_status_popup(content);
        self.render_status_popup();
    }

    /// Change the open popup's interaction state with `f` and redraw when it changed.
    fn update_status_popup(
        &mut self,
        f: impl FnOnce(&mut PopupInteraction, &StatusPopup, (f32, f32)),
    ) {
        let Some(ui) = self.status_popup else {
            return;
        };
        let popup = self.status_popup_content();
        let mut next = ui;
        f(&mut next, &popup, self.status_popup_viewport(&popup));
        if next != ui {
            self.status_popup = Some(next);
            self.render_status_popup();
        }
    }

    /// A row closes the popup, then activates its terminal (only when it still exists); "Open
    /// noriba" closes it and brings noriba forward.
    fn activate_status_popup_item(&mut self, item: PopupItem) {
        self.close_status_popup();
        match item {
            PopupItem::Row(i) => {
                if let Some(&tid) = self.status_item_tids.get(i) {
                    self.activate_from_outside(tid);
                }
            }
            PopupItem::OpenNoriba => self.window().bring_to_front(),
        }
    }

    fn status_popup_hit(&self, x: f32, y: f32) -> Option<PopupItem> {
        let ui = self.status_popup?;
        let popup = self.status_popup_content();
        popup.hit_test(self.status_popup_viewport(&popup), ui.scroll, x, y)
    }

    fn status_popup_content(&self) -> StatusPopup {
        self.status_item_last
            .as_ref()
            .map(|v| v.popup.clone())
            .unwrap_or_default()
    }

    /// The popup's viewport as last drawn, or its uncapped content size before the first draw.
    fn status_popup_viewport(&self, popup: &StatusPopup) -> (f32, f32) {
        self.status_popup_size
            .unwrap_or((POPUP_WIDTH_DIP, popup.content_height()))
    }
}
