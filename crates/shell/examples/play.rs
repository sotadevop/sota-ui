//! Plays a file in several ways and writes down everything the player of Windows reports.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    probe::main().unwrap();
}

#[cfg(windows)]
mod probe {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::LibraryLoader::*;
    use windows::Win32::UI::Shell::UrlCreateFromPathW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::*;

    static LOG: Mutex<Vec<(Instant, u32, usize, u32)>> = Mutex::new(Vec::new());

    #[implement(IMFMediaEngineNotify)]
    struct Listener;
    impl IMFMediaEngineNotify_Impl for Listener_Impl {
        fn EventNotify(&self, event: u32, a: usize, b: u32) -> Result<()> {
            LOG.lock().unwrap().push((Instant::now(), event, a, b));
            Ok(())
        }
    }

    fn name(e: u32) -> String {
        let known = [
            (1, "loadstart"),
            (2, "progress"),
            (3, "suspend"),
            (4, "abort"),
            (5, "ERROR"),
            (6, "emptied"),
            (7, "stalled"),
            (8, "play"),
            (9, "pause"),
            (10, "loadedmetadata"),
            (11, "loadeddata"),
            (12, "waiting"),
            (13, "playing"),
            (14, "canplay"),
            (15, "canplaythrough"),
            (16, "seeking"),
            (17, "seeked"),
            (18, "timeupdate"),
            (19, "ended"),
            (20, "ratechange"),
            (21, "durationchange"),
            (22, "volumechange"),
            (1000, "formatchange"),
            (1001, "purgequeued"),
            (1002, "timelinemarker"),
            (1003, "balancechange"),
            (1004, "downloadcomplete"),
            (1005, "bufferingstarted"),
            (1006, "bufferingended"),
            (1007, "framestep"),
            (1008, "notifystablestate"),
            (1009, "firstframeready"),
            (1010, "trackschange"),
            (1011, "opminfo"),
            (1012, "resourcelost"),
            (1013, "delayloadevent"),
            (1014, "STREAMRENDERINGERROR"),
            (1015, "supportedrates"),
            (1016, "audioendpointchange"),
        ];
        known.iter().find(|k| k.0 == e).map_or(e.to_string(), |k| k.1.into())
    }

    fn attributes() -> Result<IMFAttributes> {
        type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
        type Create = unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT;
        unsafe {
            let library = LoadLibraryW(w!("mfplat.dll"))?;
            let startup: Startup = std::mem::transmute(GetProcAddress(library, s!("MFStartup")).ok_or(E_NOTIMPL)?);
            let create: Create = std::mem::transmute(GetProcAddress(library, s!("MFCreateAttributes")).ok_or(E_NOTIMPL)?);
            startup(MF_VERSION, 0).ok()?;
            let mut out = None;
            create(&mut out, 4).ok()?;
            out.ok_or(E_FAIL.into())
        }
    }

    unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    fn play(title: &str, path: &str, flags: i32, with_window: bool, mute: bool) -> Result<()> {
        println!("== {title}");
        LOG.lock().unwrap().clear();
        unsafe {
            let how = attributes()?;
            let listener: IMFMediaEngineNotify = Listener.into();
            how.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &listener)?;
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut hwnd = HWND::default();
            if with_window {
                let instance = GetModuleHandleW(None)?;
                hwnd = CreateWindowExW(
                    WS_EX_NOACTIVATE,
                    w!("probe"),
                    w!("probe"),
                    if title.contains("hidden") { WS_POPUP } else { WS_POPUP | WS_VISIBLE },
                    50,
                    50,
                    640,
                    360,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                )?;
                how.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, hwnd.0 as u64)?;
            }
            let start = Instant::now();
            let engine = factory.CreateInstance(flags as u32, &how)?;
            if mute {
                engine.SetMuted(true)?;
            }
            engine.SetAutoPlay(true)?;
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut url = vec![0u16; 4096];
            let mut n = url.len() as u32;
            UrlCreateFromPathW(PCWSTR(wide.as_ptr()), PWSTR(url.as_mut_ptr()), &mut n, 0)?;
            engine.SetSource(&BSTR::from_wide(&url[..n as usize]))?;
            println!("  Play: {:?}", engine.Play());
            while start.elapsed() < Duration::from_secs(8) {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            for (at, e, a, b) in LOG.lock().unwrap().iter() {
                if *e != 18 && *e != 2 {
                    println!("  {:>5} ms {} {a} {b:#x}", at.duration_since(start).as_millis(), name(*e));
                }
            }
            let error = engine.GetError().ok().map(|e| (e.GetErrorCode(), e.GetExtendedErrorCode()));
            println!(
                "  time {:.2} length {:.2} ready {} network {} paused {} error {error:?}",
                engine.GetCurrentTime(),
                engine.GetDuration(),
                engine.GetReadyState(),
                engine.GetNetworkState(),
                engine.IsPaused().as_bool()
            );
            let _ = engine.Shutdown();
            if with_window {
                let _ = DestroyWindow(hwnd);
            }
        }
        Ok(())
    }

    pub fn main() -> Result<()> {
        let folder = std::env::args().nth(1).unwrap();
        // Every way runs in a program of its own, all at the same time.
        let Some(only) = std::env::args().nth(2).and_then(|n| n.parse::<usize>().ok()) else {
            let exe = std::env::current_exe().unwrap();
            let start = |n: usize| {
                std::process::Command::new(&exe)
                    .arg(&folder)
                    .arg(n.to_string())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .unwrap()
            };
            let all: Vec<_> = [0usize, 4, 8].into_iter().map(start).collect();
            for one in all {
                print!("{}", String::from_utf8_lossy(&one.wait_with_output().unwrap().stdout));
            }
            return Ok(());
        };
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(window),
                hInstance: GetModuleHandleW(None)?.into(),
                lpszClassName: w!("probe"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            if only == 0 {
                println!("speakers: {:?}", devices.GetDefaultAudioEndpoint(eRender, eConsole).map(|_| "there"));
            }
        }
        let at = |n: &str| format!("{folder}\\{n}");
        let audio = MF_MEDIA_ENGINE_AUDIOONLY.0;
        let force = MF_MEDIA_ENGINE_FORCEMUTE.0;
        for (title, file, flags, window, mute) in [
            ("video as in the app", "Video.mp4", 0, true, false),
            ("video, muted", "Video.mp4", 0, true, true),
            ("video, always mute", "Video.mp4", force, true, false),
            ("video without a sound track", "Silent.mp4", 0, true, false),
            ("song as in the app", "Song.mp3", audio, false, false),
            ("song, muted", "Song.mp3", audio, false, true),
            ("song, always mute", "Song.mp3", audio | force, false, false),
            ("song with a window", "Song.mp3", 0, true, false),
            ("video, hidden window", "Video.mp4", 0, true, false),
        ]
        .into_iter()
        .skip(only)
        .take(1)
        {
            if let Err(e) = play(title, &at(file), flags, window, mute) {
                println!("  failed: {e:?}");
            }
        }
        Ok(())
    }
}
