//! See-through windows without any frame, and the messages they get.
//!
//! Windows may call a window's message function at almost any moment, also in the middle of our
//! own code. To keep that simple, messages are only put in a queue here. The main loop then
//! handles them one after the other.

use crate::explorer;
use crate::paint::{Canvas, Painter, Surface};
use sotaui_core::glass;
use sotaui_core::layout::Rect;
use std::cell::RefCell;
use std::collections::VecDeque;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub const CLASS: PCWSTR = w!("sotaUI");

/// Our own messages.
pub const WM_ICONS: u32 = WM_APP + 1;
pub const WM_SONG: u32 = WM_APP + 2;
pub const WM_APPBAR: u32 = WM_APP + 3;
pub const WM_STATUS: u32 = WM_APP + 4;
pub const WM_TASKS: u32 = WM_APP + 5;
pub const WM_FOUND: u32 = WM_APP + 6;
pub const WM_CONTROLS: u32 = WM_APP + 7;
pub const WM_KEYS: u32 = WM_APP + 8;
pub const WM_THUMBS: u32 = WM_APP + 9;
pub const WM_TRAY: u32 = WM_APP + 10;
pub const WM_NOTICES: u32 = WM_APP + 11;
pub const WM_PREVIEW: u32 = WM_APP + 12;
pub const WM_IN_USE: u32 = WM_APP + 13;
pub const WM_MEDIA: u32 = WM_APP + 14;

#[derive(Clone, Copy, Debug)]
pub struct Message {
    pub hwnd: HWND,
    pub id: u32,
    pub w: usize,
    pub l: isize,
}

impl Message {
    /// The mouse position inside the window, in real pixels.
    pub fn point(&self) -> (i32, i32) {
        ((self.l & 0xffff) as i16 as i32, (self.l >> 16 & 0xffff) as i16 as i32)
    }
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Message>> = const { RefCell::new(VecDeque::new()) };
}

pub fn next() -> Option<Message> {
    QUEUE.with_borrow_mut(|q| q.pop_front())
}

unsafe extern "system" fn procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match id {
        // The bar and tooltips never take the keyboard away from the app in front.
        WM_MOUSEACTIVATE => {
            let style = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32);
            return LRESULT(if style.contains(WS_EX_NOACTIVATE) { MA_NOACTIVATE } else { MA_ACTIVATE } as isize);
        }
        // Windows is shutting down or signing out and may not wait for us.
        WM_ENDSESSION if w.0 != 0 => explorer::restore(),
        // Closing is decided by the main loop.
        WM_CLOSE | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEWHEEL
        | WM_CAPTURECHANGED | WM_KEYDOWN | WM_CHAR | WM_ACTIVATE | WM_TIMER | WM_DROPFILES | WM_DISPLAYCHANGE
        | WM_SETTINGCHANGE | WM_POWERBROADCAST | WM_ICONS | WM_SONG | WM_APPBAR | WM_STATUS | WM_TASKS | WM_FOUND
        | WM_CONTROLS | WM_KEYS | WM_THUMBS | WM_TRAY | WM_NOTICES | WM_PREVIEW | WM_IN_USE | WM_MEDIA | WM_HOTKEY => {
            push(Message { hwnd, id, w: w.0, l: l.0 });
            if id == WM_CLOSE {
                return LRESULT(0);
            }
        }
        _ if id >= 0xC000 => push(Message { hwnd, id, w: w.0, l: l.0 }), // registered by name
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, id, w, l) }
}

