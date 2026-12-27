//! Our own right-click menus: a sheet of dark glass with everything Windows and other programs
//! want to offer in it. `shell_menu.rs` finds out what that is.
//!
//! `open` only returns once something was chosen or the menu was closed, like the menus of
//! Windows do. So it must not be called while a `RefCell` is borrowed.

use crate::layer::{self, Kind, Layer, Shadow};
use crate::paint::*;
use crate::win::Screen;
use sotaui_core::glass::{self, Image};
use sotaui_core::layout::Rect;
use sotaui_core::{menu, symbols};
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const ROW: f32 = 32.0;
const EDGE: f32 = 6.0;
const RADIUS: f32 = 12.0;
const BUTTON: f32 = 58.0;
const BUTTONS: f32 = 56.0;
/// Where the text starts, behind the icon.
const TEXT_LEFT: f32 = 38.0;
const ROW_FONT: Font = font(14.0, 400, Align::Left);
const MAIN_FONT: Font = font(14.0, 600, Align::Left);
const KEYS_FONT: Font = font(12.0, 400, Align::Right);
const BUTTON_FONT: Font = font(11.0, 400, Align::Center);
/// How long the mouse has to rest on an entry until its menu opens.
const REST: Duration = Duration::from_millis(160);

#[derive(Clone, Default)]
pub enum Sign {
    #[default]
    None,
    Symbol(&'static str),
    Image(Image),
}

#[derive(Clone, Default)]
pub struct Entry {
    /// What `open` returns. Never 0.
    pub id: u32,
    pub text: String,
    pub keys: String,
    pub letter: Option<char>,
    pub sign: Sign,
    pub off: bool,
    pub checked: bool,
    /// What a double click would do.
    pub main: bool,
    pub more: More,
}

#[derive(Clone, Default)]
pub enum More {
    #[default]
    Nothing,
    /// These entries.
    Here(Vec<Option<Entry>>),
    /// A menu of Windows, and its place in the menu it belongs to. Asked for when it opens,
    /// because some programs only fill it then.
    Windows(HMENU, u32),
}

/// What is in a menu. In the lists, `None` is a line.
#[derive(Clone, Default)]
pub struct Menu {
    /// Shown as a row of buttons at the top.
    pub buttons: Vec<Entry>,
    pub entries: Vec<Option<Entry>>,
}

struct Item {
    rect: Rect,
    entry: Entry,
    button: bool,
    picture: Option<Picture>,
}

/// One open sheet.
struct Sheet {
    layer: Layer,
    shadow: Shadow,
    behind: Option<Picture>,
    items: Vec<Item>,
    lines: Vec<f32>,
    over: Option<usize>,
    /// The entry whose menu is open.
    opened: Option<usize>,
    width: f32,
    height: f32,
    /// The height of everything, which may not fit on the screen, and how far it is scrolled.
    whole: f32,
    scrolled: f32,
}

impl Sheet {
    fn new(
        p: &Painter,
        content: Menu,
        at: (i32, i32),
        beside: Option<(i32, i32)>,
        screen: &Screen,
        keyboard: bool,
    ) -> Option<Self> {
        let k = screen.scale;
        let widest = content.entries.iter().flatten().map(|e| {
            let keys = if e.keys.is_empty() { 0.0 } else { p.text_width(&e.keys, KEYS_FONT) + 26.0 };
            p.text_width(&e.text, if e.main { MAIN_FONT } else { ROW_FONT }) + keys
        });
        let width = (widest.fold(0.0, f32::max) + TEXT_LEFT + 46.0).clamp(200.0, 440.0);
        let width = width.max(content.buttons.len() as f32 * BUTTON + 2.0 * EDGE).ceil();
        let mut y = EDGE;
        let mut items = Vec::new();
        let mut lines = Vec::new();
        let mut add = |rect, entry: Entry, button| {
            let picture = if let Sign::Image(image) = &entry.sign { p.picture(image) } else { None };
            items.push(Item { rect, entry, button, picture });
        };
        if !content.buttons.is_empty() {
            let w = (width - 2.0 * EDGE) / content.buttons.len() as f32;
            for (i, entry) in content.buttons.into_iter().enumerate() {
                add(Rect::new(EDGE + w * i as f32, y, w, BUTTONS), entry, true);
            }
            lines.push(y + BUTTONS + 4.0);
            y += BUTTONS + 9.0;
        }
        for entry in content.entries {
            match entry {
                Some(entry) => {
                    add(Rect::new(EDGE, y, width - 2.0 * EDGE, ROW), entry, false);
                    y += ROW;
                }
                None => {
                    lines.push(y + 4.0);
                    y += 9.0;
                }
            }
        }
        if items.is_empty() {
            return None;
        }
        let whole = y + EDGE;
        let area = &screen.full;
        let height = whole.min((area.bottom - area.top) as f32 / k - 16.0);
        let size = ((width * k).ceil() as i32, (height * k).ceil() as i32);
        // The first entry of the new menu is next to the one it belongs to.
        let at = (at.0, if beside.is_some() { at.1 - (EDGE * k) as i32 } else { at.1 });
        let space = (area.left + 4, area.top + 4, area.right - 4, area.bottom - 4);
        let (x, y) = menu::place(at, size, beside, space);
        let behind = Surface::screenshot(x, y, size.0, size.1).and_then(|i| p.picture(&glass::frost(&i, 34.0 * k, 1.7)));
        let mut layer = Layer::new(if keyboard { Kind::Panel } else { Kind::Bar }).ok()?;
        (layer.x, layer.y) = (x, y);
        let mut sheet = Self {
            layer,
            shadow: Shadow::new().ok()?,
            behind,
            items,
            lines,
            over: None,
            opened: None,
            width,
            height,
            whole,
            scrolled: 0.0,
        };
        sheet.paint_layer(p, k);
        sheet.shadow.make(&sheet.area(), RADIUS, k);
        Some(sheet)
    }

