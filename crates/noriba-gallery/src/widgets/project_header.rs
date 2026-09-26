//! The project header bar above the preview carousel (spec §3.2 #8):
//! project name, rename / delete actions, and one "new terminal" button (+).

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::text_layout::TextMeasure;
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectHeaderHit {
    Rename,
    Delete,
    NewTerminal,
}

#[derive(Debug, Clone)]
pub struct ProjectHeader {
    pub rect: Rect,
    pub project_name: String,
    /// The Default project cannot be renamed or deleted (spec §1.2), so
    /// both actions are omitted entirely rather than shown disabled.
    pub is_default: bool,
    pub rename_state: InteractionState,
    pub delete_state: InteractionState,
    pub new_terminal_state: InteractionState,
}

impl ProjectHeader {
    pub const HEIGHT_PX: f32 = 50.0;
    pub const PAD_X: f32 = 16.0;
    pub const GAP_PX: f32 = 8.0;
    pub const NAME_STYLE: TextStyle = TextStyle::HeadlineSm;

    pub fn new(rect: Rect, project_name: impl Into<String>) -> Self {
        Self {
            rect,
            project_name: project_name.into(),
            is_default: false,
            rename_state: InteractionState::Idle,
            delete_state: InteractionState::Idle,
            new_terminal_state: InteractionState::Idle,
        }
    }

    pub fn with_default_flag(mut self, is_default: bool) -> Self {
        self.is_default = is_default;
        self
    }

    pub fn with_rename_state(mut self, state: InteractionState) -> Self {
        self.rename_state = state;
        self
    }

    pub fn with_delete_state(mut self, state: InteractionState) -> Self {
        self.delete_state = state;
        self
    }

    pub fn with_new_terminal_state(mut self, state: InteractionState) -> Self {
        self.new_terminal_state = state;
        self
    }

    /// The name takes whatever is left between the left inset and the new
    /// terminal button, minus the action buttons that sit after it. Content never
    /// widens this widget — a terminal or project name arrives from the user
    /// (spec §1.2: OSC 0/2) and has no length bound, so letting it size the
    /// box would let one long name push the terminal button off screen.
    pub fn name_rect(&self, m: &dyn TextMeasure) -> Rect {
        let lh = Self::NAME_STYLE.line_height_px();
        let left = self.rect.x + Self::PAD_X;
        let actions = if self.is_default {
            0.0
        } else {
            (IconButtonSize::Sm.dim_px() + Self::GAP_PX) * 2.0
        };
        let right_bound = self.rect.right() - Self::PAD_X - IconButtonSize::Md.dim_px();
        let available = (right_bound - Self::GAP_PX - actions - left).max(0.0);
        let natural = m.measure(Self::NAME_STYLE, &self.project_name);
        Rect::new(
            left,
            self.rect.y + (self.rect.height - lh) / 2.0,
            natural.min(available),
            lh,
        )
    }

    fn action_rect(&self, slot: usize, m: &dyn TextMeasure) -> Rect {
        let dim = IconButtonSize::Sm.dim_px();
        let x = self.name_rect(m).right() + Self::GAP_PX + slot as f32 * (dim + Self::GAP_PX);
        Rect::new(x, self.rect.y + (self.rect.height - dim) / 2.0, dim, dim)
    }

    pub fn rename_button(&self, m: &dyn TextMeasure) -> Option<IconButton> {
        if self.is_default {
            return None;
        }
        Some(
            IconButton::new(self.action_rect(0, m), IconName::Edit)
                .with_size(IconButtonSize::Sm)
                .with_variant(IconButtonVariant::Ghost)
                .with_state(self.rename_state),
        )
    }

    pub fn delete_button(&self, m: &dyn TextMeasure) -> Option<IconButton> {
        if self.is_default {
            return None;
        }
        Some(
            IconButton::new(self.action_rect(1, m), IconName::Delete)
                .with_size(IconButtonSize::Sm)
                .with_variant(IconButtonVariant::Ghost)
                .with_state(self.delete_state),
        )
    }

