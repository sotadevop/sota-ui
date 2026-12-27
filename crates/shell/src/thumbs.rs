//! Small pictures of open windows for the window switcher.
//!
//! Asking a window to draw itself can take a moment, and an app that hangs would never answer, so
//! this happens on a thread of its own, one window after the other.

use crate::paint::Surface;
use sotaui_core::glass::Image;
use std::sync::mpsc::{Receiver, channel};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Takes the pictures, at most `width` x `height` pixels. `ready` is called on the other thread
/// after each one.
pub fn take(windows: Vec<isize>, width: i32, height: i32, ready: impl Fn() + Send + 'static) -> Receiver<(isize, Image)> {
    let (send, pictures) = channel();
    std::thread::spawn(move || {
        for id in windows {
            if let Some(image) = picture(HWND(id as _), width, height) {
                // The switcher is closed again; the rest is not needed.
                if send.send((id, image)).is_err() {
                    return;
                }
                ready();
            }
        }
    });
    pictures
}

fn picture(hwnd: HWND, width: i32, height: i32) -> Option<Image> {
    const RENDER_FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
    unsafe {
        // A minimized window has nothing to draw. The switcher shows its icon instead.
        if IsIconic(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() {
            return None;
        }
        let mut all = RECT::default();
        GetWindowRect(hwnd, &mut all).ok()?;
        let mut whole = Surface::new(all.right - all.left, all.bottom - all.top).ok()?;
        if !PrintWindow(hwnd, whole.dc(), RENDER_FULL_CONTENT).as_bool() {
            return None;
        }
        // Windows counts an invisible border as part of the window.
        let mut seen = RECT::default();
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as _, size).is_err() {
            seen = all;
        }
        let from = Some(RECT {
            left: (seen.left - all.left).max(0),
            top: (seen.top - all.top).max(0),
            right: (seen.right - all.left).min(whole.width),
            bottom: (seen.bottom - all.top).min(whole.height),
        });
        let from = from.filter(|r| r.right > r.left && r.bottom > r.top)?;
        let by = (width as f32 / (from.right - from.left) as f32).min(height as f32 / (from.bottom - from.top) as f32).min(1.0);
        // Protected videos and a few old programs come out black; their icon is more useful.
        whole.shrink(from, by).filter(|i| i.pixels.chunks_exact(4).any(|p| p[..3] != [0, 0, 0]))
    }
}
