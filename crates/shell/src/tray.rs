//! The icons of apps that run in the background.
//!
//! Apps hand their icons to a window called "Shell_TrayWnd", which belongs to Explorer. sotaUI puts
//! a window of the same name in front of it, reads what arrives, and passes everything on, so
//! Explorer knows the same icons and still has them when sotaUI is closed. It has a thread of its
//! own: apps wait for the answer, and must never wait for sotaUI to finish drawing.

use crate::explorer;
use crate::layer::WM_TRAY;
use crate::{apps, win};
use sotaui_core::glass::Image;
use sotaui_core::tray::{self, Key, Kind};
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

#[derive(Clone)]
pub struct Icon {
    key: Key,
    callback: u32,
    version: u32,
    hidden: bool,
    pub tip: String,
    pub image: Option<Image>,
}

static ICONS: Mutex<Vec<Icon>> = Mutex::new(Vec::new());
static HOST: AtomicIsize = AtomicIsize::new(0);

const TIMER_FRONT: usize = 1;

/// `host` gets a `WM_TRAY` message whenever an icon changed.
pub fn start(host: HWND) {
    HOST.store(host.0 as isize, Relaxed);
    std::thread::spawn(|| {
        let _ = run();
    });
}

fn run() -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: w!("Shell_TrayWnd"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(style, class.lpszClassName, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        // Programs that do not run as administrator may talk to it even if sotaUI does.
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
        stay_in_front(hwnd);
        SetTimer(Some(hwnd), TIMER_FRONT, 3000, None);
        // Every well-behaved app adds its icon again after this message, so the ones that are
        // running already show up too.
        let again = RegisterWindowMessageW(w!("TaskbarCreated"));
        let _ = SendNotifyMessageW(HWND_BROADCAST, again, WPARAM(0), LPARAM(0));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Apps look for the first window with this name, so ours has to be before Explorer's.
fn stay_in_front(hwnd: HWND) {
    unsafe {
        if FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|first| first != hwnd) {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

thread_local!(static BUSY: RefCell<()> = const { RefCell::new(()) });

unsafe extern "system" fn procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match id {
        WM_COPYDATA if l.0 != 0 => {
            let sent = unsafe { &*(l.0 as *const COPYDATASTRUCT) };
            if sent.dwData == 1 && !sent.lpData.is_null() {
                let data = unsafe { std::slice::from_raw_parts(sent.lpData as *const u8, sent.cbData as usize) };
                BUSY.with(|b| {
                    if let (Ok(_guard), Some(order)) = (b.try_borrow_mut(), tray::read(data)) {
                        carry_out(order);
                    }
                });
            }
        }
        WM_TIMER => {
            stay_in_front(hwnd);
            forget_closed();
            return LRESULT(0);
        }
        // Such as "show the desktop" or "open Run". Nobody waits for an answer to these.
        WM_COMMAND => {
            if let Some(explorer) = explorer::taskbar() {
                unsafe {
                    let _ = PostMessageW(Some(explorer), id, w, l);
                }
            }
            return LRESULT(0);
        }
        // Everything else that apps ask a taskbar is for Explorer as well.
        id if id >= WM_USER => {}
        _ => return unsafe { DefWindowProcW(hwnd, id, w, l) },
    }
    let Some(explorer) = explorer::taskbar() else { return LRESULT(0) };
    let mut answer = 0;
    unsafe {
        SendMessageTimeoutW(explorer, id, w, l, SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
    }
    LRESULT(answer as isize)
}

fn carry_out(order: tray::Order) {
    let mut icons = ICONS.lock().unwrap_or_else(|e| e.into_inner());
    let at = icons.iter().position(|i| i.key.matches(&order.key));
    if order.kind == Kind::Remove {
        if let Some(at) = at {
            icons.remove(at);
        }
    } else {
        // Explorer's own symbols (network, sound, battery) already have their place on the bar.
        let at = match at {
            Some(at) => at,
            None if order.kind == Kind::Add && !is_explorer(order.key.window) => {
                icons.push(Icon { key: order.key, callback: 0, version: 0, hidden: false, tip: String::new(), image: None });
                icons.len() - 1
            }
            None => return,
        };
        let icon = &mut icons[at];
        if order.kind == Kind::Version {
            icon.version = order.version;
        }
        if let Some(callback) = order.callback {
            icon.callback = callback;
        }
        if let Some(tip) = order.tip {
            icon.tip = tip;
        }
        if let Some(hidden) = order.hidden {
            icon.hidden = hidden;
        }
        if let Some(handle) = order.icon {
            // Without a readable icon, the one of the program is better than none.
            icon.image =
                apps::icon_image(HICON(handle as usize as _)).or_else(|| apps::load_icon(&program(order.key.window)?, 32, false));
        }
    }
    drop(icons);
    tell();
}

fn tell() {
    unsafe {
        let _ = PostMessageW(Some(HWND(HOST.load(Relaxed) as _)), WM_TRAY, WPARAM(0), LPARAM(0));
    }
}

fn program(window: u32) -> Option<String> {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as usize as _), Some(&mut process)) };
    apps::exe_of(process)
}

fn is_explorer(window: u32) -> bool {
    program(window).is_some_and(|e| e.to_lowercase().ends_with("\\explorer.exe"))
}

/// An app that crashed cannot remove its icon any more.
fn forget_closed() {
    let mut icons = ICONS.lock().unwrap_or_else(|e| e.into_inner());
    let before = icons.len();
    icons.retain(|i| unsafe { IsWindow(Some(HWND(i.key.window as usize as _))) }.as_bool());
    let changed = icons.len() != before;
    drop(icons);
    if changed {
        tell();
    }
}

/// The icons to show, in the order they came.
pub fn icons() -> Vec<Icon> {
    ICONS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|i| !i.hidden && i.image.is_some()).cloned().collect()
}

