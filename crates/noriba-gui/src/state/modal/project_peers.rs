//! #375 (spec 5.9): the Edit project modal's "Other PCs" list. The App hands the modal the project's `PeerLinkRow`s
//! before each paint (`Modal::set_project_peers`); this module holds what the list needs to be used: the rows, the
//! selection, the scroll offset (the frame shows 4 rows), the scrollbar drag and the keyboard focus stop. What a row
//! reads like is `row_look`; the positions are in `build_form_view` and the drawing is in the widget tree.

use std::ops::Range;

use super::terminal_settings::{PeerTone, pc_state_look, thumb_for};
use super::*;
use crate::app::{FoundVia, PeerLink, PeerLinkRow};

/// Rows the list frame shows before it scrolls.
pub const VISIBLE_ROWS: usize = 4;
/// Height of one row, DIP (the gallery mockup's number).
pub const ROW_HEIGHT_DIP: f32 = 36.0;

/// The empty list's text (spec 5.9), as the three lines it is drawn in: one line is wider than the frame and would
/// be elided. Joined with a space they are the spec's sentence.
pub const EMPTY_LINES: [&str; 3] = [
    "No other PC yet.",
    "Add PCs in Settings > Network,",
    "or run noriba on the same LAN.",
];

/// Keyboard ordinal of the list's focus stop: after Generate, so the ordinals of the fields and buttons keep their
/// numbers (see `FOCUS_RING`).
pub(super) const PEER_LIST_ORDINAL: usize = 5;

/// The order Tab walks the Edit project modal: Name → Passcode → list → Cancel → Save → Generate (ordinals as in
/// `build_form_view`: 0 name, 1 passcode, 2 Save, 3 Cancel, 4 Generate, 5 list). A list with no rows has no stop.
const FOCUS_RING: [usize; 6] = [0, 1, PEER_LIST_ORDINAL, 3, 2, 4];

/// What one row of the list shows besides its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerRowLook {
    /// The small second line: how the PC was found.
    pub found_via: &'static str,
    /// The state text, glyph included.
    pub state: String,
    pub tone: PeerTone,
    /// The small dim line under the state, if any.
    pub reason: Option<String>,
    /// A PC-layer state is shown grey, the name with it.
    pub dim: bool,
}

/// What `row` shows (spec 5.5 project layer, 5.9).
pub fn row_look(row: &PeerLinkRow) -> PeerRowLook {
    let found_via = match row.found_via {
        FoundVia::Name => "via name",
        FoundVia::Lan => "on this LAN",
        FoundVia::Both => "via name \u{b7} on this LAN",
    };
    let (state, tone, reason, dim): (&str, PeerTone, Option<String>, bool) = match &row.state {
        PeerLink::Connected => ("\u{25CF} Connected", PeerTone::Success, None, false),
        PeerLink::PasscodeMismatch => (
            "\u{2715} Passcode doesn't match?",
            PeerTone::Error,
            None,
            false,
        ),
        PeerLink::CannotConnect(why) => (
            "\u{25CB} Can't connect",
            PeerTone::Warning,
            Some((*why).to_string()),
            false,
        ),
        PeerLink::Connecting => ("\u{25CC} Connecting\u{2026}", PeerTone::Normal, None, false),
        PeerLink::NotThere => ("\u{2014} Not on that PC", PeerTone::Normal, None, false),
        // The PC layer's own text, grey, pointing to the tab that has the details.
        PeerLink::Pc(pc) => (
            pc_state_look(pc).0,
            PeerTone::Dim,
            Some("see Settings > Network".to_string()),
            true,
        ),
    };
    PeerRowLook {
        found_via,
        state: state.to_string(),
        tone,
        reason,
        dim,
    }
}

/// The list's rows and what the user did to it.
pub struct PeerListState {
    pub rows: Vec<PeerLinkRow>,
    pub selected: Option<usize>,
    /// The first visible row.
    pub scroll_top: usize,
    /// The scrollbar track, set by the view builder; the thumb drag reads it.
    pub scroll_track_rect: Rect,
    /// While the thumb is dragged: where on the thumb it was grabbed.
    scrollbar_drag_offset: Option<f32>,
}

