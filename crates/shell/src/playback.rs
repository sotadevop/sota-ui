//! Plays the song or video that is being previewed, with the player that is part of Windows.
//!
//! The video has a small window of its own that lies on the preview.

use crate::layer::{CLASS, WM_MEDIA};
use crate::win;
use sotaui_core::layout::Rect;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Shell::UrlCreateFromPathW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub struct Playback {
    engine: IMFMediaEngine,
    /// Invalid for songs.
    pub window: HWND,
    place: RECT,
    shown: bool,
}

/// What an error of the player means, in words for people.
pub fn problem(code: HRESULT) -> &'static str {
    // Windows plays a video without speakers, but not a song.
    if code == MF_E_NO_AUDIO_PLAYBACK_DEVICE { "No speakers or headphones found" } else { "Windows cannot play this file" }
}

/// The player calls this on threads of its own, so it only passes a message on.
#[implement(IMFMediaEngineNotify)]
struct Listener(isize);

impl IMFMediaEngineNotify_Impl for Listener_Impl {
    fn EventNotify(&self, event: u32, a: usize, code: u32) -> Result<()> {
        note(&format!("event {event} {a} {code:#x}"));
        // Leaves out the time, which is asked for regularly anyway.
        const NEWS: [MF_MEDIA_ENGINE_EVENT; 7] = [
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA,
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY,
            MF_MEDIA_ENGINE_EVENT_LOADEDDATA,
            MF_MEDIA_ENGINE_EVENT_PLAYING,
            MF_MEDIA_ENGINE_EVENT_PAUSE,
            MF_MEDIA_ENGINE_EVENT_ENDED,
            MF_MEDIA_ENGINE_EVENT_ERROR,
        ];
        if NEWS.contains(&MF_MEDIA_ENGINE_EVENT(event as i32)) {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.0 as _)), WM_MEDIA, WPARAM(event as usize), LPARAM(code as isize));
            }
        }
        Ok(())
    }
}

/// Some editions of Windows come without a media player. The program must still start there, so
/// its functions are looked up when they are needed.
fn attributes() -> Result<IMFAttributes> {
    type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
    type Create = unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT;
    unsafe {
        let library = win::system_library(w!("mfplat.dll"))?;
        let startup = GetProcAddress(library, s!("MFStartup")).ok_or(E_NOTIMPL)?;
        let create = GetProcAddress(library, s!("MFCreateAttributes")).ok_or(E_NOTIMPL)?;
        let startup: Startup = std::mem::transmute(startup);
        let create: Create = std::mem::transmute(create);
        startup(MF_VERSION, 0).ok()?;
        let mut out = None;
        create(&mut out, 4).ok()?;
        out.ok_or(E_FAIL.into())
    }
}

fn address(path: &str) -> Result<BSTR> {
    let path = win::wide(path);
    let mut out = vec![0u16; 8192];
    let mut length = out.len() as u32;
    unsafe {
        UrlCreateFromPathW(PCWSTR(path.as_ptr()), PWSTR(out.as_mut_ptr()), &mut length, 0)?;
    }
    Ok(BSTR::from_wide(&out[..length as usize]))
}

pub fn note(text: &str) {
    use std::io::Write;
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let at = START.get_or_init(std::time::Instant::now).elapsed().as_millis();
    if let Ok(path) = std::env::var("SOTAUI_NOTES")
        && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(file, "{at} ms {text}");
    }
}

