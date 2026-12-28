//! The file explorer: our own window around the list of files that is part of Windows.
//!
//! It runs as a separate process (`sotaui.exe --files`). The list loads extensions of other
//! programs, for example for the right-click menu, and if one of them crashes, the taskbar must
//! not go down with it.
//!
//! Windows calls the window's message function again while a menu is open, a file is being
//! dragged, or a folder is loading. So nothing in here keeps a `RefCell` borrowed while it calls
//! something that could do that.

mod details;
mod look;
mod menu;
mod tab;

use crate::apps::{self, Loader};
use crate::paint::*;
use crate::selection;
use crate::shell_menu;
use crate::win;
use details::{Details, Facts};
use look::{Able, Do, Edit, Part, Scene};
use sotaui_core::address;
use sotaui_core::config::{App, FilesConfig};
use sotaui_core::layout::Rect;
use sotaui_core::tree::{Row, Tree};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use tab::Tab;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, GetLogicalDrives};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{CF_HDROP, IObjectWithSite, OleInitialize, OleUninitialize};
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const CLASS: PCWSTR = w!("sotaUI files");
const FRAME: PCWSTR = w!("sotaUI tab");
const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
/// The folders and files that were used lately. Windows calls it "Quick access".
/// It is not a part of the desktop, so its address needs the word in front.
const START: &str = "shell:::{679F85CB-0220-4080-B29B-5540CC05AAB6}";
const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

const WM_ICONS: u32 = WM_APP + 1;
const WM_MOVED: u32 = WM_APP + 2;
const WM_PREPARE: u32 = WM_APP + 3;
const WM_DETAILS: u32 = WM_APP + 4;
const WM_FOLDERS: u32 = WM_APP + 5;
const TIMER_FOOT: usize = 1;
const TIMER_RENAME: usize = 2;
const TIMER_SELECT: usize = 3;

const BACK: u32 = 0x171c28;
const FIELD_COLOR: COLORREF = COLORREF(0x0048_3830);

pub enum Event {
    /// The list was made again and has to be coloured.
    View,
    Arrived(IShellItem),
    Failed,
}

/// A folder, and the folders in it.
type Inside = (String, Vec<App>);

struct Files {
    window: HWND,
    painter: Painter,
    surface: RefCell<Option<Surface>>,
    scale: Cell<f32>,
    tabs: RefCell<Vec<Rc<Tab>>>,
    current: Cell<usize>,
    places: RefCell<Vec<App>>,
    folders: Cell<usize>,
    parts: RefCell<Vec<Part>>,
    over: Cell<Option<usize>>,
    front: Cell<bool>,
    foot: RefCell<String>,
    able: Cell<Able>,
    /// The colour behind the files. Windows decides about it in the end, so the window follows it.
    back: Cell<u32>,
    search_hint: Cell<bool>,
    address: HWND,
    search: HWND,
    font: Cell<HFONT>,
    field: HBRUSH,
    typing_address: Cell<bool>,
    icons: RefCell<HashMap<String, Option<Picture>>>,
    loader: Loader,
    new_folder: RefCell<Option<std::path::PathBuf>>,
    /// A file to select once the list has it, and how often that was tried.
    select: RefCell<Option<(std::path::PathBuf, u32)>>,
    prepared: Cell<Option<menu::Prepared>>,
    /// The folders that are open on the left, and the lines this makes.
    tree: RefCell<Tree>,
    rows: RefCell<Vec<Row>>,
    first_row: Cell<usize>,
    folders_read: (Sender<Inside>, Receiver<Inside>),
    options: RefCell<FilesConfig>,
    details: Details,
    /// The file whose details were asked for last.
    detailed: RefCell<String>,
    facts: RefCell<Facts>,
    picture: RefCell<Option<Picture>>,
}

thread_local!(static FILES: RefCell<Option<Rc<Files>>> = const { RefCell::new(None) });

fn files() -> Option<Rc<Files>> {
    FILES.with(|f| f.try_borrow().ok().and_then(|f| f.clone()))
}

pub use tab::prefer_dark;

/// `options` are a folder, or `--select` and a file.
pub fn run(options: &[String]) -> Result<()> {
    unsafe {
        OleInitialize(None)?;
        tab::prefer_dark();
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(apps::FILES_ID));
        let instance = GetModuleHandleW(None)?.into();
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        for (name, procedure) in
            [(CLASS, window_procedure as WNDPROC_), (FRAME, frame_procedure as _), (selection::HOLDER, holder_procedure as _)]
        {
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                hCursor: cursor,
                hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_thread());
            }
        }
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("File Explorer"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(instance),
            None,
        )?;
        let files = Rc::new(Files::new(window)?);
        FILES.with(|f| *f.borrow_mut() = Some(files.clone()));
        crate::layer::register()?;
        menu::watch();
        files.set_up(options);
        // On a thread of its own, so the window does not wait for it.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(400));
            if OleInitialize(None).is_ok() {
                let loaded = shell_menu::warm_up();
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
                drop(loaded);
            }
        });
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if files.takes(&message) {
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            // The buttons follow the selection at once, not only when the timer looks at it.
            if matches!(message.message, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_KEYDOWN) && message.hwnd != files.window {
                files.count();
            }
        }
        FILES.with(|f| f.borrow_mut().take());
        drop(files);
        // The window is gone, but files may still be copied, or their properties be open.
        win::linger(std::time::Duration::from_millis(300));
        win::keep_clipboard();
        OleUninitialize();
    }
    Ok(())
}

