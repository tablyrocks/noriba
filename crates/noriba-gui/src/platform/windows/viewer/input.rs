//! Pointer input for the visually hosted WebView2 (spec §5.1): the window
//! keeps the mouse, the router decides what is over the page, and this
//! module turns it into `SendMouseInput`.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_LBUTTON,
    VK_MBUTTON, VK_RBUTTON, VK_SHIFT,
};

use crate::viewer::mouse::{ViewerMouse, ViewerMouseKind};
use crate::window::MouseButton;

fn down(vk: VIRTUAL_KEY) -> bool {
    let state = unsafe { GetKeyState(vk.0 as i32) };
    state < 0
}

/// MK_* style flags from the live key state (the router has no wParam).
fn virtual_keys() -> COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS {
    let mut k = 0;
    if down(VK_LBUTTON) {
        k |= COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_LEFT_BUTTON.0;
    }
    if down(VK_RBUTTON) {
        k |= COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_RIGHT_BUTTON.0;
    }
    if down(VK_MBUTTON) {
        k |= COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_MIDDLE_BUTTON.0;
    }
    if down(VK_SHIFT) {
        k |= COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_SHIFT.0;
    }
    if down(VK_CONTROL) {
        k |= COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_CONTROL.0;
    }
    COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS(k)
}

/// The `SendMouseInput` event kind and mouse data for `kind`.
pub(super) fn kind_and_data(kind: &ViewerMouseKind) -> (COREWEBVIEW2_MOUSE_EVENT_KIND, u32) {
    use ViewerMouseKind as K;
    let by_button = |m: &MouseButton,
                     left: COREWEBVIEW2_MOUSE_EVENT_KIND,
                     right: COREWEBVIEW2_MOUSE_EVENT_KIND,
                     middle: COREWEBVIEW2_MOUSE_EVENT_KIND| match m {
        MouseButton::Left => left,
        MouseButton::Right => right,
        MouseButton::Middle => middle,
    };
    match kind {
        K::Down(m) => (
            by_button(
                m,
                COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN,
                COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOWN,
                COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOWN,
            ),
            0,
        ),
        K::DoubleClick(m) => (
            by_button(
                m,
                COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOUBLE_CLICK,
                COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOUBLE_CLICK,
                COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOUBLE_CLICK,
            ),
            0,
        ),
        K::Up(m) => (
            by_button(
                m,
                COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP,
                COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP,
                COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_UP,
            ),
            0,
        ),
        K::Move => (COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE, 0),
        // WHEEL_DELTA units; WebView2 reads the signed low word.
        K::Wheel(d) => (
            COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL,
            (*d as i16) as u16 as u32,
        ),
        K::Leave => (COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, 0),
    }
}

/// Send `ev` to the page at `origin` (the page's client-pixel top-left).
/// A move also asks Windows for a `WM_MOUSELEAVE`, so the page learns when
/// the pointer leaves the window straight from its body.
pub(super) fn send(
    hwnd: HWND,
    composition: &ICoreWebView2CompositionController,
    origin: (i32, i32),
    ev: &ViewerMouse,
) {
    let (kind, data) = kind_and_data(&ev.kind);
    let point = POINT {
        x: ev.x - origin.0,
        y: ev.y - origin.1,
    };
    if let Err(e) = unsafe { composition.SendMouseInput(kind, virtual_keys(), data, point) } {
        tracing::debug!(error = %e, "viewer: SendMouseInput failed");
    }
    if ev.kind == ViewerMouseKind::Move {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut tme);
        }
    }
}

const VK_SHIFT_: u32 = 0x10;
const VK_CONTROL_: u32 = 0x11;
const VK_MENU_: u32 = 0x12;

/// `AcceleratorKeyPressed` (spec §4.4). Decided synchronously, since
/// WebView2 reads `Handled` when this returns: noriba's chords are taken
/// from the page and queued for the router; modifier releases are passed on
/// (a project cycle commits on the Ctrl release) without taking them from
/// the page.
pub(super) fn on_accelerator(
    hwnd: HWND,
    args: &ICoreWebView2AcceleratorKeyPressedEventArgs,
) -> windows::core::Result<()> {
    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
    let mut vk = 0u32;
    unsafe {
        args.KeyEventKind(&mut kind)?;
        args.VirtualKey(&mut vk)?;
    }
    let sys = kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
    if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || sys {
        let mods = crate::window::modifiers();
        let key_mods = crate::app::key_mods_from_bits(mods);
        // The same table the router resolves keys with.
        let scheme = crate::shortcut::ShortcutScheme::current();
        if crate::viewer::keys::accelerator_goes_to_noriba(vk, key_mods, scheme) {
            unsafe { args.SetHandled(true)? };
            super::send_event(hwnd, super::ViewerEvent::KeyDown { vk, mods, sys });
        }
    } else if matches!(vk, VK_SHIFT_ | VK_CONTROL_ | VK_MENU_) {
        super::send_event(hwnd, super::ViewerEvent::KeyUp { vk });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_and_double_click_map_to_webview2_kinds() {
        assert_eq!(
            kind_and_data(&ViewerMouseKind::Wheel(-120)),
            (COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL, 0xFF88)
        );
        assert_eq!(
            kind_and_data(&ViewerMouseKind::Wheel(240)),
            (COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL, 240)
        );
        assert_eq!(
            kind_and_data(&ViewerMouseKind::DoubleClick(MouseButton::Left)),
            (COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOUBLE_CLICK, 0)
        );
        assert_eq!(
            kind_and_data(&ViewerMouseKind::Up(MouseButton::Right)),
            (COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP, 0)
        );
        assert_eq!(
            kind_and_data(&ViewerMouseKind::Leave),
            (COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, 0)
        );
    }
}
