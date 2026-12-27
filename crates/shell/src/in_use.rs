//! Whether an app is using the microphone or the camera right now.
//!
//! Windows writes this down for its own privacy settings: every app has a time when it started
//! and a time when it stopped, and the second one is 0 while the app is still at it.

use crate::win;
use std::sync::mpsc::{Receiver, channel};
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::core::*;

/// The apps that use each of them, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InUse {
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
}

const PLACE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore");

/// `ready` is called on another thread whenever there is something new. Costs nothing in between.
pub fn watch(ready: impl Fn() + Send + 'static) -> Receiver<InUse> {
    let (send, news) = channel();
    std::thread::spawn(move || unsafe {
        let mut store = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PLACE, None, KEY_READ, &mut store) != ERROR_SUCCESS {
            return;
        }
        let mut last = InUse::default();
        loop {
            let now = InUse { microphone: users(store, "microphone"), camera: users(store, "webcam") };
            if now != last {
                if send.send(now.clone()).is_err() {
                    break;
                }
                ready();
                last = now;
            }
            let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
            // Waits here until something below the key changes.
            if RegNotifyChangeKeyValue(store, true, what, None, false) != ERROR_SUCCESS {
                break;
            }
            // Several values are written one after the other.
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        let _ = RegCloseKey(store);
    });
    news
}

fn users(store: HKEY, what: &str) -> Vec<String> {
    let mut out = Vec::new();
    for name in children(store, what) {
        if name == "NonPackaged" {
            // Desktop programs are listed by their path, with # in place of \.
            let place = format!("{what}\\{name}");
            for path in children(store, &place) {
                if active(store, &format!("{place}\\{path}")) {
                    let exe = path.rsplit('#').next().unwrap_or(&path);
                    out.push(exe.strip_suffix(".exe").unwrap_or(exe).to_string());
                }
            }
        } else if active(store, &format!("{what}\\{name}")) {
            // "Microsoft.WindowsCamera_8wekyb3d8bbwe"
            let name = name.split('_').next().unwrap_or(&name);
            out.push(name.rsplit('.').next().unwrap_or(name).to_string());
        }
    }
    out
}

fn children(store: HKEY, place: &str) -> Vec<String> {
    let mut out = Vec::new();
    let place = win::wide(place);
    let mut key = HKEY::default();
    unsafe {
        if RegOpenKeyExW(store, PCWSTR(place.as_ptr()), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let name_place = Some(PWSTR(name.as_mut_ptr()));
            if RegEnumKeyExW(key, i, name_place, &mut length, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(win::text(&name));
        }
        let _ = RegCloseKey(key);
    }
    out
}

fn active(store: HKEY, place: &str) -> bool {
    let place = win::wide(place);
    let read = |name: PCWSTR| {
        let mut value = 0u64;
        let mut size = 8;
        let into = Some(&mut value as *mut u64 as *mut _);
        let result = unsafe { RegGetValueW(store, PCWSTR(place.as_ptr()), name, RRF_RT_REG_QWORD, None, into, Some(&mut size)) };
        (result == ERROR_SUCCESS).then_some(value)
    };
    read(w!("LastUsedTimeStart")).is_some_and(|t| t != 0) && read(w!("LastUsedTimeStop")) == Some(0)
}
