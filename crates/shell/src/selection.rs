//! Which file is selected in the file explorer or on the desktop.

use crate::win;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Our own file explorer keeps the path of its selected file in an invisible window of this
/// kind, because Windows' list of explorer windows does not include it.
pub const HOLDER: PCWSTR = w!("sotaUI selection");
pub const FILES_CLASS: &str = "sotaUI files";

/// Whether a window shows files at all.
pub fn shows_files(window: HWND) -> bool {
    ["CabinetWClass", "Progman", "WorkerW", FILES_CLASS].contains(&win::class_name(window).as_str())
}

/// The selected file, or the one with the focus if there are several. Asks another program, so it
/// can take a moment.
pub fn of(front: HWND) -> Option<String> {
    let class = win::class_name(front);
    if class == FILES_CLASS {
        return ours(front);
    }
    let desktop = class == "Progman" || class == "WorkerW";
    unsafe {
        if desktop {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
            let mut hwnd = 0;
            let nothing = VARIANT::default();
            let found = windows.FindWindowSW(&nothing, &nothing, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH).ok()?;
            return selected(&browser(&found)?);
        }
    }
    in_view(&view_of(front)?)
}

/// The list of files in a window of Windows' explorer.
pub fn view_of(front: HWND) -> Option<IFolderView2> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        // Every tab is a "window" of its own with the same frame. The visible tab is the first one.
        let tab = FindWindowExW(Some(front), None, w!("ShellTabWindowClass"), None).ok();
        for i in 0..windows.Count().ok()? {
            let Ok(found) = windows.Item(&VARIANT::from(i)) else { continue };
            let Some(browser) = browser(&found) else { continue };
            let Ok(window) = browser.GetWindow() else { continue };
            if Some(window) == tab || (tab.is_none() && GetAncestor(window, GA_ROOT) == front) {
                return browser.QueryActiveShellView().ok()?.cast().ok();
            }
        }
    }
    None
}

fn browser(window: &IDispatch) -> Option<IShellBrowser> {
    unsafe { window.cast::<IServiceProvider>().ok()?.QueryService(&SID_STopLevelBrowser).ok() }
}

fn selected(browser: &IShellBrowser) -> Option<String> {
    unsafe { in_view(&browser.QueryActiveShellView().ok()?.cast().ok()?) }
}

/// The path of the selected file in a list of files.
pub fn in_view(view: &IFolderView2) -> Option<String> {
    // Wine, used for trying things out, cannot list the selection.
    #[cfg(debug_assertions)]
    if win::is_wine() {
        return in_wine(view);
    }
    unsafe {
        let all = view.GetSelection(false).ok()?;
        let count = all.GetCount().ok()?;
        let focused = || view.GetItem::<IShellItem>(view.GetFocusedItem().ok()?).ok();
        let item = if count > 1 { focused() } else { None }.or_else(|| all.GetItemAt(0).ok())?;
        win::take(item.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}

fn ours(front: HWND) -> Option<String> {
    let mut buffer = [0u16; 2048];
    unsafe {
        let holder = FindWindowExW(Some(front), None, HOLDER, None).ok()?;
        let (size, place) = (WPARAM(buffer.len()), LPARAM(buffer.as_mut_ptr() as isize));
        SendMessageTimeoutW(holder, WM_GETTEXT, size, place, SMTO_ABORTIFHUNG, 500, None);
    }
    Some(win::text(&buffer)).filter(|t| !t.is_empty())
}

#[cfg(debug_assertions)]
fn in_wine(view: &IFolderView2) -> Option<String> {
    unsafe {
        let folder: IPersistFolder2 = view.GetFolder().ok()?;
        let above = folder.GetCurFolder().ok()?;
        let below = view.Item(view.GetFocusedItem().ok()?).ok()?;
        let item: IShellItem = SHCreateItemFromIDList(ILCombine(Some(above), Some(below))).ok()?;
        win::take(item.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}