/// Called by the list of a tab.
fn reported(frame: isize, event: Event) {
    let Some(files) = files() else { return };
    let tab = files.tabs.borrow().iter().find(|t| t.frame.0 as isize == frame).cloned();
    let Some(tab) = tab else { return };
    match event {
        Event::View => tab.darken(),
        Event::Arrived(item) => {
            tab.arrived(item);
            tab.darken();
            unsafe {
                let _ = PostMessageW(Some(files.window), WM_MOVED, WPARAM(0), LPARAM(0));
            }
        }
        Event::Failed => {
            tab.failed();
            unsafe {
                let _ = MessageBeep(MB_ICONWARNING);
            }
        }
    }
}

#[allow(non_camel_case_types)]
type WNDPROC_ = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

impl Files {
    fn new(window: HWND) -> Result<Self> {
        let host = window.0 as isize;
        let teller = |id: u32| {
            move || unsafe {
                let _ = PostMessageW(Some(HWND(host as _)), id, WPARAM(0), LPARAM(0));
            }
        };
        unsafe {
            let edit = |visible: WINDOW_STYLE| {
                let style = WS_CHILD | visible | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, style, 0, 0, 0, 0, Some(window), None, None, None)
            };
            let address = edit(WINDOW_STYLE(0))?;
            let search = edit(WINDOW_STYLE(0))?;
            let _ = SHAutoComplete(address, SHACF_FILESYS_DIRS | SHACF_AUTOSUGGEST_FORCE_ON);
            for edit in [address, search] {
                tab::allow_dark(edit);
                let _ = SetWindowTheme(edit, w!("DarkMode_CFD"), PCWSTR::null());
            }
            CreateWindowExW(WINDOW_EX_STYLE(0), selection::HOLDER, None, WS_CHILD, 0, 0, 0, 0, Some(window), None, None, None)?;
            Ok(Self {
                window,
                painter: Painter::new()?,
                surface: Default::default(),
                scale: Cell::new(GetDpiForWindow(window).max(96) as f32 / 96.0),
                tabs: Default::default(),
                current: Cell::new(0),
                places: Default::default(),
                folders: Cell::new(0),
                parts: Default::default(),
                over: Cell::new(None),
                front: Cell::new(true),
                foot: Default::default(),
                able: Default::default(),
                back: Cell::new(BACK),
                search_hint: Cell::new(true),
                address,
                search,
                font: Default::default(),
                field: CreateSolidBrush(FIELD_COLOR),
                typing_address: Cell::new(false),
                icons: Default::default(),
                loader: Loader::new(teller(WM_ICONS)),
                new_folder: Default::default(),
                select: Default::default(),
                prepared: Default::default(),
                tree: Default::default(),
                rows: Default::default(),
                first_row: Cell::new(0),
                folders_read: channel(),
                options: RefCell::new(FilesConfig::load(&options_file())),
                details: Details::new(teller(WM_DETAILS)),
                detailed: Default::default(),
                facts: Default::default(),
                picture: Default::default(),
            })
        }
    }

    fn set_up(self: &Rc<Self>, options: &[String]) {
        unsafe {
            // The bar tells windows of this program apart from its own by this id.
            if let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(self.window) {
                let _ = store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(apps::FILES_ID));
            }
            tab::allow_dark(self.window);
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(self.window, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
            let none: u32 = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(self.window, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
            // Applies the frame from WM_NCCALCSIZE, and gives the window a useful size.
            let k = self.scale.get();
            let area = win::Screen::main().full;
            let (w, h) = ((1120.0 * k) as i32, (720.0 * k) as i32);
            let (w, h) = (w.min(area.right - area.left - 40), h.min(area.bottom - area.top - 80));
            let _ = SetWindowPos(self.window, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED);
            self.set_font();
        }
        self.load_places();
        let start = match options {
            [how, file, ..] if how == "--select" => {
                *self.select.borrow_mut() = Some((file.into(), 0));
                std::path::Path::new(file).parent().and_then(|f| item(f.to_str()?))
            }
            [folder, ..] => item(folder),
            [] => None,
        };
        self.open_tab(start.or_else(start_page));
        unsafe {
            let _ = ShowWindow(self.window, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.window);
            SetTimer(Some(self.window), TIMER_FOOT, 400, None);
        }
        if let Some(tab) = self.tab() {
            tab.focus();
        }
    }

    // ---------------------------------------------------------------- tabs and places

    fn tab(&self) -> Option<Rc<Tab>> {
        self.tabs.borrow().get(self.current.get()).cloned()
    }

    fn open_tab(&self, item: Option<IShellItem>) {
        let place = self.list_place();
        let frame = unsafe {
            let (w, h) = (place.right - place.left, place.bottom - place.top);
            let style = WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                FRAME,
                None,
                style,
                place.left,
                place.top,
                w,
                h,
                Some(self.window),
                None,
                None,
                None,
            )
        };
        let Some(tab) = frame.ok().and_then(|f| Tab::new(f, reported).ok()) else { return };
        self.tabs.borrow_mut().push(tab.clone());
        let last = self.tabs.borrow().len() - 1;
        self.show_tab(last);
        if let Some(target) = item
            && !tab.go(&target)
            && let Some(this_pc) = self::item(THIS_PC)
        {
            tab.go(&this_pc);
        }
    }

    fn show_tab(&self, index: usize) {
        let Some(next) = self.tabs.borrow().get(index).cloned() else { return };
        let before = self.tab();
        self.current.set(index);
        self.end_address();
        unsafe {
            let _ = ShowWindow(next.frame, SW_SHOW);
            if let Some(before) = before.filter(|b| b.frame != next.frame) {
                let _ = ShowWindow(before.frame, SW_HIDE);
            }
            let _ = SetWindowTextW(self.search, w!(""));
        }
        self.moved();
        next.focus();
    }

    fn close_tab(&self, index: usize) {
        if self.tabs.borrow().len() < 2 {
            unsafe {
                let _ = PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            return;
        }
        let closed = self.tabs.borrow_mut().remove(index);
        let current = self.current.get();
        let next = if index < current || current == self.tabs.borrow().len() { current - 1 } else { current };
        self.current.set(next);
        self.show_tab(next);
        closed.close();
    }

    /// The folders on the left: the ones pinned in Windows' explorer, and the drives.
    fn load_places(&self) {
        let mut places = pinned();
        if places.is_empty() {
            for id in [
                &FOLDERID_Desktop,
                &FOLDERID_Downloads,
                &FOLDERID_Documents,
                &FOLDERID_Pictures,
                &FOLDERID_Music,
                &FOLDERID_Videos,
            ] {
                if let Some(path) = win::known_folder(id).and_then(|p| p.to_str().map(str::to_string)) {
                    places.push(apps::from_path(&path));
                }
            }
        }
        if let Ok(cloud) = std::env::var("OneDrive")
            && !places.iter().any(|p| p.target.eq_ignore_ascii_case(&cloud))
        {
            places.push(apps::from_path(&cloud));
        }
        places.push(apps::from_path(RECYCLE_BIN));
        if item(START).is_some() {
            places.insert(0, App { name: "Home".into(), target: START.into() });
        }
        // Some places have no name of their own here, only a number. The folder has one.
        places.retain_mut(|p| {
            if p.name.starts_with("::") || p.name.trim().is_empty() {
                let folder = std::path::Path::new(&p.target).file_name().map(|n| n.to_string_lossy().into_owned());
                p.name = folder.filter(|_| !p.target.starts_with("::")).unwrap_or_default();
            }
            !p.name.is_empty()
        });
        self.folders.set(places.len());
        let drives = unsafe { GetLogicalDrives() };
        for i in 0..26u8 {
            if drives & 1 << i != 0 {
                places.push(apps::from_path(&format!("{}:\\", (b'A' + i) as char)));
            }
        }
        *self.places.borrow_mut() = places;
    }

    /// Reads which folders are in a folder. Disks can be slow, so it happens in the background.
    fn read_folders(&self, path: String) {
        let (send, window) = (self.folders_read.0.clone(), self.window.0 as isize);
        std::thread::spawn(move || {
            let folders = folders_in(&path);
            let _ = send.send((path, folders));
            unsafe {
                let _ = PostMessageW(Some(HWND(window as _)), WM_FOLDERS, WPARAM(0), LPARAM(0));
            }
        });
    }

    /// The current tab shows something else now.
    fn moved(&self) {
        if let Some(tab) = self.tab() {
            let title = tab.title.borrow().clone();
            unsafe {
                let _ = SetWindowTextW(self.window, &HSTRING::from(if title.is_empty() { "File Explorer" } else { &title }));
            }
        }
        self.count();
        self.arrange();
    }

    /// "12 items, 2 selected"
    fn count(&self) {
        let text = self.tab().and_then(|t| t.view()).map(|view| unsafe {
            let all = view.ItemCount(SVGIO_ALLVIEW).unwrap_or(0);
            let chosen = view.ItemCount(SVGIO_SELECTION).unwrap_or(0);
            let items = if all == 1 { "1 item".to_string() } else { format!("{all} items") };
            if chosen > 0 { format!("{items}, {chosen} selected") } else { items }
        });
        let text = text.unwrap_or_default();
        let able = self.able();
        if *self.foot.borrow() != text || self.able.get() != able {
            *self.foot.borrow_mut() = text;
            self.able.set(able);
            self.arrange();
        }
        self.look_closer();
    }

    /// Asks for the details of the selected file, or of the open folder when nothing is selected.
    fn look_closer(&self) {
        if !self.options.borrow().details {
            return;
        }
        let Some(tab) = self.tab() else { return };
        let path = tab.view().and_then(|v| selection::in_view(&v)).unwrap_or_else(|| tab.path.borrow().clone());
        if *self.detailed.borrow() != path {
            self.detailed.replace(path.clone());
            self.details.ask(&path, (250.0 * self.scale.get()) as i32);
        }
    }

    fn take_details(&self) {
        while let Ok((facts, picture)) = self.details.answers.try_recv() {
            if facts.path == *self.detailed.borrow() {
                self.picture.replace(picture.and_then(|p| self.painter.picture(&p)));
                self.facts.replace(facts);
            }
        }
        self.arrange();
    }

    fn switch_details(&self) {
        {
            let mut options = self.options.borrow_mut();
            options.details = !options.details;
            let _ = options.save(&options_file());
        }
        self.detailed.borrow_mut().clear();
        self.resized();
        self.look_closer();
    }

    /// What is possible with the selected files, and with this folder.
    fn able(&self) -> Able {
        let Some(tab) = self.tab() else { return Able::default() };
        let is_folder = !tab.path.borrow().is_empty();
        let paste = is_folder && unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok();
        let may = tab.view().map(|v| self.allowed(&v)).unwrap_or_default();
        let has = |what: SFGAO_FLAGS| may.0 & what.0 != 0;
        Able {
            cut: has(SFGAO_CANMOVE),
            copy: has(SFGAO_CANCOPY),
            paste,
            rename: has(SFGAO_CANRENAME),
            delete: has(SFGAO_CANDELETE),
        }
    }

    fn allowed(&self, view: &IFolderView2) -> SFGAO_FLAGS {
        let all = SFGAO_CANMOVE | SFGAO_CANCOPY | SFGAO_CANRENAME | SFGAO_CANDELETE;
        // Wine, used for trying things out, cannot count or list the selection.
        #[cfg(debug_assertions)]
        if win::is_wine() {
            return if selection::in_view(view).is_some() { all } else { SFGAO_FLAGS(0) };
        }
        unsafe {
            if view.ItemCount(SVGIO_SELECTION).unwrap_or(0) == 0 {
                return SFGAO_FLAGS(0);
            }
            // The first file stands for all of them: asking thousands would take too long, and
            // Windows checks each one again anyway.
            let first = view.GetSelection(false).and_then(|s| s.GetItemAt(0));
            first.and_then(|i| i.GetAttributes(all)).unwrap_or_default()
        }
    }

    fn edit(&self, tab: &Tab, edit: Edit) {
        let Some(view) = tab.view() else { return };
        tab.focus();
        unsafe {
            if edit == Edit::Rename {
                let _ = view.DoRename();
                return;
            }
            let folder = tab.path.borrow().clone();
            let run = |menu: IContextMenu| {
                if let Ok(menu) = menu.cast::<IObjectWithSite>() {
                    let _ = menu.SetSite(&view);
                }
                shell_menu::run(&menu, self.window, &folder, edit.verb())
            };
            let which = if edit == Edit::Paste { SVGIO_BACKGROUND } else { SVGIO_SELECTION };
            let mut done = view.cast::<IShellView>().and_then(|v| v.GetItemObject(which)).and_then(run);
            // Some lists do not know this word. Then the folder itself is asked.
            if let (Edit::Paste, Err(error), Some(here)) = (edit, &done, tab.here())
                && error.code() == E_INVALIDARG
            {
                done = here.BindToHandler(None, &BHID_SFUIObject).and_then(run);
            }
            // Nobody has to be told that they pressed "Cancel".
            if done.is_err_and(|e| e.code() != ERROR_CANCELLED.to_hresult() && e.code() != E_ABORT) {
                let _ = MessageBeep(MB_ICONWARNING);
            }
        }
        self.count();
    }

    /// Looks at two places in the list where there is no file.
    fn match_list(&self) {
        let list = self.list_place();
        let k = self.scale.get();
        let y = list.bottom - (5.0 * k) as i32;
        let color = |x: i32| unsafe {
            let mut p = POINT { x, y };
            let _ = ClientToScreen(self.window, &mut p);
            if !IsChild(self.window, WindowFromPoint(p)).as_bool() {
                return None;
            }
            let dc = GetDC(None);
            let c = GetPixel(dc, p.x, p.y).0;
            ReleaseDC(None, dc);
            (c != CLR_INVALID).then_some((c & 0xff) << 16 | (c & 0xff00) | (c >> 16 & 0xff))
        };
        let (left, right) = (color(list.left + (3.0 * k) as i32), color(list.right - (26.0 * k) as i32));
        if let Some(back) = left.filter(|_| left == right)
            // A light list would need dark text everywhere; then the difference stays.
            && [16, 8, 0].iter().all(|at| back >> at & 0xff < 0x50)
            && self.back.replace(back) != back
        {
            self.redraw();
        }
    }

    // ---------------------------------------------------------------- places and drawing

    fn size(&self) -> (f32, f32) {
        let mut all = RECT::default();
        unsafe {
            let _ = GetClientRect(self.window, &mut all);
        }
        (all.right as f32 / self.scale.get(), all.bottom as f32 / self.scale.get())
    }

    fn pixels(&self, r: Rect) -> RECT {
        let k = self.scale.get();
        let at = |v: f32| (v * k).round() as i32;
        RECT { left: at(r.x), top: at(r.y), right: at(r.right()), bottom: at(r.bottom()) }
    }

    fn list_place(&self) -> RECT {
        let (w, h) = self.size();
        self.pixels(look::list(w, h, self.options.borrow().details))
    }

    fn set_font(&self) {
        unsafe {
            let font = CreateFontW(
                -(14.0 * self.scale.get()).round() as i32,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI Variable Text"),
            );
            for edit in [self.address, self.search] {
                SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            }
            let _ = DeleteObject(self.font.replace(font).into());
        }
    }

    /// Puts the child windows where they belong after the window changed its size.
    fn resized(&self) {
        let (w, _) = self.size();
        let place = |hwnd, r: RECT| unsafe {
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        };
        let text = |r: Rect, left: f32| Rect::new(r.x + left, r.center_y() - 10.0, (r.w - left - 12.0).max(0.0), 20.0);
        place(self.address, self.pixels(text(look::address(w), 12.0)));
        place(self.search, self.pixels(text(look::search(w), 36.0)));
        let list = self.list_place();
        let tabs = self.tabs.borrow().clone();
        for tab in tabs {
            place(tab.frame, list);
            tab.resize();
        }
        self.arrange();
    }

    fn arrange(&self) {
        let (width, height) = self.size();
        let tabs: Vec<App> = self
            .tabs
            .borrow()
            .iter()
            .map(|t| {
                let target = t.here().and_then(|i| parsing_name(&i)).unwrap_or_else(|| THIS_PC.into());
                App { name: t.title.borrow().clone(), target }
            })
            .collect();
        let tab = self.tab();
        let crumbs: Vec<String> =
            tab.as_ref().map(|t| t.crumbs.borrow().iter().map(|c| c.0.clone()).collect()).unwrap_or_default();
        let here = tabs.get(self.current.get()).map(|t| t.target.clone()).unwrap_or_default();
        *self.rows.borrow_mut() = self.tree.borrow().rows(&self.places.borrow(), self.folders.get());
        let rows = self.rows.borrow();
        self.first_row.set(self.first_row.get().min(look::last_row(&rows, height)));
        let facts = self.facts.borrow();
        let parts = look::arrange(
            &Scene {
                width,
                height,
                maximized: unsafe { IsZoomed(self.window) }.as_bool(),
                tabs: &tabs,
                current: self.current.get(),
                crumbs: &crumbs,
                back: tab.as_ref().is_some_and(|t| t.can_go(-1)),
                forward: tab.as_ref().is_some_and(|t| t.can_go(1)),
                up: tab.as_ref().is_some_and(|t| t.has_parent()),
                can_add: tab.as_ref().is_some_and(|t| !t.path.borrow().is_empty()),
                able: self.able.get(),
                open: rows.iter().position(|r| r.app.target.trim_start_matches("shell:").eq_ignore_ascii_case(&here)),
                rows: &rows,
                first_row: self.first_row.get(),
                details: self.options.borrow().details.then_some(&*facts),
                foot: &self.foot.borrow(),
                typing_address: self.typing_address.get(),
                search_hint: self.search_hint.get(),
            },
            &self.painter,
        );
        *self.parts.borrow_mut() = parts;
        self.redraw();
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }

    fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        let dc = unsafe { BeginPaint(self.window, &mut paint) };
        let (w, h) = self.size();
        let k = self.scale.get();
        let (pw, ph) = ((w * k).round() as i32, (h * k).round() as i32);
        let mut surface = self.surface.borrow_mut();
        if surface.as_ref().is_none_or(|s| (s.width, s.height) != (pw.max(1), ph.max(1))) {
            *surface = Surface::new(pw, ph).ok();
        }
        if let Some(surface) = surface.as_ref() {
            let icon = |c: &Canvas, app: &App, r: Rect| self.paint_icon(c, app, r);
            let _ = self.painter.draw(surface, k, |c| {
                let picture = self.picture.borrow();
                let (parts, back) = (self.parts.borrow(), self.back.get());
                look::paint(c, (w, h), &parts, (self.over.get(), self.front.get()), back, &icon, picture.as_ref());
            });
            unsafe {
                let _ = BitBlt(dc, 0, 0, pw, ph, Some(surface.dc()), 0, 0, SRCCOPY);
            }
        }
        unsafe {
            let _ = EndPaint(self.window, &paint);
        }
    }

    fn paint_icon(&self, c: &Canvas, app: &App, r: Rect) {
        let key = app.target.to_lowercase();
        let known = self.icons.borrow().get(&key).cloned();
        match known {
            Some(Some(icon)) => c.picture(&icon, r, 0.0, 1.0),
            Some(None) => {}
            None => {
                self.icons.borrow_mut().insert(key.clone(), None);
                self.loader.load(&key, &app.target, (32.0 * self.scale.get()) as i32, false);
            }
        }
    }

    fn take_icons(&self) {
        while let Ok((key, image)) = self.loader.done.try_recv() {
            let picture = image.and_then(|i| self.painter.picture(&i));
            self.icons.borrow_mut().insert(key, picture);
        }
        self.redraw();
    }

    // ---------------------------------------------------------------- mouse

    fn hit(&self, x: i32, y: i32) -> Option<(usize, Do)> {
        let k = self.scale.get();
        let (x, y) = (x as f32 / k, y as f32 / k);
        self.parts.borrow().iter().enumerate().find_map(|(i, p)| p.action.filter(|_| p.rect.contains(x, y)).map(|a| (i, a)))
    }

    fn hover(&self, over: Option<usize>) {
        if self.over.replace(over) != over {
            self.redraw();
        }
    }

    /// Which part of the window's frame is at this place on the screen.
    fn frame_part(&self, x: i32, y: i32) -> Option<u32> {
        let mut p = POINT { x, y };
        unsafe {
            let _ = ScreenToClient(self.window, &mut p);
        }
        let k = self.scale.get();
        let action = self.hit(p.x, p.y).map(|h| h.1);
        // Windows 11 shows its window layouts over whatever says that it is the maximize button.
        if action == Some(Do::Maximize) {
            return Some(HTMAXBUTTON);
        }
        if p.y < (5.0 * k) as i32 && !unsafe { IsZoomed(self.window) }.as_bool() {
            return Some(HTTOP);
        }
        (action.is_none() && p.y < (look::TITLE * k) as i32).then_some(HTCAPTION)
    }

    fn act(&self, action: Do, new_tab: bool) {
        let Some(tab) = self.tab() else { return };
        match action {
            Do::Back => tab.travel(-1),
            Do::Forward => tab.travel(1),
            Do::Up => tab.up(),
            Do::Refresh => {
                self.detailed.borrow_mut().clear();
                self.load_places();
                let opened = self.tree.borrow().opened();
                opened.into_iter().for_each(|path| self.read_folders(path));
                unsafe {
                    if let Some(view) = tab.view().and_then(|v| v.cast::<IShellView>().ok()) {
                        let _ = view.Refresh();
                    }
                }
                self.arrange();
            }
            Do::NewFolder => self.new_folder(),
            Do::Edit(edit) => self.edit(&tab, edit),
            Do::View => {
                if let Some(view) = tab.view() {
                    self.view_menu(&view);
                }
            }
            Do::Details => self.switch_details(),
            Do::Properties => details::show_all(self.window, &self.facts.borrow().path.clone()),
            Do::Address => self.start_address(),
            Do::Search => self.start_search(),
            Do::Crumb(i) => {
                let target = tab.crumbs.borrow().get(i).map(|c| c.1.clone());
                self.go(&tab, target, new_tab);
            }
            Do::Place(i) => {
                let target = self.rows.borrow().get(i).and_then(|r| item(&r.app.target));
                self.go(&tab, target, new_tab);
            }
            Do::Unfold(i) => {
                let Some(path) = self.rows.borrow().get(i).map(|r| r.app.target.clone()) else { return };
                if self.tree.borrow_mut().toggle(&path) {
                    self.read_folders(path);
                }
                self.arrange();
            }
            Do::Tab(i) if new_tab => self.close_tab(i),
            Do::Tab(i) => self.show_tab(i),
            Do::CloseTab(i) => self.close_tab(i),
            Do::ThisPc => self.go(&tab, item(THIS_PC), new_tab),
            Do::NewTab => self.open_tab(start_page()),
            Do::Minimize => unsafe {
                let _ = ShowWindow(self.window, SW_MINIMIZE);
            },
            Do::Maximize => unsafe {
                let zoomed = IsZoomed(self.window).as_bool();
                let _ = ShowWindow(self.window, if zoomed { SW_RESTORE } else { SW_MAXIMIZE });
            },
            Do::Close => unsafe {
                let _ = PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
        }
    }

    fn go(&self, tab: &Tab, target: Option<IShellItem>, new_tab: bool) {
        match target {
            Some(target) if new_tab => self.open_tab(Some(target)),
            Some(target) => {
                tab.go(&target);
                tab.focus();
            }
            None => unsafe {
                let _ = MessageBeep(MB_ICONWARNING);
            },
        }
    }

    fn new_folder(&self) {
        let Some(tab) = self.tab() else { return };
        if let Some(path) = tab.new_folder() {
            *self.new_folder.borrow_mut() = Some(path);
            unsafe {
                // The list needs a moment to notice it.
                SetTimer(Some(self.window), TIMER_RENAME, 300, None);
            }
        }
    }

    /// The list fills up in the background, so the file may not be in it yet.
    fn select_file(&self) {
        let next = self.select.borrow_mut().take();
        let done = match (next, self.tab()) {
            (Some((path, tries)), Some(tab)) => {
                tab.select(&path);
                let chosen = tab.view().and_then(|v| unsafe { v.ItemCount(SVGIO_SELECTION).ok() }).unwrap_or(0);
                if chosen == 0 && tries < 15 {
                    *self.select.borrow_mut() = Some((path, tries + 1));
                }
                chosen > 0 || tries >= 15
            }
            _ => true,
        };
        if done {
            unsafe {
                let _ = KillTimer(Some(self.window), TIMER_SELECT);
            }
        }
    }

    // ---------------------------------------------------------------- typing

    fn start_address(&self) {
        let path = self.tab().map(|t| t.path.borrow().clone()).unwrap_or_default();
        self.typing_address.set(true);
        self.arrange();
        unsafe {
            let _ = SetWindowTextW(self.address, &HSTRING::from(path));
            let _ = ShowWindow(self.address, SW_SHOW);
            let _ = SetFocus(Some(self.address));
            SendMessageW(self.address, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    fn start_search(&self) {
        self.search_hint.set(false);
        self.arrange();
        unsafe {
            let _ = ShowWindow(self.search, SW_SHOW);
            let _ = SetFocus(Some(self.search));
            SendMessageW(self.search, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    fn end_address(&self) {
        if self.typing_address.replace(false) {
            unsafe {
                let _ = ShowWindow(self.address, SW_HIDE);
            }
            self.arrange();
        }
    }

    fn entered(&self, edit: HWND) {
        let Some(tab) = self.tab() else { return };
        let text = win::title(edit).trim().to_string();
        if text.is_empty() {
            return;
        }
        if edit == self.address {
            // "%appdata%" and the like.
            let mut long = [0u16; 2048];
            let short = win::wide(&text);
            unsafe {
                windows::Win32::System::Environment::ExpandEnvironmentStringsW(PCWSTR(short.as_ptr()), Some(&mut long));
            }
            let path = win::text(&long);
            // A path to a file opens the file.
            if std::path::Path::new(&path).is_file() {
                win::open(&path);
                self.end_address();
            } else if let Some(target) = item(&path) {
                self.end_address();
                self.go(&tab, Some(target), false);
            } else {
                self.go(&tab, None, false);
            }
        } else {
            // Searching again looks in the same folder, not in the results.
            let crumbs = tab.crumbs.borrow().clone();
            let folder = crumbs.iter().rev().find_map(|c| file_path(&c.1));
            let folder = folder.or_else(|| std::env::var("USERPROFILE").ok()).unwrap_or_default();
            self.go(&tab, item(&address::search(&text, &folder)), false);
        }
    }

    /// Keys for the whole window, before the list gets them. Returns whether it was one.
    fn takes(&self, m: &MSG) -> bool {
        if m.message == WM_XBUTTONUP && (m.hwnd == self.window || unsafe { IsChild(self.window, m.hwnd) }.as_bool()) {
            self.act(if m.wParam.0 >> 16 & 0xffff == 1 { Do::Back } else { Do::Forward }, false);
            return true;
        }
        if !matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP) {
            return false;
        }
        let Some(tab) = self.tab() else { return false };
        let key = VIRTUAL_KEY(m.wParam.0 as u16);
        let own_edit = m.hwnd == self.address || m.hwnd == self.search;
        if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
            let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
            match (key, held(VK_CONTROL), held(VK_MENU), held(VK_SHIFT)) {
                (VK_LEFT, false, true, _) => self.act(Do::Back, false),
                (VK_RIGHT, false, true, _) => self.act(Do::Forward, false),
                (VK_UP, false, true, _) => self.act(Do::Up, false),
                (VK_T, true, false, false) => self.act(Do::NewTab, false),
                (VK_W, true, false, false) => self.close_tab(self.current.get()),
                (VK_N, true, false, false) => _ = win::open_files(&[]),
                (VK_N, true, false, true) => self.new_folder(),
                (VK_L, true, false, false) | (VK_D, false, true, false) | (VK_F4, false, false, false) => self.start_address(),
                (VK_F, true, false, false) | (VK_E, true, false, false) | (VK_F3, false, false, false) => self.start_search(),
                (VK_TAB, true, false, back) => {
                    let count = self.tabs.borrow().len();
                    self.show_tab((self.current.get() + if back { count - 1 } else { 1 }) % count);
                }
                (VK_RETURN, ..) if own_edit => self.entered(m.hwnd),
                (VK_ESCAPE, ..) if own_edit => {
                    self.end_address();
                    unsafe {
                        let _ = SetWindowTextW(self.search, w!(""));
                    }
                    tab.focus();
                }
                // In the list, but not while a file is being renamed.
                (VK_BACK, false, false, false) if !own_edit && win::class_name(m.hwnd) != "Edit" => self.act(Do::Back, false),
                _ => return !own_edit && tab.takes_key(m),
            }
            return true;
        }
        !own_edit && tab.takes_key(m)
    }

    // ---------------------------------------------------------------- messages

    fn handle(&self, id: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        match id {
            WM_PAINT => self.paint(),
            WM_ERASEBKGND => return Some(1),
            WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => self.resized(),
            WM_ACTIVATE => {
                self.front.set(w.0 & 0xffff != 0);
                self.redraw();
                return None;
            }
            WM_SETFOCUS => {
                if let Some(tab) = self.tab() {
                    tab.focus();
                }
            }
            WM_MOUSEMOVE => {
                self.hover(self.hit(x, y).map(|h| h.0));
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.window,
                    ..Default::default()
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
            }
            WM_MOUSELEAVE | WM_NCMOUSELEAVE => self.hover(None),
            WM_NCMOUSEMOVE => {
                let button = self.parts.borrow().iter().position(|p| p.action == Some(Do::Maximize));
                self.hover(button.filter(|_| w.0 as u32 == HTMAXBUTTON));
                return None;
            }
            // Without this, Windows would draw its own old button here.
            WM_NCLBUTTONDOWN if w.0 as u32 == HTMAXBUTTON => {}
            WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => self.act(Do::Maximize, false),
            WM_LBUTTONUP | WM_MBUTTONUP => {
                let action = self.hit(x, y).map(|h| h.1);
                if self.typing_address.get() && action != Some(Do::Address) {
                    self.end_address();
                }
                if let Some(action) = action {
                    self.act(action, id == WM_MBUTTONUP || w.0 as u32 & MK_CONTROL.0 != 0);
                }
            }
            WM_RBUTTONUP => {
                if let Some((_, action)) = self.hit(x, y) {
                    self.own_menu(action, x, y);
                }
            }
            WM_NCRBUTTONUP if w.0 as u32 == HTCAPTION => self.window_menu(POINT { x, y }),
            WM_ICONS => self.take_icons(),
            WM_FOLDERS => {
                while let Ok((path, folders)) = self.folders_read.1.try_recv() {
                    self.tree.borrow_mut().fill(&path, folders);
                }
                self.arrange();
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                unsafe {
                    let _ = ScreenToClient(self.window, &mut p);
                }
                if p.x < (look::SIDE * self.scale.get()) as i32 {
                    let up = (w.0 >> 16) as i16 > 0;
                    let first = self.first_row.get();
                    self.first_row.set(if up { first.saturating_sub(2) } else { first + 2 });
                    self.arrange();
                }
            }
            WM_DETAILS => self.take_details(),
            WM_PREPARE => self.prepare_menu(),
            WM_MOVED => {
                self.moved();
                if self.select.borrow().is_some() {
                    unsafe {
                        SetTimer(Some(self.window), TIMER_SELECT, 120, None);
                    }
                }
            }
            WM_TIMER if w.0 == TIMER_SELECT => self.select_file(),
            WM_TIMER if w.0 == TIMER_FOOT => {
                if self.front.get() {
                    self.match_list();
                    self.count();
                }
            }
            WM_TIMER if w.0 == TIMER_RENAME => {
                unsafe {
                    let _ = KillTimer(Some(self.window), TIMER_RENAME);
                }
                let path = self.new_folder.borrow_mut().take();
                if let (Some(tab), Some(path)) = (self.tab(), path) {
                    tab.focus();
                    tab.rename(&path);
                }
            }
            WM_DEVICECHANGE => {
                self.load_places();
                self.arrange();
            }
            WM_COMMAND if l.0 == self.search.0 as isize => {
                let writing = unsafe { GetFocus() } == self.search;
                let empty = unsafe { GetWindowTextLengthW(self.search) } == 0;
                if self.search_hint.replace(empty && !writing) != (empty && !writing) {
                    unsafe {
                        // The hint is behind the field, which shows only while it is of use.
                        let _ = ShowWindow(self.search, if empty && !writing { SW_HIDE } else { SW_SHOW });
                    }
                    self.arrange();
                }
            }
            WM_CTLCOLOREDIT => {
                let dc = HDC(w.0 as _);
                unsafe {
                    SetTextColor(dc, COLORREF(0x00fa_f4f1));
                    SetBkColor(dc, FIELD_COLOR);
                }
                return Some(self.field.0 as isize);
            }
            WM_GETMINMAXINFO => {
                let k = self.scale.get();
                unsafe {
                    (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (700.0 * k) as i32, y: (420.0 * k) as i32 };
                }
            }
            WM_DPICHANGED => {
                self.scale.set((w.0 & 0xffff) as f32 / 96.0);
                self.icons.borrow_mut().clear();
                self.set_font();
                unsafe {
                    let r = &*(l.0 as *const RECT);
                    let (w, h) = (r.right - r.left, r.bottom - r.top);
                    let _ = SetWindowPos(self.window, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
            WM_DESTROY => {
                let tabs = std::mem::take(&mut *self.tabs.borrow_mut());
                tabs.iter().for_each(|t| t.close());
                unsafe {
                    PostQuitMessage(0);
                }
            }
            _ => return None,
        }
        Some(0)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.get().into());
            let _ = DeleteObject(self.field.into());
        }
    }
}

unsafe extern "system" fn window_procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        // The window has no title bar of its own: the space goes to the tabs. The borders on the
        // other sides stay, because Windows uses them to change the size.
        if id == WM_NCCALCSIZE && w.0 != 0 {
            let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
            let top = r.top;
            DefWindowProcW(hwnd, id, w, l);
            // A maximized window is a little larger than the screen on every side.
            let dpi = GetDpiForWindow(hwnd);
            let edge = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            r.top = top + if IsZoomed(hwnd).as_bool() { edge } else { 0 };
            return LRESULT(0);
        }
        let Some(files) = files() else { return DefWindowProcW(hwnd, id, w, l) };
        if id == WM_NCHITTEST {
            let usual = DefWindowProcW(hwnd, id, w, l);
            let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
            let ours = if usual.0 as u32 == HTCLIENT { files.frame_part(x, y) } else { None };
            return ours.map_or(usual, |part| LRESULT(part as isize));
        }
        match files.handle(id, w, l) {
            Some(answer) => LRESULT(answer),
            None => DefWindowProcW(hwnd, id, w, l),
        }
    }
}

/// The frame around a tab's list only fills itself with the background colour.
unsafe extern "system" fn frame_procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if id == WM_ERASEBKGND {
            let mut all = RECT::default();
            let _ = GetClientRect(hwnd, &mut all);
            let brush = CreateSolidBrush(tab::BACK);
            FillRect(HDC(w.0 as _), &all, brush);
            let _ = DeleteObject(brush.into());
            return LRESULT(1);
        }
        DefWindowProcW(hwnd, id, w, l)
    }
}

/// Tells the preview which file is selected; see `selection.rs`.
unsafe extern "system" fn holder_procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if id != WM_GETTEXT || w.0 == 0 {
        return unsafe { DefWindowProcW(hwnd, id, w, l) };
    }
    let path = files().and_then(|f| f.tab()).and_then(|t| t.view()).and_then(|v| selection::in_view(&v)).unwrap_or_default();
    let mut text: Vec<u16> = path.encode_utf16().take(w.0 - 1).collect();
    let length = text.len();
    text.push(0);
    // Windows made this place, and takes the text over to the program that asked.
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), l.0 as *mut u16, text.len()) };
    LRESULT(length as isize)
}