    fn area(&self) -> [Rect; 1] {
        [Rect::new(0.0, 0.0, self.width, self.height)]
    }

    fn show(&mut self, k: f32) {
        let (x, y) = (self.layer.x, self.layer.y);
        self.layer.show(x, y, 1.0);
        self.shadow.show(&self.area(), RADIUS, x, y, k, 1.0);
        self.shadow.layer.place_behind(&self.layer);
    }

    fn draw(&mut self, p: &Painter, k: f32) {
        self.paint_layer(p, k);
        self.layer.show(self.layer.x, self.layer.y, 1.0);
    }

    fn paint_layer(&mut self, p: &Painter, k: f32) {
        let (w, h) = ((self.width * k).ceil() as i32, (self.height * k).ceil() as i32);
        let mut layer = std::mem::replace(&mut self.layer, Layer::empty());
        layer.paint(p, w, h, k, |c| self.paint(c));
        self.layer = layer;
    }

    fn paint(&self, c: &Canvas) {
        let all = Rect::new(0.0, 0.0, self.width, self.height);
        let seen = Rect::new(0.0, 0.0, 1.0, 1.0);
        c.glass(all, RADIUS, self.behind.as_ref().map(|b| (b, seen)), (rgb(0x282f3f, 0.86), rgb(0x161b27, 0.9)));
        c.clip(Rect::new(0.0, 1.0, self.width, self.height - 2.0), || {
            for y in &self.lines {
                c.fill(Rect::new(14.0, y - self.scrolled, self.width - 28.0, 1.0), 0.0, white(0.11));
            }
            for (i, item) in self.items.iter().enumerate() {
                let r = Rect { y: item.rect.y - self.scrolled, ..item.rect };
                if r.bottom() < 0.0 || r.y > self.height {
                    continue;
                }
                let hot = (self.over == Some(i) || self.opened == Some(i)) && !item.entry.off;
                if item.button { paint_button(c, item, r, hot) } else { paint_row(c, item, r, hot) }
            }
        });
        if self.whole > self.height {
            let h = self.height * self.height / self.whole;
            let y = self.scrolled / (self.whole - self.height) * (self.height - h - 8.0) + 4.0;
            c.fill(Rect::new(self.width - 5.0, y, 3.0, h), 1.5, white(0.3));
        }
    }

