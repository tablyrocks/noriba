//! `ContextMenuRequested` (spec §4 [right-click menu]): the default menu stays
//! on, but only the items of `ALLOWED_MENU_ITEMS` survive; separators that no
//! longer separate anything are dropped. Fail closed: when the menu cannot be
//! read or cut, the whole menu is suppressed.

use std::cell::RefCell;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::PWSTR;

/// The menu items a page's right-click may offer (WebView2 item names).
pub(super) const ALLOWED_MENU_ITEMS: &[&str] = &[
    "cut",
    "copy",
    "paste",
    "selectAll",
    "copyLinkLocation",
    "copyImage",
    "back",
    "forward",
    "reload",
];

/// Whether the item named `name` may stay in the menu.
pub(super) fn menu_item_allowed(name: &str) -> bool {
    ALLOWED_MENU_ITEMS.contains(&name)
}

/// One entry of a menu as far as the filter cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Entry {
    pub separator: bool,
    pub allowed: bool,
}

/// Which entries to keep: allowed items, plus the separators that still sit
/// between two kept items (none leading, trailing or doubled).
pub(super) fn keep_flags(entries: &[Entry]) -> Vec<bool> {
    let mut keep = vec![false; entries.len()];
    let mut last_kept_is_item = false;
    for (i, e) in entries.iter().enumerate() {
        if e.separator {
            let item_follows = entries[i + 1..].iter().any(|n| !n.separator && n.allowed);
            if last_kept_is_item && item_follows {
                keep[i] = true;
                last_kept_is_item = false;
            }
        } else if e.allowed {
            keep[i] = true;
            last_kept_is_item = true;
        }
    }
    keep
}

/// One recorded menu: (names before the cut, names kept).
pub(super) type RecordedMenu = (Vec<String>, Vec<String>);

thread_local! {
    /// Test seam: when armed, every menu is recorded and then suppressed
    /// instead of shown.
    static RECORD: RefCell<Option<Vec<RecordedMenu>>> = const { RefCell::new(None) };
}

/// Start recording menus (and suppressing their display).
pub(super) fn record_menus() {
    RECORD.with(|r| *r.borrow_mut() = Some(Vec::new()));
}

/// The menus recorded since `record_menus`: (names before, names kept).
pub(super) fn recorded_menus() -> Vec<RecordedMenu> {
    RECORD.with(|r| r.borrow().clone().unwrap_or_default())
}

fn recording() -> bool {
    RECORD.with(|r| r.borrow().is_some())
}

/// Cut the menu down; the names it had and the names left.
fn filter(
    args: &ICoreWebView2ContextMenuRequestedEventArgs,
) -> windows::core::Result<(Vec<String>, Vec<String>)> {
    let items = unsafe { args.MenuItems()? };
    let mut count = 0u32;
    unsafe { items.Count(&mut count)? };
    let mut names = Vec::new();
    let mut entries = Vec::new();
    for i in 0..count {
        let item = unsafe { items.GetValueAtIndex(i)? };
        let mut name = PWSTR::null();
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
        unsafe {
            item.Name(&mut name)?;
            item.Kind(&mut kind)?;
        }
        let name = webview2_com::take_pwstr(name);
        entries.push(Entry {
            separator: kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            allowed: menu_item_allowed(&name),
        });
        names.push(name);
    }
    let keep = keep_flags(&entries);
    // From the end, so the indices still to cut do not move.
    for i in (0..count as usize).rev() {
        if !keep[i] {
            unsafe { items.RemoveValueAtIndex(i as u32)? };
        }
    }
    let kept = names
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(n, _)| n.clone())
        .collect();
    Ok((names, kept))
}

/// The handler body. Any failure suppresses the menu altogether.
pub(super) fn on_context_menu(args: &ICoreWebView2ContextMenuRequestedEventArgs) {
    let cut = filter(args);
    let suppress = match &cut {
        Ok((before, kept)) => {
            RECORD.with(|r| {
                if let Some(rec) = r.borrow_mut().as_mut() {
                    rec.push((before.clone(), kept.clone()));
                }
            });
            kept.is_empty() || recording()
        }
        Err(e) => {
            tracing::warn!(error = %e, "browser: context menu could not be cut, suppressing it");
            true
        }
    };
    if suppress && let Err(e) = unsafe { args.SetHandled(true) } {
        // Fail closed: the default menu would offer every command, so empty
        // the one that was going to show.
        tracing::warn!(error = %e, "browser: SetHandled failed on a context menu");
        if let Err(e) = empty_menu(args) {
            tracing::warn!(error = %e, "browser: emptying a context menu failed too");
        }
    }
}

/// Remove every item of the menu that is about to show.
fn empty_menu(args: &ICoreWebView2ContextMenuRequestedEventArgs) -> windows::core::Result<()> {
    let items = unsafe { args.MenuItems()? };
    let mut count = 0u32;
    unsafe { items.Count(&mut count)? };
    for i in (0..count).rev() {
        unsafe { items.RemoveValueAtIndex(i)? };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(allowed: bool) -> Entry {
        Entry {
            separator: false,
            allowed,
        }
    }
    const SEP: Entry = Entry {
        separator: true,
        allowed: false,
    };

    #[test]
    fn only_the_spec_items_survive() {
        for ok in ALLOWED_MENU_ITEMS {
            assert!(menu_item_allowed(ok));
        }
        for bad in [
            "saveAs",
            "print",
            "openLinkInNewWindow",
            "saveLinkAs",
            "saveImageAs",
            "inspectElement",
            "createQrCode",
            "share",
            "emoji",
            "",
            "Copy",
        ] {
            assert!(!menu_item_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn separators_are_not_leading_trailing_or_doubled() {
        let e = [
            SEP,
            item(false),
            SEP,
            item(true),
            SEP,
            SEP,
            item(false),
            SEP,
            item(true),
            SEP,
            item(false),
        ];
        assert_eq!(
            keep_flags(&e),
            [
                false, false, false, true, true, false, false, false, true, false, false
            ]
        );
    }

    #[test]
    fn a_menu_with_nothing_allowed_is_empty() {
        let e = [item(false), SEP, item(false)];
        assert_eq!(keep_flags(&e), [false, false, false]);
    }
}
