//! Our right-click menu on the desktop.
//!
//! The desktop belongs to Windows' explorer, so its menu cannot simply be exchanged. A mouse hook
//! notices the right button there and keeps it from the explorer. The menu itself is shown by a
//! short-lived copy of this program (`sotaui.exe --desktop-menu`): it loads extensions of other
//! programs, and if one of them crashes, the taskbar must not go down with it.
//!
//! With Shift held, everything stays with Windows and its own menu opens.

use crate::files;
use crate::keys;
use crate::paint::Painter;
use crate::popup::{Entry, More, Sign};
use crate::selection;
use crate::shell_menu::{self, Answer, Ask, OURS};
use crate::win;
use sotaui_core::symbols;
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::{IObjectWithSite, OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

// ---------------------------------------------------------------- noticing the right button

/// The thread with the hook, or 0.
static LISTENER: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// The right button went down on the desktop, so letting go of it is ours too.
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// Starts or stops watching. A mouse hook sees every movement of the mouse, so there is none
/// while a game fills the screen, or if this menu is not wanted.
pub fn listen(on: bool) {
    let listener = LISTENER.load(Relaxed);
    if on == (listener != 0) {
        return;
    }
    if !on {
        LISTENER.store(0, Relaxed);
        unsafe {
            let _ = PostThreadMessageW(listener, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        return;
    }
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut message = MSG::default();
        // Makes sure that this thread can get messages before anybody sends one.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0);
        let _ = ready.send(if hook.is_ok() { GetCurrentThreadId() } else { 0 });
        let Ok(hook) = hook else { return };
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    });
    LISTENER.store(wait.recv().unwrap_or(0), Relaxed);
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        match w.0 as u32 {
            WM_RBUTTONDOWN => {
                let place = unsafe { (*(l.0 as *const MSLLHOOKSTRUCT)).pt };
                let ours = is_desktop(place) && !keys::is_down(VK_SHIFT);
                HELD.set(ours);
                if ours {
                    return LRESULT(1);
                }
            }
            WM_RBUTTONUP if HELD.replace(false) => {
                keys::tell(keys::DESKTOP_MENU);
                return LRESULT(1);
            }
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn is_desktop(place: POINT) -> bool {
    let window = unsafe { WindowFromPoint(place) };
    let class = win::class_name(window);
    // While a name is being typed there, its field has its own menu.
    ["SysListView32", "SHELLDLL_DefView", "Progman", "WorkerW"].contains(&class.as_str())
        && ["Progman", "WorkerW"].contains(&win::class_name(unsafe { GetAncestor(window, GA_ROOT) }).as_str())
}

/// Lets the short-lived copy show the menu where the mouse is.
pub fn open_menu() {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    let Ok(program) = std::env::current_exe() else { return };
    let started = std::process::Command::new(program).args(["--desktop-menu", &p.x.to_string(), &p.y.to_string()]).spawn();
    if let Ok(copy) = started {
        unsafe {
            let _ = AllowSetForegroundWindow(copy.id());
        }
    }
}

// ---------------------------------------------------------------- the menu, in its own process

const VIEW: u32 = OURS + 1;
const SORT: u32 = OURS + 10;
const ARRANGE: u32 = OURS + 20;
const GRID: u32 = OURS + 21;
const HIDE: u32 = OURS + 22;
const REFRESH: u32 = OURS + 23;
const DISPLAY: u32 = OURS + 24;
const PERSONALIZE: u32 = OURS + 25;

const SIZES: [(&str, i32); 3] = [("Large icons", 96), ("Medium icons", 48), ("Small icons", 32)];
const COLUMNS: [(&str, PROPERTYKEY); 4] =
    [("Name", PKEY_ItemNameDisplay), ("Size", PKEY_Size), ("Type", PKEY_ItemTypeText), ("Date modified", PKEY_DateModified)];

pub fn run(options: &[String]) -> Result<()> {
    let number = |i: usize| options.get(i).and_then(|o| o.parse().ok()).unwrap_or(0);
    let at = POINT { x: number(0), y: number(1) };
    unsafe {
        OleInitialize(None)?;
    }
    files::prefer_dark();
    crate::layer::register()?;
    let painter = Painter::new()?;
    show(&painter, at);
    // What was chosen may still be open, like a window with properties, or be copying files.
    win::linger(Duration::from_secs(2));
    win::keep_clipboard();
    unsafe {
        OleUninitialize();
    }
    Ok(())
}

fn show(painter: &Painter, at: POINT) -> Option<()> {
    let view = selection::desktop()?;
    let on_file = select_at(&view, at);
    let folder = win::known_folder(&FOLDERID_Desktop).and_then(|p| p.to_str().map(str::to_string)).unwrap_or_default();
    let menu = if on_file { menu_of_selected(&view) } else { None };
    let empty_place = menu.is_none();
    let menu = match menu {
        Some(menu) => menu,
        None => unsafe { SHGetDesktopFolder().ok()?.CreateViewObject::<IContextMenu>(HWND::default()).ok()? },
    };
    // Lets new files be named right after they were made.
    if let (true, Ok(menu)) = (empty_place, menu.cast::<IObjectWithSite>()) {
        unsafe {
            let _ = menu.SetSite(&view);
        }
    }
    let (more, end) = if empty_place { (own_entries(&view), settings()) } else { (vec![], vec![]) };
    let ask = Ask {
        menu,
        owner: HWND::default(),
        at,
        empty_place,
        folder: &folder,
        more,
        end,
        hide: &["display", "personalize", "refresh"],
        keyboard: true,
    };
    match shell_menu::show(painter, ask, &["rename"])? {
        Answer::Verb(_) => unsafe { view.DoRename().ok()? },
        Answer::Ours(id) => act(&view, id)?,
        _ => {}
    }
    Some(())
}

/// Selects the file at this place, the way the right mouse button does. Returns whether there is
/// one.
fn select_at(view: &IFolderView2, at: POINT) -> bool {
    unsafe {
        let (mut found, mut child) = (None, VARIANT::default());
        let _ = AccessibleObjectFromPoint(at, &mut found, &mut child);
        // The list counts its files from 1; 0 is the list itself.
        let number = whole_number(&child);
        let Some(list) = found.filter(|_| number > 0) else {
            if let Ok(view) = view.cast::<IShellView>() {
                let _ = view.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32);
            }
            return false;
        };
        let state = list.get_accState(&child).map_or(0, |s| whole_number(&s)) as u32;
        // With several files selected, the menu is for all of them.
        if state & STATE_SYSTEM_SELECTED == 0 {
            let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0;
            let _ = view.SelectItem(number - 1, how as u32);
        }
        true
    }
}

fn whole_number(value: &VARIANT) -> i32 {
    // `i32::try_from` would do the same with a function that Wine does not have.
    unsafe {
        let inside = &value.Anonymous.Anonymous;
        if inside.vt == VT_I4 { inside.Anonymous.lVal } else { 0 }
    }
}

/// The menu for the selected files. It has to be made in this process, so only the addresses of
/// the files are taken over from the explorer.
fn menu_of_selected(view: &IFolderView2) -> Option<IContextMenu> {
    unsafe {
        let all = view.GetSelection(false).ok()?;
        let count = all.GetCount().ok()?;
        let lists: Vec<*mut ITEMIDLIST> =
            (0..count).filter_map(|i| SHGetIDListFromObject(&all.GetItemAt(i).ok()?).ok()).collect();
        let addresses: Vec<*const ITEMIDLIST> = lists.iter().map(|l| *l as _).collect();
        let menu = if addresses.is_empty() {
            None
        } else {
            let items = SHCreateShellItemArrayFromIDLists(&addresses).ok();
            items.and_then(|i| i.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject).ok())
        };
        lists.iter().for_each(|l| CoTaskMemFree(Some(*l as _)));
        menu
    }
}

fn entry(id: u32, text: &str, symbol: Option<&'static str>, checked: bool) -> Option<Entry> {
    let sign = symbol.map_or(Sign::None, Sign::Symbol);
    Some(Entry { id, text: text.into(), sign, checked, ..Default::default() })
}

fn has(view: &IFolderView2, flag: FOLDERFLAGS) -> bool {
    unsafe { view.GetCurrentFolderFlags() }.unwrap_or(0) & flag.0 as u32 != 0
}

/// How the icons are shown. Only the explorer's own menu has these.
fn own_entries(view: &IFolderView2) -> Vec<Option<Entry>> {
    let (mut mode, mut size) = (FVM_AUTO, 0);
    let mut sorted = [SORTCOLUMN::default()];
    unsafe {
        let _ = view.GetViewModeAndIconSize(&mut mode, &mut size);
        let _ = view.GetSortColumns(&mut sorted);
    }
    let sizes = SIZES.iter().enumerate().map(|(i, (name, s))| entry(VIEW + i as u32, name, None, *s == size));
    let mut looks: Vec<Option<Entry>> = sizes.collect();
    looks.extend([
        None,
        entry(ARRANGE, "Auto arrange icons", None, has(view, FWF_AUTOARRANGE)),
        entry(GRID, "Align icons to grid", None, has(view, FWF_SNAPTOGRID)),
        None,
        entry(HIDE, "Show icons", None, !has(view, FWF_NOICONS)),
    ]);
    let columns = COLUMNS.iter().enumerate();
    let columns = columns.map(|(i, (name, key))| entry(SORT + i as u32, name, None, *key == sorted[0].propkey)).collect();
    let with = |e: Option<Entry>, more| e.map(|e| Entry { more: More::Here(more), ..e });
    vec![
        with(entry(OURS, "View", Some(symbols::GRID), false), looks),
        with(entry(OURS, "Sort by", Some(symbols::SORT), false), columns),
        entry(REFRESH, "Refresh", Some(symbols::REFRESH), false),
        None,
    ]
}

fn settings() -> Vec<Option<Entry>> {
    vec![
        entry(DISPLAY, "Display settings", Some(symbols::SCREENS), false),
        entry(PERSONALIZE, "Personalize", Some(symbols::BRUSH), false),
    ]
}

fn act(view: &IFolderView2, id: u32) -> Option<()> {
    let flip = |flag: FOLDERFLAGS| {
        let now = if has(view, flag) { 0 } else { flag.0 as u32 };
        unsafe { view.SetCurrentFolderFlags(flag.0 as u32, now) }.ok()
    };
    match id {
        ARRANGE => flip(FWF_AUTOARRANGE)?,
        GRID => flip(FWF_SNAPTOGRID)?,
        HIDE => flip(FWF_NOICONS)?,
        REFRESH => unsafe { view.cast::<IShellView>().ok()?.Refresh().ok()? },
        DISPLAY => _ = win::open("ms-settings:display"),
        PERSONALIZE => _ = win::open("ms-settings:personalization"),
        SORT..ARRANGE => {
            let (_, key) = *COLUMNS.get((id - SORT) as usize)?;
            let direction = if key == PKEY_DateModified { SORT_DESCENDING } else { SORT_ASCENDING };
            unsafe { view.SetSortColumns(&[SORTCOLUMN { propkey: key, direction }]) }.ok()?;
        }
        VIEW..SORT => unsafe { view.SetViewModeAndIconSize(FVM_ICON, SIZES.get((id - VIEW) as usize)?.1).ok()? },
        _ => {}
    }
    Some(())
}
