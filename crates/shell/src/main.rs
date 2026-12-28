//! sotaUI: a taskbar for Windows 11 that wants to become a whole shell.
//!
//! Started without options it shows the taskbar. `--restore` brings the Windows taskbar back,
//! `--quit` closes a running sotaUI, `--files` opens the file explorer. `--guard` and
//! `--desktop-menu` are used by sotaUI itself.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod bar;
#[cfg(windows)]
mod catalog;
#[cfg(windows)]
mod control;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod explorer;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod in_use;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod layer;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod notices;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod playback;
#[cfg(windows)]
mod popup;
#[cfg(windows)]
mod preview;
#[cfg(windows)]
mod selection;
#[cfg(windows)]
mod shell_menu;
#[cfg(windows)]
mod status;
#[cfg(windows)]
mod takeover;
#[cfg(windows)]
mod tasks;
#[cfg(windows)]
mod thumbs;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod views;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    app::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("sotaUI only runs on Windows.");
}

#[cfg(windows)]
mod app {
    use crate::layer::{self, WM_TASKS};
    use crate::{explorer, takeover, ui};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::*;

    pub fn main() -> Result<()> {
        let options: Vec<String> = std::env::args().skip(1).collect();
        match options.first().map(String::as_str) {
            Some("--guard") => {
                if let Some(process) = options.get(1).and_then(|p| p.parse().ok()) {
                    explorer::guard(process);
                }
                return Ok(());
            }
            Some("--restore") => {
                quit_running();
                explorer::restore();
                return Ok(());
            }
            Some("--files") => {
                let result = crate::files::run(&options[1..]);
                if let Err(problem) = &result {
                    report("The file explorer could not be opened.", &problem.to_string());
                }
                return result;
            }
            Some("--play") => {
                unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
                }
                layer::register()?;
                let host = layer::host()?;
                let video = options[1].ends_with("4");
                let how = options.get(2).cloned().unwrap_or_default();
                let path = options[1].clone();
                if !how.is_empty() {
                    let (done, wait) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                        let picture = crate::apps::thumbnail(&path, 700).is_some();
                        let _ = done.send(picture);
                        let mut message = MSG::default();
                        while how == "answers" && unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                            unsafe { DispatchMessageW(&message) };
                        }
                        std::thread::sleep(Duration::from_secs(60));
                    });
                    crate::playback::note(&format!("picture first, {}: {:?}", options[2], wait.recv()));
                }
                crate::playback::note(&format!("in a program of its own: {}", options[1]));
                let made = crate::playback::Playback::new(&options[1], video, false, host, host);
                crate::playback::note(&format!("made: {:?}", made.as_ref().map(|_| ()).map_err(|e| e.clone())));
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(8) {
                    let mut message = MSG::default();
                    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                        unsafe { DispatchMessageW(&message) };
                    }
                    while layer::next().is_some() {}
                    std::thread::sleep(Duration::from_millis(5));
                }
                return Ok(());
            }
            Some("--desktop-menu") => return crate::desktop::run(&options[1..]),
            Some("--quit") => {
                quit_running();
                return Ok(());
            }
            _ => {}
        }

        std::panic::set_hook(Box::new(|info| {
            // The normal taskbar first, the explanation second.
            explorer::restore();
            report(STOPPED, &info.to_string());
        }));

        // Only one sotaUI at a time. The name stays reserved until the process ends.
        let _only = unsafe { CreateMutexW(None, true, w!("Local\\sotaUI-is-running")) };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let result = start();
        // Also after an error: the Windows taskbar must come back.
        explorer::restore();
        if let Err(problem) = &result {
            report(STOPPED, &problem.to_string());
        }
        result
    }

    fn start() -> Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        }
        layer::register()?;
        let host = layer::host()?;
        explorer::start_guard();
        watch_windows(host);
        // The bar and the window switcher should answer at once, also while other programs are busy.
        // Drawing takes milliseconds, so nobody else has to wait for it.
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        }
        run(host)
    }

    const STOPPED: &str = "sotaUI had to stop. The Windows taskbar is back.";

    /// Says what went wrong, instead of just disappearing.
    fn report(what: &str, problem: &str) {
        let version = env!("CARGO_PKG_VERSION");
        let text = format!("{what}\n\n{problem}\n\nVersion {version}");
        // On a thread of its own: the message box would otherwise run sotaUI's windows again.
        let _ = std::thread::spawn(move || unsafe {
            MessageBoxW(None, PCWSTR(crate::win::wide(&text).as_ptr()), w!("sotaUI"), MB_ICONERROR | MB_SETFOREGROUND);
        })
        .join();
    }

    fn quit_running() {
        unsafe {
            if let Ok(host) = FindWindowW(layer::CLASS, w!("sotaUI host")) {
                let _ = PostMessageW(Some(host), WM_CLOSE, WPARAM(0), LPARAM(0));
                // Give it a moment to put everything back.
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(50));
                    if !IsWindow(Some(host)).as_bool() {
                        break;
                    }
                }
            }
        }
    }

    fn run(host: HWND) -> Result<()> {
        let mut ui = ui::Ui::new(host)?;
        #[cfg(debug_assertions)]
        if let Some(count) = std::env::var("SOTAUI_DEMO_NOTICES").ok().and_then(|n| n.parse().ok()) {
            ui.demo_notices(count);
        }
        #[cfg(debug_assertions)]
        if let Some(song) = demo_song() {
            ui.demo_song(song);
        }
        let mut busy = true;
        while !ui.quit {
            let mut message = MSG::default();
            unsafe {
                // While something moves: take what is there and go on drawing. Otherwise: sleep.
                if !busy {
                    if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                        break;
                    }
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            while let Some(message) = layer::next() {
                ui.handle(message);
            }
            busy = ui.frame();
            if busy {
                // Wait for the screen's next refresh. If Windows does not make us wait (screen
                // off, remote desktop), a short sleep keeps this from using a whole core.
                let start = Instant::now();
                let _ = unsafe { DwmFlush() };
                if start.elapsed() < Duration::from_millis(1) {
                    std::thread::sleep(Duration::from_millis(7));
                }
            }
        }
        ui.shut_down();
        unsafe {
            let _ = DestroyWindow(host);
        }
        Ok(())
    }

    /// Asks Windows to report windows that appear, disappear, or move to another virtual desktop.
    fn watch_windows(host: HWND) {
        thread_local!(static HOST: std::cell::Cell<HWND> = const { std::cell::Cell::new(HWND(std::ptr::null_mut())) });
        unsafe extern "system" fn changed(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
            if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
                return;
            }
            // Pop-ups and controls come and go all the time; only whole windows matter.
            let whole = event == EVENT_OBJECT_DESTROY || unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd;
            if event == EVENT_OBJECT_DESTROY {
                takeover::gone(hwnd);
            } else if whole && event == EVENT_OBJECT_SHOW {
                takeover::shown(hwnd);
            }
            if whole {
                unsafe {
                    let _ = PostMessageW(Some(HOST.get()), WM_TASKS, WPARAM(0), LPARAM(0));
                }
            }
        }
        HOST.set(host);
        takeover::start();
        let others = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        for (from, to, flags) in [
            // Also when sotaUI itself brings a window forward, so its icon is marked as active.
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, others),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, others),
        ] {
            unsafe {
                SetWinEventHook(from, to, None, Some(changed), 0, 0, flags);
            }
        }
    }

    /// For trying out the bar without a music app: `SOTAUI_DEMO_SONG="Title|Artist"`.
    #[cfg(debug_assertions)]
    fn demo_song() -> Option<crate::media::Song> {
        let text = std::env::var("SOTAUI_DEMO_SONG").ok()?;
        let (title, artist) = text.split_once('|')?;
        Some(crate::media::Song { title: title.into(), artist: artist.into(), playing: true, ..Default::default() })
    }
}