fn item(address: &str) -> Option<IShellItem> {
    let address = win::wide(address);
    unsafe { SHCreateItemFromParsingName(PCWSTR(address.as_ptr()), None).ok() }
}

/// What a new window or tab shows.
fn start_page() -> Option<IShellItem> {
    item(START).or_else(|| item(THIS_PC))
}

fn parsing_name(item: &IShellItem) -> Option<String> {
    unsafe { item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok().and_then(|t| win::take(t)) }
}

fn file_path(item: &IShellItem) -> Option<String> {
    unsafe { item.GetDisplayName(SIGDN_FILESYSPATH).ok().and_then(|t| win::take(t)) }
}

/// The folders in a folder, in the order Windows' own explorer has them.
fn folders_in(path: &str) -> Vec<App> {
    let Ok(inside) = std::fs::read_dir(path) else { return Vec::new() };
    let hidden = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    let mut out: Vec<App> = inside
        .flatten()
        .filter(|f| f.metadata().is_ok_and(|m| m.is_dir() && m.file_attributes() & hidden == 0))
        .map(|f| App { name: f.file_name().to_string_lossy().into_owned(), target: f.path().to_string_lossy().into_owned() })
        .collect();
    out.sort_by_cached_key(|f| Name(win::wide(&f.name)));
    out
}