    fn hit(&self, x: i32, y: i32, k: f32) -> Option<usize> {
        let (x, y) = (x as f32 / k, y as f32 / k + self.scrolled);
        self.items.iter().position(|i| i.rect.contains(x, y))
    }

    fn scroll(&mut self, by: f32) {
        self.scrolled = (self.scrolled + by).clamp(0.0, self.whole - self.height);
    }

    /// Goes to the next entry for an arrow key, round and round.
    fn step(&mut self, forward: bool) {
        let usable = |i: &usize| !self.items[*i].entry.off;
        let count = self.items.len();
        // From the row of buttons, up and down leave the whole row.
        let buttons = self.items.iter().filter(|i| i.button).count();
        let start = match self.over {
            Some(i) if i < buttons => {
                if forward {
                    buttons
                } else {
                    count * 2 - 1
                }
            }
            Some(i) if forward => i + 1,
            Some(i) => i + count - 1,
            None if forward => buttons,
            None => count - 1,
        };
        let next = (0..count).map(|n| if forward { start + n } else { start + count - n } % count).find(usable);
        self.go_to(next);
    }

    fn step_aside(&mut self, forward: bool) -> bool {
        let Some(i) = self.over.filter(|i| self.items[*i].button) else { return false };
        let usable = |i: &usize| self.items[*i].button && !self.items[*i].entry.off;
        let next = if forward { (i + 1..self.items.len()).find(usable) } else { (0..i).rev().find(usable) };
        if next.is_some() {
            self.go_to(next);
        }
        true
    }

    fn go_to(&mut self, next: Option<usize>) {
        self.over = next.or(self.over);
        if let Some(r) = next.map(|i| self.items[i].rect) {
            let up = (self.scrolled - (r.y - EDGE)).max(0.0);
            let down = (r.bottom() + EDGE - self.scrolled - self.height).max(0.0);
            self.scroll(down - up);
        }
    }
}

fn paint_sign(c: &Canvas, item: &Item, r: Rect, ink: Color) {
    match (&item.picture, &item.entry.sign) {
        (Some(picture), _) => c.picture(picture, r, 0.0, if item.entry.off { 0.4 } else { 1.0 }),
        (_, Sign::Symbol(path)) => c.symbol(path, r.inset(-1.0), 24.0, ink, if *path == symbols::MORE { 3.0 } else { 1.7 }),
        _ => {}
    }
}

fn ink(item: &Item) -> Color {
    if item.entry.off { rgb(0xcdd5e3, 0.38) } else { TEXT }
}

fn paint_button(c: &Canvas, item: &Item, r: Rect, hot: bool) {
    if hot {
        c.fill(r.inset(1.0), 9.0, white(0.13));
    }
    paint_sign(c, item, Rect::new(r.center_x() - 9.0, r.y + 10.0, 18.0, 18.0), ink(item));
    let soft = if item.entry.off { ink(item) } else { TEXT_SOFT };
    c.text(&item.entry.text, Rect::new(r.x + 2.0, r.y + 33.0, r.w - 4.0, 17.0), BUTTON_FONT, soft);
}

fn paint_row(c: &Canvas, item: &Item, r: Rect, hot: bool) {
    let e = &item.entry;
    if hot {
        c.fill(r, 8.0, white(0.13));
    }
    let sign = Rect::new(r.x + 10.0, r.center_y() - 8.0, 16.0, 16.0);
    if e.checked {
        c.symbol(symbols::CHECK, sign, 24.0, ACCENT, 2.6);
    } else {
        paint_sign(c, item, sign, ink(item));
    }
    let text = Rect::new(r.x + TEXT_LEFT, r.y, r.w - TEXT_LEFT - 26.0, r.h);
    c.text(&e.text, text, if e.main { MAIN_FONT } else { ROW_FONT }, ink(item));
    if !matches!(e.more, More::Nothing) {
        c.symbol(symbols::RIGHT, Rect::new(r.right() - 22.0, r.center_y() - 7.0, 14.0, 14.0), 24.0, ink(item), 2.2);
    } else if !e.keys.is_empty() {
        c.text(&e.keys, Rect::new(r.x, r.y, r.w - 10.0, r.h), KEYS_FONT, rgb(0xcdd5e3, 0.6));
    }
}

/// Fills a menu of Windows when it is about to be shown.
pub type Fill<'a> = &'a dyn Fn(HMENU, u32) -> Vec<Option<Entry>>;

struct Open<'a> {
    painter: &'a Painter,
    screen: Screen,
    fill: Fill<'a>,
    sheets: Vec<Sheet>,
    /// The mouse rests on this entry of this sheet since then.
    resting: Option<(usize, usize, Instant)>,
    /// Where the mouse was last. Windows also reports it when only a window moved.
    mouse: (i32, i32),
    /// The window that has the keyboard while the menu is open, and whether it has had it yet:
    /// Windows can take a moment to hand it over.
    front: HWND,
    was_front: bool,
}

