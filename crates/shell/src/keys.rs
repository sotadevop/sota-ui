//! The keys sotaUI listens to: the Windows key alone, Windows+E, Alt+Tab, and Space in
//! the file explorer.
//!
//! Windows only lets a program react to these with a keyboard hook. The hook sees every key, so
//! this file is kept small and easy to check: nothing is stored or passed on except which of the
//! few actions below was asked for. It runs on its own thread, so typing never waits for sotaUI.
//! In windows of programs run as administrator Windows does not call it at all; there `switch.rs`
//! gets Alt+Tab as a hotkey.

use crate::layer::WM_KEYS;
use crate::win;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What was asked for. Sent as the first number of a `WM_KEYS` message.
pub const START: usize = 1;
pub const SWITCH_NEXT: usize = 2;
pub const SWITCH_BACK: usize = 3;
pub const SWITCH_DOWN: usize = 4;
pub const SWITCH_UP: usize = 5;
pub const SWITCH_DONE: usize = 6;
pub const SWITCH_CANCEL: usize = 7;
pub const PREVIEW: usize = 8;
pub const PREVIEW_CLOSE: usize = 9;
pub const FILES: usize = 10;
/// Alt was held a moment longer, so the switcher should be seen.
pub const SWITCH_SHOW: usize = 11;
/// Sent by `desktop.rs`: the right mouse button was used on the desktop.
pub const DESKTOP_MENU: usize = 12;
/// The button went down, so the menu will be needed in a moment.
pub const DESKTOP_PREPARE: usize = 13;

/// What to listen to.
pub const WINDOWS_KEY: u32 = 1;
pub const ALT_TAB: u32 = 2;
pub const SPACE: u32 = 4;
pub const WINDOWS_E: u32 = 8;

static WANTED: AtomicU32 = AtomicU32::new(0);
static HOST: AtomicIsize = AtomicIsize::new(0);
/// While a preview is open, Escape closes it.
pub static PREVIEW_OPEN: AtomicBool = AtomicBool::new(false);
/// The window switcher is open, or about to be.
pub static SWITCHING: AtomicBool = AtomicBool::new(false);

/// Marks key presses that sotaUI makes itself.
const OURS: usize = 0x736f7461;
/// A key code that means nothing. Pressing it tells Windows that the Windows key or Alt was used
/// together with something, so it does not open the Start menu or an app's menu.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

pub fn want(what: u32) {
    WANTED.store(what, Relaxed);
}

pub fn start(host: HWND) {
    HOST.store(host.0 as isize, Relaxed);
    std::thread::spawn(|| unsafe {
        // Every key waits for this thread, so it goes first, also while the computer is busy.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else { return };
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    });
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if key.dwExtraInfo != OURS && taken(VIRTUAL_KEY(key.vkCode as u16), down, key.flags.contains(LLKHF_ALTDOWN)) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

pub fn tell(what: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(HOST.load(Relaxed) as _)), WM_KEYS, WPARAM(what), LPARAM(0));
    }
}

pub fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

fn press(keys: &[(VIRTUAL_KEY, bool)]) {
    let input = |(key, down): &(VIRTUAL_KEY, bool)| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: *key,
                dwFlags: if *down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP },
                dwExtraInfo: OURS,
                ..Default::default()
            },
        },
    };
    let all: Vec<INPUT> = keys.iter().map(input).collect();
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}

thread_local! {
    /// The key pressed last.
    static LAST: Cell<VIRTUAL_KEY> = const { Cell::new(VIRTUAL_KEY(0)) };
    /// The Windows key is down and nothing else was pressed since.
    static ALONE: Cell<bool> = const { Cell::new(false) };
    /// When a letter was typed last.
    static TYPED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Decides about one key event. `true` keeps it from everybody else.
fn taken(key: VIRTUAL_KEY, down: bool, alt: bool) -> bool {
    let wanted = WANTED.load(Relaxed);
    let repeated = down && LAST.get() == key;
    LAST.set(if down { key } else { VIRTUAL_KEY(0) });
    // Windows says with every key whether Alt is held; Wine, used for tests, does not.
    let alt = alt || is_down(VK_MENU);
    let is_windows_key = key == VK_LWIN || key == VK_RWIN;

    if down && is_windows_key {
        if !repeated {
            ALONE.set(true);
        }
        return false;
    }
    if !down && is_windows_key {
        let alone = ALONE.replace(false) && wanted & WINDOWS_KEY != 0;
        if alone {
            press(&[(NOTHING, true), (NOTHING, false), (key, false)]);
            tell(START);
        }
        return alone;
    }
    if down {
        ALONE.set(false);
    }

    if SWITCHING.load(Relaxed) {
        if !down {
            if [VK_LMENU, VK_RMENU, VK_MENU].contains(&key) {
                SWITCHING.store(false, Relaxed);
                tell(SWITCH_DONE);
            }
            return key == VK_TAB;
        }
        let what = match key {
            VK_TAB if is_down(VK_SHIFT) => SWITCH_BACK,
            VK_TAB | VK_RIGHT => SWITCH_NEXT,
            VK_LEFT => SWITCH_BACK,
            VK_DOWN => SWITCH_DOWN,
            VK_UP => SWITCH_UP,
            VK_ESCAPE => {
                SWITCHING.store(false, Relaxed);
                SWITCH_CANCEL
            }
            _ => return false,
        };
        tell(what);
        return true;
    }
    if !down {
        return false;
    }
    if key == VK_TAB && alt && wanted & ALT_TAB != 0 && !is_down(VK_CONTROL) {
        SWITCHING.store(true, Relaxed);
        press(&[(NOTHING, true), (NOTHING, false)]);
        tell(if is_down(VK_SHIFT) { SWITCH_BACK } else { SWITCH_NEXT });
        return true;
    }
    if key == VK_E
        && wanted & WINDOWS_E != 0
        && (is_down(VK_LWIN) || is_down(VK_RWIN))
        && !alt
        && !is_down(VK_CONTROL)
        && !is_down(VK_SHIFT)
    {
        if !repeated {
            press(&[(NOTHING, true), (NOTHING, false)]);
            tell(FILES);
        }
        return true;
    }
    if key == VK_ESCAPE && PREVIEW_OPEN.load(Relaxed) {
        tell(PREVIEW_CLOSE);
        return true;
    }
    if key == VK_SPACE && wanted & SPACE != 0 && !alt && ![VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| is_down(*k)) {
        // Explorer jumps to files while their name is typed, and names have spaces in them.
        let typing = TYPED.get().is_some_and(|t| t.elapsed() < Duration::from_millis(1000));
        if !typing && in_file_list() {
            if !repeated {
                tell(PREVIEW);
            }
            return true;
        }
    }
    if key.0 >= VK_0.0 && key.0 <= VK_Z.0 {
        TYPED.set(Some(Instant::now()));
    }
    false
}

/// Whether the keyboard is in a list of files: not in a text field, and not in another app.
fn in_file_list() -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if !crate::selection::shows_files(front) {
            return false;
        }
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut info).is_ok()
            && info.hwndCaret.is_invalid()
            && ["DirectUIHWND", "SysListView32"].contains(&win::class_name(info.hwndFocus).as_str())
    }
}
