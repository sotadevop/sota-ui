//! The preview of the file that is selected in the file explorer. It follows the selection until
//! it is closed or another window comes to the front.

use super::*;
use crate::playback::{self, Playback};
use crate::preview::{Answer, Ask, Body, Preview, Previews};
use crate::selection;
use crate::views::{self, Inside, Media};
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
    /// The size of the picture or video itself.
    shape: Option<(f32, f32)>,
    playback: Option<Playback>,
    /// Stays off for the next files, once it was turned off.
    quiet: bool,
}

impl Peek {
    pub fn new(host: HWND) -> Self {
        Self {
            loader: None,
            host,
            window: HWND::default(),
            waiting: false,
            file: None,
            picture: None,
            shape: None,
            playback: None,
            quiet: false,
        }
    }

    pub fn is_video(&self, window: HWND) -> bool {
        self.playback.as_ref().is_some_and(|p| !p.window.is_invalid() && p.window == window)
    }

    pub fn play_or_pause(&self) {
        if let Some(p) = &self.playback {
            p.play_or_pause();
        }
    }

    pub fn go_to(&self, way: f64) {
        if let Some(p) = &self.playback {
            p.go_to(way);
        }
    }

    pub fn toggle_quiet(&mut self) {
        self.quiet = !self.quiet;
        if let Some(p) = &self.playback {
            p.set_quiet(self.quiet);
        }
    }

    /// Keeps the video on its place in the panel.
    pub fn place_video(&mut self, content: &Content, x: i32, y: i32, scale: f32) {
        let place = content.parts.iter().find(|p| p.look == panel::Look::Video);
        if let (Some(playback), Some(part)) = (&mut self.playback, place) {
            playback.place(playback::on_screen(part.rect, x, y, scale));
        }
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

    /// The largest size, in design pixels.
    fn peek_size(&self, large: bool) -> (f32, f32) {
        let k = self.screen.scale;
        let (w, h) = (self.screen.width() as f32 / k, self.screen.height() as f32 / k);
        if large { (w, h) } else { ((w * 0.7).round(), (h * 0.8).round()) }
    }

    /// The longer side in real pixels, so pictures are sharp but not larger than needed.
    fn peek_pixels(&self) -> u32 {
        (self.peek_size(false).0 * self.screen.scale) as u32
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
            (self.peek.file, self.peek.picture, self.peek.playback) = (None, None, None);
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
        self.media_moved();
    }

    /// Brings the time and the buttons up to date.
    pub(super) fn media_moved(&mut self) {
        let Peek { file: Some((_, Inside::Media(shown))), playback: Some(p), quiet, .. } = &mut self.peek else { return };
        // Twice a second is enough for a clock with seconds.
        let at = (p.at() * 2.0).floor() / 2.0;
        let now = Media { at, length: p.length(), paused: p.paused(), quiet: *quiet, ..*shown };
        if now != *shown {
            *shown = now;
            self.update_if(Shows::Preview);
        }
    }

    pub(super) fn media_news(&mut self, event: u32, code: u32) {
        use windows::Win32::Media::MediaFoundation::*;
        let Some(playback) = &mut self.peek.playback else { return };
        match MF_MEDIA_ENGINE_EVENT(event as i32) {
            MF_MEDIA_ENGINE_EVENT_ERROR => {
                self.peek.playback = None;
                if let Some((_, inside)) = &mut self.peek.file {
                    // Its picture is still better than nothing.
                    let video = matches!(inside, Inside::Media(m) if m.video);
                    let still = video && self.peek.picture.is_some();
                    *inside = if still { Inside::Picture } else { Inside::Icon(playback::problem(HRESULT(code as i32))) };
                }
                return self.update_if(Shows::Preview);
            }
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => {
                let shape = playback.shape();
                if shape.is_some() && shape != self.peek.shape {
                    self.peek.shape = shape;
                    self.update_if(Shows::Preview);
                }
            }
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY | MF_MEDIA_ENGINE_EVENT_LOADEDDATA | MF_MEDIA_ENGINE_EVENT_PLAYING => {
                playback.show();
            }
            _ => {}
        }
        self.media_moved();
    }

    /// Starts the song or video, once the panel it belongs to is there.
    fn start_media(&mut self) {
        let Some(owner) = self.panel.as_ref().filter(|p| p.shows == Shows::Preview).map(|p| p.layer.hwnd) else { return };
        let Some((file, Inside::Media(m))) = &self.peek.file else { return };
        match Playback::new(&file.path, m.video, self.peek.quiet, self.host, owner) {
            Ok(playback) => {
                self.peek.playback = Some(playback);
                if let Some(p) = &mut self.panel {
                    p.settled = false; // puts the video in its place
                }
            }
            Err(e) => {
                playback::note(&format!("could not start: {e:?}"));
                if let Some((_, inside)) = &mut self.peek.file {
                    *inside = Inside::Icon(playback::problem(e.code()));
                }
                self.update_if(Shows::Preview);
            }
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
                    (self.peek.playback, self.peek.picture, self.peek.shape) = (None, None, None);
                    let mut keep = |image: &Image| {
                        self.peek.picture = self.painter.picture(image);
                        self.peek.shape = Some((image.width as f32 / self.screen.scale, image.height as f32 / self.screen.scale));
                    };
                    let inside = match &file.body {
                        Body::Picture(image) => {
                            keep(image);
                            Inside::Picture
                        }
                        Body::Media { video, still } => {
                            if let Some(still) = still {
                                keep(still);
                            }
                            Inside::Media(Media {
                                video: *video,
                                cover: still.is_some(),
                                quiet: self.peek.quiet,
                                ..Default::default()
                            })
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
                    self.start_media();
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

    pub(super) fn peek_content(&self, s: &State) -> Option<Content> {
        let (file, inside) = self.peek.file.as_ref()?;
        Some(views::preview(&views::Preview {
            path: &file.path,
            name: &file.name,
            details: &file.details,
            opens_with: &file.opens_with,
            inside,
            first: s.first,
            pages: file.pages as usize,
            shape: self.peek.shape,
            size: self.peek_size(s.show_all),
            large: s.show_all,
        }))
    }

    /// The wheel moves through a text, or to the next page of a PDF.
    pub(super) fn scroll_preview(&mut self, up: bool) {
        let large = self.panel.as_ref().is_some_and(|p| p.state.show_all);
        let height = self.peek_size(large).1;
        let (Some((file, inside)), Some(p)) = (&self.peek.file, &mut self.panel) else { return };
        let (step, last) = match inside {
            Inside::Lines(lines) => (3, views::last_line(lines.len(), height)),
            Inside::Icon(_) | Inside::Media(_) => return,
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
