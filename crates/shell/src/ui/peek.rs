//! The preview of the file that is selected in the file explorer. It follows the selection until
//! it is closed or another window comes to the front.

use super::*;
use crate::preview::{Answer, Ask, Body, Preview, Previews};
use crate::selection;
use crate::views::{self, Inside};
use std::sync::atomic::Ordering::Relaxed;

pub struct Peek {
    /// Made when it is needed for the first time.
    loader: Option<Previews>,
    host: HWND,
    /// The window with the files.
    window: HWND,
    /// Set between a question and its answer, so slow disks do not collect questions.
    waiting: bool,
    file: Option<(Preview, Inside)>,
    pub picture: Option<Picture>,
}

impl Peek {
    pub fn new(host: HWND) -> Self {
        Self { loader: None, host, window: HWND::default(), waiting: false, file: None, picture: None }
    }

    fn ask(&mut self, what: Ask, size: u32) {
        let host = self.host;
        self.waiting = !matches!(what, Ask::Forget);
        self.loader.get_or_insert_with(|| Previews::new(poster(host, WM_PREVIEW))).ask(what, size);
    }
}

impl Ui {
    fn is_peeking(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| p.shows == Shows::Preview)
    }

    /// In design pixels. The same for every file, so nothing jumps while moving through a folder.
    fn peek_size(&self) -> (f32, f32) {
        let k = self.screen.scale;
        let (w, h) = (self.screen.width() as f32 / k, self.screen.height() as f32 / k);
        ((w * 0.62).min(1080.0).round(), (h * 0.74).min(800.0).round())
    }

    /// The longer side in real pixels, so pictures are sharp but not larger than needed.
    fn peek_pixels(&self) -> u32 {
        (self.peek_size().0 * self.screen.scale) as u32
    }

    pub(super) fn toggle_preview(&mut self) {
        if self.is_peeking() {
            return self.close_preview();
        }
        self.peek.window = unsafe { GetForegroundWindow() };
        self.peek.ask(Ask::Look(self.peek.window.0 as isize), self.peek_pixels());
        unsafe {
            SetTimer(Some(self.host), TIMER_PREVIEW, 120, None);
        }
    }

    pub(super) fn close_preview(&mut self) {
        if self.is_peeking() {
            self.close_panel(false);
        }
    }

    /// Tidies up when something else than the preview is going to be shown.
    pub(super) fn peek_over(&mut self, next: Shows) {
        keys::PREVIEW_OPEN.store(next == Shows::Preview, Relaxed);
        if next != Shows::Preview && (self.is_peeking() || self.peek.file.is_some()) {
            (self.peek.file, self.peek.picture) = (None, None);
            self.peek.ask(Ask::Forget, 0);
            unsafe {
                let _ = KillTimer(Some(self.host), TIMER_PREVIEW);
            }
        }
    }

    /// Runs a few times a second while the preview is open.
    pub(super) fn follow_selection(&mut self) {
        let front = unsafe { GetForegroundWindow() };
        if front != self.peek.window || !selection::shows_files(front) {
            unsafe {
                let _ = KillTimer(Some(self.host), TIMER_PREVIEW);
            }
            return self.close_preview();
        }
        if !self.peek.waiting {
            self.peek.ask(Ask::Look(front.0 as isize), self.peek_pixels());
        }
    }

    pub(super) fn take_preview(&mut self) {
        while let Some(Ok(answer)) = self.peek.loader.as_ref().map(|l| l.answers.try_recv()) {
            self.peek.waiting = false;
            match answer {
                Answer::Show(file) => {
                    // The answer to a question from before another window came to the front.
                    if unsafe { GetForegroundWindow() } != self.peek.window {
                        continue;
                    }
                    let inside = match &file.body {
                        Body::Picture(image) => {
                            self.peek.picture = self.painter.picture(image);
                            Inside::Picture
                        }
                        Body::Text(lines) => Inside::Lines(lines.clone()),
                        Body::Icon(words) => Inside::Icon(words),
                    };
                    let page = file.page as usize;
                    self.peek.file = Some((*file, inside));
                    if self.is_peeking() {
                        if let Some(p) = &mut self.panel {
                            p.state.first = page;
                        }
                        self.update_panel();
                    } else {
                        self.open(Shows::Preview);
                    }
                }
                // Nothing is selected any more: the last file stays until the preview is closed.
                Answer::Same | Answer::Nothing => {
                    if !self.is_peeking() {
                        unsafe {
                            let _ = KillTimer(Some(self.host), TIMER_PREVIEW);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn peek_content(&self, first: usize) -> Option<Content> {
        let (file, inside) = self.peek.file.as_ref()?;
        Some(views::preview(&views::Preview {
            path: &file.path,
            name: &file.name,
            details: &file.details,
            inside,
            first,
            pages: file.pages as usize,
            size: self.peek_size(),
        }))
    }

    /// The wheel moves through a text, or to the next page of a PDF.
    pub(super) fn scroll_preview(&mut self, up: bool) {
        let height = self.peek_size().1;
        let (Some((file, inside)), Some(p)) = (&self.peek.file, &mut self.panel) else { return };
        let (step, last) = match inside {
            Inside::Lines(lines) => (3, views::last_line(lines.len(), height)),
            _ => (1, file.pages as usize - 1),
        };
        let first = if up { p.state.first.saturating_sub(step) } else { (p.state.first + step).min(last) };
        if first == p.state.first {
            return;
        }
        if matches!(inside, Inside::Lines(_)) {
            p.state.first = first;
            self.update_panel();
        } else if !self.peek.waiting {
            self.peek.ask(Ask::Page(first as u32), self.peek_pixels());
        }
    }
}
