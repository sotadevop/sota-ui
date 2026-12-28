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
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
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
    watch();
    message(ABM_SETSTATE, ABS_AUTOHIDE as isize);
    hide_windows();
}

/// Windows' name for the running watch, 0 when there is none.
static WATCH: AtomicIsize = AtomicIsize::new(0);

/// Asks Windows to report when Explorer shows its taskbar, so it can go away again at once.
fn watch() {
    unwatch();
    let Some(bar) = taskbar() else { return };
    let mut process = 0;
    unsafe {
        let thread = GetWindowThreadProcessId(bar, Some(&mut process));
        let hook =
            SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(shown), process, thread, WINEVENT_OUTOFCONTEXT);
        WATCH.store(hook.0 as isize, Ordering::Relaxed);
    }
}

fn unwatch() {
    let hook = WATCH.swap(0, Ordering::Relaxed);
    if hook != 0 {
        let _ = unsafe { UnhookWinEvent(HWINEVENTHOOK(hook as _)) };
    }
}

extern "system" fn shown(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    // A report may still be on its way after the watch has ended.
    if object == OBJID_WINDOW.0 && WATCH.load(Ordering::Relaxed) != 0 && taskbars().contains(&hwnd) {
        let _ = unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
    }
}

/// Explorer shows its taskbar again now and then, for example when an app asks for attention.
/// The watch normally catches that; this is the second look.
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
    unwatch();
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
