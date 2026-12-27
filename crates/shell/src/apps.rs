//! Apps on this computer: what a shortcut points to, which app a window belongs to, and icons.

use crate::paint::bitmap_info;
use crate::win;
use sotaui_core::config::App;
use sotaui_core::glass::Image;
use sotaui_core::icon;
use sotaui_core::identity::{Identity, is_packaged};
use std::path::Path;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription, PKEY_Link_TargetParsingPath};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const APPS_FOLDER: &str = "shell:AppsFolder\\";
const EXPLORER_ID: &str = "Microsoft.Windows.Explorer";

fn explorer_exe() -> String {
    format!("{}\\explorer.exe", std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()))
}

/// Works out which app a pinned icon stands for.
pub fn identity_of(target: &str) -> Identity {
    if let Some(id) = strip_prefix_ignore_case(target, APPS_FOLDER) {
        // Programs without an id of their own are in that list by the path of their shortcut.
        let exe = if is_packaged(id) { None } else { program_behind(target) };
        return Identity::new(Some(id), exe.as_deref());
    }
    if !target.to_lowercase().ends_with(".lnk") {
        return Identity::new(None, Some(target));
    }
    let (exe, id) = read_shortcut(target).unwrap_or_default();
    // Windows' own shortcut for File Explorer has no path, only this id.
    if id.as_deref() == Some(EXPLORER_ID) {
        return Identity::new(None, Some(&explorer_exe()));
    }
    Identity::new(id.as_deref(), exe.as_deref())
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let start = text.get(..prefix.len())?;
    start.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

fn program_behind(target: &str) -> Option<String> {
    let path = win::wide(target);
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        win::take(item.GetString(&PKEY_Link_TargetParsingPath).ok()?)
    }
}

/// The file a shortcut leads to.
pub fn shortcut_target(path: &str) -> Option<String> {
    read_shortcut(path)?.0
}

/// Everything in Windows' list of installed apps, in no particular order.
pub fn apps_folder() -> Vec<App> {
    let mut out = Vec::new();
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return out };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut next = [None];
            if items.Next(&mut next, None).is_err() {
                break;
            }
            let [Some(item)] = next else { break };
            let text = |kind| item.GetDisplayName(kind).ok().and_then(|t| win::take(t));
            if let (Some(name), Some(id)) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING)) {
                out.push(App { name, target: format!("{APPS_FOLDER}{id}") });
            }
        }
    }
    out
}

fn read_shortcut(path: &str) -> Option<(Option<String>, Option<String>)> {
    let path = win::wide(path);
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
        let mut buffer = [0; 1024];
        let _ = link.GetPath(&mut buffer, std::ptr::null_mut(), 0);
        let exe = Some(win::text(&buffer)).filter(|t| !t.is_empty());
        let id = link.cast::<IPropertyStore>().ok().and_then(|s| win::property(&s, &PKEY_AppUserModel_ID));
        Some((exe, id))
    }
}

/// Which app does this window belong to, and how can it be started again?
pub fn app_of(hwnd: HWND) -> Option<(Identity, App)> {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    let (exe, package_id) = inspect(process);
    let window_id = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd).ok() }
        .and_then(|s| win::property(&s, &PKEY_AppUserModel_ID));
    let id = window_id.or(package_id);
    let identity = Identity::new(id.as_deref(), exe.as_deref());
    let target = match (&id, &exe) {
        (Some(id), _) if is_packaged(id) => format!("{APPS_FOLDER}{id}"),
        (_, Some(exe)) => exe.clone(),
        _ => return None,
    };
    let name = display_name(&target).unwrap_or_else(|| win::title(hwnd));
    Some((identity, App { name, target }))
}

