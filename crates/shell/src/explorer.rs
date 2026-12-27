//! Puts Explorer's own taskbar out of the way, and always brings it back.
//!
//! This is the safety net. Three things can restore the normal taskbar:
//! 1. sotaUI itself when it closes.
//! 2. The guard: a second tiny copy of sotaUI that only waits, and steps in if the first one
//!    crashes or is killed.
//! 3. `sotaui.exe --restore`, for when both are gone.
//!
//! What to go back to is written to a file before anything is changed.

use crate::win;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

fn note() -> PathBuf {
    win::data_folder().join("windows-taskbar-state")
}

/// Explorer's taskbar on the main screen, and the ones on other screens.
fn taskbars() -> Vec<HWND> {
    let mut out = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = None;
        while let Ok(hwnd) = unsafe { FindWindowExW(None, after, class, None) } {
            // `tray.rs` has a window of the same name.
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
            if process != std::process::id() {
                out.push(hwnd);
            }
            after = Some(hwnd);
        }
    }
    out
}

/// Explorer's taskbar on the main screen.
pub fn taskbar() -> Option<HWND> {
    taskbars().first().copied()
}

fn message(kind: u32, state: isize) -> usize {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: taskbars().first().copied().unwrap_or_default(),
        lParam: LPARAM(state),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(kind, &mut data) }
}

/// Hides the Windows taskbar. It is also switched to auto-hide, because otherwise Windows keeps
/// an empty strip free for it.
pub fn hide() {
    if !note().exists() {
        let _ = fs::create_dir_all(win::data_folder());
        // Without the note there would be no way back, so then nothing is touched.
        if fs::write(note(), message(ABM_GETSTATE, 0).to_string()).is_err() {
            return;
        }
    }
    message(ABM_SETSTATE, ABS_AUTOHIDE as isize);
    hide_windows();
}

/// Explorer shows its taskbar again now and then, for example when an app asks for attention.
pub fn hide_if_shown() {
    if taskbars().iter().any(|t| unsafe { IsWindowVisible(*t) }.as_bool()) {
        hide_windows();
    }
}

fn hide_windows() {
    for hwnd in taskbars() {
        unsafe {
            let _ = ShowWindowAsync(hwnd, SW_HIDE);
        }
    }
}

/// Brings the Windows taskbar back exactly as it was. Safe to call at any time.
pub fn restore() {
    let Ok(state) = fs::read_to_string(note()) else { return };
    for hwnd in taskbars() {
        unsafe {
            let _ = ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
        }
    }
    message(ABM_SETSTATE, state.trim().parse().unwrap_or(0));
    let _ = fs::remove_file(note());
}

/// Starts the guard for this process.
pub fn start_guard() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .args(["--guard", &std::process::id().to_string()])
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn();
    }
}

/// The guard's whole life: wait for sotaUI to end, then make sure the taskbar is back.
pub fn guard(process: u32) {
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            WaitForSingleObject(handle, INFINITE);
            let _ = CloseHandle(handle);
        }
    }
    restore();
}
