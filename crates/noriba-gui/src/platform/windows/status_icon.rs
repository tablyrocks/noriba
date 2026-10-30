//! #144 (spec §4.2, §5.1): the notification-area icon of a tray state as an `HICON`. The base
//! is the exe's icon (loaded like `Window::create` loads it) at the taskbar's small-icon size,
//! read back as pixels, composed with `compose_tray_icon` and turned into a new `HICON`.

use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, GetDC, GetDIBits, HBITMAP, ReleaseDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, FindWindowW, GetIconInfo, HICON, ICONINFO, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadImageW, SM_CXSMICON,
};
use windows::core::{PCWSTR, w};

use crate::status_item::TrayState;
use crate::status_item::icon::{IconColors, IconImage, compose_tray_icon};

use super::taskbar_theme::taskbar_uses_dark;

/// The icon of `state` at the taskbar's small-icon size, in the colours of the taskbar's light /
/// dark mode (#158); `None` when GDI fails.
pub(super) fn tray_hicon(state: TrayState) -> Option<HICON> {
    let size = tray_icon_size();
    let base = load_exe_icon(size).unwrap_or_else(|| {
        tracing::warn!("tray: the exe icon could not be read; the overlay is drawn alone");
        IconImage {
            size,
            bgra: vec![0; (size * size * 4) as usize],
        }
    });
    let colors = IconColors::for_os_appearance(taskbar_uses_dark());
    let image = compose_tray_icon(&base, state, &colors);
    create_hicon(&image)
}

/// Release an icon made by `tray_hicon`.
pub(super) fn destroy(icon: HICON) {
    // SAFETY: `icon` was created by `CreateIconIndirect` and is no longer shown.
    if let Err(e) = unsafe { DestroyIcon(icon) } {
        tracing::debug!(error = %e, "tray: DestroyIcon failed");
    }
}

/// `SM_CXSMICON` at the DPI of the taskbar (the system DPI when it cannot be found).
fn tray_icon_size() -> u32 {
    // SAFETY: plain queries; a missing taskbar window falls back to the system DPI.
    unsafe {
        let taskbar_dpi = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
            .ok()
            .map(|hwnd| GetDpiForWindow(hwnd))
            .filter(|&dpi| dpi != 0);
        let dpi = taskbar_dpi.unwrap_or_else(|| GetDpiForSystem());
        let size = GetSystemMetricsForDpi(SM_CXSMICON, dpi);
        if size > 0 { size as u32 } else { 16 }
    }
}

/// A top-down 32-bit BGRA DIB header of `size` x `size`.
fn bgra_info(size: u32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The exe's icon (resource 1, as `Window::create` loads it) at `size`, as straight-alpha BGRA.
fn load_exe_icon(size: u32) -> Option<IconImage> {
    // SAFETY: the loaded icon is not shared (no `LR_SHARED`), so it is destroyed here; the
    // bitmaps `GetIconInfo` returns are owned by the caller and deleted in `read_icon`.
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        #[allow(clippy::manual_dangling_ptr)]
        let handle = LoadImageW(
            Some(hinstance),
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            size as i32,
            size as i32,
            LR_DEFAULTCOLOR,
        )
        .ok()?;
        let icon = HICON(handle.0);
        let image = read_icon(icon, size);
        destroy(icon);
        image
    }
}

/// The pixels of `icon`; an icon without an alpha channel takes its alpha from the mask.
unsafe fn read_icon(icon: HICON, size: u32) -> Option<IconImage> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let color = read_bits(info.hbmColor, size);
        let mask = read_bits(info.hbmMask, size);
        for bitmap in [info.hbmColor, info.hbmMask] {
            if !bitmap.is_invalid() {
                let _ = DeleteObject(bitmap.into());
            }
        }
        let mut bgra = color?;
        if bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
            let mask = mask?;
            for (px, m) in bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(mask.as_chunks::<4>().0)
            {
                // A set mask bit is transparent.
                px[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        Some(IconImage { size, bgra })
    }
}

/// `bitmap` converted to `size` x `size` top-down BGRA; `None` when it is absent or unreadable.
unsafe fn read_bits(bitmap: HBITMAP, size: u32) -> Option<Vec<u8>> {
    if bitmap.is_invalid() {
        return None;
    }
    unsafe {
        let mut info = bgra_info(size);
        let mut bgra = vec![0u8; (size * size * 4) as usize];
        let hdc = GetDC(None);
        let lines = GetDIBits(
            hdc,
            bitmap,
            0,
            size,
            Some(bgra.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, hdc);
        (lines == size as i32).then_some(bgra)
    }
}

/// A new `HICON` of `image` (straight alpha, so the mask stays all opaque).
fn create_hicon(image: &IconImage) -> Option<HICON> {
    let size = image.size;
    // SAFETY: the DIB section is `size * size * 4` bytes, the mask buffer is the word-aligned
    // 1-bpp size; both bitmaps are copied by `CreateIconIndirect` and deleted afterwards.
    unsafe {
        let info = bgra_info(size);
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        std::ptr::copy_nonoverlapping(image.bgra.as_ptr(), bits.cast::<u8>(), image.bgra.len());
        let stride = size.div_ceil(16) as usize * 2;
        let mask_bits = vec![0u8; stride * size as usize];
        let mask = CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(mask_bits.as_ptr().cast()),
        );
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        match icon {
            Ok(icon) => Some(icon),
            Err(e) => {
                tracing::warn!(error = %e, "tray: CreateIconIndirect failed");
                None
            }
        }
    }
}
