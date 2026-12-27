//! What Windows and other programs offer for files and folders, shown in our own menu.
//!
//! Every program can add entries to the right-click menu of files. Windows collects them in a
//! menu of its own (`IContextMenu`). Here that menu is read and never shown; `popup.rs` shows it.

use crate::apps;
use crate::paint::{Painter, Surface};
use crate::popup::{self, Drawn, Entry, Menu, More, Sign};
use crate::win;
use sotaui_core::glass::Image;
use sotaui_core::{icon, menu, symbols};
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Numbers up to this one belong to Windows' menu; ours come after it.
const LAST: u32 = 0x6fff;
pub const OURS: u32 = 0x7000;

pub struct Ask {
    pub menu: IContextMenu,
    pub owner: HWND,
    pub at: POINT,
    /// The menu is for an empty place in a folder, not for files.
    pub empty_place: bool,
    /// The path of that folder, if it has one.
    pub folder: String,
    /// Our own entries, with numbers from `OURS` on. They come after the first one.
    pub more: Vec<Option<Entry>>,
    /// More of them, for the end of the menu.
    pub end: Vec<Option<Entry>>,
    /// Verbs that make no sense where this menu is.
    pub hide: &'static [&'static str],
    /// The menu belongs to a window of another program.
    pub keyboard: bool,
    /// Told before and after something is done, which can take as long as copying files.
    pub working: fn(bool),
}

#[derive(Debug, PartialEq)]
pub enum Answer {
    Closed,
    /// One of our own entries.
    Ours(u32),
    /// Something that only the list of files can do, like "rename".
    Verb(String),
    Done,
}

struct Reader<'a> {
    menu: &'a IContextMenu,
    /// An entry that only its program knows how to draw. Then Windows has to show the menu.
    strange: Cell<bool>,
}

/// A menu that is filled and only has to be shown. Filling it takes the most time, because every
/// program that adds something is asked for it.
pub struct Ready {
    ask: Ask,
    handle: HMENU,
    /// `None` if this menu cannot be shown by us.
    content: Option<Menu>,
    drawn: Option<Drawn>,
}

impl Drop for Ready {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.handle);
        }
    }
}

pub fn prepare(ask: Ask) -> Option<Ready> {
    let mut ready = Ready { handle: unsafe { CreatePopupMenu() }.ok()?, ask, content: None, drawn: None };
    let ask = &ready.ask;
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
    let mut flags = CMF_NORMAL | CMF_EXPLORE;
    if !ask.empty_place {
        flags |= CMF_CANRENAME | CMF_ITEMMENU;
    }
    if held(VK_SHIFT) {
        flags |= CMF_EXTENDEDVERBS;
    }
    if unsafe { ask.menu.QueryContextMenu(ready.handle, 0, 1, LAST, flags) }.is_ok() {
        let reader = Reader { menu: &ask.menu, strange: Cell::new(false) };
        let content = arrange(reader.read(ready.handle, 0), &reader, ask);
        // On the desktop there is no other menu to go back to, so there such entries are left out.
        let possible = ask.keyboard || !reader.strange.get();
        ready.content = possible.then_some(content);
    }
    Some(ready)
}

impl Ready {
    /// Draws the menu ahead of time, for this place.
    pub fn draw(mut self, painter: &Painter, at: POINT) -> Self {
        if let Some(content) = &self.content {
            self.drawn = popup::draw(painter, content.clone(), at, self.ask.keyboard);
        }
        self
    }

    /// Shows the menu and does what was chosen, except for the verbs in `keep`. `None` if this
    /// menu cannot be shown by us.
    pub fn show(mut self, painter: &Painter, at: POINT, keep: &[&str]) -> Option<Answer> {
        self.ask.at = at;
        let content = self.content.take()?;
        let ask = &self.ask;
        let reader = Reader { menu: &ask.menu, strange: Cell::new(false) };
        let fill = |menu, index| reader.read(menu, index);
        let id = match self.drawn.take().filter(|d| d.fits(at)) {
            Some(drawn) => popup::open_drawn(painter, drawn, &fill),
            None => popup::open(painter, content, ask.at, ask.keyboard, &fill),
        };
        let Some(id) = id else { return Some(Answer::Closed) };
        if id >= OURS {
            return Some(Answer::Ours(id));
        }
        let verb = reader.verb(id).to_lowercase();
        if keep.contains(&verb.as_str()) {
            return Some(Answer::Verb(verb));
        }
        (ask.working)(true);
        invoke(ask, id);
        (ask.working)(false);
        Some(Answer::Done)
    }
}

