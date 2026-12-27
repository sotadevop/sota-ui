//! Alt+Tab: shows the open windows, the one used last first.

use super::*;
use crate::layer::WM_THUMBS;
use crate::thumbs;
use crate::views::Open;
use std::sync::mpsc::Receiver;

pub struct Switching {
    pub windows: Vec<Open>,
    pub chosen: usize,
    /// Pictures of the windows, on their way.
    pub pictures: Option<Receiver<(isize, Image)>>,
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
            keys::FILES => _ = win::open(apps::FILES),
            keys::PREVIEW => self.toggle_preview(),
            keys::PREVIEW_CLOSE => self.close_preview(),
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
            self.switching = Some(Switching { windows, chosen: start, pictures: None });
            // A quick Alt+Tab only switches; nothing flashes up.
            unsafe {
                SetTimer(Some(self.host), TIMER_SWITCH, 110, None);
            }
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
        unsafe {
            let _ = KillTimer(Some(self.host), TIMER_SWITCH);
        }
        if self.switching.as_ref().is_none_or(|s| s.windows.is_empty()) {
            return;
        }
        self.open(Shows::Switcher);
        let k = self.screen.scale;
        if let Some(s) = &mut self.switching {
            let ids = s.windows.iter().map(|w| w.id).collect();
            s.pictures = Some(thumbs::take(ids, (212.0 * k) as i32, (140.0 * k) as i32, poster(self.host, WM_THUMBS)));
        }
    }

    pub(super) fn take_thumbs(&mut self) {
        while let Some(Ok((id, image))) = self.switching.as_ref().and_then(|s| Some(s.pictures.as_ref()?.try_recv())) {
            self.icons.borrow_mut().insert(format!("window:{id}"), self.painter.picture(&image));
        }
        self.update_if(Shows::Switcher);
    }

    /// Ends the switcher and, if wanted, goes to the chosen window.
    fn switch(&mut self, go: bool) {
        let Some(s) = self.switching.take() else { return };
        unsafe {
            let _ = KillTimer(Some(self.host), TIMER_SWITCH);
        }
        self.close_panel(false);
        self.icons.borrow_mut().retain(|name, _| !name.starts_with("window:"));
        if let Some(open) = s.windows.get(s.chosen).filter(|_| go) {
            tasks::activate(HWND(open.id as _));
            self.refresh_windows_soon();
        }
    }
}
