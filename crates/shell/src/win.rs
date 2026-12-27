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
    let base = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None).ok().and_then(|p| take(p)) };
    base.map_or_else(std::env::temp_dir, PathBuf::from).join(NAME)
}

pub fn roaming_folder() -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None).ok().and_then(|p| take(p)) }.map(PathBuf::from)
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
        unsafe {
            let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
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
    let target = wide(target);
    // Values up to 32 are error codes from the 16-bit days.
    unsafe { ShellExecuteW(None, None, PCWSTR(target.as_ptr()), None, None, SW_SHOWNORMAL).0 as usize > 32 }
}

/// Development builds are tried out with Wine, which lacks some functions of Windows.
pub fn is_wine() -> bool {
    use windows::Win32::System::LibraryLoader::*;
    unsafe { GetModuleHandleW(w!("ntdll.dll")).is_ok_and(|m| GetProcAddress(m, s!("wine_get_version")).is_some()) }
}
