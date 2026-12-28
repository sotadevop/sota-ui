//! The running taskbar: keeps track of windows, icons and the mouse, and reacts to everything.

use crate::apps::{self, Loader};
use crate::bar::{Bar, LiveView, START_INSET, Scene, Slot, paint_item};
use crate::catalog::{Ask, Catalog, Found};
use crate::control::{Control, Controls};
use crate::in_use::{self, InUse};
use crate::layer::*;
use crate::media::{Order, Player, Song};
use crate::notices::{self, Notices};
use crate::paint::*;
use crate::panel::{self, Action, Content, Drawer, Entry, IconTab, Setting, Slider};
use crate::status::{self, Status};
use crate::views::Notice;
use crate::win::{self, Screen};
use crate::{autostart, desktop, explorer, keys, takeover, tasks, thumbs, tray};
use sotaui_core::config::*;
use sotaui_core::drag::{self, Drop};
use sotaui_core::glass::{self, Image};
use sotaui_core::identity::Identity;
use sotaui_core::layout::{LIVE_SMALL, LIVE_WIDTH, Layout, MARGIN, Part, Rect, TILE};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

mod actions;
mod hide;
mod panels;
mod peek;
mod switch;

const TIMER_CLOCK: usize = 1;
const TIMER_TASKS: usize = 2;
const TIMER_TIP: usize = 3;
const TIMER_PANEL: usize = 4;
const TIMER_HIDE: usize = 5;
const TIMER_EDGE: usize = 6;
const TIMER_COUNT: usize = 7;
const TIMER_PREVIEW: usize = 9;
const TIMER_PICTURE: usize = 10;
const TIMER_ALT: usize = 11;
const HOTKEY_SEARCH: i32 = 1;
const HOTKEY_SWITCH: i32 = 2;
const HOTKEY_SWITCH_BACK: i32 = 3;

struct Window {
    hwnd: HWND,
    identity: Identity,
    app: App,
}

/// What an open panel shows. The number is the group's place on the bar.
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    Group(usize),
    Picker(usize),
    /// Chooses apps for a group.
    Chooser(usize),
    /// A menu, with the part of the bar it belongs to.
    Menu(Option<Part>),
    /// Chooses what is on the bar.
    Bar,
    Start,
    Search,
    Quick,
    Calendar,
    Switcher,
    Preview,
}

/// Where a panel opens.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// Above this place on the bar, in design pixels.
    Above(f32),
    /// In the middle of the screen, a little higher.
    Middle,
    /// Right at the mouse.
    Pointer,
}

/// What was typed, scrolled and chosen in a panel.
#[derive(Clone, Default)]
struct State {
    text: String,
    /// Rows that are scrolled out of view.
    first: usize,
    chosen: usize,
    found: Vec<Found>,
    /// All apps, all notifications, or the preview as large as the screen.
    show_all: bool,
    /// The quick settings are being changed.
    arranging: bool,
    /// Months from now, in the calendar.
    month: i32,
    editing: Option<panel::Naming>,
    tab: IconTab,
}

struct Panel {
    layer: Layer,
    shadow: Shadow,
    shows: Shows,
    state: State,
    place: Place,
    content: Content,
    behind: Option<Picture>,
    /// The size of the picture behind the glass, in design pixels: how far the panel can grow.
    room: (f32, f32),
    over: Option<usize>,
    /// The slider being dragged.
    slide: Option<Slider>,
    /// The quick setting being dragged, and the one it changed places with last.
    held: Option<(Quick, Option<Quick>)>,
    /// Where the mouse holds the panel while it is moved.
    grabbed: Option<(i32, i32)>,
    /// How far it was moved from its usual place.
    moved: (i32, i32),
    /// When it started to slide in.
    opened: Instant,
    /// When its window was made.
    made: Instant,
    settled: bool,
    /// The window that had the keyboard before.
    before: HWND,
    x: i32,
    y: i32,
}

