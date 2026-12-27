//! The menus of the file explorer belong to Windows, with everything other programs add to them.
//! Only their frame is ours: Windows draws a light line around dark menus.

use super::tab::allow_dark;
use crate::win;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The colour of dark menus in Windows 11.
const MENU: COLORREF = COLORREF(0x002c_2c2c);

/// From now on, every menu that opens in this thread gets a new frame.
pub fn watch() {
    unsafe {
        let _ = SetWindowsHookExW(WH_CBT, Some(created), None, GetCurrentThreadId());
    }
}

unsafe extern "system" fn created(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let window = HWND(w.0 as _);
    // The class of every menu has this number for a name.
    if code == HCBT_CREATEWND as i32 && win::class_name(window) == "#32768" {
        unsafe {
            let _ = SetWindowSubclass(window, Some(procedure), 1, 0);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

unsafe extern "system" fn procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let answer = DefSubclassProc(hwnd, id, w, l);
        match id {
            WM_CREATE => {
                allow_dark(hwnd);
                let on = 1u32;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
                let none: u32 = DWMWA_COLOR_NONE;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
            }
            WM_NCPAINT => {
                let dc = GetWindowDC(Some(hwnd));
                cover_frame(hwnd, dc);
                ReleaseDC(Some(hwnd), dc);
            }
            // The menu fades in, and is drawn into a picture for that.
            WM_PRINT => cover_frame(hwnd, HDC(w.0 as _)),
            _ => {}
        }
        answer
    }
}

/// Paints the frame in the colour the menu has right next to it.
unsafe fn cover_frame(hwnd: HWND, dc: HDC) {
    unsafe {
        let (mut all, mut inside) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(hwnd, &mut all);
        let _ = GetClientRect(hwnd, &mut inside);
        let mut corner = POINT::default();
        let _ = ClientToScreen(hwnd, &mut corner);
        let (left, top) = (corner.x - all.left, corner.y - all.top);
        let whole = RECT { left: 0, top: 0, right: all.right - all.left, bottom: all.bottom - all.top };
        if left <= 0 && top <= 0 {
            return;
        }
        // The outermost line is the light one; what is behind it already has the right colour.
        let seen = if left > 1 { GetPixel(dc, left - 1, whole.bottom / 2) } else { COLORREF(CLR_INVALID) };
        let color = if seen.0 == CLR_INVALID { MENU } else { seen };
        let brush = CreateSolidBrush(color);
        for i in 0..left.max(top).min(8) {
            // Rings from the outside to the inside, but never over the entries.
            let ring = RECT { left: i, top: i, right: whole.right - i, bottom: whole.bottom - i };
            if i < left && i < top {
                FrameRect(dc, &ring, brush);
            }
        }
        let _ = DeleteObject(brush.into());
    }
}
