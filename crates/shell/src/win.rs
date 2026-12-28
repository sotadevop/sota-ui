//! Small helpers around Windows calls that several parts need.

use std::path::PathBuf;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub const NAME: &str = "sotaUI";

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Reads a text that ends at the first zero.
pub fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Takes over a text that Windows allocated for us.
///
/// # Safety
/// `text` must be null or a zero-terminated string from the COM allocator that nobody else frees.
pub unsafe fn take(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    unsafe {
        let out = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        out
    }
}

/// `%LOCALAPPDATA%\sotaUI`: settings and nothing else.
pub fn data_folder() -> PathBuf {
    known_folder(&FOLDERID_LocalAppData).unwrap_or_else(std::env::temp_dir).join(NAME)
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok().and_then(|p| take(p)) }.map(PathBuf::from)
}

/// The name of whoever is signed in, for the Start menu.
pub fn user_name() -> String {
    use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
    let mut buffer = [0u16; 256];
    let mut length = buffer.len() as u32;
    let known = unsafe { GetUserNameExW(NameDisplay, Some(PWSTR(buffer.as_mut_ptr())), &mut length) };
    let name = if known != 0 { text(&buffer) } else { String::new() };
    if name.trim().is_empty() { std::env::var("USERNAME").unwrap_or_default() } else { name }
}

pub fn property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    let value: PROPVARIANT = unsafe { store.GetValue(key).ok()? };
    let text = BSTR::try_from(&value).ok()?.display().to_string();
    (!text.is_empty()).then_some(text)
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
}

pub fn title(hwnd: HWND) -> String {
    let mut buffer = [0; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
}

/// The main screen in real pixels, and how much bigger than normal things are drawn on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub full: RECT,
    pub scale: f32,
}

impl Screen {
    pub fn main() -> Self {
        Self::at(POINT::default())
    }
    /// The screen this place is on.
    pub fn at(place: POINT) -> Self {
        unsafe {
            let monitor = MonitorFromPoint(place, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let (mut dpi, mut other) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
            Self { full: info.rcMonitor, scale: dpi as f32 / 96.0 }
        }
    }
    pub fn width(&self) -> i32 {
        self.full.right - self.full.left
    }
    pub fn height(&self) -> i32 {
        self.full.bottom - self.full.top
    }
}

/// The "Animation effects" switch in Windows' accessibility settings.
pub fn animations_on() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    on.as_bool()
}

/// Opens a shortcut, exe, file or `shell:` address the same way a double click does.
pub fn open(target: &str) -> bool {
    let ours = crate::takeover::ON.load(std::sync::atomic::Ordering::Relaxed);
    if crate::apps::is_explorer(target) {
        return if ours { open_files(&[]) } else { run(&crate::apps::explorer_exe(), None, None) };
    }
    if ours && std::path::Path::new(target).is_dir() {
        return open_files(&[target]);
    }
    run(target, None, None)
}

/// Opens our own file explorer, which is another copy of this program. The options are a folder,
/// or `--select` and a file.
pub fn open_files(options: &[&str]) -> bool {
    let Ok(program) = std::env::current_exe() else { return false };
    std::process::Command::new(program).arg("--files").args(options).spawn().is_ok()
}

pub fn open_as_admin(target: &str) -> bool {
    run(target, Some("runas"), None)
}

/// Opens the folder a file is in, with the file selected.
pub fn show_in_folder(path: &str) -> bool {
    if crate::takeover::ON.load(std::sync::atomic::Ordering::Relaxed) {
        return open_files(&["--select", path]);
    }
    run(&crate::apps::explorer_exe(), None, Some(&format!("/select,\"{path}\"")))
}

fn run(target: &str, verb: Option<&str>, options: Option<&str>) -> bool {
    let target = wide(target);
    let (verb, options) = (verb.map(wide), options.map(wide));
    let pointer = |t: &Option<Vec<u16>>| t.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr()));
    // Values up to 32 are error codes from the 16-bit days.
    let done = unsafe { ShellExecuteW(None, pointer(&verb), PCWSTR(target.as_ptr()), pointer(&options), None, SW_SHOWNORMAL) };
    done.0 as usize > 32
}

/// Keeps the screen on and the computer from falling asleep by itself, until it is turned off or
/// sotaUI closes.
pub fn keep_awake(on: bool) {
    use windows::Win32::System::Power::*;
    let what = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
    unsafe {
        SetThreadExecutionState(what);
    }
}

pub fn copy_text(text: &str) {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    let text = wide(text);
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2) {
            let place = GlobalLock(memory) as *mut u16;
            if !place.is_null() {
                std::ptr::copy_nonoverlapping(text.as_ptr(), place, text.len());
                let _ = GlobalUnlock(memory);
                // From here on the memory belongs to Windows.
                let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn pasted_text() -> Option<String> {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let place = GlobalLock(memory) as *const u16;
            if place.is_null() {
                return None;
            }
            let length = GlobalSize(memory) / 2;
            let out = text(std::slice::from_raw_parts(place, length));
            let _ = GlobalUnlock(memory);
            Some(out)
        });
        let _ = CloseClipboard();
        text
    }
}

/// Loads a library that is part of Windows, and only from Windows' own folder. By default Windows
/// looks next to the exe first, where another program could have put a file of the same name.
pub fn system_library(name: PCWSTR) -> Result<HMODULE> {
    use windows::Win32::System::LibraryLoader::*;
    unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

/// The full address of a tool that is part of Windows, for the same reason.
pub fn system_program(name: &str) -> Option<PathBuf> {
    known_folder(&FOLDERID_System).map(|f| f.join(name))
}

/// Development builds are tried out with Wine, which lacks some functions of Windows.
pub fn is_wine() -> bool {
    use windows::Win32::System::LibraryLoader::*;
    unsafe { GetModuleHandleW(w!("ntdll.dll")).is_ok_and(|m| GetProcAddress(m, s!("wine_get_version")).is_some()) }
}

/// Waits until all windows of this process are closed, but at least this long.
pub fn linger(least: std::time::Duration) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn each(hwnd: HWND, seen: LPARAM) -> BOOL {
        let mut process = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut process));
            if process == std::process::id() && IsWindowVisible(hwnd).as_bool() {
                *(seen.0 as *mut bool) = true;
            }
        }
        true.into()
    }
    let mut last_seen = std::time::Instant::now();
    unsafe {
        let timer = SetTimer(None, 0, 200, None);
        let mut message = MSG::default();
        while last_seen.elapsed() < least && GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            let mut seen = false;
            let _ = EnumWindows(Some(each), LPARAM(&mut seen as *mut _ as isize));
            if seen {
                last_seen = std::time::Instant::now();
            }
        }
        let _ = KillTimer(None, timer);
    }
}

/// Copied files can still be pasted after this process has ended.
pub fn keep_clipboard() {
    unsafe {
        let _ = windows::Win32::System::Ole::OleFlushClipboard();
    }
}
