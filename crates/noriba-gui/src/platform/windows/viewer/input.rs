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

/// What `AcceleratorKeyPressed` does with one key.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Accelerator {
    /// A noriba chord: `SetHandled(true)` (the page never sees it) and the
    /// event goes to the router.
    Take(super::ViewerEvent),
    /// A modifier release: the router learns it, the page keeps it too.
    Tell(super::ViewerEvent),
    /// The page's own key.
    Leave,
}

/// The decision of `on_accelerator`, free of WebView2 and of live key state:
/// `mods` are the router's `MOD_*` bits held while the key went down.
pub(super) fn accelerator_decision(
    kind: COREWEBVIEW2_KEY_EVENT_KIND,
    vk: u32,
    mods: u32,
    scheme: crate::shortcut::ShortcutScheme,
) -> Accelerator {
    let sys = kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
    if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || sys {
        let key_mods = crate::app::key_mods_from_bits(mods);
        // The same table the router resolves keys with.
        if crate::viewer::keys::accelerator_goes_to_noriba(vk, key_mods, scheme) {
            return Accelerator::Take(super::ViewerEvent::KeyDown { vk, mods, sys });
        }
        Accelerator::Leave
    } else if matches!(vk, VK_SHIFT_ | VK_CONTROL_ | VK_MENU_) {
        Accelerator::Tell(super::ViewerEvent::KeyUp { vk })
    } else {
        Accelerator::Leave
    }
}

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
    let scheme = crate::shortcut::ShortcutScheme::current();
    match accelerator_decision(kind, vk, crate::window::modifiers(), scheme) {
        Accelerator::Take(ev) => {
            unsafe { args.SetHandled(true)? };
            super::send_event(hwnd, ev);
        }
        Accelerator::Tell(ev) => super::send_event(hwnd, ev),
        Accelerator::Leave => {}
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

    /// `AcceleratorKeyPressed`'s decision with the Windows scheme: noriba's
    /// chords are taken (Handled) with the held modifiers, a system key keeps
    /// its `sys` flag, the page's own keys and key-ups stay the page's, and a
    /// modifier release is told to the router without being taken.
    #[test]
    fn the_page_accelerator_takes_only_noriba_chords_and_tells_modifier_releases() {
        use super::super::ViewerEvent;
        use crate::shortcut::ShortcutScheme;
        const CTRL: u32 = 0x1;
        const ALT: u32 = 0x2;
        const SHIFT: u32 = 0x4;
        const VK_E: u32 = 0x45;
        const VK_C: u32 = 0x43;
        const VK_F4: u32 = 0x73;
        let s = ShortcutScheme::Windows;
        let down = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
        let up = COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP;
        let sys_down = COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
        let sys_up = COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_UP;
        // Ctrl+Shift+E (back to the terminal) and Ctrl+Shift+C (noriba copy).
        assert_eq!(
            accelerator_decision(down, VK_E, CTRL | SHIFT, s),
            Accelerator::Take(ViewerEvent::KeyDown {
                vk: VK_E,
                mods: CTRL | SHIFT,
                sys: false
            })
        );
        assert_eq!(
            accelerator_decision(down, VK_C, CTRL | SHIFT, s),
            Accelerator::Take(ViewerEvent::KeyDown {
                vk: VK_C,
                mods: CTRL | SHIFT,
                sys: false
            })
        );
        // The `sys` flag is carried as reported. No noriba chord is a system
        // key on Windows today (Alt-held keys are never chords), so this
        // pins only the decision's plumbing.
        assert_eq!(
            accelerator_decision(sys_down, VK_E, CTRL | SHIFT, s),
            Accelerator::Take(ViewerEvent::KeyDown {
                vk: VK_E,
                mods: CTRL | SHIFT,
                sys: true
            })
        );
        // The page's own copy, a plain letter and its key-up stay the page's.
        assert_eq!(
            accelerator_decision(down, VK_C, CTRL, s),
            Accelerator::Leave
        );
        assert_eq!(accelerator_decision(down, VK_E, 0, s), Accelerator::Leave);
        assert_eq!(
            accelerator_decision(up, VK_E, CTRL | SHIFT, s),
            Accelerator::Leave
        );
        // A system key the router knows nothing about (Alt+F4) is not taken.
        assert_eq!(
            accelerator_decision(sys_down, VK_F4, ALT, s),
            Accelerator::Leave
        );
        // Modifier releases (a project cycle commits on the Ctrl release).
        for vk in [VK_SHIFT_, VK_CONTROL_] {
            assert_eq!(
                accelerator_decision(up, vk, 0, s),
                Accelerator::Tell(ViewerEvent::KeyUp { vk })
            );
        }
        assert_eq!(
            accelerator_decision(sys_up, VK_MENU_, 0, s),
            Accelerator::Tell(ViewerEvent::KeyUp { vk: VK_MENU_ })
        );
    }
}