pub fn show(painter: &Painter, ask: Ask, keep: &[&str]) -> Option<Answer> {
    let at = ask.at;
    prepare(ask)?.show(painter, at, keep)
}

/// The programs that add entries are loaded when they are asked for the first time, which takes
/// a while. This does it ahead of time. They stay loaded as long as the result is kept.
pub fn warm_up() -> Vec<IContextMenu> {
    unsafe {
        let desktop = SHGetDesktopFolder().and_then(|d| d.CreateViewObject::<IContextMenu>(HWND::default()));
        let menu_of = |path: std::path::PathBuf| {
            let path = win::wide(path.to_str()?);
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
            item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject).ok()
        };
        // One for an empty place, a folder and a file: they have different entries.
        let folder = win::known_folder(&FOLDERID_Documents).and_then(menu_of);
        let file = std::env::current_exe().ok().and_then(menu_of);
        let menus: Vec<_> = [desktop.ok(), folder, file].into_iter().flatten().collect();
        for menu in &menus {
            if let Ok(handle) = CreatePopupMenu() {
                let _ = menu.QueryContextMenu(handle, 0, 1, LAST, CMF_NORMAL | CMF_EXPLORE);
                let _ = DestroyMenu(handle);
            }
        }
        menus
    }
}

/// Does one thing from this menu without showing it.
pub fn run(menu: &IContextMenu, owner: HWND, folder: &str, verb: &str) -> Result<()> {
    let (short, wide, folder) = (std::ffi::CString::new(verb).unwrap_or_default(), win::wide(verb), win::wide(folder));
    unsafe {
        let handle = CreatePopupMenu()?;
        // A menu knows its verbs only after it was filled.
        let done = menu.QueryContextMenu(handle, 0, 1, LAST, CMF_NORMAL | CMF_EXPLORE).ok().and_then(|_| {
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: SEE_MASK_UNICODE,
                hwnd: owner,
                lpVerb: PCSTR(short.as_ptr() as _),
                lpVerbW: PCWSTR(wide.as_ptr()),
                lpDirectoryW: if folder.len() < 2 { PCWSTR::null() } else { PCWSTR(folder.as_ptr()) },
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            menu.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO)
        });
        let _ = DestroyMenu(handle);
        done
    }
}

fn invoke(ask: &Ask, id: u32) {
    let folder = win::wide(&ask.folder);
    // A few old programs only look at this one.
    let old = std::ffi::CString::new(ask.folder.as_str()).ok().filter(|f| ask.folder.is_ascii() && !f.is_empty());
    let held = |k: VIRTUAL_KEY, flag| if unsafe { GetAsyncKeyState(k.0 as i32) } < 0 { flag } else { 0 };
    // Windows takes the number of an entry in place of a text.
    let number = (id - 1) as usize;
    let info = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: SEE_MASK_UNICODE
            | CMIC_MASK_PTINVOKE
            | held(VK_SHIFT, CMIC_MASK_SHIFT_DOWN)
            | held(VK_CONTROL, CMIC_MASK_CONTROL_DOWN),
        hwnd: ask.owner,
        lpVerb: PCSTR(number as _),
        lpVerbW: PCWSTR(number as _),
        lpDirectory: old.as_ref().map_or(PCSTR::null(), |f| PCSTR(f.as_ptr() as _)),
        lpDirectoryW: if ask.folder.is_empty() { PCWSTR::null() } else { PCWSTR(folder.as_ptr()) },
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: ask.at,
        ..Default::default()
    };
    unsafe {
        // Windows shows a message itself if something is not possible.
        let _ = ask.menu.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO);
    }
}

