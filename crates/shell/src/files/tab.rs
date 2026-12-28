//! One tab: Windows' own list of files, and where it has been.

use super::Event;
use crate::win;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// The colours of the list, as Windows wants them: blue, green, red.
pub const BACK: COLORREF = COLORREF(0x0028_1c17);
const TEXT: COLORREF = COLORREF(0x00fa_f4f1);
const TEXT_SOFT: COLORREF = COLORREF(0x00d2_c5b8);

pub struct Tab {
    /// Holds the list, so a whole tab can be shown and hidden.
    pub frame: HWND,
    browser: IExplorerBrowser,
    cookie: Cell<u32>,
    pub title: RefCell<String>,
    /// The path for the address field; empty for places that have none, like "This PC".
    pub path: RefCell<String>,
    /// The folders above this one, the outermost first, ending with this one.
    pub crumbs: RefCell<Vec<(String, IShellItem)>>,
    history: RefCell<Vec<IShellItem>>,
    at: Cell<usize>,
    /// Where back or forward is about to go.
    going: Cell<Option<usize>>,
}

/// Passes on what the list reports, together with the frame of its tab.
#[implement(IExplorerBrowserEvents)]
struct Watcher {
    frame: isize,
    tell: fn(isize, Event),
}

impl IExplorerBrowserEvents_Impl for Watcher_Impl {
    fn OnNavigationPending(&self, _: *const ITEMIDLIST) -> Result<()> {
        Ok(())
    }
    fn OnViewCreated(&self, _: Ref<IShellView>) -> Result<()> {
        (self.tell)(self.frame, Event::View);
        Ok(())
    }
    fn OnNavigationComplete(&self, folder: *const ITEMIDLIST) -> Result<()> {
        if let Ok(item) = unsafe { SHCreateItemFromIDList::<IShellItem>(folder) } {
            (self.tell)(self.frame, Event::Arrived(item));
        }
        Ok(())
    }
    fn OnNavigationFailed(&self, _: *const ITEMIDLIST) -> Result<()> {
        (self.tell)(self.frame, Event::Failed);
        Ok(())
    }
}

impl Tab {
    pub fn new(frame: HWND, tell: fn(isize, Event)) -> Result<Rc<Self>> {
        unsafe {
            let browser: IExplorerBrowser = CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER)?;
            let _ = browser.SetOptions(EBO_NOBORDER | EBO_NOTRAVELLOG);
            // Windows remembers how each folder is shown under this name, apart from its own explorer.
            let _ = browser.SetPropertyBag(w!("sotaUI.Files"));
            let how = FOLDERSETTINGS { ViewMode: FVM_AUTO.0 as u32, fFlags: (FWF_NOCLIENTEDGE.0 | FWF_SHOWSELALWAYS.0) as u32 };
            let mut all = RECT::default();
            GetClientRect(frame, &mut all)?;
            browser.Initialize(frame, &all, Some(&how))?;
            let tab = Rc::new(Self {
                frame,
                browser,
                cookie: Cell::new(0),
                title: Default::default(),
                path: Default::default(),
                crumbs: Default::default(),
                history: Default::default(),
                at: Cell::new(0),
                going: Cell::new(None),
            });
            let watcher: IExplorerBrowserEvents = Watcher { frame: frame.0 as isize, tell }.into();
            tab.cookie.set(tab.browser.Advise(&watcher)?);
            Ok(tab)
        }
    }

    pub fn close(&self) {
        unsafe {
            let _ = self.browser.Unadvise(self.cookie.get());
            let _ = self.browser.Destroy();
            let _ = DestroyWindow(self.frame);
        }
    }

    pub fn resize(&self) {
        unsafe {
            let mut all = RECT::default();
            let _ = GetClientRect(self.frame, &mut all);
            let _ = self.browser.SetRect(None, all);
        }
    }

    pub fn go(&self, item: &IShellItem) -> bool {
        unsafe { self.browser.BrowseToObject(item, SBSP_ABSOLUTE).is_ok() }
    }

    pub fn failed(&self) {
        self.going.set(None);
    }

    pub fn arrived(&self, item: IShellItem) {
        let name = |i: &IShellItem| unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().and_then(|t| win::take(t)) };
        let path = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH).ok().and_then(|t| win::take(t)) };
        *self.title.borrow_mut() = name(&item).unwrap_or_default();
        *self.path.borrow_mut() = path.unwrap_or_default();
        let mut crumbs = Vec::new();
        let mut next = Some(item.clone());
        while let Some(here) = next {
            next = unsafe { here.GetParent().ok() };
            // The outermost folder is the desktop, which everything is in.
            if next.is_some() || crumbs.is_empty() {
                crumbs.push((name(&here).unwrap_or_default(), here));
            }
        }
        crumbs.reverse();
        *self.crumbs.borrow_mut() = crumbs;
        let mut history = self.history.borrow_mut();
        match self.going.take() {
            Some(at) => self.at.set(at),
            None => {
                let keep = if history.is_empty() { 0 } else { self.at.get() + 1 };
                history.truncate(keep);
                history.push(item);
                self.at.set(history.len() - 1);
            }
        }
    }

    pub fn can_go(&self, by: isize) -> bool {
        self.at.get().checked_add_signed(by).is_some_and(|i| i < self.history.borrow().len())
    }

    /// -1 is back, 1 is forward.
    pub fn travel(&self, by: isize) {
        if !self.can_go(by) {
            return;
        }
        let at = self.at.get().wrapping_add_signed(by);
        let item = self.history.borrow()[at].clone();
        self.going.set(Some(at));
        if !self.go(&item) {
            self.going.set(None);
        }
    }

    pub fn up(&self) {
        let above = self.crumbs.borrow().iter().rev().nth(1).map(|c| c.1.clone());
        if let Some(above) = above {
            self.go(&above);
        }
    }

    pub fn has_parent(&self) -> bool {
        self.crumbs.borrow().len() > 1
    }

    pub fn here(&self) -> Option<IShellItem> {
        self.crumbs.borrow().last().map(|c| c.1.clone())
    }

    pub fn view(&self) -> Option<IFolderView2> {
        unsafe { self.browser.GetCurrentView().ok() }
    }

    pub fn focus(&self) {
        unsafe {
            if let Ok(view) = self.browser.GetCurrentView::<IShellView>() {
                let _ = view.UIActivate(SVUIA_ACTIVATE_FOCUS.0 as u32);
            }
        }
    }

    /// Lets the list handle its own keys: F2, Delete, Ctrl+C and so on.
    pub fn takes_key(&self, message: &MSG) -> bool {
        let Ok(input) = self.browser.cast::<IInputObject>() else { return false };
        // The usual wrapper cannot tell "handled" from "not handled".
        unsafe { (Interface::vtable(&input).TranslateAcceleratorIO)(Interface::as_raw(&input), message) == S_OK }
    }

    pub fn new_folder(&self) -> Option<std::path::PathBuf> {
        let folder = std::path::PathBuf::from(self.path.borrow().as_str());
        if folder.as_os_str().is_empty() {
            return None;
        }
        let new = folder.join(sotaui_core::address::free_name("New folder", |n| folder.join(n).exists()));
        let wide = win::wide(new.to_str()?);
        // Tells other explorer windows about it too, and shows a message if it is not allowed.
        let done = unsafe { SHCreateDirectoryExW(Some(self.frame), PCWSTR(wide.as_ptr()), None) };
        (done == 0).then_some(new)
    }

    /// Selects a file and lets the user type a new name for it.
    pub fn rename(&self, path: &std::path::Path) -> Option<()> {
        self.pick(path, SVSI_EDIT.0)
    }

    fn pick(&self, path: &std::path::Path, more: i32) -> Option<()> {
        let wide = win::wide(path.to_str()?);
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
            let list = SHGetIDListFromObject(&item).ok()?;
            let view: Result<IShellView> = self.browser.GetCurrentView();
            let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0 | more;
            let done = view.and_then(|v| v.SelectItem(ILFindLastID(list), how as u32));
            CoTaskMemFree(Some(list as _));
            done.ok()
        }
    }

    /// Dark colours for the list. The colours come last, because a new theme brings its own.
    pub fn darken(&self) {
        unsafe {
            let _ = EnumChildWindows(Some(self.frame), Some(dark_window), LPARAM(0));
            if let Ok(looks) = self.browser.GetCurrentView::<IVisualProperties>() {
                let _ = looks.SetColor(VPCF_BACKGROUND, BACK);
                let _ = looks.SetColor(VPCF_TEXT, TEXT);
                let _ = looks.SetColor(VPCF_SUBTEXT, TEXT_SOFT);
                let _ = looks.SetColor(VPCF_SORTCOLUMN, BACK);
            }
        }
    }

    /// Selects a file, without a name field.
    pub fn select(&self, path: &std::path::Path) -> bool {
        self.pick(path, 0).is_some()
    }
}

