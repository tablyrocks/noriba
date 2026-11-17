//! Pointer events the router hands to a platform WebView that does not
//! receive the mouse itself (Windows visual hosting, spec §5.1).

use crate::window::MouseButton;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewerMouseKind {
    Down(MouseButton),
    DoubleClick(MouseButton),
    Up(MouseButton),
    Move,
    Wheel(i32),
    /// #230: raw `WM_MOUSEHWHEEL` delta (WHEEL_DELTA units, positive = right).
    HWheel(i32),
    Leave,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerMouse {
    pub kind: ViewerMouseKind,
    /// Client physical pixels (the platform subtracts the page origin).
    pub x: i32,
    pub y: i32,
}