/// A name that is compared the way Windows does it: "File 9" comes before "File 10".
#[derive(PartialEq, Eq)]
struct Name(Vec<u16>);

impl Ord for Name {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        unsafe { StrCmpLogicalW(PCWSTR(self.0.as_ptr()), PCWSTR(other.0.as_ptr())) }.cmp(&0)
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn options_file() -> std::path::PathBuf {
    win::data_folder().join("explorer.json")
}

/// The folders pinned under "Quick access" in Windows' own explorer.
fn pinned() -> Vec<App> {
    let mut out = Vec::new();
    unsafe {
        let mut is_pinned = PROPERTYKEY::default();
        let Some(folder) = item(START) else { return out };
        if PSGetPropertyKeyFromName(w!("System.Home.IsPinned"), &mut is_pinned).is_err() {
            return out;
        }
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut next = [None];
            if items.Next(&mut next, None).is_err() {
                break;
            }
            let [Some(item)] = next else { break };
            let pinned = item.cast::<IShellItem2>().and_then(|i| i.GetBool(&is_pinned)).is_ok_and(|p| p.as_bool());
            if pinned && let (Some(path), Ok(name)) = (file_path(&item), item.GetDisplayName(SIGDN_NORMALDISPLAY)) {
                out.push(App { name: win::take(name).unwrap_or_default(), target: path });
            }
        }
    }
    out
}