fn push(message: Message) {
    let first = QUEUE.with_borrow_mut(|q| {
        q.push_back(message);
        q.len() == 1
    });
    if first {
        // Wakes up the main loop if it is waiting; it does not see this function being called.
        unsafe {
            let _ = PostMessageW(None, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn register() -> Result<()> {
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 { Err(Error::from_thread()) } else { Ok(()) }
    }
}

/// An invisible window that only receives messages meant for the whole app.
pub fn host() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS,
            w!("sotaUI host"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Reacts to the mouse but leaves the keyboard alone.
    Bar,
    /// Takes the keyboard, and closes when it loses it.
    Panel,
    /// Only to look at; clicks go through to whatever is below.
    Ghost,
}

/// One see-through window and its picture.
pub struct Layer {
    pub hwnd: HWND,
    pub x: i32,
    pub y: i32,
    surface: Option<Surface>,
    visible: bool,
}

impl Layer {
    pub fn new(kind: Kind) -> Result<Self> {
        let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        if kind != Kind::Panel {
            style |= WS_EX_NOACTIVATE;
        }
        if kind == Kind::Ghost {
            style |= WS_EX_TRANSPARENT;
        }
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            CreateWindowExW(style, CLASS, w!("sotaUI"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None)?
        };
        Ok(Self { hwnd, x: 0, y: 0, surface: None, visible: false })
    }

    /// A stand-in without a window, for while the real one is being drawn into.
    pub fn empty() -> Self {
        Self { hwnd: HWND::default(), x: 0, y: 0, surface: None, visible: false }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Gives the window a bitmap of this size (real pixels), keeping the old one if it fits.
    fn surface(&mut self, width: i32, height: i32) -> Option<&mut Surface> {
        if self.surface.as_ref().is_none_or(|s| (s.width, s.height) != (width, height)) {
            self.surface = Surface::new(width, height).ok();
        }
        self.surface.as_mut()
    }

    pub fn paint(&mut self, painter: &Painter, width: i32, height: i32, scale: f32, paint: impl FnOnce(&Canvas)) {
        if let Some(surface) = self.surface(width, height) {
            let _ = painter.draw(surface, scale, paint);
        }
    }

    pub fn show(&mut self, x: i32, y: i32, opacity: f32) {
        (self.x, self.y) = (x, y);
        if let Some(surface) = &self.surface {
            surface.show(self.hwnd, x, y, opacity);
            if !std::mem::replace(&mut self.visible, true) {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
        }
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.visible) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    /// Puts this window in front of our other ones.
    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Puts this window right behind another one.
    pub fn place_behind(&self, front: &Layer) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(front.hwnd),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// The soft shadow around glass. It is a window of its own that lets clicks through, so the
/// space around the bar still belongs to the app behind it.
pub struct Shadow {
    pub layer: Layer,
    made_for: Vec<Rect>,
}

const REACH: f32 = 48.0;

impl Shadow {
    pub fn new() -> Result<Self> {
        Ok(Self { layer: Layer::new(Kind::Ghost)?, made_for: Vec::new() })
    }

    /// `pieces` are relative to `x`/`y`, in design pixels.
    pub fn show(&mut self, pieces: &[Rect], radius: f32, x: i32, y: i32, scale: f32, opacity: f32) {
        self.make(pieces, radius, scale);
        let reach = (REACH * scale) as i32;
        self.layer.show(x - reach, y - reach, opacity);
    }

    /// Draws the shadow, which takes longer than showing it.
    pub fn make(&mut self, pieces: &[Rect], radius: f32, scale: f32) {
        let reach = (REACH * scale) as i32;
        if self.made_for != pieces {
            let right = pieces.iter().map(Rect::right).fold(0.0, f32::max);
            let bottom = pieces.iter().map(Rect::bottom).fold(0.0, f32::max);
            let width = (right * scale).ceil() as i32 + 2 * reach;
            let height = (bottom * scale).ceil() as i32 + 2 * reach;
            let place = |r: &Rect| (r.x * scale + reach as f32, r.y * scale + reach as f32, r.w * scale, r.h * scale);
            let rects: Vec<_> = pieces.iter().map(place).collect();
            let color = [2.0 / 255.0, 5.0 / 255.0, 14.0 / 255.0, 0.55];
            let image = glass::shadow(width as usize, height as usize, &rects, radius * scale, 12.0 * scale, 34.0 * scale, color);
            if let Some(surface) = self.layer.surface(width, height) {
                surface.set(&image);
            }
            self.made_for = pieces.to_vec();
        }
    }
}