impl Default for PeerListState {
    fn default() -> Self {
        Self::new()
    }
}

impl PeerListState {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            selected: None,
            scroll_top: 0,
            scroll_track_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            scrollbar_drag_offset: None,
        }
    }

    /// Takes the project's current rows. Returns whether they differ from the ones held (the App repaints then);
    /// the selection and the scroll offset are kept valid for the new length.
    pub fn set_rows(&mut self, rows: Vec<PeerLinkRow>) -> bool {
        if self.rows == rows {
            return false;
        }
        self.rows = rows;
        self.selected = match self.selected {
            _ if self.rows.is_empty() => None,
            Some(s) => Some(s.min(self.rows.len() - 1)),
            None => None,
        };
        self.clamp_scroll();
        true
    }

    /// The largest scroll offset: the rows beyond the frame.
    pub fn max_scroll(&self) -> usize {
        self.rows.len().saturating_sub(VISIBLE_ROWS)
    }

    /// The rows the frame shows.
    pub fn visible_range(&self) -> Range<usize> {
        let top = self.scroll_top.min(self.max_scroll());
        top..(top + VISIBLE_ROWS).min(self.rows.len())
    }

    /// Scrolls the frame by `delta` rows (positive = down), clamped at both ends; the selection stays.
    pub fn scroll_by(&mut self, delta: i32) {
        let next = (self.scroll_top as i64 + i64::from(delta)).clamp(0, self.max_scroll() as i64);
        self.scroll_top = next as usize;
    }

    fn clamp_scroll(&mut self) {
        self.scroll_top = self.scroll_top.min(self.max_scroll());
    }

    /// Scrolls the least that shows the selected row.
    pub fn ensure_visible(&mut self) {
        if let Some(i) = self.selected {
            if i < self.scroll_top {
                self.scroll_top = i;
            } else if i >= self.scroll_top + VISIBLE_ROWS {
                self.scroll_top = i + 1 - VISIBLE_ROWS;
            }
        }
        self.clamp_scroll();
    }

    /// Moves the selection by one row, selecting the first row when nothing is selected, and shows it.
    pub fn move_selection(&mut self, down: bool) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() - 1;
        self.selected = Some(match (self.selected, down) {
            (None, _) => 0,
            (Some(s), true) => (s + 1).min(last),
            (Some(s), false) => s.saturating_sub(1),
        });
        self.ensure_visible();
    }

    pub fn is_scrollbar_dragging(&self) -> bool {
        self.scrollbar_drag_offset.is_some()
    }

    pub fn end_scrollbar_drag(&mut self) {
        self.scrollbar_drag_offset = None;
    }

    /// Begins dragging the thumb. A press on the thumb keeps where it was grabbed; a press on the track outside it
    /// centres the thumb on the pointer (as the Network list's scrollbar does).
    pub fn start_scrollbar_drag(&mut self, at_y: f32) {
        let total = self.rows.len();
        let track = self.scroll_track_rect;
        if total <= VISIBLE_ROWS || track.height <= 0.0 {
            return;
        }
        let (thumb_h, offset) = thumb_for(track.height, total, VISIBLE_ROWS, self.scroll_top);
        let thumb_y = track.y + offset;
        let grab = if at_y >= thumb_y && at_y <= thumb_y + thumb_h {
            at_y - thumb_y
        } else {
            self.scroll_to_thumb_top(at_y - thumb_h / 2.0);
            thumb_h / 2.0
        };
        self.scrollbar_drag_offset = Some(grab);
    }

    /// Moves the list while the thumb is dragged.
    pub fn drag_scrollbar_to(&mut self, current_y: f32) {
        if let Some(grab) = self.scrollbar_drag_offset {
            self.scroll_to_thumb_top(current_y - grab);
        }
    }

    fn scroll_to_thumb_top(&mut self, thumb_y: f32) {
        let total = self.rows.len();
        let track = self.scroll_track_rect;
        if total <= VISIBLE_ROWS || track.height <= 0.0 {
            return;
        }
        let (thumb_h, _) = thumb_for(track.height, total, VISIBLE_ROWS, 0);
        let usable = track.height - thumb_h;
        if usable > 0.0 {
            let ratio = ((thumb_y - track.y) / usable).clamp(0.0, 1.0);
            self.scroll_top = (ratio * self.max_scroll() as f32).round() as usize;
        }
    }
}

