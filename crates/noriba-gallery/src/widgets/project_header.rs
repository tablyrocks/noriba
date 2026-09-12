//! The project header bar above the preview carousel (spec §3.2 #8):
//! project name, rename / delete actions, and one "new terminal" pill
//! per shell.
//!
//! Spec §3.2 describes the shell buttons as `IconButton×3` but labels
//! them `[+ PS5] [+ PS7] [+ WSL]`; icon-only buttons cannot carry those
//! labels, so they are PillButtons with a leading `+`.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::text_layout::TextMeasure;
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, PillButton, PillButtonVariant,
};

/// The shells a terminal can be created with (spec §1.3). Gallery-local:
/// P3 maps these onto `noriba-gui`'s own `ShellChoice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    PowerShell5,
    PowerShell7,
    Wsl,
}

impl ShellKind {
    /// Left-to-right order in the header.
    pub const ALL: [ShellKind; 3] = [Self::PowerShell5, Self::PowerShell7, Self::Wsl];

    pub fn label(self) -> &'static str {
        match self {
            Self::PowerShell5 => "PS5",
            Self::PowerShell7 => "PS7",
            Self::Wsl => "WSL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectHeaderHit {
    Rename,
    Delete,
    NewTerminal(ShellKind),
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
    /// Indexed the same way as `ShellKind::ALL`.
    pub shell_states: [InteractionState; 3],
}

impl ProjectHeader {
    pub const HEIGHT_PX: f32 = 50.0;
    pub const PAD_X: f32 = 16.0;
    pub const GAP_PX: f32 = 8.0;
    pub const SHELL_BUTTON_HEIGHT_PX: f32 = 32.0;
    pub const NAME_STYLE: TextStyle = TextStyle::HeadlineSm;
    pub const SHELL_LABEL_STYLE: TextStyle = TextStyle::LabelMd;

