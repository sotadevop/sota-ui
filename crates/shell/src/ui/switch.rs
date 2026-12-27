//! Alt+Tab: shows the open windows, the one used last first.

use super::*;
use crate::views::Open;
use std::sync::atomic::Ordering::Relaxed;

pub struct Switching {
    pub windows: Vec<Open>,
    pub chosen: usize,
    /// Opened over a program run as administrator, where the keys only arrive once the switcher
    /// itself is in front.
    pub forward: bool,
}

impl Ui {
    pub(super) fn key_pressed(&mut self, what: usize) {
        match what {
            keys::START => {
                if self.panel.as_ref().is_some_and(|p| p.shows == Shows::Start) {
                    self.close_panel(true);
                } else {
                    self.open(Shows::Start);
                }
            }
            keys::FILES => _ = win::open_files(&[]),
            keys::DESKTOP_PREPARE => desktop::prepare_menu(),
            keys::DESKTOP_MENU => desktop::open_menu(),
            keys::PREVIEW => self.toggle_preview(),
            keys::PREVIEW_CLOSE => self.close_preview(),
            keys::SWITCH_SHOW => self.show_switcher(),
            keys::SWITCH_DONE => self.switch(true),
            keys::SWITCH_CANCEL => self.switch(false),
            keys::SWITCH_NEXT | keys::SWITCH_BACK | keys::SWITCH_DOWN | keys::SWITCH_UP => self.step_switcher(what),
            _ => {}
        }
    }

    fn step_switcher(&mut self, what: usize) {
        if self.switching.is_none() {
            self.close_panel(false);
            self.look_who_is_active();
            let mut windows: Vec<Open> = self
                .windows
                .iter()
                .map(|w| Open { id: w.hwnd.0 as isize, title: win::title(w.hwnd), app: w.app.clone() })
                .collect();
            let place = |id: isize| self.used.iter().position(|w| *w == id).unwrap_or(usize::MAX);
            windows.sort_by_key(|w| place(w.id));
            // Without a window in front (on the desktop), the first one is already another one.
            let start =
                if windows.first().is_some_and(|w| w.id == self.active.0 as isize) { 0 } else { windows.len().max(1) - 1 };
            self.switching = Some(Switching { windows, chosen: start, forward: false });
            // A quick Alt+Tab only switches; nothing flashes up.
            // Windows keeps its own timers back while there is anything else to do; this is not one.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(30));
                keys::tell(keys::SWITCH_SHOW);
            });
        }
        let columns = self.panel.as_ref().map_or(1, |p| {
            let y = p.content.parts.first().map_or(0.0, |p| p.rect.y);
            p.content.parts.iter().filter(|p| p.rect.y == y).count().max(1)
        });
        let Some(s) = &mut self.switching else { return };
        let count = s.windows.len();
        if count == 0 {
            return;
        }
        s.chosen = match what {
            keys::SWITCH_NEXT => (s.chosen + 1) % count,
            keys::SWITCH_BACK => (s.chosen + count - 1) % count,
            keys::SWITCH_DOWN if s.chosen + columns < count => s.chosen + columns,
            keys::SWITCH_UP if s.chosen >= columns => s.chosen - columns,
            _ => s.chosen,
        };
        self.update_if(Shows::Switcher);
    }

    pub(super) fn show_switcher(&mut self) {
        // It may be over already, or have been opened by the hotkey.
        if self.panel.as_ref().is_some_and(|p| p.shows == Shows::Switcher)
            || self.switching.as_ref().is_none_or(|s| s.windows.is_empty())
        {
            return;
        }
        // Pictures from before are shown right away and replaced by new ones as they come in.
        self.open(Shows::Switcher);
        let ids = self.switching.iter().flat_map(|s| &s.windows).map(|w| w.id).collect();
        self.ask_pictures(ids);
    }

    fn ask_pictures(&self, windows: Vec<isize>) {
        let k = self.screen.scale;
        self.thumbs.take(windows, (212.0 * k) as i32, (140.0 * k) as i32);
    }

    /// Keeps a picture of the window that is in front, so the switcher has it at once.
    pub(super) fn take_picture(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.host), TIMER_PICTURE);
        }
        if !self.fullscreen && self.config.alt_tab && self.windows.iter().any(|w| w.hwnd == self.active) {
            self.ask_pictures(vec![self.active.0 as isize]);
        }
    }

    pub(super) fn take_thumbs(&mut self) {
        while let Ok((id, image)) = self.thumbs.pictures.try_recv() {
            // It may have been closed in the meantime.
            if self.windows.iter().any(|w| w.hwnd.0 as isize == id) {
                self.icons.borrow_mut().insert(format!("window:{id}"), self.painter.picture(&image));
            }
        }
        self.update_if(Shows::Switcher);
    }

    /// Alt+Tab over a program run as administrator. Windows keeps other keys from us there, so the
    /// switcher comes to the front at once and gets them itself.
    pub(super) fn switch_by_hotkey(&mut self, what: usize) {
        if self.switching.is_some() {
            return self.step_switcher(what);
        }
        self.step_switcher(what);
        keys::SWITCHING.store(true, Relaxed);
        if let Some(s) = &mut self.switching {
            s.forward = true;
        }
        self.show_switcher();
        unsafe {
            SetTimer(Some(self.host), TIMER_ALT, 25, None);
        }
    }

    /// Letting go of Alt can go unnoticed until the switcher is in front.
    pub(super) fn watch_alt(&mut self) {
        if self.switching.is_none() || !keys::is_down(VK_MENU) {
            unsafe {
                let _ = KillTimer(Some(self.host), TIMER_ALT);
            }
            self.switch(true);
        }
    }

    /// Ends the switcher and, if wanted, goes to the chosen window.
    fn switch(&mut self, go: bool) {
        keys::SWITCHING.store(false, Relaxed);
        let Some(s) = self.switching.take() else { return };
        self.close_panel(!go);
        if let Some(open) = s.windows.get(s.chosen).filter(|_| go) {
            tasks::activate(HWND(open.id as _));
            self.refresh_windows_soon();
        }
    }
}