impl Playback {
    /// Starts to play. `host` gets a `WM_MEDIA` message when something happens, and `owner` is the
    /// window the video lies on.
    pub fn new(path: &str, video: bool, quiet: bool, host: HWND, owner: HWND) -> Result<Self> {
        unsafe {
            note(&format!("== new {path} video {video}"));
            let how = attributes()?;
            let listener: IMFMediaEngineNotify = Listener(host.0 as isize).into();
            how.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &listener)?;
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut window = HWND::default();
            let mut flags = MF_MEDIA_ENGINE_AUDIOONLY.0 as u32;
            if video {
                flags = 0;
                let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
                let instance = GetModuleHandleW(None)?;
                window = CreateWindowExW(
                    style,
                    CLASS,
                    w!("sotaUI"),
                    WS_POPUP,
                    0,
                    0,
                    16,
                    16,
                    Some(owner),
                    None,
                    Some(instance.into()),
                    None,
                )?;
                let corners = DWMWCP_ROUNDSMALL;
                let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &corners as *const _ as _, 4);
                let none: u32 = DWMWA_COLOR_NONE;
                let _ = DwmSetWindowAttribute(window, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
                how.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, window.0 as u64)?;
            }
            let engine = match factory.CreateInstance(flags, &how) {
                Ok(engine) => engine,
                Err(e) => {
                    let _ = DestroyWindow(window);
                    return Err(e);
                }
            };
            let out = Self { engine, window, place: RECT::default(), shown: false };
            out.engine.SetMuted(quiet)?;
            out.engine.SetAutoPlay(true)?;
            out.engine.SetSource(&address(path)?)?;
            note(&format!("source set, address {:?}", address(path)?));
            note(&format!("play: {:?}", out.engine.Play()));
            Ok(out)
        }
    }

    /// Puts the video at this place on the screen, in real pixels.
    pub fn place(&mut self, r: RECT) {
        if self.window.is_invalid() || r == self.place {
            return;
        }
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let resized = (width, height) != (self.place.right - self.place.left, self.place.bottom - self.place.top);
        self.place = r;
        unsafe {
            let _ = SetWindowPos(self.window, None, r.left, r.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if resized {
            self.fill();
        }
    }

    fn fill(&self) {
        let all = RECT { left: 0, top: 0, right: self.place.right - self.place.left, bottom: self.place.bottom - self.place.top };
        let black = MFARGB { rgbAlpha: 255, ..Default::default() };
        if let Ok(engine) = self.engine.cast::<IMFMediaEngineEx>() {
            unsafe {
                let _ = engine.UpdateVideoStream(None, Some(&all), Some(&black));
            }
        }
    }

    /// Until there is something to see, a still picture of the video is in its place.
    pub fn show(&mut self) {
        if !self.window.is_invalid() && !std::mem::replace(&mut self.shown, true) {
            self.fill();
            unsafe {
                let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
            }
        }
    }

    /// The shape of the video.
    pub fn shape(&self) -> Option<(f32, f32)> {
        let (mut w, mut h) = (0, 0);
        unsafe { self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).ok()? };
        (w > 0 && h > 0).then_some((w as f32, h as f32))
    }

    pub fn at(&self) -> f64 {
        unsafe { self.engine.GetCurrentTime() }
    }

    /// 0 while it is not known.
    pub fn length(&self) -> f64 {
        let length = unsafe { self.engine.GetDuration() };
        if length.is_finite() { length } else { 0.0 }
    }

    pub fn paused(&self) -> bool {
        unsafe { self.engine.IsPaused().as_bool() || self.engine.IsEnded().as_bool() }
    }

    pub fn play_or_pause(&self) {
        unsafe {
            if self.engine.IsEnded().as_bool() {
                let _ = self.engine.SetCurrentTime(0.0);
            }
            let _ = if self.paused() { self.engine.Play() } else { self.engine.Pause() };
        }
    }

    /// Goes to a place between the start (0) and the end (1).
    pub fn go_to(&self, way: f64) {
        unsafe {
            let _ = self.engine.SetCurrentTime(way * self.length());
        }
    }

    pub fn set_quiet(&self, quiet: bool) {
        unsafe {
            let _ = self.engine.SetMuted(quiet);
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        unsafe {
            note(&format!(
                "shutdown at {} ready {} network {}",
                self.at(),
                self.engine.GetReadyState(),
                self.engine.GetNetworkState()
            ));
            let _ = self.engine.Shutdown();
            if !self.window.is_invalid() {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

/// A place in a panel at `x`/`y`, in real pixels.
pub fn on_screen(r: Rect, x: i32, y: i32, scale: f32) -> RECT {
    let at = |v: f32| (v * scale).round() as i32;
    RECT { left: x + at(r.x), top: y + at(r.y), right: x + at(r.right()), bottom: y + at(r.bottom()) }
}
