//! One file explorer: when a program opens a folder in Windows' explorer, ours opens instead.
//!
//! Nothing in Windows is changed for this. The new window is hidden, asked which folder it shows,
//! and closed again. Places that are not files, like the Control Panel, stay with Windows. If
//! anything goes wrong, its window simply comes back.

use crate::selection;
use crate::win;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// The setting for all of this.
pub static ON: AtomicBool = AtomicBool::new(true);

const EXPLORER_CLASS: &str = "CabinetWClass";
const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// The start page of the explorer in Windows 11.
const HOME: &str = "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}";

thread_local! {
    /// Windows that were already there, or have been looked at.
    static KNOWN: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
}

/// Leaves the windows that are open already alone.
pub fn start() {
    unsafe extern "system" fn each(hwnd: HWND, _: LPARAM) -> BOOL {
        if win::class_name(hwnd) == EXPLORER_CLASS {
            KNOWN.with_borrow_mut(|k| k.insert(hwnd.0 as isize));
        }
        true.into()
    }
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(0));
    }
}

/// A window was shown.
pub fn shown(hwnd: HWND) {
    if win::class_name(hwnd) != EXPLORER_CLASS || !KNOWN.with_borrow_mut(|k| k.insert(hwnd.0 as isize)) || !ON.load(Relaxed) {
        return;
    }
    let id = hwnd.0 as isize;
    unsafe {
        // Does not wait for the explorer, which is busy at this moment.
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
    }
    std::thread::spawn(move || {
        let hwnd = HWND(id as _);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let taken = place_of(hwnd).is_some_and(|(folder, file)| match file {
            Some(file) => win::open_files(&["--select", &file]),
            None => win::open_files(&[&folder]),
        });
        unsafe {
            if taken {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            } else {
                let _ = ShowWindowAsync(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            CoUninitialize();
        }
    });
}

pub fn gone(hwnd: HWND) {
    KNOWN.with_borrow_mut(|k| k.remove(&(hwnd.0 as isize)));
}

/// The folder a window of the explorer shows, and the file that was selected in it. Waits until
/// the explorer knows it. `None` if ours cannot show it.
fn place_of(hwnd: HWND) -> Option<(String, Option<String>)> {
    let start = Instant::now();
    let view = loop {
        if let Some(view) = selection::view_of(hwnd) {
            break view;
        }
        if start.elapsed() > Duration::from_secs(4) || !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let folder = folder_of(&view)?;
    // "Show in folder" selects the file a moment after the window has opened.
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(250) {
        if let Some(file) = selection::in_view(&view) {
            return Some((folder, Some(file)));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Some((folder, None))
}

fn folder_of(view: &IFolderView2) -> Option<String> {
    unsafe {
        let folder: IPersistFolder2 = view.GetFolder().ok()?;
        let place = folder.GetCurFolder().ok()?;
        let item = SHCreateItemFromIDList::<IShellItem>(place);
        CoTaskMemFree(Some(place as _));
        let name = win::take(item.ok()?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?)?;
        if name.eq_ignore_ascii_case(HOME) {
            return Some(THIS_PC.into());
        }
        let ours = [THIS_PC, RECYCLE_BIN].iter().any(|p| name.eq_ignore_ascii_case(p)) || std::path::Path::new(&name).is_dir();
        ours.then_some(name)
    }
}
