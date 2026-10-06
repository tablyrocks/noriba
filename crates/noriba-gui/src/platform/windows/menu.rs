//! v0.4.24: the main window's menu bar (spec §3.2). Only translates
//! `app::WINDOWS_MENU` into a Win32 `HMENU` whose item ids are
//! `MenuCommand::tag()`. Clicks arrive as `WM_COMMAND` and enable state is
//! asked on `WM_INITMENUPOPUP` (`wnd_proc`); `App` answers both. No
//! accelerator table: the router owns every key.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateMenu, CreatePopupMenu, DestroyMenu, EnableMenuItem, GetMenuItemCount,
    GetMenuItemID, HMENU, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    SetMenu,
};
use windows::core::PCWSTR;

use crate::app::{MenuCommand, MenuEntry, WINDOWS_MENU, windows_accelerator_text};

/// The item text: the title, then a tab and the displayed shortcut
/// (Win32 right-aligns what follows the tab).
pub fn menu_item_label(cmd: MenuCommand) -> String {
    match windows_accelerator_text(cmd) {
        Some(acc) => format!("{}\t{}", cmd.title(), acc),
        None => cmd.title().to_string(),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Build the menu bar. On error nothing is leaked.
pub(crate) fn build_main_menu() -> windows::core::Result<HMENU> {
    unsafe {
        let bar = CreateMenu()?;
        for section in WINDOWS_MENU {
            let popup = match CreatePopupMenu() {
                Ok(p) => p,
                Err(e) => {
                    let _ = DestroyMenu(bar);
                    return Err(e);
                }
            };
            for entry in section.entries {
                let appended = match entry {
                    MenuEntry::Separator => AppendMenuW(popup, MF_SEPARATOR, 0, PCWSTR::null()),
                    MenuEntry::Command(cmd) => {
                        let text = wide(&menu_item_label(*cmd));
                        AppendMenuW(popup, MF_STRING, cmd.tag() as usize, PCWSTR(text.as_ptr()))
                    }
                };
                if let Err(e) = appended {
                    let _ = DestroyMenu(popup);
                    let _ = DestroyMenu(bar);
                    return Err(e);
                }
            }
            let title = wide(section.title);
            if let Err(e) = AppendMenuW(bar, MF_POPUP, popup.0 as usize, PCWSTR(title.as_ptr())) {
                let _ = DestroyMenu(popup);
                let _ = DestroyMenu(bar);
                return Err(e);
            }
        }
        Ok(bar)
    }
}

/// Attach a fresh menu bar to `hwnd`; `DestroyWindow` destroys it later.
pub(crate) fn install(hwnd: HWND) -> windows::core::Result<()> {
    let menu = build_main_menu()?;
    if let Err(e) = unsafe { SetMenu(hwnd, Some(menu)) } {
        let _ = unsafe { DestroyMenu(menu) };
        return Err(e);
    }
    Ok(())
}

/// `WM_INITMENUPOPUP`: enable or grey each command of `popup` by
/// `enabled(tag)`. Separators (id 0) and submenus (id -1) are skipped.
pub(crate) fn refresh_popup(popup: HMENU, mut enabled: impl FnMut(isize) -> bool) {
    let count = unsafe { GetMenuItemCount(Some(popup)) };
    for pos in 0..count.max(0) {
        let id = unsafe { GetMenuItemID(popup, pos) };
        if id == 0 || id == u32::MAX {
            continue;
        }
        let flag = if enabled(id as isize) {
            MF_ENABLED
        } else {
            MF_GRAYED
        };
        let _ = unsafe { EnableMenuItem(popup, id, MF_BYCOMMAND | flag) };
    }
}