/// Puts the entries in order: buttons at the top, rare things into a menu of their own.
fn arrange(entries: Vec<Option<Entry>>, reader: &Reader, ask: &Ask) -> Menu {
    let mut buttons: Vec<(usize, Entry)> = Vec::new();
    let mut rows: Vec<Option<Entry>> = Vec::new();
    let mut rare: Vec<Option<Entry>> = Vec::new();
    let mut last = Vec::new();
    for entry in entries {
        let Some(mut entry) = entry else {
            rows.push(None);
            continue;
        };
        let more = !matches!(entry.more, More::Nothing);
        let verb = if more { String::new() } else { reader.verb(entry.id).to_lowercase() };
        if ask.hide.contains(&verb.as_str()) {
            continue;
        }
        if let (Sign::None, Some(symbol)) = (&entry.sign, symbol_for(&verb)) {
            entry.sign = Sign::Symbol(symbol);
        }
        let quick = menu::QUICK.iter().position(|q| *q == verb);
        if let (Some(place), false) = (quick, ask.empty_place) {
            // In the row, all of them look alike.
            entry.sign = symbol_for(&verb).map_or(Sign::None, Sign::Symbol);
            buttons.push((place, entry));
        } else if verb == "properties" {
            last.push(Some(entry));
        } else if menu::is_rare(&verb) {
            rare.push(Some(entry));
        } else {
            rows.push(Some(entry));
        }
    }
    buttons.sort_by_key(|b| b.0);
    let mut buttons: Vec<Entry> = buttons.into_iter().map(|b| b.1).collect();
    if buttons.len() < 3 {
        rows.push(None);
        rows.extend(buttons.drain(..).map(Some));
    }
    let mut entries = menu::tidy(rows);
    if !ask.more.is_empty() {
        let after = if ask.empty_place { 0 } else { entries.len().min(1) };
        entries.splice(after..after, ask.more.iter().cloned());
    }
    entries.push(None);
    match rare.len() {
        0 => {}
        1 => entries.append(&mut rare),
        _ => entries.push(Some(Entry {
            id: OURS,
            text: "More".into(),
            sign: Sign::Symbol(symbols::MORE),
            more: More::Here(rare),
            ..Default::default()
        })),
    }
    entries.append(&mut last);
    entries.push(None);
    entries.extend(ask.end.iter().cloned());
    Menu { buttons, entries: menu::tidy(entries) }
}

fn symbol_for(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "open" | "opennewwindow" | "opennewtab" | "explore" => symbols::OPEN,
        "cut" => symbols::CUT,
        "copy" => symbols::COPY,
        "paste" => symbols::PASTE,
        "rename" => symbols::PENCIL,
        "delete" | "empty" => symbols::TRASH,
        "properties" => symbols::INFO,
        "refresh" => symbols::REFRESH,
        "print" => symbols::PRINT,
        "edit" => symbols::PENCIL,
        "undo" | "undelete" => symbols::UNDO,
        "runas" => symbols::SHIELD,
        "powershell" | "cmd" => symbols::TERMINAL,
        "personalize" => symbols::BRUSH,
        "display" => symbols::SCREENS,
        "find" => symbols::SEARCH,
        _ => return None,
    })
}

