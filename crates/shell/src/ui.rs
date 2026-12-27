//! The running taskbar: keeps track of windows, icons and the mouse, and reacts to everything.

use crate::apps::{self, Loader};
use crate::bar::{Bar, START_INSET, Scene, Slot, paint_item};
use crate::layer::*;
use crate::media::{Order, Player, Song};
use crate::paint::*;
use crate::panel::{self, Action, Content, Entry, IconTab};
use crate::status::{self, Status};
use crate::win::{self, Screen};
use crate::{autostart, explorer, tasks};
use sotaui_core::config::*;
use sotaui_core::drag::{self, Drop};
use sotaui_core::glass::{self, Image};
use sotaui_core::identity::Identity;
use sotaui_core::layout::{Layout, MARGIN, Part, Rect, TILE};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const TIMER_CLOCK: usize = 1;
const TIMER_TASKS: usize = 2;
const TIMER_TIP: usize = 3;
const TIMER_PANEL: usize = 4;

struct Window {
    hwnd: HWND,
    identity: Identity,
    app: App,
}

/// What an open panel shows. The number is the group's place on the bar.
#[derive(Clone, PartialEq)]
enum Shows {
    Group(usize),
    Picker(usize),
    /// A menu, with the part of the bar it belongs to.
    Menu(Option<Part>),
}

struct Panel {
    layer: Layer,
    shadow: Shadow,
    shows: Shows,
    content: Content,
    behind: Option<Picture>,
    over: Option<usize>,
    editing: Option<panel::Naming>,
    tab: IconTab,
    opened: Instant,
    settled: bool,
    /// The window that had the keyboard before.
    before: HWND,
    x: i32,
    y: i32,
}

struct Press {
    part: Option<Part>,
    x: f32,
    y: f32,
    /// Set once the mouse moved far enough to be a drag.
    drag: Option<Drop>,
}

pub struct Ui {
    painter: Painter,
    host: HWND,
    screen: Screen,
    config: Config,
    config_file: PathBuf,
    bar: Bar,
    bar_layer: Layer,
    bar_shadow: Shadow,
    bar_x: i32,
    bar_y: i32,
    slots: Vec<Slot>,
    pinned: Vec<Identity>,
    windows: Vec<Window>,
    active: HWND,
    /// Whether a mouse button was down when `watch_clicks` last looked.
    button_down: bool,
    attention: HashSet<isize>,
    icons: RefCell<HashMap<String, Option<Picture>>>,
    loader: Loader,
    player: Player,
    song: Option<Song>,
    art: Option<Picture>,
    reader: status::Reader,
    status: Status,
    wallpaper: Option<Picture>,
    start: Option<Picture>,
    /// The size the logo was loaded for, in real pixels.
    start_size: u32,
    press: Option<Press>,
    ghost: Layer,
    tip: Layer,
    tip_for: Option<(Part, String)>,
    panel: Option<Panel>,
    windows_taskbar: bool,
    fullscreen: bool,
    animate: bool,
    dirty: bool,
    moving: bool,
    last_frame: Instant,
    wm_shellhook: u32,
    wm_taskbar_created: u32,
    reserved: Option<RECT>,
    pub quit: bool,
}

/// Lets other threads wake the main loop with one of our messages.
fn poster(host: HWND, message: u32) -> impl Fn() + Send + 'static {
    let host = host.0 as isize;
    move || unsafe {
        let _ = PostMessageW(Some(HWND(host as _)), message, WPARAM(0), LPARAM(0));
    }
}