/// The exe of a process and, for packaged apps, its id.
fn inspect(process: u32) -> (Option<String>, Option<String>) {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return (None, None) };
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let exe = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length)
            .is_ok()
            .then(|| String::from_utf16_lossy(&buffer[..length as usize]));
        let mut id = [0u16; 256];
        let mut length = id.len() as u32;
        let known = !cfg!(debug_assertions) || !win::is_wine();
        let id = (known && GetApplicationUserModelId(handle, &mut length, Some(PWSTR(id.as_mut_ptr()))) == ERROR_SUCCESS)
            .then(|| win::text(&id));
        let _ = CloseHandle(handle);
        (exe, id)
    }
}

/// The name people know the app by: "Google Chrome", not "chrome.exe".
pub fn display_name(target: &str) -> Option<String> {
    let path = win::wide(target);
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        if target.to_lowercase().ends_with(".exe")
            && let Ok(name) = item.GetString(&PKEY_FileDescription)
            && let Some(name) = win::take(name).filter(|n| !n.trim().is_empty())
        {
            return Some(name.trim().to_string());
        }
        let name = win::take(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)?;
        let lower = name.to_lowercase();
        let end = [".lnk", ".exe", ".url"].iter().find(|e| lower.ends_with(**e)).map_or(0, |e| e.len());
        Some(name[..name.len() - end].to_string())
    }
}

pub fn from_path(path: &str) -> App {
    let fallback = || Path::new(path).file_stem().map_or_else(|| path.to_string(), |s| s.to_string_lossy().into_owned());
    App { name: display_name(path).unwrap_or_else(fallback), target: path.to_string() }
}

/// The programs pinned to the Windows taskbar. Pinned Store apps are not included, because
/// Windows only lists those in a private format.
pub fn windows_pins() -> Vec<App> {
    let Some(folder) = win::known_folder(&FOLDERID_RoamingAppData) else { return Vec::new() };
    let folder = folder.join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let Ok(files) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut out: Vec<App> = files
        .filter_map(|f| f.ok()?.path().to_str().map(str::to_string))
        .filter(|p| p.to_lowercase().ends_with(".lnk"))
        .map(|p| from_path(&p))
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// The app's icon, or a picture file, at about `size` pixels.
pub fn load_icon(target: &str, size: i32, is_picture: bool) -> Option<Image> {
    if is_picture {
        return load_picture(Path::new(target), size as u32).map(|i| centered(&i));
    }
    // Development only: other icons, for a preview on a computer that has none of the apps.
    #[cfg(debug_assertions)]
    if let (Ok(folder), Some(name)) = (std::env::var("SOTAUI_DEMO_ICONS"), Path::new(target).file_stem()) {
        return load_picture(&Path::new(&folder).join(name).with_extension("png"), size as u32);
    }
    let image = shell_image(target, size).filter(|i| i.pixels.iter().any(|b| *b != 0));
    let mut image = image.or_else(|| simple_icon(target))?;
    icon::normalize_alpha(&mut image);
    Some(icon::trim(&image))
}

/// The largest square from the middle of a picture.
pub fn centered(image: &Image) -> Image {
    let side = image.width.min(image.height);
    image.crop(((image.width - side) / 2) as i32, ((image.height - side) / 2) as i32, side, side)
}

fn shell_image(target: &str, size: i32) -> Option<Image> {
    let path = win::wide(target);
    let bitmap = unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_BIGGERSIZEOK | SIIGBF_ICONONLY).ok()?
    };
    let image = read_bitmap(bitmap);
    unsafe {
        let _ = DeleteObject(bitmap.into());
    }
    image
}

/// The old way to get an icon, for the rare file where the new one finds nothing.
fn simple_icon(target: &str) -> Option<Image> {
    let path = win::wide(target);
    let mut info = SHFILEINFOW::default();
    unsafe {
        let size = size_of::<SHFILEINFOW>() as u32;
        SHGetFileInfoW(PCWSTR(path.as_ptr()), FILE_ATTRIBUTE_NORMAL, Some(&mut info), size, SHGFI_ICON | SHGFI_LARGEICON);
        let mut parts = ICONINFO::default();
        GetIconInfo(info.hIcon, &mut parts).ok()?;
        let image = read_bitmap(parts.hbmColor);
        let _ = DeleteObject(parts.hbmColor.into());
        let _ = DeleteObject(parts.hbmMask.into());
        let _ = DestroyIcon(info.hIcon);
        image
    }
}