impl Reader<'_> {
    /// Passes a message on to the programs that fill or draw parts of this menu.
    fn tell(&self, message: u32, w: WPARAM, l: LPARAM) -> bool {
        unsafe {
            if let Ok(menu) = self.menu.cast::<IContextMenu3>() {
                let mut answer = LRESULT(0);
                return menu.HandleMenuMsg2(message, w, l, Some(&mut answer)).is_ok();
            }
            self.menu.cast::<IContextMenu2>().is_ok_and(|m| m.HandleMenuMsg(message, w, l).is_ok())
        }
    }

    /// The name of an entry that is the same in every language, or nothing.
    fn verb(&self, id: u32) -> String {
        let mut text = [0u16; 260];
        unsafe {
            let place = PSTR(text.as_mut_ptr() as _);
            if id == 0 || id > LAST || self.menu.GetCommandString((id - 1) as usize, GCS_VERBW, None, place, 259).is_err() {
                return String::new();
            }
        }
        win::text(&text)
    }

    fn read(&self, menu: HMENU, index: u32) -> Vec<Option<Entry>> {
        self.tell(WM_INITMENUPOPUP, WPARAM(menu.0 as usize), LPARAM(index as isize));
        let count = unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
        menu::tidy((0..count).filter_map(|i| self.entry(menu, i)).collect())
    }

    /// The outer `None` leaves the entry out, the inner one is a line.
    fn entry(&self, menu: HMENU, index: u32) -> Option<Option<Entry>> {
        let mut raw = [0u16; 512];
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP | MIIM_DATA | MIIM_CHECKMARKS,
            dwTypeData: PWSTR(raw.as_mut_ptr()),
            cch: raw.len() as u32,
            ..Default::default()
        };
        unsafe { GetMenuItemInfoW(menu, index, true, &mut info) }.ok()?;
        if info.fType.0 & MFT_SEPARATOR.0 != 0 {
            return Some(None);
        }
        let label = menu::label(&win::text(&raw));
        if label.text.is_empty() {
            if info.fType.0 & MFT_OWNERDRAW.0 != 0 {
                self.strange.set(true);
            }
            return None;
        }
        let checked = info.fState.0 & MFS_CHECKED.0 != 0;
        let image = match info.hbmpItem.0 as isize {
            0 if checked || info.hbmpUnchecked.is_invalid() => None,
            0 => apps::read_bitmap(info.hbmpUnchecked),
            -1 => self.drawn(menu, &info),
            // Small numbers stand for the signs on old window buttons.
            1..=11 => None,
            _ => apps::read_bitmap(info.hbmpItem),
        };
        let sign = image.map_or(Sign::None, |mut image| {
            icon::normalize_alpha(&mut image);
            menu::readable(&mut image);
            Sign::Image(image)
        });
        Some(Some(Entry {
            id: info.wID,
            text: label.text,
            keys: label.keys,
            letter: label.letter,
            sign,
            off: info.fState.0 & MFS_DISABLED.0 != 0,
            checked,
            main: info.fState.0 & MFS_DEFAULT.0 != 0,
            more: if info.hSubMenu.is_invalid() { More::Nothing } else { More::Windows(info.hSubMenu, index) },
        }))
    }

    /// Some programs draw their symbol themselves, at the moment it is needed.
    fn drawn(&self, menu: HMENU, info: &MENUITEMINFOW) -> Option<Image> {
        let mut size = MEASUREITEMSTRUCT { CtlType: ODT_MENU, itemID: info.wID, itemData: info.dwItemData, ..Default::default() };
        self.tell(WM_MEASUREITEM, WPARAM(0), LPARAM(&mut size as *mut _ as isize));
        let (w, h) = (size.itemWidth.clamp(16, 64) as i32, size.itemHeight.clamp(16, 64) as i32);
        // Some draw to the left of their place, where old menus had a column for symbols.
        const LEFT: i32 = 24;
        let draw = |ground: GET_STOCK_OBJECT_FLAGS| unsafe {
            let mut surface = Surface::new(LEFT + w, h).ok()?;
            let all = RECT { left: 0, top: 0, right: LEFT + w, bottom: h };
            FillRect(surface.dc(), &all, HBRUSH(GetStockObject(ground).0));
            let mut order = DRAWITEMSTRUCT {
                CtlType: ODT_MENU,
                itemID: info.wID,
                itemAction: ODA_DRAWENTIRE,
                hwndItem: HWND(menu.0),
                hDC: surface.dc(),
                rcItem: RECT { left: LEFT, ..all },
                itemData: info.dwItemData,
                ..Default::default()
            };
            self.tell(WM_DRAWITEM, WPARAM(0), LPARAM(&mut order as *mut _ as isize));
            surface.image()
        };
        menu::crop(&menu::cut_out(&draw(BLACK_BRUSH)?, &draw(WHITE_BRUSH)?))
    }
}