unsafe extern "system" fn dark_window(hwnd: HWND, _: LPARAM) -> BOOL {
    let class = win::class_name(hwnd);
    unsafe {
        allow_dark(hwnd);
        match class.as_str() {
            "SysHeader32" => _ = SetWindowTheme(hwnd, w!("DarkMode_ItemsView"), PCWSTR::null()),
            "SysListView32" => super::menu::take_over(hwnd),
            "ScrollBar" | "SysTreeView32" => _ = SetWindowTheme(hwnd, w!("DarkMode_Explorer"), PCWSTR::null()),
            "Edit" => _ = SetWindowTheme(hwnd, w!("DarkMode_CFD"), PCWSTR::null()),
            // The list itself keeps its theme: with another name it loses the look of selected
            // files. Being allowed to be dark, it picks the dark version of its own theme.
            "DirectUIHWND" | "SHELLDLL_DefView" | "CtrlNotifySink" => {
                SendMessageW(hwnd, WM_THEMECHANGED, None, None);
                super::menu::take_over(hwnd);
            }
            _ => {}
        }
    }
    true.into()
}

/// Windows has no official way for a desktop program to ask for dark menus, scroll bars and
/// lists. These functions have no names, only numbers; Notepad++ and many others use the same
/// ones. When they are missing, everything still works, only lighter.
fn hidden_function(number: usize) -> Option<unsafe extern "system" fn() -> isize> {
    if cfg!(debug_assertions) && win::is_wine() {
        return None;
    }
    unsafe { GetProcAddress(win::system_library(w!("uxtheme.dll")).ok()?, PCSTR(number as *const u8)) }
}

/// Before any window is made.
pub fn prefer_dark() {
    const FORCE_DARK: i32 = 2;
    if let Some(set_preferred_app_mode) = hidden_function(135) {
        unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32) -> i32>(
                set_preferred_app_mode,
            )(FORCE_DARK);
        }
    }
    if let Some(flush_menu_themes) = hidden_function(136) {
        unsafe {
            flush_menu_themes();
        }
    }
}

pub fn allow_dark(hwnd: HWND) {
    if let Some(allow_dark_mode_for_window) = hidden_function(133) {
        unsafe {
            let _ = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(HWND, BOOL) -> BOOL>(
                allow_dark_mode_for_window,
            )(hwnd, true.into());
        }
    }
}