/// Something that happens right now and gets a place next to the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Live {
    Song,
    Timer,
    Microphone,
    Camera,
}

struct Countdown {
    end: Instant,
    /// Set once the time is up and somebody still has to notice.
    over: bool,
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
    /// Windows in the order they were used, the current one first.
    used: Vec<isize>,
    icons: RefCell<HashMap<String, Option<Picture>>>,
    loader: Loader,
    player: Player,
    song: Option<Song>,
    art: Option<Picture>,
    live: Vec<Live>,
    countdown: Option<Countdown>,
    catalog: Catalog,
    apps: Arc<Vec<App>>,
    recent: Vec<Found>,
    /// Made when the quick settings open for the first time.
    control: Option<Control>,
    tray: Vec<tray::Icon>,
    notices: Notices,
    /// Newest first.
    notice_list: Vec<Notice>,
    /// The newest one the user has seen.
    seen_notice: Option<u32>,
    next_news: Instant,
    controls: Controls,
    user: String,
    switching: Option<switch::Switching>,
    thumbs: thumbs::Thumbs,
    /// Set while Windows is kept from sleeping.
    awake: bool,
    peek: peek::Peek,
    in_use: InUse,
    in_use_news: std::sync::mpsc::Receiver<InUse>,
    /// An almost invisible line at the bottom of the screen that brings the bar back.
    edge: Layer,
    /// Where the mouse was when that line appeared.
    edge_mouse: POINT,
    /// 0 when the bar is on the screen, 1 when it is out of view.
    away: f32,
    hidden: bool,
    last_use: Instant,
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
            used: Vec::new(),
            button_down: false,
            attention: HashSet::new(),
            icons: Default::default(),
            loader: Loader::new(poster(host, WM_ICONS)),
            player: Player::new(poster(host, WM_SONG)),
            song: None,
            art: None,
            live: Vec::new(),
            countdown: None,
            catalog: Catalog::new(poster(host, WM_FOUND)),
            apps: Default::default(),
            recent: Vec::new(),
            control: None,
            tray: Vec::new(),
            notices: Notices::new(poster(host, WM_NOTICES)),
            notice_list: Vec::new(),
            seen_notice: None,
            next_news: Instant::now(),
            controls: Controls::default(),
            user: win::user_name(),
            switching: None,
            thumbs: thumbs::Thumbs::new(poster(host, WM_THUMBS)),
            awake: false,
            peek: peek::Peek::new(host),
            in_use: InUse::default(),
            in_use_news: in_use::watch(poster(host, WM_IN_USE)),
            edge: Layer::new(Kind::Bar)?,
            edge_mouse: POINT::default(),
            away: 0.0,
            hidden: false,
            last_use: Instant::now(),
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
        // There is one file explorer. Windows' icon stays where it is if both are on the bar.
        let is_explorer = |i: &Item| matches!(i, Item::App(a) if apps::is_explorer(&a.target));
        if ui.config.items.iter().filter(|i| is_explorer(i)).count() > 1 {
            ui.config.items.retain(|i| !matches!(i, Item::App(a) if a.target == apps::FILES));
        }
        for item in &mut ui.config.items {
            if let Item::App(a) = item
                && a.target == apps::FILES
            {
                a.name = apps::files_app().name;
            }
        }
        ui.save();
        ui.status = ui.reader.read(ui.config.shown.seconds);
        ui.load_wallpaper();
        explorer::hide();
        ui.reserve_space();
        ui.refresh_windows();
        keys::start(host);
        tray::start(host);
        ui.notices.ask(notices::Ask::Refresh);
        ui.set_keys();
        // Long enough to see where the bar goes.
        ui.last_use = Instant::now() + Duration::from_secs(2);
        ui.reveal();
        unsafe {
            let _ = RegisterShellHookWindow(host);
            DragAcceptFiles(ui.bar_layer.hwnd, true);
            SetTimer(Some(host), TIMER_CLOCK, status::until_next_tick(ui.config.shown.seconds), None);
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

    pub fn shut_down(&mut self) {
        let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.host, ..Default::default() };
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut data);
            let _ = DeregisterShellHookWindow(self.host);
            for key in [HOTKEY_SEARCH, HOTKEY_SWITCH, HOTKEY_SWITCH_BACK] {
                let _ = UnregisterHotKey(Some(self.host), key);
            }
        }
        self.bar_layer.hide();
        self.bar_shadow.layer.hide();
        self.edge.hide();
        explorer::restore();
    }

    fn refresh_windows(&mut self) {
        let now = tasks::list();
        self.windows.retain(|w| now.contains(&w.hwnd));
        let gone = |name: &str| {
            let id = name.strip_prefix("window:").and_then(|id| id.parse::<isize>().ok());
            id.is_some_and(|id| !now.iter().any(|w| w.0 as isize == id))
        };
        self.icons.borrow_mut().retain(|name, _| !gone(name));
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
            if self.active != front {
                // Once it has settled, a picture of it is taken for the window switcher.
                unsafe {
                    SetTimer(Some(self.host), TIMER_PICTURE, 700, None);
                }
            }
            self.active = front;
            let id = front.0 as isize;
            self.used.retain(|w| *w != id);
            self.used.insert(0, id);
            self.used.truncate(64);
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
        self.live = self.live_now();
        let live: Vec<f32> = self.live.iter().map(|l| if *l == Live::Song { LIVE_WIDTH } else { LIVE_SMALL }).collect();
        let width = self.screen.width() as f32 / self.screen.scale;
        let status = crate::bar::status_widths(&self.painter, &self.config.shown, &self.status);
        self.bar.layout = Layout::new(self.config.layout, self.slots.len(), &live, status, width);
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
        // Large icons, as in the search preview, are loaded separately.
        let large = r.w > TILE * 1.2;
        let key = if large { format!("large:{}", app.target.to_lowercase()) } else { app.target.to_lowercase() };
        let known = self.icons.borrow().get(&key).cloned();
        match known {
            Some(Some(icon)) => c.picture(&icon, r, 0.0, 1.0),
            Some(None) => {
                c.fill_gradient(r, r.w * 0.23, rgb(0x7d889c, 1.0), rgb(0x363e4d, 1.0));
                let letter: String = app.name.chars().take(1).flat_map(char::to_uppercase).collect();
                c.text(&letter, r, font(r.h * 0.5, 600, Align::Center), white(1.0));
            }
            None => {
                self.icons.borrow_mut().insert(key.clone(), None);
                let size = if large { r.w } else { TILE * 1.15 };
                self.loader.load(&key, &app.target, (size * self.screen.scale) as i32, false);
            }
        }
    }

    fn group_picture(&self, path: &str) -> Option<Picture> {
        let key = path.to_lowercase();
        if let Some(known) = self.icons.borrow().get(&key) {
            return known.clone();
        }
        self.icons.borrow_mut().insert(key.clone(), None);
        self.loader.load(&key, path, (TILE * 1.15 * self.screen.scale) as i32, true);
        None
    }

    fn take_icons(&mut self) {
        while let Ok((key, image)) = self.loader.done.try_recv() {
            if let Some(picture) = image.and_then(|i| self.painter.picture(&i)) {
                self.icons.borrow_mut().insert(key, Some(picture));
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
        let sliding = self.slide_bar(dt);
        if !self.is_away() && (self.dirty || self.moving || sliding) {
            self.moving = self.bar.advance(&self.slots, dt, self.animate);
            self.dirty = false;
            self.draw_bar();
            more |= self.moving || sliding;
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
            shown: &self.config.shown,
            news: self.notice_list.first().is_some_and(|n| Some(n.id) != self.seen_notice),
            live: self.live.iter().map(|l| self.live_view(*l)).collect(),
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
        let down = self.way_down();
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
        self.bar_layer.show(x, y + down, 1.0);
        let radius = sotaui_core::layout::BAR_RADIUS * self.bar.layout.scale;
        let first = !self.bar_shadow.layer.is_visible();
        self.bar_shadow.show(&self.bar.pieces, radius, x, y + down, scale, 1.0);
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
        let pictures = |name: &str| self.named_picture(name);
        let drawer = Drawer { icons: &icons, pictures: &pictures };
        let (width, height) = ((p.content.width * scale).ceil() as i32, (p.content.height * scale).ceil() as i32);
        let (content, behind, over) = (&p.content, p.behind.as_ref(), p.over);
        let whole_screen = matches!(p.shows, Shows::Switcher | Shows::Preview);
        let (sw, sh) = (self.screen.width() as f32, self.screen.height() as f32);
        let (left, top) = ((p.x - self.screen.full.left) as f32, (p.y - self.screen.full.top) as f32);
        let (seen, behind) = if whole_screen {
            (Rect::new(left / sw, top / sh, width as f32 / sw, height as f32 / sh), self.wallpaper.as_ref())
        } else {
            (p.seen(), behind)
        };
        p.layer.paint(&self.painter, width, height, scale, |c| content.paint(c, &self.painter, behind, seen, over, &drawer));
        p.layer.show(p.x, y, eased);
        let first = !p.shadow.layer.is_visible();
        let whole = [Rect::new(0.0, 0.0, p.content.width, p.content.height)];
        p.shadow.show(&whole, p.content.radius, p.x, y, scale, eased);
        if first {
            p.shadow.layer.place_behind(&p.layer);
        }
        if p.shows == Shows::Preview {
            self.peek.place_video(&p.content, p.x, y, scale);
        }
        p.settled = t >= 1.0;
        let more = !p.settled;
        self.panel = Some(p);
        more
    }

    // ---------------------------------------------------------------- panels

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
        // The preview stays while other files are clicked; `peek.rs` closes it.
        if pressed
            && self.panel.as_ref().is_some_and(|p| p.shows != Shows::Preview)
            && unsafe { GetCursorPos(&mut point) }.is_ok()
            && !self.is_ours(unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) })
        {
            self.close_panel(false);
        }
    }

    fn close_panel(&mut self, give_back_keyboard: bool) {
        self.finish_rename(true);
        if self.panel.as_ref().is_some_and(|p| matches!(p.shows, Shows::Start | Shows::Search)) {
            self.catalog.ask(Ask::Forget);
        }
        self.peek_over(Shows::Start);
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
            Some(Part::Live(i)) => l.live.get(i).map_or(l.width / 2.0, Rect::center_x),
            Some(Part::Status | Part::Clock) => l.status.center_x(),
            Some(Part::Start) => l.start.center_x(),
            None => l.width / 2.0,
        }
    }

    fn finish_rename(&mut self, keep: bool) {
        let Some(p) = &mut self.panel else { return };
        let (Some(name), Shows::Group(i)) = (p.state.editing.take(), p.shows) else { return };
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
        let Item::App(app) = &slot.item else { return self.open_picker(index) };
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
        entries.push(panel::row("Add to a group...", Action::ChooseGroup(app.clone())));
        if !slot.windows.is_empty() {
            let text = if slot.windows.len() == 1 { "Close window" } else { "Close all windows" };
            entries.push(panel::row(text, Action::CloseWindows(slot.windows.clone())));
        }
        self.open_menu(Some(Part::Item(index)), entries, Place::Above(self.anchor(Some(Part::Item(index)))));
    }

    fn window_entries(&self, slot: &Slot) -> Vec<Entry> {
        let row = |id: &isize| {
            let title = win::title(HWND(*id as _));
            Entry::Row(title, *id == self.active.0 as isize, Action::Activate(*id))
        };
        slot.windows.iter().map(row).collect()
    }

    fn bar_menu(&mut self, x: f32) {
        let entries = vec![
            panel::row("Customize the bar...", Action::BarSettings),
            Entry::Row("Hide the taskbar when not in use".into(), self.config.auto_hide, Action::Set(Setting::AutoHide)),
            panel::row("Keys...", Action::Settings),
            Entry::Row("Start with Windows".into(), autostart::is_on(), Action::Autostart),
            Entry::Row("Show the Windows taskbar".into(), self.windows_taskbar, Action::WindowsTaskbar),
            Entry::Line,
            panel::row("Close sotaUI", Action::Quit),
        ];
        self.open_menu(None, entries, Place::Above(x));
    }

    // ---------------------------------------------------------------- mouse on the bar

    fn click(&mut self, part: Part) {
        // A second click on the same thing closes what the first one opened.
        let toggles = self.panel.as_ref().is_some_and(|p| match (p.shows, part) {
            (Shows::Group(open), Part::Item(i)) => open == i,
            (Shows::Menu(of), _) => of == Some(part),
            (Shows::Start, Part::Start) | (Shows::Quick, Part::Status) | (Shows::Calendar, Part::Clock) => true,
            _ => false,
        });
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
                            return self.open_menu(Some(part), entries, Place::Above(self.anchor(Some(part))));
                        }
                    },
                }
            }
            Part::Start => return self.open(Shows::Start),
            Part::Status => return self.open(Shows::Quick),
            Part::Clock => return self.open(Shows::Calendar),
            Part::Live(i) => match self.live.get(i) {
                Some(Live::Song) => self.player.order(Order::PlayPause),
                Some(Live::Timer) if self.countdown.as_ref().is_some_and(|c| c.over) => self.stop_timer(),
                Some(Live::Timer) => return self.open(Shows::Calendar),
                Some(Live::Microphone) => _ = win::open("ms-settings:privacy-microphone"),
                Some(Live::Camera) => _ = win::open("ms-settings:privacy-webcam"),
                None => {}
            },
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
            Part::Item(i) => match self.slots.get(i).map(|s| &s.item) {
                Some(Item::App(a)) => a.name.clone(),
                Some(Item::Group(g)) => g.name.clone(),
                None => return self.hide_tip(),
            },
            Part::Live(i) => match (self.live.get(i), &self.song) {
                (Some(Live::Song), Some(s)) if s.artist.is_empty() => s.title.clone(),
                (Some(Live::Song), Some(s)) => format!("{}, {}", s.title, s.artist),
                (Some(Live::Timer), _) => "Timer".into(),
                (Some(Live::Microphone), _) => format!("Microphone in use by {}", self.in_use.microphone.join(", ")),
                (Some(Live::Camera), _) => format!("Camera in use by {}", self.in_use.camera.join(", ")),
                _ => return self.hide_tip(),
            },
            Part::Status => {
                let sound = self.status.volume.map_or("Muted".into(), |v| format!("Volume {:.0}%", v * 100.0));
                match self.status.battery {
                    Some(b) => format!("{sound}, battery {}%", b.percent),
                    None => sound,
                }
            }
            Part::Clock => "Calendar, notifications and timer".into(),
        };
        self.show_tip(part, &text, 14.0);
    }

    fn show_tip(&mut self, part: Part, text: &str, above: f32) {
        let x = self.bar_left() + (self.anchor(Some(part)) * self.screen.scale) as i32;
        self.show_words(text, x, self.bar_y - (above * self.screen.scale) as i32);
        self.tip_for = Some((part, text.to_string()));
    }

    /// Shows a line of text, centred above this place on the screen.
    fn show_words(&mut self, text: &str, x: i32, y: i32) {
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
        let x = (x - size.0 / 2).min(self.screen.full.right - size.0 - 8).max(self.screen.full.left + 8);
        self.tip.show(x, y - size.1, 1.0);
        self.tip.raise();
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
        // While the bar is out of view, the line at the edge gets that message.
        if m.id == WM_CLOSE && (m.hwnd == self.bar_layer.hwnd || m.hwnd == self.edge.hwnd) {
            self.quit = true;
        } else if m.hwnd == self.bar_layer.hwnd {
            self.handle_bar(m);
        } else if m.hwnd == self.edge.hwnd {
            self.handle_edge(m);
        } else if self.panel.as_ref().is_some_and(|p| p.layer.hwnd == m.hwnd) {
            self.handle_panel(m);
        } else if self.peek.is_video(m.hwnd) {
            if m.id == WM_LBUTTONUP {
                self.act(Action::PlayFile);
            }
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
                Some(part @ Part::Live(i)) if self.live.get(i) == Some(&Live::Song) => {
                    let entries = vec![panel::row("Next song", Action::Next), panel::row("Previous song", Action::Previous)];
                    self.open_menu(Some(part), entries, Place::Above(self.anchor(Some(part))));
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
            WM_FOUND => self.take_answers(),
            WM_CONTROLS => self.take_controls(),
            WM_KEYS => self.key_pressed(m.w),
            WM_TRAY => self.take_tray(),
            WM_NOTICES => self.take_notices(),
            WM_THUMBS => self.take_thumbs(),
            WM_PREVIEW => self.take_preview(),
            WM_MEDIA => self.media_news(m.w as u32, m.l as u32),
            WM_IN_USE => {
                while let Ok(now) = self.in_use_news.try_recv() {
                    self.in_use = now;
                }
                self.arrange();
            }
            WM_HOTKEY => match m.w as i32 {
                HOTKEY_SWITCH => self.switch_by_hotkey(keys::SWITCH_NEXT),
                HOTKEY_SWITCH_BACK => self.switch_by_hotkey(keys::SWITCH_BACK),
                _ => self.toggle_search(),
            },
            WM_STATUS | WM_POWERBROADCAST => self.refresh_status(),
            WM_TASKS => self.refresh_windows_soon(),
            WM_TIMER => match m.w {
                TIMER_CLOCK => {
                    self.refresh_status();
                    if !self.windows_taskbar {
                        explorer::hide_if_shown();
                    }
                    // With seconds on the clock, this runs far more often than there is news.
                    if !self.config.shown.seconds || Instant::now() >= self.next_news {
                        self.next_news = Instant::now() + Duration::from_secs(30);
                        self.notices.ask(notices::Ask::Refresh);
                    }
                    unsafe {
                        SetTimer(Some(self.host), TIMER_CLOCK, status::until_next_tick(self.config.shown.seconds), None);
                    }
                }
                TIMER_TASKS => {
                    unsafe {
                        let _ = KillTimer(Some(self.host), TIMER_TASKS);
                    }
                    self.refresh_windows();
                }
                TIMER_PANEL => self.watch_clicks(),
                TIMER_HIDE => self.maybe_hide(),
                TIMER_EDGE => self.edge_reached(),
                TIMER_COUNT => self.count_down(),
                TIMER_PREVIEW => self.follow_selection(),
                TIMER_PICTURE => self.take_picture(),
                TIMER_ALT => self.watch_alt(),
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
                desktop::listen(self.config.desktop_menu && !self.fullscreen);
                if self.fullscreen {
                    self.close_panel(false);
                    self.hide_tip();
                    self.bar_layer.hide();
                    self.bar_shadow.layer.hide();
                    self.edge.hide();
                } else if self.is_away() {
                    self.show_edge();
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
                    if self.is_away() {
                        self.show_edge();
                    }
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
        let status = self.reader.read(self.config.shown.seconds);
        if status != self.status {
            self.status = status;
            self.arrange();
        }
    }

    #[cfg(debug_assertions)]
    pub fn demo_notices(&mut self, count: u32) {
        let notice = |id| Notice {
            id,
            app: "Mail".into(),
            title: format!("Message {id}"),
            text: "Can you have a look at the new drawings before lunch?".into(),
            time: "14:05".into(),
            target: String::new(),
        };
        self.notice_list = (1..=count).map(notice).collect();
        self.dirty = true;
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