impl Modal {
    /// The Edit project list, `None` for every other form (New project has none).
    pub fn project_peers(&self) -> Option<&PeerListState> {
        match &self.form {
            ModalForm::RenameProject { peers, .. } => Some(peers),
            _ => None,
        }
    }

    pub fn project_peers_mut(&mut self) -> Option<&mut PeerListState> {
        match &mut self.form {
            ModalForm::RenameProject { peers, .. } => Some(peers),
            _ => None,
        }
    }

    /// Hands the Edit project modal the project's current rows; returns whether they changed. False for any other
    /// form.
    pub fn set_project_peers(&mut self, rows: Vec<PeerLinkRow>) -> bool {
        let emptied = rows.is_empty();
        let changed = self
            .project_peers_mut()
            .is_some_and(|peers| peers.set_rows(rows));
        // The list's focus stop goes with its last row: the focus moves on to the next stop (Cancel).
        if changed && emptied && self.focused_ordinal == PEER_LIST_ORDINAL {
            self.step_project_focus(true);
        }
        changed
    }

    /// Whether the keyboard focus is on the Edit project list.
    pub(crate) fn peer_list_focused(&self) -> bool {
        self.project_peers().is_some() && self.focused_ordinal == PEER_LIST_ORDINAL
    }

    /// Tab / Shift+Tab in the Edit project modal (`FOCUS_RING`); false for any other form. Entering the list selects
    /// its first row when none is selected and shows the selected row.
    pub(super) fn step_project_focus(&mut self, forward: bool) -> bool {
        let Some(peers) = self.project_peers() else {
            return false;
        };
        let has_rows = !peers.rows.is_empty();
        // Walk the whole ring from where the focus is (even from a stop that is gone, an emptied list's) to the
        // next stop that exists.
        let n = FOCUS_RING.len();
        let mut at = FOCUS_RING
            .iter()
            .position(|&o| o == self.focused_ordinal)
            .unwrap_or(0);
        loop {
            at = if forward {
                (at + 1) % n
            } else {
                (at + n - 1) % n
            };
            if FOCUS_RING[at] != PEER_LIST_ORDINAL || has_rows {
                break;
            }
        }
        self.focused_ordinal = FOCUS_RING[at];
        if self.focused_ordinal == PEER_LIST_ORDINAL
            && let Some(peers) = self.project_peers_mut()
        {
            if peers.selected.is_none() {
                peers.selected = Some(0);
            }
            peers.ensure_visible();
        }
        true
    }

    /// A click on the list frame or on one of its rows. A click on the frame of an empty list changes nothing.
    pub fn click_project_peers(&mut self, widget: WidgetId) {
        let Some(peers) = self.project_peers_mut() else {
            return;
        };
        match widget {
            WidgetId::ModalProjectPeerRow(i) => {
                let i = usize::from(i);
                if i >= peers.rows.len() {
                    return;
                }
                peers.selected = Some(i);
                peers.ensure_visible();
                self.focused_ordinal = PEER_LIST_ORDINAL;
            }
            WidgetId::ModalProjectPeerList if !peers.rows.is_empty() => {
                self.focused_ordinal = PEER_LIST_ORDINAL;
            }
            _ => {}
        }
    }

    /// Up / Down on the focused list. Returns whether the key was the list's.
    pub(super) fn project_peers_key(&mut self, vk: u32) -> bool {
        if !self.peer_list_focused() {
            return false;
        }
        let Some(peers) = self.project_peers_mut() else {
            return false;
        };
        match vk {
            VK_UP => peers.move_selection(false),
            VK_DOWN => peers.move_selection(true),
            _ => return false,
        }
        true
    }
}
