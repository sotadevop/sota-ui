//! "Start with Windows": one entry in the usual place for this user. Task Manager shows it under
//! Startup apps, so it can also be switched off there.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::core::*;

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("sotaUI");

pub fn is_on() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

pub fn set(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME);
        } else if let Some(exe) = std::env::current_exe().ok().and_then(|e| e.to_str().map(str::to_string)) {
            // The quotes matter: without them a space in the path could start another program.
            let value = crate::win::wide(&format!("\"{exe}\""));
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, KEY, NAME, REG_SZ.0, Some(value.as_ptr() as _), (value.len() * 2) as u32);
        }
    }
}