impl Ui {
    pub fn new(host: HWND) -> Result<Self> {
        let config_file = win::data_folder().join("settings.json");
        let config = Config::load(&config_file);
        let mut ui = Self {
            painter: Painter::new()?,
            host,
            screen: Screen::main(),
            config,
            config_file,
            bar: Bar::default(),
            bar_layer: Layer::new(Kind::Bar)?,
            bar_shadow: Shadow::new()?,
            bar_x: 0,
            bar_y: 0,
            slots: Vec::new(),
            pinned: Vec::new(),
            windows: Vec::new(),
            active: HWND::default(),
            button_down: false,
            attention: HashSet::new(),
            icons: Default::default(),
            loader: Loader::new(poster(host, WM_ICONS)),
            player: Player::new(poster(host, WM_SONG)),
            song: None,
            art: None,
            reader: status::Reader::new(host),
            status: Status::default(),
            wallpaper: None,
            start: None,
            start_size: 0,
            press: None,
            ghost: Layer::new(Kind::Ghost)?,
            tip: Layer::new(Kind::Ghost)?,
            tip_for: None,
            panel: None,
            windows_taskbar: false,
            fullscreen: false,
            animate: win::animations_on(),
            dirty: true,
            moving: false,
            last_frame: Instant::now(),
            wm_shellhook: unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) },
            wm_taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            reserved: None,
            quit: false,
        };
        if !ui.config.pins_imported {
            let known: Vec<String> = ui.config.items.iter().map(key_of).collect();
            let pins = apps::windows_pins().into_iter().map(Item::App).filter(|i| !known.contains(&key_of(i)));
            ui.config.items.extend(pins);
            ui.config.pins_imported = true;
        }
        ui.save();
        ui.status = ui.reader.read();
        ui.load_wallpaper();
        explorer::hide();
        ui.reserve_space();
        ui.refresh_windows();
        unsafe {
            let _ = RegisterShellHookWindow(host);
            DragAcceptFiles(ui.bar_layer.hwnd, true);
            SetTimer(Some(host), TIMER_CLOCK, status::until_next_minute(), None);
        }
        Ok(ui)
    }

    // ---------------------------------------------------------------- settings and data

    /// Writes the settings and brings everything that depends on them up to date.
    fn save(&mut self) {
        let _ = self.config.save(&self.config_file);
        let identity = |i: &Item| match i {
            Item::App(a) => apps::identity_of(&a.target),
            Item::Group(_) => Identity::default(),
        };
        self.pinned = self.config.items.iter().map(identity).collect();
        self.rebuild();
    }

    fn load_wallpaper(&mut self) {
        let mut path = [0u16; 1024];
        let _ = unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                path.len() as u32,
                Some(path.as_mut_ptr() as _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        let path = win::text(&path);
        let picture = if path.is_empty() { None } else { apps::load_picture(Path::new(&path), 512) };
        let picture = picture.unwrap_or_else(|| {
            let c = unsafe { GetSysColor(COLOR_DESKTOP) }.to_le_bytes(); // red, green, blue
            Image::filled(16, 16, [c[2], c[1], c[0], 255])
        });
        // Cut to the shape of the screen, the way Windows' "Fill" setting does.
        let (sw, sh) = (self.screen.width().max(1) as usize, self.screen.height().max(1) as usize);
        let (width, height) = if picture.width * sh > picture.height * sw {
            ((picture.height * sw / sh).max(1), picture.height)
        } else {
            (picture.width, (picture.width * sh / sw).max(1))
        };
        let (x, y) = ((picture.width - width) / 2, (picture.height - height) / 2);
        let cut = picture.crop(x as i32, y as i32, width, height);
        self.wallpaper = self.painter.picture(&glass::frost(&cut, width as f32 * 0.03, 1.1));
        self.dirty = true;
    }

    /// Keeps the strip of the screen under the bar free, so maximized windows end above it.
    fn reserve_space(&mut self) {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.host,
            uCallbackMessage: WM_APPBAR,
            uEdge: ABE_BOTTOM,
            rc: self.screen.full,
            ..Default::default()
        };
        let height = ((self.bar.layout.height.max(1.0) + MARGIN + 8.0) * self.screen.scale).round() as i32;
        data.rc.top = data.rc.bottom - height;
        if self.reserved == Some(data.rc) {
            return;
        }
        unsafe {
            if self.reserved.is_none() {
                SHAppBarMessage(ABM_NEW, &mut data);
            }
            self.reserved = Some(data.rc);
            SHAppBarMessage(ABM_SETPOS, &mut data);
        }
    }

    pub fn shut_down(&mut self) {
        let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.host, ..Default::default() };
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut data);
            let _ = DeregisterShellHookWindow(self.host);
        }
        self.bar_layer.hide();
        self.bar_shadow.layer.hide();
        explorer::restore();
    }

    fn refresh_windows(&mut self) {
        let now = tasks::list();
        self.windows.retain(|w| now.contains(&w.hwnd));
        for hwnd in now {
            if !self.windows.iter().any(|w| w.hwnd == hwnd)
                && let Some((identity, app)) = apps::app_of(hwnd)
            {
                self.windows.push(Window { hwnd, identity, app });
            }
        }
        self.look_who_is_active();
        self.attention.remove(&(self.active.0 as isize));
        self.rebuild();
    }

    fn look_who_is_active(&mut self) {
        let front = tasks::active();
        // Our own panels do not count: the app below them still looks active.
        if !self.is_ours(front) {
            self.active = front;
        }
    }

    fn is_ours(&self, hwnd: HWND) -> bool {
        win::class_name(hwnd) == win::NAME
    }

    /// Works out which icons are on the bar: pinned ones first, then other running apps.
    fn rebuild(&mut self) {
        let mut slots: Vec<Slot> = self
            .config
            .items
            .iter()
            .map(|item| Slot { key: key_of(item), item: item.clone(), windows: vec![], active: false, attention: false })
            .collect();
        let mut identities: Vec<Identity> = self.pinned.clone();
        for w in &self.windows {
            let slot = identities.iter().position(|i| i.matches(&w.identity)).unwrap_or_else(|| {
                let item = Item::App(w.app.clone());
                slots.push(Slot { key: key_of(&item), item, windows: vec![], active: false, attention: false });
                identities.push(w.identity.clone());
                slots.len() - 1
            });
            let id = w.hwnd.0 as isize;
            slots[slot].windows.push(id);
            slots[slot].active |= w.hwnd == self.active;
            slots[slot].attention |= self.attention.contains(&id);
        }
        self.slots = slots;
        self.arrange();
    }

    /// Where the icons go. Called whenever their number, the song or the screen changes.
    fn arrange(&mut self) {
        let live = self.song.is_some() && self.config.now_playing;
        let width = self.screen.width() as f32 / self.screen.scale;
        self.bar.layout = Layout::new(self.config.layout, self.slots.len(), live, self.status.battery.is_some(), width);
        let size = ((TILE - 2.0 * START_INSET) * self.bar.layout.scale * self.screen.scale).round() as u32;
        if size != self.start_size {
            self.start = apps::start_logo(size).and_then(|i| self.painter.picture(&i));
            self.start_size = size;
        }
        self.reserve_space();
        self.dirty = true;
    }

    // ---------------------------------------------------------------- icons

    /// Draws an app's icon, or its first letter until the icon is loaded.
    fn paint_icon(&self, c: &Canvas, app: &App, r: Rect) {
        let key = app.target.to_lowercase();
        let known = self.icons.borrow().get(&key).cloned();
        match known {
            Some(Some(icon)) => c.picture(&icon, r, 0.0, 1.0),
            Some(None) => {
                c.fill_gradient(r, r.w * 0.23, rgb(0x7d889c, 1.0), rgb(0x363e4d, 1.0));
                let letter: String = app.name.chars().take(1).flat_map(char::to_uppercase).collect();
                c.text(&letter, r, font(r.h * 0.5, 600, Align::Center), white(1.0));
            }
            None => {
                self.icons.borrow_mut().insert(key, None);
                self.loader.load(&app.target, (TILE * 1.15 * self.screen.scale) as i32, false);
            }
        }
    }

    fn group_picture(&self, path: &str) -> Option<Picture> {
        let key = path.to_lowercase();
        if let Some(known) = self.icons.borrow().get(&key) {
            return known.clone();
        }
        self.icons.borrow_mut().insert(key, None);
        self.loader.load(path, (TILE * 1.15 * self.screen.scale) as i32, true);
        None
    }

    fn take_icons(&mut self) {
        while let Ok((target, image)) = self.loader.done.try_recv() {
            if let Some(picture) = image.and_then(|i| self.painter.picture(&i)) {
                self.icons.borrow_mut().insert(target.to_lowercase(), Some(picture));
            }
            self.dirty = true;
            if let Some(p) = &mut self.panel {
                p.settled = false;
            }
        }
    }

    // ---------------------------------------------------------------- drawing

    /// Draws whatever changed. Returns whether another frame should follow right away.
    pub fn frame(&mut self) -> bool {
        let now = Instant::now();
        let dt = if self.moving { (now - self.last_frame).as_secs_f32().min(0.05) } else { 0.016 };
        self.last_frame = now;
        let mut more = false;
        if self.dirty || self.moving {
            self.moving = self.bar.advance(&self.slots, dt, self.animate);
            self.dirty = false;
            self.draw_bar();
            more |= self.moving;
        }
        more |= self.draw_panel();
        more
    }

    fn scene<'a>(
        &'a self,
        on_screen: &'a dyn Fn(Rect) -> Rect,
        icons: &'a dyn Fn(&Canvas, &App, Rect),
        group_picture: &'a dyn Fn(&str) -> Option<Picture>,
    ) -> Scene<'a> {
        let drop = self.press.as_ref().and_then(|p| p.drag);
        let from = self.press.as_ref().and_then(|p| match (p.drag, p.part) {
            (Some(_), Some(Part::Item(i))) => Some(i),
            _ => None,
        });
        Scene {
            slots: &self.slots,
            status: &self.status,
            song: self.song.as_ref().map(|s| (s, self.art.as_ref())),
            start: self.start.as_ref(),
            wallpaper: self.wallpaper.as_ref(),
            on_screen,
            icons,
            group_picture,
            dragged: from,
            target: if let Some(Drop::Onto(i)) = drop { Some(i) } else { None },
            insert_at: if let Some(Drop::Before(i)) = drop { Some(i) } else { None },
        }
    }

    fn draw_bar(&mut self) {
        if self.fullscreen {
            return;
        }
        let scale = self.screen.scale;
        let (sw, sh) = (self.screen.width() as f32, self.screen.height() as f32);
        let width = (self.bar.width() * scale).ceil() as i32;
        let height = (self.bar.layout.height * scale).ceil() as i32;
        let x = self.screen.full.left + (self.screen.width() - width) / 2;
        let y = self.screen.full.bottom - height - (MARGIN * scale).round() as i32;
        (self.bar_x, self.bar_y) = (x, y);

        let (left, top) = ((x - self.screen.full.left) as f32, (y - self.screen.full.top) as f32);
        let on_screen =
            move |r: Rect| Rect::new((left + r.x * scale) / sw, (top + r.y * scale) / sh, r.w * scale / sw, r.h * scale / sh);
        let mut layer = std::mem::replace(&mut self.bar_layer, Layer::empty());
        let icons = |c: &Canvas, a: &App, r: Rect| self.paint_icon(c, a, r);
        let pictures = |p: &str| self.group_picture(p);
        layer.paint(&self.painter, width, height, scale, |c| {
            self.bar.paint(c, &self.scene(&on_screen, &icons, &pictures));
        });
        self.bar_layer = layer;
        self.bar_layer.show(x, y, 1.0);
        let radius = sotaui_core::layout::BAR_RADIUS * self.bar.layout.scale;
        let first = !self.bar_shadow.layer.is_visible();
        self.bar_shadow.show(&self.bar.pieces, radius, x, y, scale, 1.0);
        if first {
            self.bar_shadow.layer.place_behind(&self.bar_layer);
        }
    }

    fn draw_panel(&mut self) -> bool {
        const TIME: f32 = 0.2;
        let scale = self.screen.scale;
        let Some(mut p) = self.panel.take() else { return false };
        if p.settled {
            self.panel = Some(p);
            return false;
        }
        let t = if self.animate { (p.opened.elapsed().as_secs_f32() / TIME).min(1.0) } else { 1.0 };
        let eased = 1.0 - (1.0 - t).powi(3);
        let y = p.y + ((1.0 - eased) * 16.0 * scale) as i32;
        let icons = |c: &Canvas, a: &App, r: Rect| self.paint_icon(c, a, r);
        let (width, height) = ((p.content.width * scale).ceil() as i32, (p.content.height * scale).ceil() as i32);
        let (content, behind, over) = (&p.content, p.behind.as_ref(), p.over);
        p.layer.paint(&self.painter, width, height, scale, |c| content.paint(c, &self.painter, behind, over, &icons));
        p.layer.show(p.x, y, eased);
        let first = !p.shadow.layer.is_visible();
        let whole = [Rect::new(0.0, 0.0, p.content.width, p.content.height)];
        p.shadow.show(&whole, p.content.radius, p.x, y, scale, eased);
        if first {
            p.shadow.layer.place_behind(&p.layer);
        }
        p.settled = t >= 1.0;
        let more = !p.settled;
        self.panel = Some(p);
        more
    }

    // ---------------------------------------------------------------- panels

    /// Opens a panel above `anchor` (a place on the bar in design pixels), or replaces the
    /// content of the open one if it is the same panel.
    fn open_panel(&mut self, shows: Shows, content: Content, anchor: f32, tab: IconTab) {
        let scale = self.screen.scale;
        let before = match self.panel.take() {
            Some(old) => old.before,
            None => unsafe { GetForegroundWindow() },
        };
        self.hide_tip();
        let (width, height) = ((content.width * scale).ceil() as i32, (content.height * scale).ceil() as i32);
        let side = (12.0 * scale) as i32;
        let x = (self.bar_left() + (anchor * scale) as i32 - width / 2)
            .min(self.screen.full.right - width - side)
            .max(self.screen.full.left + side);
        let y = (self.bar_y - (14.0 * scale) as i32 - height).max(self.screen.full.top);
        // Glass shows what is behind it: a blurred picture of the screen at this moment. Windows
        // needs one more frame until a panel or name that was just closed is really gone.
        let _ = unsafe { DwmFlush() };
        let behind =
            Surface::screenshot(x, y, width, height).and_then(|i| self.painter.picture(&glass::frost(&i, 34.0 * scale, 1.7)));
        let (Ok(layer), Ok(shadow)) = (Layer::new(Kind::Panel), Shadow::new()) else { return };
        let hwnd = layer.hwnd;
        self.panel = Some(Panel {
            layer,
            shadow,
            shows,
            content,
            behind,
            over: None,
            editing: None,
            tab,
            opened: Instant::now(),
            settled: false,
            before,
            x,
            y,
        });
        self.draw_panel();
        self.button_down = mouse_down();
        unsafe {
            SetTimer(Some(self.host), TIMER_PANEL, 30, None);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    /// Closes the panel after a click outside of it. Windows only reports that itself while the
    /// panel has the keyboard, which it does not always get.
    fn watch_clicks(&mut self) {
        if self.panel.is_none() {
            unsafe {
                let _ = KillTimer(Some(self.host), TIMER_PANEL);
            }
            return;
        }
        let down = mouse_down();
        let before = std::mem::replace(&mut self.button_down, down);
        let pressed = down && !before;
        let mut point = POINT::default();
        if pressed
            && unsafe { GetCursorPos(&mut point) }.is_ok()
            && !self.is_ours(unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) })
        {
            self.close_panel(false);
        }
    }

    fn close_panel(&mut self, give_back_keyboard: bool) {
        self.finish_rename(true);
        if let Some(p) = self.panel.take()
            && give_back_keyboard
            && unsafe { GetForegroundWindow() } == p.layer.hwnd
        {
            unsafe {
                let _ = SetForegroundWindow(p.before);
            }
        }
    }

    fn group(&self, index: usize) -> Option<&Group> {
        match self.config.items.get(index) {
            Some(Item::Group(g)) => Some(g),
            _ => None,
        }
    }

    /// Where the bar starts once it has stopped moving.
    fn bar_left(&self) -> i32 {
        self.screen.full.left + ((self.screen.width() as f32 - self.bar.layout.width * self.screen.scale) / 2.0) as i32
    }

    fn anchor(&self, part: Option<Part>) -> f32 {
        let l = &self.bar.layout;
        match part {
            Some(Part::Item(i)) => l.items.get(i).map_or(l.width / 2.0, Rect::center_x),
            Some(Part::Live) => l.live.map_or(l.width / 2.0, |r| r.center_x()),
            Some(Part::Status | Part::Clock) => l.status.center_x(),
            Some(Part::Start) => l.start.center_x(),
            Some(Part::Search) => l.search.center_x(),
            None => l.width / 2.0,
        }
    }

    fn open_group(&mut self, index: usize) {
        if let Some(g) = self.group(index) {
            let content = panel::group(index, g, None);
            self.open_panel(Shows::Group(index), content, self.anchor(Some(Part::Item(index))), IconTab::Apps);
        }
    }

    fn open_picker(&mut self, index: usize, tab: Option<IconTab>) {
        if let Some(g) = self.group(index) {
            let tab = tab.unwrap_or(match g.icon {
                GroupIcon::Apps => IconTab::Apps,
                GroupIcon::Symbol { .. } => IconTab::Symbol,
                GroupIcon::Picture { .. } => IconTab::Picture,
            });
            let content = panel::picker(index, g, tab);
            self.open_panel(Shows::Picker(index), content, self.anchor(Some(Part::Item(index))), tab);
        }
    }

    fn open_menu(&mut self, part: Option<Part>, entries: Vec<Entry>, anchor: f32) {
        let content = panel::menu(&self.painter, entries);
        self.open_panel(Shows::Menu(part), content, anchor, IconTab::Apps);
    }

    /// Redraws an open group or picker after something in it changed, without closing it.
    fn update_panel(&mut self) {
        let Some(p) = &self.panel else { return };
        let content = match p.shows {
            Shows::Group(i) => self.group(i).map(|g| panel::group(i, g, p.editing.as_ref())),
            Shows::Picker(i) => self.group(i).map(|g| panel::picker(i, g, p.tab)),
            Shows::Menu(_) => return,
        };
        let Some(content) = content else { return self.close_panel(true) };
        if (content.width, content.height) != (p.content.width, p.content.height) {
            // Another size means another place on the screen, so it opens again.
            match p.shows.clone() {
                Shows::Group(i) => self.open_group(i),
                Shows::Picker(i) => {
                    let tab = p.tab;
                    self.open_picker(i, Some(tab));
                }
                Shows::Menu(_) => {}
            }
        } else if let Some(p) = &mut self.panel {
            p.content = content;
            p.settled = false;
        }
    }

    fn finish_rename(&mut self, keep: bool) {
        let Some(p) = &mut self.panel else { return };
        let (Some(name), Shows::Group(i)) = (p.editing.take(), p.shows.clone()) else { return };
        let name = name.text.trim().to_string();
        if keep
            && !name.is_empty()
            && let Some(Item::Group(g)) = self.config.items.get_mut(i)
        {
            g.name = name;
            self.save();
        }
        self.update_panel();
    }

    fn item_menu(&mut self, index: usize) {
        let Some(slot) = self.slots.get(index).cloned() else { return };
        let Item::App(app) = &slot.item else { return self.open_picker(index, None) };
        let mut entries = self.window_entries(&slot);
        if !entries.is_empty() {
            entries.push(Entry::Line);
        }
        let open = if slot.windows.is_empty() { "Open" } else { "Open a new window" };
        entries.push(panel::row(open, Action::Launch(app.target.clone())));
        entries.push(if index < self.config.items.len() {
            panel::row("Remove from taskbar", Action::Unpin(index))
        } else {
            panel::row("Keep in taskbar", Action::Pin(app.clone()))
        });
        if !slot.windows.is_empty() {
            let text = if slot.windows.len() == 1 { "Close window" } else { "Close all windows" };
            entries.push(panel::row(text, Action::CloseWindows(slot.windows.clone())));
        }
        self.open_menu(Some(Part::Item(index)), entries, self.anchor(Some(Part::Item(index))));
    }

    fn window_entries(&self, slot: &Slot) -> Vec<Entry> {
        let row = |id: &isize| {
            let title = win::title(HWND(*id as _));
            Entry::Row(title, *id == self.active.0 as isize, Action::Activate(*id))
        };
        slot.windows.iter().map(row).collect()
    }

    fn bar_menu(&mut self, x: f32) {
        let layout = |text: &str, kind| Entry::Row(text.into(), self.config.layout == kind, Action::Layout(kind));
        let entries = vec![
            layout("One bar", BarLayout::OneBar),
            layout("Two pieces", BarLayout::TwoPieces),
            Entry::Line,
            Entry::Row("Show what is playing".into(), self.config.now_playing, Action::NowPlaying),
            Entry::Row("Start with Windows".into(), autostart::is_on(), Action::Autostart),
            Entry::Row("Show the Windows taskbar".into(), self.windows_taskbar, Action::WindowsTaskbar),
            Entry::Line,
            panel::row("Close sotaUI", Action::Quit),
        ];
        self.open_menu(None, entries, x);
    }

    fn act(&mut self, action: Action) {
        let index = match &self.panel {
            Some(Panel { shows: Shows::Group(i) | Shows::Picker(i), .. }) => Some(*i),
            _ => None,
        };
        match action {
            Action::Launch(target) => {
                self.close_panel(false);
                win::open(&target);
            }
            Action::Rename => {
                if let (Some(i), Some(p)) = (index, &mut self.panel)
                    && let Some(Item::Group(g)) = self.config.items.get(i)
                {
                    p.editing = Some(panel::Naming { text: g.name.clone(), selected: true });
                    self.update_panel();
                }
            }
            Action::OpenGroup(i) => self.open_group(i),
            Action::OpenPicker(i) => {
                self.finish_rename(true);
                self.open_picker(i, None);
            }
            Action::Tab(tab) => {
                if let Some(p) = &mut self.panel {
                    p.tab = tab;
                }
                if tab == IconTab::Apps {
                    self.set_group_icon(index, GroupIcon::Apps);
                }
                self.update_panel();
            }
            Action::Symbol(name) => {
                let color = match index.and_then(|i| self.group(i)).map(|g| &g.icon) {
                    Some(GroupIcon::Symbol { color, .. }) => color.clone(),
                    _ => "blue".into(),
                };
                self.set_group_icon(index, GroupIcon::Symbol { symbol: name.into(), color });
            }
            Action::Color(name) => {
                let symbol = match index.and_then(|i| self.group(i)).map(|g| &g.icon) {
                    Some(GroupIcon::Symbol { symbol, .. }) => symbol.clone(),
                    _ => "star".into(),
                };
                self.set_group_icon(index, GroupIcon::Symbol { symbol, color: name.into() });
            }
            Action::ChoosePicture => {
                self.close_panel(false);
                if let Some(path) = choose_picture() {
                    self.set_group_icon(index, GroupIcon::Picture { path });
                }
            }
            Action::OpenAll(i) => {
                let targets: Vec<String> =
                    self.group(i).map(|g| g.apps.iter().map(|a| a.target.clone()).collect()).unwrap_or_default();
                self.close_panel(false);
                targets.iter().for_each(|t| {
                    win::open(t);
                });
            }
            Action::Ungroup(i) => {
                self.close_panel(true);
                self.config.ungroup(i);
                self.save();
            }
            Action::RemoveFromGroup(i, app) => {
                self.close_panel(true);
                self.config.remove_from_group(i, app);
                self.save();
                self.open_group(i);
            }
            Action::TakeOut(i, app) => {
                self.close_panel(true);
                let still_there = self.group(i).is_some_and(|g| g.apps.len() > 1);
                if let Some(app) = self.config.remove_from_group(i, app) {
                    self.config.items.insert(if still_there { i + 1 } else { i }, Item::App(app));
                }
                self.save();
            }
            Action::Activate(id) => {
                self.close_panel(false);
                tasks::activate(HWND(id as _));
            }
            Action::CloseWindows(ids) => {
                self.close_panel(true);
                ids.iter().for_each(|id| tasks::close(HWND(*id as _)));
            }
            Action::Pin(app) => {
                self.close_panel(true);
                self.config.items.push(Item::App(app));
                self.save();
            }
            Action::Unpin(i) => {
                self.close_panel(true);
                if i < self.config.items.len() {
                    self.config.items.remove(i);
                    self.save();
                }
            }
            Action::Layout(kind) => {
                self.close_panel(true);
                self.config.layout = kind;
                self.save();
            }
            Action::NowPlaying => {
                self.close_panel(true);
                self.config.now_playing = !self.config.now_playing;
                self.save();
            }
            Action::WindowsTaskbar => {
                self.close_panel(true);
                self.windows_taskbar = !self.windows_taskbar;
                if self.windows_taskbar { explorer::restore() } else { explorer::hide() }
            }
            Action::Autostart => {
                self.close_panel(true);
                autostart::set(!autostart::is_on());
            }
            Action::Next => {
                self.close_panel(true);
                self.player.order(Order::Next);
            }
            Action::Previous => {
                self.close_panel(true);
                self.player.order(Order::Previous);
            }
            Action::Quit => {
                self.close_panel(true);
                self.quit = true;
            }
        }
    }

    fn set_group_icon(&mut self, index: Option<usize>, icon: GroupIcon) {
        if let Some(Item::Group(g)) = index.and_then(|i| self.config.items.get_mut(i)) {
            g.icon = icon;
            self.save();
            self.update_panel();
        }
    }

    // ---------------------------------------------------------------- mouse on the bar

    fn click(&mut self, part: Part) {
        let toggles = match (&self.panel, part) {
            (Some(p), Part::Item(i)) => p.shows == Shows::Group(i) || p.shows == Shows::Menu(Some(part)),
            _ => false,
        };
        if toggles {
            return self.close_panel(true);
        }
        match part {
            Part::Item(i) => {
                let Some(slot) = self.slots.get(i).cloned() else { return };
                match &slot.item {
                    Item::Group(_) => return self.open_group(i),
                    Item::App(app) => match slot.windows[..] {
                        [] => {
                            win::open(&app.target);
                        }
                        [only] => {
                            // Ask again: the last report from Windows may be a moment old.
                            self.look_who_is_active();
                            let window = HWND(only as _);
                            if self.active == window && !unsafe { IsIconic(window) }.as_bool() {
                                tasks::minimize(window);
                            } else {
                                tasks::activate(window);
                            }
                            self.refresh_windows_soon();
                        }
                        _ => {
                            let entries = self.window_entries(&slot);
                            return self.open_menu(Some(part), entries, self.anchor(Some(part)));
                        }
                    },
                }
            }
            // Until sotaUI has its own, these open the ones from Windows.
            Part::Start => press_keys(&[VK_LWIN]),
            Part::Search => press_keys(&[VK_LWIN, VK_S]),
            Part::Status => press_keys(&[VK_LWIN, VK_A]),
            Part::Clock => press_keys(&[VK_LWIN, VK_N]),
            Part::Live => self.player.order(Order::PlayPause),
        }
        self.close_panel(false);
    }

    fn bar_point(&self, m: &Message) -> (f32, f32) {
        let (x, y) = m.point();
        (x as f32 / self.screen.scale, y as f32 / self.screen.scale)
    }

    fn mouse_moved(&mut self, x: f32, y: f32) {
        let k = self.bar.layout.scale;
        if let Some(press) = &mut self.press {
            let far = (x - press.x).hypot(y - press.y) > 8.0;
            if let Some(Part::Item(i)) = press.part
                && (far || press.drag.is_some())
                && let Some(home) = self.bar.layout.items.get(i)
            {
                let (cx, cy) = (home.center_x() + x - press.x, home.center_y() + y - press.y);
                press.drag = Some(drag::aim(&self.bar.layout, &self.config.items, Some(i), cx, cy));
                self.bar.hover = None;
                self.dirty = true;
                self.close_panel(false);
                self.draw_ghost(i, cx, cy);
                let tip = match self.press.as_ref().and_then(|p| p.drag) {
                    Some(Drop::Onto(on)) => Some((
                        Part::Item(on),
                        match self.config.items.get(on) {
                            Some(Item::Group(g)) => format!("Add to {}", g.name),
                            _ => "New group".into(),
                        },
                    )),
                    _ => None,
                };
                if tip != self.tip_for {
                    match tip {
                        Some((part, text)) => self.show_tip(part, &text, 30.0 * k),
                        None => self.hide_tip(),
                    }
                }
            }
            return;
        }
        let over = self.bar.layout.hit(x, y);
        if over != self.bar.hover {
            self.bar.hover = over;
            self.dirty = true;
            // The first name waits a moment; moving on to the next icon shows it right away.
            if self.tip_for.is_some() && over.is_some() {
                self.show_name();
            } else {
                self.hide_tip();
                unsafe {
                    SetTimer(Some(self.host), TIMER_TIP, 450, None);
                }
            }
        }
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.bar_layer.hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut track);
        }
    }

    fn mouse_released(&mut self, x: f32, y: f32) {
        let Some(press) = self.press.take() else { return };
        unsafe {
            let _ = ReleaseCapture();
        }
        self.dirty = true;
        match (press.drag, press.part) {
            (Some(drop), Some(Part::Item(i))) => {
                self.ghost.hide();
                self.hide_tip();
                let Some(item) = self.slots.get(i).map(|s| s.item.clone()) else { return };
                let from = (i < self.config.items.len()).then_some(i);
                let group = drag::apply(&mut self.config.items, item, from, drop);
                if drop != Drop::Nothing {
                    self.save();
                }
                if let Some(group) = group {
                    self.open_group(group);
                }
            }
            (None, Some(part)) if self.bar.layout.hit(x, y) == Some(part) => self.click(part),
            _ => {}
        }
    }

    fn cancel_drag(&mut self) {
        if self.press.take().is_some() {
            self.ghost.hide();
            self.hide_tip();
            self.dirty = true;
        }
    }

    /// The icon that follows the mouse. `x`/`y` is its centre on the bar.
    fn draw_ghost(&mut self, index: usize, x: f32, y: f32) {
        let Some(slot) = self.slots.get(index) else { return };
        let scale = self.screen.scale;
        let side = TILE * self.bar.layout.scale;
        let room = side * 1.3;
        let size = (room * scale).ceil() as i32;
        let r = Rect::new((room - side) / 2.0, (room - side) / 2.0, side, side);
        let mut layer = std::mem::replace(&mut self.ghost, Layer::empty());
        let icons = |c: &Canvas, a: &App, r: Rect| self.paint_icon(c, a, r);
        let pictures = |p: &str| self.group_picture(p);
        layer.paint(&self.painter, size, size, scale, |c| {
            c.lifted(r, 1.06, 0.0, || paint_item(c, &self.scene(&|r| r, &icons, &pictures), &slot.item, r));
        });
        self.ghost = layer;
        self.ghost.show(self.bar_x + (x * scale) as i32 - size / 2, self.bar_y + (y * scale) as i32 - size / 2, 1.0);
    }

    // ---------------------------------------------------------------- names above icons

    fn show_name(&mut self) {
        let Some(part) = self.bar.hover else { return self.hide_tip() };
        if self.panel.is_some() || self.press.is_some() {
            return self.hide_tip();
        }
        let text = match part {
            Part::Start => "Start".into(),
            Part::Search => "Search".into(),
            Part::Item(i) => match self.slots.get(i).map(|s| &s.item) {
                Some(Item::App(a)) => a.name.clone(),
                Some(Item::Group(g)) => g.name.clone(),
                None => return self.hide_tip(),
            },
            Part::Live => match &self.song {
                Some(s) if s.artist.is_empty() => s.title.clone(),
                Some(s) => format!("{}, {}", s.title, s.artist),
                None => return self.hide_tip(),
            },
            Part::Status => {
                let sound = self.status.volume.map_or("Muted".into(), |v| format!("Volume {:.0}%", v * 100.0));
                match self.status.battery {
                    Some(b) => format!("{sound}, battery {}%", b.percent),
                    None => sound,
                }
            }
            Part::Clock => "Notifications and calendar".into(),
        };
        self.show_tip(part, &text, 14.0);
    }

    fn show_tip(&mut self, part: Part, text: &str, above: f32) {
        const FONT: Font = font(14.0, 600, Align::Center);
        let scale = self.screen.scale;
        let width = (self.painter.text_width(text, FONT) + 28.0).min(420.0);
        let area = Rect::new(0.0, 0.0, width, 36.0);
        let size = ((width * scale).ceil() as i32, (36.0 * scale).ceil() as i32);
        self.tip.paint(&self.painter, size.0, size.1, scale, |c| {
            c.fill(area, 10.0, rgb(0x20273a, 0.97));
            c.edge_light(area, 10.0, 0.3, 0.12);
            c.text(text, area.inset(8.0), FONT, TEXT);
        });
        let x = self.bar_left() + (self.anchor(Some(part)) * scale) as i32 - size.0 / 2;
        let x = x.min(self.screen.full.right - size.0 - 8).max(self.screen.full.left + 8);
        self.tip.show(x, self.bar_y - size.1 - (above * scale) as i32, 1.0);
        self.tip_for = Some((part, text.to_string()));
    }

    fn hide_tip(&mut self) {
        self.tip.hide();
        self.tip_for = None;
        unsafe {
            let _ = KillTimer(Some(self.host), TIMER_TIP);
        }
    }

    // ---------------------------------------------------------------- messages

    pub fn handle(&mut self, m: Message) {
        // SotaHub asks the bar to close before it updates or removes sotaUI.
        if m.id == WM_CLOSE && m.hwnd == self.bar_layer.hwnd {
            self.quit = true;
        } else if m.hwnd == self.bar_layer.hwnd {
            self.handle_bar(m);
        } else if self.panel.as_ref().is_some_and(|p| p.layer.hwnd == m.hwnd) {
            self.handle_panel(m);
        } else if m.hwnd == self.host {
            self.handle_host(m);
        }
    }

    fn handle_bar(&mut self, m: Message) {
        let (x, y) = self.bar_point(&m);
        match m.id {
            WM_MOUSEMOVE => self.mouse_moved(x, y),
            WM_MOUSELEAVE => {
                self.bar.hover = None;
                self.dirty = true;
                self.hide_tip();
            }
            WM_LBUTTONDOWN => {
                self.hide_tip();
                self.press = Some(Press { part: self.bar.layout.hit(x, y), x, y, drag: None });
                unsafe {
                    SetCapture(self.bar_layer.hwnd);
                }
            }
            WM_LBUTTONUP => self.mouse_released(x, y),
            WM_CAPTURECHANGED => self.cancel_drag(),
            WM_MBUTTONUP => {
                if let Some(Part::Item(i)) = self.bar.layout.hit(x, y)
                    && let Some(Slot { item: Item::App(app), .. }) = self.slots.get(i)
                {
                    win::open(&app.target);
                }
            }
            WM_RBUTTONUP => match self.bar.layout.hit(x, y) {
                Some(Part::Item(i)) => self.item_menu(i),
                Some(Part::Live) => {
                    let entries = vec![panel::row("Next song", Action::Next), panel::row("Previous song", Action::Previous)];
                    self.open_menu(Some(Part::Live), entries, self.anchor(Some(Part::Live)));
                }
                _ => self.bar_menu(x),
            },
            WM_MOUSEWHEEL => {
                // The wheel over the sound symbol changes the volume. Its position is on the screen.
                let (sx, sy) = m.point();
                let (x, y) = ((sx - self.bar_x) as f32 / self.screen.scale, (sy - self.bar_y) as f32 / self.screen.scale);
                if self.bar.layout.hit(x, y) == Some(Part::Status) {
                    let up = (m.w >> 16 & 0xffff) as i16 > 0;
                    self.reader.change_volume(if up { 0.02 } else { -0.02 });
                    self.refresh_status();
                    self.show_name();
                }
            }
            WM_DROPFILES => self.files_dropped(HDROP(m.w as _)),
            _ => {}
        }
    }

    fn files_dropped(&mut self, files: HDROP) {
        let mut point = POINT::default();
        let mut paths = Vec::new();
        unsafe {
            let _ = DragQueryPoint(files, &mut point);
            for i in 0..DragQueryFileW(files, u32::MAX, None) {
                let mut buffer = [0u16; 1024];
                DragQueryFileW(files, i, Some(&mut buffer));
                paths.push(win::text(&buffer));
            }
            DragFinish(files);
        }
        let (x, y) = (point.x as f32 / self.screen.scale, point.y as f32 / self.screen.scale);
        let mut drop = drag::aim(&self.bar.layout, &self.config.items, None, x, y);
        for path in paths.iter().filter(|p| !p.is_empty()) {
            let group = drag::apply(&mut self.config.items, Item::App(apps::from_path(path)), None, drop);
            if let Drop::Before(i) = &mut drop {
                *i += 1; // several files keep their order
            }
            if let Some(i) = group {
                drop = Drop::Onto(i);
            }
        }
        self.save();
    }

    fn handle_panel(&mut self, m: Message) {
        let scale = self.screen.scale;
        let (px, py) = m.point();
        let (x, y) = (px as f32 / scale, py as f32 / scale);
        let Some(p) = &mut self.panel else { return };
        match m.id {
            // Another window is in front now. Right after opening, that is only the keyboard moving
            // around, and `watch_clicks` closes the panel when the user clicks somewhere else.
            WM_ACTIVATE if m.w & 0xffff == 0 && p.opened.elapsed() > Duration::from_millis(400) => {
                self.close_panel(false);
            }
            WM_MOUSEMOVE => {
                let over = p.content.hit(x, y);
                if over != p.over {
                    p.over = over;
                    p.settled = false;
                }
            }
            WM_LBUTTONUP => {
                let action = p.content.hit(x, y).and_then(|i| p.content.parts[i].action.clone());
                if action != Some(Action::Rename) {
                    self.finish_rename(true);
                }
                if let Some(action) = action {
                    self.act(action);
                }
            }
            WM_RBUTTONUP => {
                // Right-click on an app inside a group.
                if let Shows::Group(group) = p.shows
                    && let Some(i) = p.content.hit(x, y)
                    && let panel::Look::App(app) = &p.content.parts[i].look
                {
                    let index = p.content.parts[..i].iter().filter(|p| matches!(p.look, panel::Look::App(_))).count();
                    let entries = vec![
                        panel::row("Open", Action::Launch(app.target.clone())),
                        panel::row("Move to the taskbar", Action::TakeOut(group, index)),
                        panel::row("Remove from group", Action::RemoveFromGroup(group, index)),
                    ];
                    self.open_menu(Some(Part::Item(group)), entries, self.anchor(Some(Part::Item(group))));
                }
            }
            WM_KEYDOWN => {
                if let Some(name) = &mut p.editing {
                    // Moving the cursor keeps the old name, to add to it.
                    if [VK_LEFT, VK_RIGHT, VK_HOME, VK_END].contains(&VIRTUAL_KEY(m.w as u16)) {
                        name.selected = false;
                        self.update_panel();
                    }
                    return;
                }
                let way = match VIRTUAL_KEY(m.w as u16) {
                    VK_LEFT => (-1, 0),
                    VK_RIGHT => (1, 0),
                    VK_UP => (0, -1),
                    VK_DOWN => (0, 1),
                    _ => return,
                };
                p.over = p.content.step(p.over, way);
                p.settled = false;
            }
            WM_CHAR => match (char::from_u32(m.w as u32), &mut p.editing) {
                (Some('\x1b'), Some(_)) => self.finish_rename(false),
                (Some('\x1b'), None) => self.close_panel(true),
                (Some('\r'), Some(_)) => self.finish_rename(true),
                (Some('\r'), None) => {
                    if let Some(action) = p.over.and_then(|i| p.content.parts[i].action.clone()) {
                        self.act(action);
                    }
                }
                (Some('\x08'), Some(name)) => {
                    if std::mem::take(&mut name.selected) {
                        name.text.clear();
                    }
                    name.text.pop();
                    self.update_panel();
                }
                (Some(c), Some(name)) if !c.is_control() && (name.selected || name.text.chars().count() < 40) => {
                    if std::mem::take(&mut name.selected) {
                        name.text.clear();
                    }
                    name.text.push(c);
                    self.update_panel();
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn handle_host(&mut self, m: Message) {
        match m.id {
            WM_CLOSE => self.quit = true,
            WM_ICONS => self.take_icons(),
            WM_SONG => {
                while let Ok(song) = self.player.songs.try_recv() {
                    self.art = song.as_ref().and_then(|s| s.art.as_ref()).and_then(|a| self.painter.picture(a));
                    self.song = song;
                }
                self.arrange();
            }
            WM_STATUS | WM_POWERBROADCAST => self.refresh_status(),
            WM_TASKS => self.refresh_windows_soon(),
            WM_TIMER => match m.w {
                TIMER_CLOCK => {
                    self.refresh_status();
                    unsafe {
                        SetTimer(Some(self.host), TIMER_CLOCK, status::until_next_minute(), None);
                    }
                }
                TIMER_TASKS => {
                    unsafe {
                        let _ = KillTimer(Some(self.host), TIMER_TASKS);
                    }
                    self.refresh_windows();
                }
                TIMER_PANEL => self.watch_clicks(),
                TIMER_TIP => {
                    unsafe {
                        let _ = KillTimer(Some(self.host), TIMER_TIP);
                    }
                    self.show_name();
                }
                _ => {}
            },
            WM_APPBAR if m.w as u32 == ABN_FULLSCREENAPP => {
                self.fullscreen = m.l != 0;
                if self.fullscreen {
                    self.close_panel(false);
                    self.hide_tip();
                    self.bar_layer.hide();
                    self.bar_shadow.layer.hide();
                }
                self.dirty = true;
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                let screen = Screen::main();
                if screen != self.screen {
                    self.close_panel(false);
                    if screen.scale != self.screen.scale {
                        self.icons.borrow_mut().clear(); // load them again in the right size
                    }
                    self.screen = screen;
                    self.arrange();
                }
                self.animate = win::animations_on();
                if m.id == WM_DISPLAYCHANGE || m.w as u32 == SPI_SETDESKWALLPAPER.0 {
                    self.load_wallpaper();
                }
            }
            id if id == self.wm_shellhook => {
                const FLASH: usize = (HSHELL_REDRAW | HSHELL_HIGHBIT) as usize;
                if m.w == FLASH && m.l != self.active.0 as isize {
                    self.attention.insert(m.l);
                }
                self.refresh_windows_soon();
            }
            // Explorer was restarted and made a new taskbar.
            id if id == self.wm_taskbar_created => {
                self.reserved = None;
                if !self.windows_taskbar {
                    explorer::hide();
                }
                self.reserve_space();
            }
            _ => {}
        }
    }

    /// Opening an app causes many messages at once; this answers all of them together.
    fn refresh_windows_soon(&mut self) {
        unsafe {
            SetTimer(Some(self.host), TIMER_TASKS, 40, None);
        }
        if !self.windows_taskbar {
            explorer::hide_if_shown();
        }
    }

    fn refresh_status(&mut self) {
        let status = self.reader.read();
        if status != self.status {
            self.status = status;
            self.arrange();
        }
    }

    #[cfg(debug_assertions)]
    pub fn demo_song(&mut self, song: Song) {
        self.art = song.art.as_ref().and_then(|a| self.painter.picture(a));
        self.song = Some(song);
        self.arrange();
    }
}

fn key_of(item: &Item) -> String {
    match item {
        Item::App(a) => a.target.to_lowercase(),
        // The first app stays the same when a group is renamed or gets another icon.
        Item::Group(g) => format!("group:{}", g.apps.first().map_or("", |a| &a.target).to_lowercase()),
    }
}

/// Presses keys together, like a person would, to open parts of Windows that have no other door.
fn press_keys(keys: &[VIRTUAL_KEY]) {
    let key = |k: &VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: flags, ..Default::default() } },
    };
    let down = keys.iter().map(|k| key(k, KEYBD_EVENT_FLAGS(0)));
    let up = keys.iter().rev().map(|k| key(k, KEYEVENTF_KEYUP));
    let all: Vec<INPUT> = down.chain(up).collect();
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}

/// Whether a mouse button is down, or was since the last time this was asked.
fn mouse_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|b| unsafe { GetAsyncKeyState(b.0 as i32) } != 0).contains(&true)
}

fn choose_picture() -> Option<String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let kinds =
            [COMDLG_FILTERSPEC { pszName: w!("Pictures and icons"), pszSpec: w!("*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.ico") }];
        dialog.SetFileTypes(&kinds).ok()?;
        dialog.Show(None).ok()?;
        win::take(dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}