/// What a key or click leads to.
enum Next {
    Stay,
    Close,
    Chosen(u32),
}

thread_local! {
    static IS_OPEN: Cell<bool> = const { Cell::new(false) };
    static CLOSING: Cell<bool> = const { Cell::new(false) };
}

/// Closes the open menu of this thread, if there is one.
pub fn close() {
    CLOSING.set(IS_OPEN.get());
}

/// A menu that is drawn already, but not on the screen yet.
pub struct Drawn {
    sheet: Sheet,
    screen: Screen,
    at: POINT,
    keyboard: bool,
}

impl Drawn {
    /// Whether the mouse is still where the menu was drawn for. A hand is never quite still.
    pub fn fits(&self, at: POINT) -> bool {
        (self.at.x - at.x).abs() < 5 && (self.at.y - at.y).abs() < 5
    }
}

/// `keyboard`: the menu takes the keyboard, because the window it belongs to is part of another
/// program.
pub fn draw(painter: &Painter, content: Menu, at: POINT, keyboard: bool) -> Option<Drawn> {
    let screen = Screen::at(at);
    let sheet = Sheet::new(painter, content, (at.x, at.y), None, &screen, keyboard)?;
    Some(Drawn { sheet, screen, at, keyboard })
}

/// Shows a menu and waits for the answer.
pub fn open(painter: &Painter, content: Menu, at: POINT, keyboard: bool, fill: Fill) -> Option<u32> {
    open_drawn(painter, draw(painter, content, at, keyboard)?, fill)
}

pub fn open_drawn(painter: &Painter, drawn: Drawn, fill: Fill) -> Option<u32> {
    if IS_OPEN.replace(true) {
        return None;
    }
    let Drawn { sheet, screen, at, keyboard } = drawn;
    let mut open = Open {
        painter,
        screen,
        fill,
        sheets: vec![],
        resting: None,
        mouse: (at.x, at.y),
        front: HWND::default(),
        was_front: false,
    };
    let answer = open.run(sheet, keyboard);
    // Whatever the closed windows still had to say.
    drop(open);
    while layer::next().is_some() {}
    CLOSING.set(false);
    IS_OPEN.set(false);
    answer
}

