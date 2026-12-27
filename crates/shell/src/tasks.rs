//! The list of open windows, the way a taskbar sees them.

use crate::win;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// All windows that belong on a taskbar, in a stable order (oldest first is not known to
/// Windows, so the caller keeps its own order and only adds new ones).
pub fn list() -> Vec<HWND> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        if belongs(hwnd) {
            unsafe { (*(out.0 as *mut Vec<HWND>)).push(hwnd) };
        }
        true.into()
    }
    let mut out: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

/// The rules Windows itself uses: visible, not owned by another window, not a tool window.
fn belongs(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let style = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        if style.contains(WS_EX_APPWINDOW) {
            return !hidden_by_windows(hwnd);
        }
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        !owned
            && !style.contains(WS_EX_TOOLWINDOW)
            && !style.contains(WS_EX_NOACTIVATE)
            && GetWindowTextLengthW(hwnd) > 0
            && !hidden_by_windows(hwnd)
            && !matches!(win::class_name(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    }
}

/// Suspended Store apps and windows on other virtual desktops are "cloaked": they count as
/// visible but nobody can see them.
fn hidden_by_windows(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
    }
    cloaked != 0
}

/// The window that has the keyboard, or the one that owns it (a dialog's app).
pub fn active() -> HWND {
    unsafe {
        let hwnd = GetForegroundWindow();
        let owner = GetAncestor(hwnd, GA_ROOTOWNER);
        if owner.is_invalid() { hwnd } else { owner }
    }
}

pub fn activate(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        bring_forward(hwnd);
    }
}

/// Gives a window the keyboard. Windows only allows that to the program the user touched last,
/// and a press seen by `keys.rs` does not count as that. An empty mouse event of our own does.
pub fn bring_forward(hwnd: HWND) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe {
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn minimize(hwnd: HWND) {
    unsafe {
        let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
    }
}

/// Asks the window to close, like clicking its X. The app can still ask to save.
pub fn close(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}