    pub fn new_terminal_button(&self) -> Option<IconButton> {
        let dim = IconButtonSize::Md.dim_px();
        let rect = Rect::new(
            self.rect.right() - Self::PAD_X - dim,
            self.rect.y + (self.rect.height - dim) / 2.0,
            dim,
            dim,
        );
        Some(
            IconButton::new(rect, IconName::Add)
                .with_size(IconButtonSize::Md)
                .with_variant(IconButtonVariant::Filled)
                .with_state(self.new_terminal_state)
                .with_label("New Terminal (Ctrl+Shift+T)"),
        )
    }

    pub fn hit_test(&self, point: (f32, f32), m: &dyn TextMeasure) -> Option<ProjectHeaderHit> {
        if let Some(b) = self.new_terminal_button()
            && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
        {
            return Some(ProjectHeaderHit::NewTerminal);
        }
        if let Some(b) = self.rename_button(m)
            && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
        {
            return Some(ProjectHeaderHit::Rename);
        }
        if let Some(b) = self.delete_button(m)
            && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
        {
            return Some(ProjectHeaderHit::Delete);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    fn header() -> ProjectHeader {
        ProjectHeader::new(
            Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX),
            "NextGen E-Commerce",
        )
    }

    #[test]
    fn new_terminal_button_geometry_and_hit_test() {
        let m = FixedAdvance::new(10.0);
        let h = header();
        let btn = h.new_terminal_button().unwrap();
        assert_eq!(btn.size, IconButtonSize::Md);
        assert_eq!(btn.variant, IconButtonVariant::Filled);
        assert_eq!(btn.label.as_deref(), Some("New Terminal (Ctrl+Shift+T)"));
        assert_eq!(btn.icon, IconName::Add);
        assert_eq!(btn.rect.x, 848.0);
        assert_eq!(btn.rect.y, 7.0);
        assert_eq!(btn.rect.width, 36.0);
        assert_eq!(btn.rect.height, 36.0);

        let hit_inside = h.hit_test((855.0, 20.0), &m);
        assert_eq!(hit_inside, Some(ProjectHeaderHit::NewTerminal));

        let hit_outside = h.hit_test((840.0, 20.0), &m);
        assert_ne!(hit_outside, Some(ProjectHeaderHit::NewTerminal));
    }

    #[test]
    fn name_rect_expands_with_single_button() {
        let m = FixedAdvance::new(10.0);
        let h = ProjectHeader::new(
            Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX),
            "an absurdly long project name that cannot possibly fit in the bar even with extra padding",
        );
        let name = h.name_rect(&m);
        assert_eq!(name.width, 752.0);
    }

    #[test]
    fn with_new_terminal_state_updates_button_state() {
        let h = header().with_new_terminal_state(InteractionState::Hover);
        assert_eq!(
            h.new_terminal_button().unwrap().state,
            InteractionState::Hover
        );
    }

    #[test]
    fn non_default_project_shows_rename_then_delete_after_the_name() {
        let m = FixedAdvance::new(10.0);
        let h = header();
        let name = h.name_rect(&m);
        let rename = h.rename_button(&m).unwrap().rect;
        let delete = h.delete_button(&m).unwrap().rect;
        assert!(rename.x >= name.right());
        assert!(delete.x > rename.x);
        assert!((delete.x - rename.right() - ProjectHeader::GAP_PX).abs() < 0.01);
    }

    #[test]
    fn default_project_hides_rename_and_delete() {
        let m = FixedAdvance::new(10.0);
        let h = header().with_default_flag(true);
        assert!(h.rename_button(&m).is_none());
        assert!(h.delete_button(&m).is_none());
    }