fn read_bitmap(bitmap: HBITMAP) -> Option<Image> {
    unsafe {
        let mut info = BITMAP::default();
        if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as _)) == 0 {
            return None;
        }
        let (width, height) = (info.bmWidth, info.bmHeight.abs());
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let screen = GetDC(None);
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as _),
            &mut bitmap_info(width, height),
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        if lines == 0 { None } else { Image::from_pixels(width as usize, height as usize, pixels) }
    }
}

/// Loads any picture file, made smaller to at most `max` pixels on its longer side.
pub fn load_picture(path: &Path, max: u32) -> Option<Image> {
    use windows::Win32::Graphics::Imaging::*;
    let path = win::wide(path.to_str()?);
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder =
            factory.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        decode(&factory, &decoder, max)
    }
}

/// The silver sota logo at exactly `size` pixels, made from the next larger file.
pub fn start_logo(size: u32) -> Option<Image> {
    use windows::Win32::Graphics::Imaging::*;
    // One file for each usual display scale (100, 125, 150, 200, 250 and 300 percent).
    const FILES: [(u32, &[u8]); 7] = [
        (54, include_bytes!("../res/start/54.png")),
        (68, include_bytes!("../res/start/68.png")),
        (81, include_bytes!("../res/start/81.png")),
        (108, include_bytes!("../res/start/108.png")),
        (135, include_bytes!("../res/start/135.png")),
        (162, include_bytes!("../res/start/162.png")),
        (256, include_bytes!("../res/start/256.png")),
    ];
    let file = FILES.iter().find(|f| f.0 >= size).unwrap_or(&FILES[6]).1;
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(file).ok()?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        decode(&factory, &decoder, size)
    }
}

pub fn decode(
    factory: &windows::Win32::Graphics::Imaging::IWICImagingFactory,
    decoder: &windows::Win32::Graphics::Imaging::IWICBitmapDecoder,
    max: u32,
) -> Option<Image> {
    use windows::Win32::Graphics::Imaging::*;
    unsafe {
        let frame = decoder.GetFrame(0).ok()?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height).ok()?;
        let by = (max as f32 / width.max(height) as f32).min(1.0);
        let (width, height) = (((width as f32 * by) as u32).max(1), ((height as f32 * by) as u32).max(1));
        let small = factory.CreateBitmapScaler().ok()?;
        small.Initialize(&frame, width, height, WICBitmapInterpolationModeFant).ok()?;
        let converted = factory.CreateFormatConverter().ok()?;
        converted
            .Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
            .ok()?;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        converted.CopyPixels(std::ptr::null(), width * 4, &mut pixels).ok()?;
        Image::from_pixels(width as usize, height as usize, pixels)
    }
}

/// Loads icons on a second thread, so a slow disk never freezes the bar.
pub struct Loader {
    ask: std::sync::mpsc::Sender<(String, String, i32, bool)>,
    pub done: std::sync::mpsc::Receiver<(String, Option<Image>)>,
}

impl Loader {
    /// `ready` is called on the other thread whenever something arrived in `done`.
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = std::sync::mpsc::channel::<(String, String, i32, bool)>();
        let (send, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            for (key, target, size, is_picture) in asked {
                let image = load_icon(&target, size, is_picture);
                if send.send((key, image)).is_err() {
                    break;
                }
                ready();
            }
        });
        Self { ask, done }
    }

    /// The answer comes back in `done` together with `key`.
    pub fn load(&self, key: &str, target: &str, size: i32, is_picture: bool) {
        let _ = self.ask.send((key.to_string(), target.to_string(), size, is_picture));
    }
}
