//! The right-click menus of the file explorer.
//!
//! They are ours (`popup.rs`), with everything Windows and other programs add to them. A few
//! others still come from Windows, for example after dragging with the right button. Those only
//! get a new frame here, because Windows draws a light line around dark menus.

use super::look::Do;
use super::tab::allow_dark;
use super::{Files, files, item};
use crate::popup::{self, Entry, Menu, Sign};
use crate::shell_menu::{self, Answer, Ask, OURS, Ready};
use crate::win;
use sotaui_core::symbols;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Ole::IObjectWithSite;
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// The colour of dark menus in Windows 11.
const MENU: COLORREF = COLORREF(0x002c_2c2c);

/// From now on, every menu that opens in this thread gets a new frame.
pub fn watch() {
    unsafe {
        let _ = SetWindowsHookExW(WH_CBT, Some(created), None, GetCurrentThreadId());
    }
}

unsafe extern "system" fn created(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let window = HWND(w.0 as _);
    // The class of every menu has this number for a name.
    if code == HCBT_CREATEWND as i32 && win::class_name(window) == "#32768" {
        unsafe {
            let _ = SetWindowSubclass(window, Some(procedure), 1, 0);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

unsafe extern "system" fn procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let answer = DefSubclassProc(hwnd, id, w, l);
        match id {
            WM_CREATE => {
                allow_dark(hwnd);
                let on = 1u32;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
                let none: u32 = DWMWA_COLOR_NONE;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
            }
            WM_NCPAINT => {
                let dc = GetWindowDC(Some(hwnd));
                cover_frame(hwnd, dc);
                ReleaseDC(Some(hwnd), dc);
            }
            // The menu fades in, and is drawn into a picture for that.
            WM_PRINT => cover_frame(hwnd, HDC(w.0 as _)),
            _ => {}
        }
        answer
    }
}

/// Paints the frame in the colour the menu has right next to it.
unsafe fn cover_frame(hwnd: HWND, dc: HDC) {
    unsafe {
        let (mut all, mut inside) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(hwnd, &mut all);
        let _ = GetClientRect(hwnd, &mut inside);
        let mut corner = POINT::default();
        let _ = ClientToScreen(hwnd, &mut corner);
        let (left, top) = (corner.x - all.left, corner.y - all.top);
        let whole = RECT { left: 0, top: 0, right: all.right - all.left, bottom: all.bottom - all.top };
        if left <= 0 && top <= 0 {
            return;
        }
        // The outermost line is the light one; what is behind it already has the right colour.
        let seen = if left > 1 { GetPixel(dc, left - 1, whole.bottom / 2) } else { COLORREF(CLR_INVALID) };
        let color = if seen.0 == CLR_INVALID { MENU } else { seen };
        let brush = CreateSolidBrush(color);
        for i in 0..left.max(top).min(8) {
            // Rings from the outside to the inside, but never over the entries.
            let ring = RECT { left: i, top: i, right: whole.right - i, bottom: whole.bottom - i };
            if i < left && i < top {
                FrameRect(dc, &ring, brush);
            }
        }
        let _ = DeleteObject(brush.into());
    }
}

/// A menu that was filled while the mouse button was still down.
pub struct Prepared {
    ready: Ready,
    /// The selected folder, for "Open in new tab".
    folder: Option<IShellItem>,
    /// What was selected then. Only for the same files is the menu of use.
    chosen: Option<(i32, i32)>,
}

/// How many files are selected, and the first one of them.
fn chosen(view: &IFolderView2) -> Option<(i32, i32)> {
    unsafe {
        let count = view.ItemCount(SVGIO_SELECTION).ok()?;
        Some((count, if count > 0 { view.GetSelectedItem(-1).ok()? } else { -1 }))
    }
}

/// Lets the list of files show our menu instead of its own.
pub fn take_over(list: HWND) {
    unsafe {
        let _ = SetWindowSubclass(list, Some(list_procedure), 2, 0);
    }
}

unsafe extern "system" fn list_procedure(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if id == WM_RBUTTONDOWN
        && let Some(files) = files()
    {
        files.prepared.set(None);
        // Arrives after the list has selected the file under the mouse.
        unsafe {
            let _ = PostMessageW(Some(files.window), super::WM_PREPARE, WPARAM(0), LPARAM(0));
        }
    }
    // The menu of the column titles stays with Windows: it chooses the columns.
    if id == WM_CONTEXTMENU && win::class_name(HWND(w.0 as _)) != "SysHeader32" && files().is_some_and(|f| f.list_menu(hwnd, l)) {
        return LRESULT(0);
    }
    unsafe { DefSubclassProc(hwnd, id, w, l) }
}

fn own(number: u32, text: &str, symbol: Option<&'static str>) -> Option<Entry> {
    Some(Entry { id: OURS + number, text: text.into(), sign: symbol.map_or(Sign::None, Sign::Symbol), ..Default::default() })
}

fn nothing(_: HMENU, _: u32) -> Vec<Option<Entry>> {
    vec![]
}

impl Files {
    /// The menu for the selected files, or for the folder itself.
    fn list_menu(&self, list: HWND, place: LPARAM) -> bool {
        let Some(view) = self.tab().and_then(|t| t.view()) else { return false };
        let by_mouse = place.0 != -1;
        let mut at = POINT { x: (place.0 & 0xffff) as i16 as i32, y: (place.0 >> 16 & 0xffff) as i16 as i32 };
        if !by_mouse {
            // Opened with the keyboard: next to the file.
            unsafe {
                let below = view.GetFocusedItem().and_then(|i| view.Item(i));
                let near = below.and_then(|i| {
                    let at = view.GetItemPosition(i);
                    CoTaskMemFree(Some(i as _));
                    at
                });
                let near = near.unwrap_or_default();
                at = POINT { x: near.x + 40, y: near.y + 20 };
                let _ = ClientToScreen(list, &mut at);
            }
        }
        let early = self.prepared.take().filter(|p| by_mouse && p.chosen.is_some() && p.chosen == chosen(&view));
        let Some(menu) = early.or_else(|| self.prepare(&view)) else { return false };
        match menu.ready.show(&self.painter, at, &["rename"]) {
            None => return false,
            Some(Answer::Ours(_)) => self.open_tab(menu.folder),
            Some(Answer::Verb(_)) => _ = unsafe { view.DoRename() },
            Some(_) => {}
        }
        true
    }

    fn prepare(&self, view: &IFolderView2) -> Option<Prepared> {
        unsafe {
            let count = view.ItemCount(SVGIO_SELECTION).unwrap_or(0);
            let shell_view = view.cast::<IShellView>().ok()?;
            let selected = if count > 0 { shell_view.GetItemObject::<IContextMenu>(SVGIO_SELECTION).ok() } else { None };
            let empty_place = selected.is_none();
            let menu = selected.or_else(|| shell_view.GetItemObject(SVGIO_BACKGROUND).ok())?;
            // Tells the menu which window it is for, so folders open right here.
            if let Ok(menu) = menu.cast::<IObjectWithSite>() {
                let _ = menu.SetSite(view);
            }
            let folder = if count == 1 { self.chosen_folder(view) } else { None };
            let more = if folder.is_some() { vec![own(1, "Open in new tab", Some(symbols::PLUS))] } else { vec![] };
            let ready = shell_menu::prepare(Ask {
                menu,
                owner: self.window,
                at: POINT::default(),
                empty_place,
                folder: self.tab()?.path.borrow().clone(),
                more,
                end: vec![],
                hide: &[],
                keyboard: false,
                working: |_| {},
            })?;
            Some(Prepared { ready, folder, chosen: chosen(view) })
        }
    }

    /// The right button is down. The menu opens when it is let go, so there is a moment to fill it.
    pub(super) fn prepare_menu(&self) {
        if let Some(view) = self.tab().and_then(|t| t.view()) {
            let mut at = POINT::default();
            let _ = unsafe { GetCursorPos(&mut at) };
            let prepared = self.prepare(&view);
            self.prepared.set(prepared.map(|p| Prepared { ready: p.ready.draw(&self.painter, at), ..p }));
        }
    }

    /// The selected item, if it is a folder.
    fn chosen_folder(&self, view: &IFolderView2) -> Option<IShellItem> {
        unsafe {
            let item = view.GetSelection(false).ok()?.GetItemAt(0).ok()?;
            let is = item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).ok()?;
            // Windows also counts zip files as folders.
            (is.0 & SFGAO_FOLDER.0 != 0 && is.0 & SFGAO_STREAM.0 == 0).then_some(item)
        }
    }

    /// The right mouse button on something outside of the list.
    pub(super) fn own_menu(&self, action: Do, x: i32, y: i32) {
        let mut at = POINT { x, y };
        unsafe {
            let _ = ClientToScreen(self.window, &mut at);
        }
        let folder = match action {
            Do::Place(i) | Do::Unfold(i) => self.rows.borrow().get(i).and_then(|r| item(&r.app.target)),
            Do::Crumb(i) => self.tab().and_then(|t| t.crumbs.borrow().get(i).map(|c| c.1.clone())),
            Do::Tab(i) | Do::CloseTab(i) => return self.tab_menu(i, at),
            _ => return,
        };
        let Some(folder) = folder else { return };
        let Ok(menu) = (unsafe { folder.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) }) else { return };
        let path = super::file_path(&folder).unwrap_or_default();
        let more = vec![own(1, "Open in new tab", Some(symbols::PLUS))];
        // There is no field for a new name here, and a folder that is only a place on the left
        // should not be deleted by accident.
        let hide = &["rename", "delete", "cut"];
        let ask = Ask {
            menu,
            owner: self.window,
            at,
            empty_place: false,
            folder: path,
            more,
            end: vec![],
            hide,
            keyboard: false,
            working: |_| {},
        };
        match shell_menu::show(&self.painter, ask, &["open"]) {
            Some(Answer::Ours(_)) => self.open_tab(Some(folder)),
            Some(Answer::Verb(verb)) if verb == "open" => {
                if let Some(tab) = self.tab() {
                    self.go(&tab, Some(folder), false);
                }
            }
            _ => {}
        }
    }

    fn tab_menu(&self, tab: usize, at: POINT) {
        let count = self.tabs.borrow().len();
        let off = |entry: Option<Entry>, off| entry.map(|e| Entry { off, ..e });
        let entries = vec![
            own(1, "New tab", Some(symbols::PLUS)),
            own(2, "Duplicate tab", Some(symbols::COPY)),
            None,
            own(3, "Close tab", Some(symbols::CROSS)),
            off(own(4, "Close other tabs", None), count < 2),
        ];
        match popup::open(&self.painter, Menu { buttons: vec![], entries }, at, false, &nothing).map(|id| id - OURS) {
            Some(1) => self.act(Do::NewTab, false),
            Some(2) => {
                let here = self.tabs.borrow().get(tab).and_then(|t| t.here());
                self.open_tab(here);
            }
            Some(3) => self.close_tab(tab),
            Some(4) => {
                for i in (0..count).rev().filter(|i| *i != tab) {
                    self.close_tab(i);
                }
            }
            _ => {}
        }
    }

    /// The menu of the title bar.
    pub(super) fn window_menu(&self, at: POINT) {
        let zoomed = unsafe { IsZoomed(self.window) }.as_bool();
        let size = if zoomed { "Restore" } else { "Maximize" };
        let entries = vec![own(1, "Minimize", None), own(2, size, None), None, own(3, "Close", Some(symbols::CROSS))];
        match popup::open(&self.painter, Menu { buttons: vec![], entries }, at, false, &nothing).map(|id| id - OURS) {
            Some(1) => self.act(Do::Minimize, false),
            Some(2) => self.act(Do::Maximize, false),
            Some(3) => self.act(Do::Close, false),
            _ => {}
        }
    }

    /// How the files are shown.
    pub(super) fn view_menu(&self, view: &IFolderView2) {
        let kinds = [
            ("Extra large icons", FVM_ICON, 256),
            ("Large icons", FVM_ICON, 96),
            ("Medium icons", FVM_ICON, 48),
            ("List", FVM_LIST, 16),
            ("Details", FVM_DETAILS, 16),
            ("Tiles", FVM_TILE, 48),
        ];
        unsafe {
            let (mut mode, mut size) = (FVM_AUTO, 0);
            let _ = view.GetViewModeAndIconSize(&mut mode, &mut size);
            let entry = |(i, (name, kind, large)): (usize, &(&str, FOLDERVIEWMODE, i32))| {
                let checked = *kind == mode && (*kind != FVM_ICON || *large == size);
                own(i as u32 + 1, name, None).map(|e| Entry { checked, ..e })
            };
            let entries = kinds.iter().enumerate().map(entry).collect();
            let button = self.parts.borrow().iter().find(|p| p.action == Some(Do::View)).map(|p| p.rect);
            let place = self.pixels(button.unwrap_or_default());
            let mut at = POINT { x: place.left, y: place.bottom + 6 };
            let _ = ClientToScreen(self.window, &mut at);
            let chosen = popup::open(&self.painter, Menu { buttons: vec![], entries }, at, false, &nothing);
            if let Some((_, kind, size)) = chosen.and_then(|id| kinds.get((id - OURS) as usize - 1)) {
                let _ = view.SetViewModeAndIconSize(*kind, *size);
            }
        }
    }
}