    #[test]
    fn hit_test_finds_rename_and_delete() {
        let m = FixedAdvance::new(10.0);
        let h = header();
        let r = h.rename_button(&m).unwrap().rect;
        let d = h.delete_button(&m).unwrap().rect;
        assert_eq!(
            h.hit_test((r.x + r.width / 2.0, r.y + r.height / 2.0), &m),
            Some(ProjectHeaderHit::Rename)
        );
        assert_eq!(
            h.hit_test((d.x + d.width / 2.0, d.y + d.height / 2.0), &m),
            Some(ProjectHeaderHit::Delete)
        );
    }

    #[test]
    fn hit_test_over_the_name_returns_none() {
        let m = FixedAdvance::new(10.0);
        let h = header();
        let n = h.name_rect(&m);
        assert_eq!(h.hit_test((n.x + 4.0, n.y + n.height / 2.0), &m), None);
    }

    #[test]
    fn a_long_name_never_pushes_the_actions_into_the_new_terminal_button() {
        let m = FixedAdvance::new(10.0);
        let h = ProjectHeader::new(
            Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX),
            "an absurdly long project name that cannot possibly fit in the bar even with extra padding",
        );
        let delete = h.delete_button(&m).expect("non-default project has delete");
        let new_terminal = h.new_terminal_button().expect("new terminal button").rect;
        assert!(
            delete.rect.right() <= new_terminal.x,
            "delete ends at {} but the new terminal button starts at {}",
            delete.rect.right(),
            new_terminal.x
        );
    }

    #[test]
    fn a_short_name_is_not_padded_out_to_the_available_space() {
        let m = FixedAdvance::new(10.0);
        let h = ProjectHeader::new(Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX), "ab");
        // 2 graphemes at 10.0 each.
        assert!((h.name_rect(&m).width - 20.0).abs() < 0.01);
    }

    #[test]
    fn a_default_project_reclaims_the_action_button_space_for_its_name() {
        let m = FixedAdvance::new(10.0);
        let long = "an absurdly long project name that cannot possibly fit in the bar even with extra padding";
        let rect = Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX);
        let normal = ProjectHeader::new(rect, long);
        let default = ProjectHeader::new(rect, long).with_default_flag(true);
        let freed = (IconButtonSize::Sm.dim_px() + ProjectHeader::GAP_PX) * 2.0;
        let widened = default.name_rect(&m).width - normal.name_rect(&m).width;
        assert!(
            (widened - freed).abs() < 0.01,
            "default project gained {widened} of name width, expected {freed}"
        );
        let new_terminal = default
            .new_terminal_button()
            .expect("new terminal button")
            .rect;
        assert!(
            default.name_rect(&m).right() <= new_terminal.x,
            "name ends at {} but the new terminal button starts at {}",
            default.name_rect(&m).right(),
            new_terminal.x
        );
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::legacy_ctx;
    use crate::primitives::{DrawError, Text};
    use crate::tokens::Palette;
    use crate::ui_fonts::UiFonts;
    use noriba_render::Canvas;

    impl ProjectHeader {
        pub fn draw(
            &self,
            canvas: &mut dyn Canvas,
            fonts: &UiFonts,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            // Bridge (Task 10 -> Task 11): the body still draws through the
            // legacy D2D hatch; only the migrated children take `canvas` / `ui`.
            let ctx = &legacy_ctx(canvas);
            let ui = fonts;
            let fonts = ui.legacy();
            // The header sits directly on the canvas — no surface of its
            // own (the mockup wraps it in the same card as the carousel,
            // which is a P3 layout concern).
            Text::new(
                self.name_rect(fonts),
                self.project_name.clone(),
                Self::NAME_STYLE,
                palette.on_surface,
            )
            .draw(ctx, fonts)?;

            if let Some(b) = self.rename_button(fonts) {
                b.draw(canvas, ui, palette);
            }
            if let Some(b) = self.delete_button(fonts) {
                // Destructive action reads red (spec §6.1 `error`).
                b.with_tint(palette.error).draw(canvas, ui, palette);
            }
            if let Some(b) = self.new_terminal_button() {
                b.draw(canvas, ui, palette);
            }
            Ok(())
        }
    }
}