impl Open<'_> {
    fn run(&mut self, mut first: Sheet, keyboard: bool) -> Option<u32> {
        first.show(self.screen.scale);
        let host = first.layer.hwnd;
        self.sheets.push(first);
        mouse_pressed();
        unsafe {
            if keyboard {
                crate::tasks::bring_forward(host);
            }
            SetTimer(Some(host), 1, 30, None);
        }
        self.front = if keyboard { host } else { unsafe { GetForegroundWindow() } };
        let mut message = MSG::default();
        loop {
            unsafe {
                if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                    // The program is ending; its own loop has to see that too.
                    PostQuitMessage(message.wParam.0 as i32);
                    return None;
                }
            }
            let ours = self.sheets.iter().any(|s| s.layer.hwnd == message.hwnd);
            let next = match message.message {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let next = self.key(VIRTUAL_KEY(message.wParam.0 as u16));
                    if let Some(next) = next {
                        next
                    } else {
                        // Makes a letter out of it, which arrives as WM_CHAR.
                        let _ = unsafe { TranslateMessage(&message) };
                        Next::Stay
                    }
                }
                WM_CHAR | WM_SYSCHAR => self.letter(char::from_u32(message.wParam.0 as u32)),
                WM_KEYUP | WM_SYSKEYUP => Next::Stay,
                WM_LBUTTONDOWN | WM_NCLBUTTONDOWN | WM_MBUTTONDOWN | WM_NCMBUTTONDOWN if !ours => Next::Close,
                WM_RBUTTONDOWN | WM_NCRBUTTONDOWN if !ours => {
                    // The next menu can open right away.
                    unsafe {
                        let _ = PostMessageW(Some(message.hwnd), message.message, message.wParam, message.lParam);
                    }
                    Next::Close
                }
                _ => {
                    unsafe {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                    Next::Stay
                }
            };
            let mut next = if CLOSING.take() { Next::Close } else { next };
            while let (Next::Stay, Some(m)) = (&next, layer::next()) {
                next = self.handle(m);
            }
            match next {
                Next::Stay => {}
                Next::Close => return None,
                Next::Chosen(id) => return Some(id),
            }
        }
    }

    fn handle(&mut self, m: layer::Message) -> Next {
        let Some(sheet) = self.sheets.iter().position(|s| s.layer.hwnd == m.hwnd) else { return Next::Stay };
        let (x, y) = m.point();
        match m.id {
            WM_MOUSEMOVE => {
                let s = &self.sheets[sheet];
                let at = (s.layer.x + x, s.layer.y + y);
                if std::mem::replace(&mut self.mouse, at) != at {
                    let over = s.hit(x, y, self.screen.scale);
                    self.hover(sheet, over);
                }
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some(i) = self.sheets[sheet].hit(x, y, self.screen.scale) {
                    return self.choose(sheet, i, false);
                }
            }
            WM_MOUSEWHEEL => {
                self.close_after(sheet);
                self.sheets[sheet].scroll((m.w >> 16) as i16 as f32 / -120.0 * ROW * 2.0);
                self.draw(sheet);
            }
            WM_TIMER => return self.tick(),
            WM_CLOSE => return Next::Close,
            _ => {}
        }
        Next::Stay
    }

    fn draw(&mut self, sheet: usize) {
        self.sheets[sheet].draw(self.painter, self.screen.scale);
    }

    fn hover(&mut self, sheet: usize, over: Option<usize>) {
        if self.sheets[sheet].over != over {
            self.sheets[sheet].over = over;
            self.resting = over.map(|i| (sheet, i, Instant::now()));
            self.draw(sheet);
        }
        // On the way back into a menu, the entry it belongs to stays marked.
        for i in 0..sheet {
            let opened = self.sheets[i].opened;
            if self.sheets[i].over != opened {
                self.sheets[i].over = opened;
                self.draw(i);
            }
        }
    }

    /// Runs a few times per second: opens menus, and notices clicks into other programs.
    fn tick(&mut self) -> Next {
        if let Some((sheet, item, since)) = self.resting
            && since.elapsed() >= REST
        {
            self.resting = None;
            if self.sheets.get(sheet).is_some_and(|s| s.over == Some(item) && s.opened != Some(item)) {
                self.close_after(sheet);
                self.open_more(sheet, item);
            }
        }
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let below = unsafe { WindowFromPoint(p) };
        let inside = self.sheets.iter().position(|s| s.layer.hwnd == below);
        if inside.is_none() && (p.x, p.y) != self.mouse {
            self.mouse = (p.x, p.y);
            for i in 0..self.sheets.len() {
                let opened = self.sheets[i].opened;
                if self.sheets[i].over != opened {
                    self.sheets[i].over = opened;
                    self.draw(i);
                }
            }
            self.resting = None;
        }
        // Another program came to the front, or was clicked.
        let there = unsafe { GetForegroundWindow() } == self.front;
        let elsewhere = self.was_front && !there;
        self.was_front |= there;
        if elsewhere || (mouse_pressed() && inside.is_none()) { Next::Close } else { Next::Stay }
    }

    fn close_after(&mut self, sheet: usize) {
        self.sheets.truncate(sheet + 1);
        self.sheets[sheet].opened = None;
    }

    fn open_more(&mut self, sheet: usize, item: usize) -> bool {
        let entry = self.sheets[sheet].items[item].entry.clone();
        let entries = match entry.more {
            _ if entry.off => return false,
            More::Nothing => return false,
            More::Here(entries) => entries,
            More::Windows(menu, index) => (self.fill)(menu, index),
        };
        let s = &self.sheets[sheet];
        let k = self.screen.scale;
        let y = s.layer.y + ((s.items[item].rect.y - s.scrolled) * k) as i32;
        let beside = (s.layer.x + (4.0 * k) as i32, s.layer.x + ((s.width - 4.0) * k) as i32);
        let content = Menu { buttons: vec![], entries: menu::tidy(entries) };
        let Some(mut new) = Sheet::new(self.painter, content, (0, y), Some(beside), &self.screen, false) else { return false };
        new.show(k);
        self.sheets.push(new);
        self.sheets[sheet].opened = Some(item);
        self.sheets[sheet].over = Some(item);
        self.draw(sheet);
        true
    }

    fn choose(&mut self, sheet: usize, item: usize, by_key: bool) -> Next {
        let entry = &self.sheets[sheet].items[item].entry;
        if entry.off {
            return Next::Stay;
        }
        if matches!(entry.more, More::Nothing) {
            return Next::Chosen(entry.id);
        }
        if self.sheets[sheet].opened != Some(item) {
            self.close_after(sheet);
            self.resting = None;
            if self.open_more(sheet, item) && by_key {
                let last = self.sheets.len() - 1;
                self.sheets[last].step(true);
                self.draw(last);
            }
        }
        Next::Stay
    }

    /// `None` if the key means nothing here, and may be a letter.
    fn key(&mut self, key: VIRTUAL_KEY) -> Option<Next> {
        let last = self.sheets.len() - 1;
        self.resting = None;
        let over = self.sheets[last].over;
        match key {
            VK_ESCAPE | VK_LEFT if last > 0 => {
                self.close_after(last - 1);
                self.draw(last - 1);
                return Some(Next::Stay);
            }
            VK_ESCAPE | VK_MENU | VK_F10 | VK_LWIN | VK_RWIN | VK_APPS => return Some(Next::Close),
            VK_DOWN => self.sheets[last].step(true),
            VK_UP => self.sheets[last].step(false),
            VK_LEFT => _ = self.sheets[last].step_aside(false),
            VK_RIGHT if self.sheets[last].step_aside(true) => {}
            VK_RIGHT => {
                let more = |i: &usize| !matches!(self.sheets[last].items[*i].entry.more, More::Nothing);
                if let Some(i) = over.filter(more) {
                    return Some(self.choose(last, i, true));
                }
            }
            VK_RETURN | VK_SPACE => return Some(over.map_or(Next::Stay, |i| self.choose(last, i, true))),
            _ => return None,
        }
        self.draw(last);
        Some(Next::Stay)
    }

    fn letter(&mut self, letter: Option<char>) -> Next {
        let Some(letter) = letter.and_then(|l| l.to_lowercase().next()).filter(|l| l.is_alphanumeric()) else {
            return Next::Stay;
        };
        let last = self.sheets.len() - 1;
        let s = &mut self.sheets[last];
        let fits = |i: &usize| {
            let e = &s.items[*i].entry;
            !e.off && e.letter.or_else(|| e.text.to_lowercase().chars().next()) == Some(letter)
        };
        let all: Vec<usize> = (0..s.items.len()).filter(fits).collect();
        match all[..] {
            [] => Next::Stay,
            [only] => self.choose(last, only, true),
            // Several entries with that letter: one after the other.
            [first, ..] => {
                let next = all.iter().copied().find(|i| Some(*i) > s.over).unwrap_or(first);
                s.go_to(Some(next));
                self.draw(last);
                Next::Stay
            }
        }
    }
}

/// Whether a mouse button is down, or was since the last time this was asked.
fn mouse_pressed() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|b| unsafe { GetAsyncKeyState(b.0 as i32) } != 0).contains(&true)
}