    pub fn new(rect: Rect, project_name: impl Into<String>) -> Self {
        Self {
            rect,
            project_name: project_name.into(),
            is_default: false,
            rename_state: InteractionState::Idle,
            delete_state: InteractionState::Idle,
            shell_states: [InteractionState::Idle; 3],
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

    /// `index` follows `ShellKind::ALL`; out-of-range indices are ignored.
    pub fn with_shell_state(mut self, index: usize, state: InteractionState) -> Self {
        if let Some(slot) = self.shell_states.get_mut(index) {
            *slot = state;
        }
        self
    }

    /// The name takes whatever is left between the left inset and the shell
    /// pill group, minus the action buttons that sit after it. Content never
    /// widens this widget — a terminal or project name arrives from the user
    /// (spec §1.2: OSC 0/2) and has no length bound, so letting it size the
    /// box would let one long name push the shell buttons off screen.
    pub fn name_rect(&self, m: &dyn TextMeasure) -> Rect {
        let lh = Self::NAME_STYLE.line_height_px();
        let left = self.rect.x + Self::PAD_X;
        let actions = if self.is_default {
            0.0
        } else {
            (IconButtonSize::Sm.dim_px() + Self::GAP_PX) * 2.0
        };
        let shell_left = self.rect.right() - Self::PAD_X - self.shell_group_width(m);
        let available = (shell_left - Self::GAP_PX - actions - left).max(0.0);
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

    /// A zero-width probe used only to ask `preferred_width`.
    fn shell_probe(kind: ShellKind, state: InteractionState) -> PillButton {
        PillButton::new(
            Rect::new(0.0, 0.0, 0.0, Self::SHELL_BUTTON_HEIGHT_PX),
            kind.label(),
        )
        .with_leading_icon(IconName::Add)
        .with_variant(PillButtonVariant::Secondary)
        .with_text_style(Self::SHELL_LABEL_STYLE)
        .with_state(state)
    }

    /// Width of every shell pill plus the gaps between them.
    fn shell_group_width(&self, m: &dyn TextMeasure) -> f32 {
        let widths: f32 = ShellKind::ALL
            .iter()
            .map(|k| Self::shell_probe(*k, InteractionState::Idle).preferred_width(m))
            .sum();
        widths + Self::GAP_PX * (ShellKind::ALL.len() - 1) as f32
    }

    /// `index` follows `ShellKind::ALL`, laid out left-to-right and
    /// ending flush against the header's right inset.
    pub fn shell_button(&self, index: usize, m: &dyn TextMeasure) -> Option<PillButton> {
        let kind = *ShellKind::ALL.get(index)?;
        let state = self.shell_states[index];
        let mut x = self.rect.right() - Self::PAD_X - self.shell_group_width(m);
        for previous in &ShellKind::ALL[..index] {
            x += Self::shell_probe(*previous, InteractionState::Idle).preferred_width(m)
                + Self::GAP_PX;
        }
        let mut button = Self::shell_probe(kind, state);
        button.rect = Rect::new(
            x,
            self.rect.y + (self.rect.height - Self::SHELL_BUTTON_HEIGHT_PX) / 2.0,
            button.preferred_width(m),
            Self::SHELL_BUTTON_HEIGHT_PX,
        );
        Some(button)
    }

    pub fn hit_test(&self, point: (f32, f32), m: &dyn TextMeasure) -> Option<ProjectHeaderHit> {
        for (index, kind) in ShellKind::ALL.iter().enumerate() {
            if let Some(b) = self.shell_button(index, m)
                && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
            {
                return Some(ProjectHeaderHit::NewTerminal(*kind));
            }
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
    fn shell_buttons_run_left_to_right_and_end_at_the_right_inset() {
        let m = FixedAdvance::new(10.0);
        let h = header();
        let ps5 = h.shell_button(0, &m).unwrap();
        let ps7 = h.shell_button(1, &m).unwrap();
        let wsl = h.shell_button(2, &m).unwrap();
        assert!(ps5.rect.x < ps7.rect.x && ps7.rect.x < wsl.rect.x);
        // Tolerances, not equalities: `shell_group_width` sums the widths
        // and `shell_button` adds them back one at a time, so the two
        // paths can differ by an f32 ULP even though the layout is exact.
        assert!((ps7.rect.x - ps5.rect.right() - ProjectHeader::GAP_PX).abs() < 0.01);
        assert!((wsl.rect.right() - (900.0 - ProjectHeader::PAD_X)).abs() < 0.01);
        assert_eq!(ps5.label, "PS5");
        assert_eq!(wsl.label, "WSL");
    }

    #[test]
    fn shell_button_index_out_of_range_is_none() {
        let m = FixedAdvance::new(10.0);
        assert!(header().shell_button(3, &m).is_none());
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
    fn hit_test_maps_each_shell_button_to_its_kind() {
        let m = FixedAdvance::new(10.0);
        let h = header();
        for (index, kind) in ShellKind::ALL.iter().enumerate() {
            let b = h.shell_button(index, &m).unwrap().rect;
            let p = (b.x + b.width / 2.0, b.y + b.height / 2.0);
            assert_eq!(
                h.hit_test(p, &m),
                Some(ProjectHeaderHit::NewTerminal(*kind))
            );
        }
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
    fn with_shell_state_targets_the_right_button() {
        let m = FixedAdvance::new(10.0);
        let h = header().with_shell_state(2, InteractionState::Hover);
        assert_eq!(h.shell_button(0, &m).unwrap().state, InteractionState::Idle);
        assert_eq!(
            h.shell_button(2, &m).unwrap().state,
            InteractionState::Hover
        );
    }

    #[test]
    fn a_long_name_never_pushes_the_actions_into_the_shell_group() {
        let m = FixedAdvance::new(10.0);
        let h = ProjectHeader::new(
            Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX),
            "an absurdly long project name that cannot possibly fit in the bar",
        );
        let delete = h.delete_button(&m).expect("non-default project has delete");
        let leftmost_shell = h.shell_button(0, &m).expect("PS5").rect;
        assert!(
            delete.rect.right() <= leftmost_shell.x,
            "delete ends at {} but the shell group starts at {}",
            delete.rect.right(),
            leftmost_shell.x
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
        // The default project draws no rename/delete buttons, so its name may
        // run all the way up to the shell group. Pinning the delta keeps the
        // `is_default` branch honest: subtracting the action width
        // unconditionally would silently under-size every default name.
        let m = FixedAdvance::new(10.0);
        let long = "an absurdly long project name that cannot possibly fit in the bar";
        let rect = Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX);
        let normal = ProjectHeader::new(rect, long);
        let default = ProjectHeader::new(rect, long).with_default_flag(true);
        let freed = (IconButtonSize::Sm.dim_px() + ProjectHeader::GAP_PX) * 2.0;
        let widened = default.name_rect(&m).width - normal.name_rect(&m).width;
        assert!(
            (widened - freed).abs() < 0.01,
            "default project gained {widened} of name width, expected {freed}"
        );
        // Reclaiming that space must not run the name into the shell group.
        let leftmost_shell = default.shell_button(0, &m).expect("PS5").rect;
        assert!(
            default.name_rect(&m).right() <= leftmost_shell.x,
            "name ends at {} but the shell group starts at {}",
            default.name_rect(&m).right(),
            leftmost_shell.x
        );
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, Text};
    use crate::tokens::Palette;
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl ProjectHeader {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // The header sits directly on the canvas — no surface of its
            // own (the mockup wraps it in the same card as the carousel,
            // which is a P3 layout concern).
            Text::new(
                self.name_rect(fonts),
                self.project_name.clone(),
                Self::NAME_STYLE,
                palette.on_surface,
            )
            .draw(ctx, fonts, dpi_scale)?;

            if let Some(b) = self.rename_button(fonts) {
                b.draw(ctx, fonts, palette, dpi_scale)?;
            }
            if let Some(b) = self.delete_button(fonts) {
                // Destructive action reads red (spec §6.1 `error`).
                b.with_tint(palette.error)
                    .draw(ctx, fonts, palette, dpi_scale)?;
            }
            for index in 0..ShellKind::ALL.len() {
                if let Some(b) = self.shell_button(index, fonts) {
                    b.draw(ctx, fonts, palette, dpi_scale)?;
                }
            }
            Ok(())
        }
    }
}