/// Tells the app that its icon was clicked, the way Explorer does it.
pub fn click(icon: &Icon, right: bool) {
    thread_local!(static LAST: RefCell<Option<(Key, Instant)>> = const { RefCell::new(None) });
    let window = HWND(icon.key.window as usize as _);
    let mut p = POINT::default();
    let mut process = 0;
    unsafe {
        let _ = GetCursorPos(&mut p);
        GetWindowThreadProcessId(window, Some(&mut process));
        // The app is about to open a window or a menu, which needs the keyboard.
        let _ = AllowSetForegroundWindow(process);
    }
    let send = |event: u32| {
        let (w, l) = if icon.version >= 4 {
            let place = (p.x as u16 as usize) | (p.y as u16 as usize) << 16;
            (place, (event & 0xffff | icon.key.number << 16) as isize)
        } else {
            (icon.key.number as usize, event as isize)
        };
        unsafe {
            let _ = SendNotifyMessageW(window, icon.callback, WPARAM(w), LPARAM(l));
        }
    };
    const NIN_SELECT: u32 = WM_USER;
    if right {
        send(WM_RBUTTONDOWN);
        send(WM_RBUTTONUP);
        if icon.version >= 3 {
            send(WM_CONTEXTMENU);
        }
        return;
    }
    let double = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
    let second = LAST.take().is_some_and(|(key, when)| key == icon.key && when.elapsed() < double);
    if !second {
        LAST.set(Some((icon.key, Instant::now())));
    }
    send(if second { WM_LBUTTONDBLCLK } else { WM_LBUTTONDOWN });
    send(WM_LBUTTONUP);
    if icon.version >= 3 && !second {
        send(NIN_SELECT);
    }
}

/// The name of the icon when an app gives it none.
pub fn name(icon: &Icon) -> String {
    let first = icon.tip.lines().next().unwrap_or("").trim();
    if first.is_empty() { win::title(HWND(icon.key.window as usize as _)) } else { first.to_string() }
}
