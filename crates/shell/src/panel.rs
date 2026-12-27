//! The glass panels: an opened group, its icon picker, menus, and how every part of a panel looks.
//! What the larger panels contain is in `views.rs`.
//!
//! A panel is just a list of `Part`s with a place, a look and what happens on a click. Drawing
//! and clicking both use that list, so they can never disagree.

use crate::catalog::{Found, Sort};
use crate::paint::*;
use sotaui_core::config::{App, BarLayout, Group, GroupIcon, Quick, SearchKeys};
use sotaui_core::glyphs;
use sotaui_core::layout::Rect;
use sotaui_core::symbols;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconTab {
    #[default]
    Apps,
    Symbol,
    Picture,
}

/// Everything a click in a panel can do. `usize` numbers are places on the bar.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Launch(String),
    Rename,
    OpenGroup(usize),
    OpenPicker(usize),
    Tab(IconTab),
    Color(&'static str),
    ChoosePicture,
    OpenAll(usize),
    Ungroup(usize),
    RemoveFromGroup(usize, usize),
    TakeOut(usize, usize),
    Activate(isize),
    CloseWindows(Vec<isize>),
    Pin(App),
    Unpin(usize),
    Layout(BarLayout),
    /// Opens the panel to choose what the bar shows.
    BarSettings,
    /// Shows something on the bar, or stops showing it.
    Show(OnBar),
    /// Changes the quick settings, or finishes that.
    EditQuick(bool),
    /// Can be dragged to another place.
    GrabQuick(Quick),
    AddQuick(Quick),
    RemoveQuick(Quick),
    UsualQuick,
    /// All notifications, or only the newest.
    AllNotices(bool),
    /// Opens the app a notification came from.
    OpenNotice(u32, String),
    /// The preview as large as the screen, or in its own size.
    Large(bool),
    /// Plays or pauses the previewed file, or turns its sound off and on.
    PlayFile,
    MuteFile,
    WindowsTaskbar,
    Autostart,
    PlayPause,
    Next,
    Previous,
    Quit,
    Glyph(char),
    /// Chooses apps for a group.
    AddApps(usize),
    /// Puts an app into a group, or takes it out again.
    Toggle(usize, App),
    /// Opens a menu to choose a group for the app.
    ChooseGroup(App),
    AddToGroup(usize, App),
    NewGroup(App),
    OpenAsAdmin(String),
    ShowInFolder(String),
    Copy(String),
    PinToStart(App),
    UnpinFromStart(App),
    /// Between the pinned apps and all apps in the Start menu.
    AllApps(bool),
    PowerMenu,
    Power(Power),
    Switch(Switch),
    Slide(Slider),
    /// Goes to another month; 0 is the current one.
    Month(i32),
    Timer(u32),
    StopTimer,
    Settings,
    Set(Setting),
    SearchKeys(SearchKeys),
    Dismiss(u32),
    DismissAll,
    ClosePreview,
    /// A click on the icon of a background app.
    Tray(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Switch {
    Wifi,
    Bluetooth,
    Dark,
    Mute,
    Microphone,
    KeepAwake,
}

/// Everything on the bar that can be hidden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OnBar {
    Network,
    Sound,
    Battery,
    BatteryPercent,
    Controls,
    Time,
    Seconds,
    Date,
    News,
    Song,
    Microphone,
    Camera,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slider {
    Sound,
    Brightness,
    /// The place in a previewed song or video.
    Time,
}

/// Things that can be turned on and off in the settings menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    AutoHide,
    WindowsKey,
    AltTab,
    WindowsE,
    Preview,
    ReplaceExplorer,
    DesktopMenu,
}

/// A name being typed. The old one starts out selected, so typing replaces it.
#[derive(Clone, Debug, PartialEq)]
pub struct Naming {
    pub text: String,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Title(String),
    /// A group's name.
    Name(String),
    /// The same while it is being changed.
    Naming(Naming),
    App(App),
    Dots,
    Tab(&'static str, bool),
    Color(u32, u32, bool),
    Hint(&'static str),
    Row(String, bool),
    Line,
    /// Where text is typed.
    Field {
        text: String,
        hint: &'static str,
        big: bool,
    },
    Section(&'static str),
    /// Any text: size, weight, alignment, soft colour.
    Text(String, f32, i32, Align, bool),
    /// A result of the search, and whether it is the chosen one.
    Found(Found, bool),
    /// Only the icon.
    Icon(Found),
    Button(String, bool),
    /// A round button with a symbol; line width 0 fills it.
    Round(&'static str, f32),
    Switch {
        symbol: &'static str,
        name: &'static str,
        state: String,
        on: bool,
    },
    Slider(&'static str, f32),
    /// Something that is on or off, with a switch at its end.
    Toggle(String, bool),
    /// The same as `Switch`, while the quick settings are being changed.
    Movable {
        symbol: &'static str,
        name: &'static str,
        used: bool,
        held: bool,
    },
    /// The round sign on a movable part: plus or minus.
    Badge(bool),
    /// How far a song or video is.
    Track(f32),
    /// Where the video is; it is a window of its own.
    Video,
    Card,
    /// A picture by its name.
    Picture(String, f32),
    Day {
        number: u32,
        faded: bool,
        today: bool,
    },
    Glyph(char, bool),
    /// An app that can be ticked.
    Pick(App, bool),
    /// An open window: its picture's name, title, app, and whether it is the chosen one.
    Window(String, String, App, bool),
    /// Shows how far a list is scrolled.
    Bar,
    Tray(usize),
    /// Lines of a text file, and the first one to show.
    Lines(Arc<Vec<String>>, usize),
}

/// The height of a line in the text preview.
pub const LINE: f32 = 19.0;

/// Everything a panel cannot draw by itself.
pub struct Drawer<'a> {
    pub icons: &'a dyn Fn(&Canvas, &App, Rect),
    pub pictures: &'a dyn Fn(&str) -> Option<Picture>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub rect: Rect,
    pub look: Look,
    pub action: Option<Action>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub parts: Vec<Part>,
}

const NAME_FONT: Font = font(16.0, 600, Align::Left);
const ROW_FONT: Font = font(14.0, 400, Align::Left);

pub fn part(rect: Rect, look: Look, action: Option<Action>) -> Part {
    Part { rect, look, action }
}

/// The little bar next to a list that is longer than its place.
pub fn scroll_bar(all: Rect, rows: usize, shown: usize, first: usize) -> Part {
    let h = (all.h * shown as f32 / rows as f32).max(24.0);
    let way = first as f32 / (rows - shown).max(1) as f32;
    part(Rect { y: all.y + (all.h - h) * way.min(1.0), h, ..all }, Look::Bar, None)
}

/// The box around a group's name.
fn name_field(r: Rect) -> Rect {
    Rect::new(r.x - 10.0, r.y + 2.0, r.w + 10.0, r.h - 4.0)
}

/// The apps of a group. The sizes are the ones from GroupLauncher.
pub fn group(index: usize, group: &Group, editing: Option<&Naming>) -> Content {
    let count = group.apps.len();
    let columns = 4.max((count as f32).sqrt().ceil() as usize);
    let width = 24.0 + 88.0 * columns as f32;
    let mut parts = vec![
        part(
            Rect::new(18.0, 10.0, width - 90.0, 40.0),
            match editing {
                Some(naming) => Look::Naming(naming.clone()),
                None => Look::Name(group.name.clone()),
            },
            Some(Action::Rename),
        ),
        part(Rect::new(width - 56.0, 10.0, 40.0, 40.0), Look::Dots, Some(Action::OpenPicker(index))),
    ];
    for (i, app) in group.apps.iter().enumerate() {
        let (column, row) = ((i % columns) as f32, (i / columns) as f32);
        parts.push(part(
            Rect::new(12.0 + 88.0 * column, 54.0 + 90.0 * row, 88.0, 90.0),
            Look::App(app.clone()),
            Some(Action::Launch(app.target.clone())),
        ));
    }
    Content { width, height: 66.0 + 90.0 * count.div_ceil(columns).max(1) as f32, radius: 16.0, parts }
}

/// The icons shown at once in the picker.
const GLYPH_ROWS: usize = 6;

pub fn glyph_rows(typed: &str) -> usize {
    glyphs::search(typed).len().div_ceil(8).saturating_sub(GLYPH_ROWS)
}

/// Chooses a group's icon.
pub fn picker(index: usize, group: &Group, tab: IconTab, typed: &str, first: usize) -> Content {
    let width = 376.0;
    let inner = width - 32.0;
    let mut parts = vec![part(Rect::new(18.0, 16.0, inner, 24.0), Look::Title(format!("Icon for {}", group.name)), None)];
    let third = (inner - 8.0) / 3.0;
    for (i, (name, kind)) in
        [("App icons", IconTab::Apps), ("Symbol", IconTab::Symbol), ("Picture", IconTab::Picture)].into_iter().enumerate()
    {
        let r = Rect::new(20.0 + third * i as f32, 58.0, third, 38.0);
        parts.push(part(r, Look::Tab(name, tab == kind), Some(Action::Tab(kind))));
    }
    let mut y = 112.0;
    let (now, shade) = match &group.icon {
        GroupIcon::Symbol { symbol, color } => (symbol.as_str(), color.as_str()),
        _ => ("", ""),
    };
    match tab {
        IconTab::Apps => {
            parts.push(part(Rect::new(18.0, y, inner, 40.0), Look::Hint("Shows the first four apps of the group"), None));
            y += 48.0;
        }
        IconTab::Symbol => {
            let size = inner / 8.0;
            let field = Rect::new(16.0, y, inner, 38.0);
            parts.push(part(field, Look::Field { text: typed.into(), hint: "Search icons", big: false }, None));
            y += 46.0;
            let chosen = glyphs::read(now);
            let found = glyphs::search(typed);
            for (i, glyph) in found.iter().skip(first * 8).take(GLYPH_ROWS * 8).enumerate() {
                let r = Rect::new(16.0 + size * (i % 8) as f32, y + 42.0 * (i / 8) as f32, size, 42.0);
                parts.push(part(r.inset(2.0), Look::Glyph(*glyph, Some(*glyph) == chosen), Some(Action::Glyph(*glyph))));
            }
            let rows = found.len().div_ceil(8);
            if rows > GLYPH_ROWS {
                parts.push(scroll_bar(Rect::new(width - 9.0, y, 4.0, 42.0 * GLYPH_ROWS as f32), rows, GLYPH_ROWS, first));
            }
            y += 42.0 * GLYPH_ROWS as f32 + 8.0;
            let size = inner / symbols::GROUP_COLORS.len() as f32;
            for (i, (name, top, bottom)) in symbols::GROUP_COLORS.iter().enumerate() {
                let r = Rect::new(16.0 + size * i as f32, y, size, 44.0);
                parts.push(part(r, Look::Color(*top, *bottom, *name == shade), Some(Action::Color(name))));
            }
            y += 52.0;
        }
        IconTab::Picture => {
            let r = Rect::new(16.0, y, inner, 40.0);
            parts.push(part(r, Look::Row("Choose a picture or icon file...".into(), false), Some(Action::ChoosePicture)));
            y += 48.0;
        }
    }
    parts.push(part(Rect::new(0.0, y, width, 1.0), Look::Line, None));
    y += 9.0;
    for (name, action) in [
        ("Open the group", Action::OpenGroup(index)),
        ("Add apps...", Action::AddApps(index)),
        ("Open all apps", Action::OpenAll(index)),
        ("Ungroup", Action::Ungroup(index)),
    ] {
        parts.push(part(Rect::new(8.0, y, width - 16.0, 40.0), Look::Row(name.into(), false), Some(action)));
        y += 40.0;
    }
    Content { width, height: y + 8.0, radius: 16.0, parts }
}

pub enum Entry {
    Row(String, bool, Action),
    Line,
}

pub fn row(text: &str, action: Action) -> Entry {
    Entry::Row(text.into(), false, action)
}

pub fn menu(painter: &Painter, entries: Vec<Entry>) -> Content {
    let widest = entries.iter().map(|e| match e {
        Entry::Row(text, checked, _) => painter.text_width(text, ROW_FONT) + if *checked { 28.0 } else { 0.0 },
        Entry::Line => 0.0,
    });
    let width = (widest.fold(0.0, f32::max) + 40.0).clamp(180.0, 380.0).ceil();
    let mut y = 6.0;
    let mut parts = Vec::new();
    for entry in entries {
        match entry {
            Entry::Row(text, checked, action) => {
                parts.push(part(Rect::new(6.0, y, width - 12.0, 36.0), Look::Row(text, checked), Some(action)));
                y += 36.0;
            }
            Entry::Line => {
                parts.push(part(Rect::new(0.0, y + 4.0, width, 1.0), Look::Line, None));
                y += 9.0;
            }
        }
    }
    Content { width, height: y + 6.0, radius: 12.0, parts }
}

impl Content {
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let at = |p: &Part| p.action.is_some() && p.rect.contains(x, y);
        // The small signs lie on top of the part they belong to.
        let sign = self.parts.iter().position(|p| matches!(p.look, Look::Badge(_)) && at(p));
        sign.or_else(|| self.parts.iter().position(at))
    }

    /// The next part for an arrow key: `(1, 0)` is right, `(0, -1)` is up.
    pub fn step(&self, from: Option<usize>, (dx, dy): (i32, i32)) -> Option<usize> {
        let usable = || self.parts.iter().enumerate().filter(|(_, p)| p.action.is_some());
        let first_app = || usable().find(|(_, p)| matches!(p.look, Look::App(_) | Look::Pick(..))).or_else(|| usable().next());
        let Some(from) = from else { return first_app().map(|(i, _)| i) };
        let here = self.parts[from].rect;
        // The closest one in that direction; being off to the side counts double.
        usable()
            .filter(|(i, _)| *i != from)
            .filter_map(|(i, p)| {
                let (x, y) = (p.rect.center_x() - here.center_x(), p.rect.center_y() - here.center_y());
                let (ahead, aside) = if dx != 0 { (x * dx as f32, y.abs()) } else { (y * dy as f32, x.abs()) };
                (ahead > 1.0).then_some((i, ahead + 2.0 * aside))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
            .or(Some(from))
    }

    /// `seen` is the part of the picture `behind` that this panel covers, from 0 to 1.
    pub fn paint(
        &self,
        c: &Canvas,
        painter: &Painter,
        behind: Option<&Picture>,
        seen: Rect,
        over: Option<usize>,
        drawer: &Drawer,
    ) {
        let all = Rect::new(0.0, 0.0, self.width, self.height);
        c.glass(all, self.radius, behind.map(|p| (p, seen)), (rgb(0x282f3f, 0.84), rgb(0x161b27, 0.88)));
        if let Some(first) = self.parts.iter().find(|p| matches!(p.look, Look::Tab(..))) {
            let r = first.rect;
            c.fill(Rect::new(16.0, r.y - 4.0, self.width - 32.0, r.h + 8.0), 11.0, white(0.1));
        }
        for (i, p) in self.parts.iter().enumerate() {
            let r = p.rect;
            let hot = over == Some(i);
            match &p.look {
                Look::Title(text) => c.text(text, r, NAME_FONT, TEXT),
                Look::Name(text) => {
                    if hot {
                        c.fill(name_field(r), 9.0, white(0.08));
                    }
                    c.text(text, r, NAME_FONT, TEXT);
                }
                Look::Naming(Naming { text, selected }) => {
                    c.fill(name_field(r), 9.0, white(0.12));
                    let width = painter.text_width(text, NAME_FONT);
                    if *selected {
                        let marked = Rect::new(r.x - 2.0, r.y + 8.0, (width + 4.0).min(r.w - 4.0), r.h - 16.0);
                        c.fill(marked, 3.0, rgb(0x7cc0ff, 0.35));
                    }
                    c.text(text, r, NAME_FONT, TEXT);
                    if !*selected {
                        let end = (r.x + width + 1.0).min(r.right() - 4.0);
                        c.fill(Rect::new(end, r.y + 10.0, 1.5, 20.0), 0.75, ACCENT);
                    }
                }
                Look::App(app) => {
                    if hot {
                        c.fill(r, 10.0, white(0.12));
                    }
                    (drawer.icons)(c, app, Rect::new(r.center_x() - 24.0, r.y + 11.0, 48.0, 48.0));
                    c.text(&app.name, Rect::new(r.x + 4.0, r.y + 63.0, r.w - 8.0, 20.0), font(13.0, 400, Align::Center), TEXT);
                }
                Look::Dots => {
                    if hot {
                        c.fill(r, 9.0, white(0.12));
                    }
                    for i in [-1.0, 0.0, 1.0] {
                        c.fill(Rect::new(r.center_x() + 6.5 * i - 1.6, r.center_y() - 1.6, 3.2, 3.2), 1.6, TEXT);
                    }
                }
                Look::Tab(text, on) => {
                    if *on || hot {
                        c.fill(r, 8.0, white(if *on { 0.24 } else { 0.08 }));
                    }
                    c.text(text, r, font(14.0, 600, Align::Center), TEXT);
                }
                Look::Color(top, bottom, on) => {
                    let place = Rect::new(r.center_x() - 14.0, r.center_y() - 14.0, 28.0, 28.0);
                    if *on || hot {
                        c.outline(place.inset(-5.0), 13.0, white(if *on { 1.0 } else { 0.35 }), 2.5);
                    }
                    c.fill_gradient(place, 9.0, rgb(*top, 1.0), rgb(*bottom, 1.0));
                }
                Look::Hint(text) => c.text(text, r, ROW_FONT, TEXT_SOFT),
                Look::Row(text, checked) => {
                    if hot {
                        c.fill(r, 9.0, white(0.12));
                    }
                    let room = if *checked { 44.0 } else { 20.0 };
                    c.text(text, Rect::new(r.x + 10.0, r.y, r.w - room, r.h), ROW_FONT, TEXT);
                    if *checked {
                        c.symbol(symbols::CHECK, Rect::new(r.right() - 28.0, r.center_y() - 9.0, 18.0, 18.0), 24.0, ACCENT, 2.4);
                    }
                }
                Look::Line => c.fill(r, 0.0, white(0.12)),
                Look::Field { text, hint, big } => {
                    let f = font(if *big { 22.0 } else { 15.0 }, 400, Align::Left);
                    let mut inside = Rect::new(r.x + 14.0, r.y, r.w - 28.0, r.h);
                    if *big {
                        let size = 24.0;
                        c.symbol(symbols::SEARCH, Rect::new(r.x, r.center_y() - 12.0, size, size), 24.0, TEXT, 2.0);
                        inside = Rect::new(r.x + 38.0, r.y, r.w - 38.0, r.h);
                    } else {
                        c.fill(r, 9.0, white(0.1));
                    }
                    if text.is_empty() {
                        c.text(hint, Rect::new(inside.x + 3.0, inside.y, inside.w, inside.h), f, rgb(0xcdd5e3, 0.62));
                    }
                    // A long text shows its end, because that is where the typing happens.
                    let width = painter.text_width(text, f);
                    let shift = (width - inside.w + 4.0).max(0.0);
                    c.clip(inside, || {
                        c.text(text, Rect::new(inside.x - shift, inside.y, width + 40.0, inside.h), f, TEXT);
                    });
                    let h = f.size * 1.25;
                    c.fill(Rect::new(inside.x + width - shift + 1.0, r.center_y() - h / 2.0, 1.5, h), 0.75, ACCENT);
                }
                Look::Section(text) => c.text(text, r, font(14.0, 600, Align::Left), TEXT),
                Look::Text(text, size, weight, align, soft) => {
                    c.text(text, r, font(*size, *weight, *align), if *soft { TEXT_SOFT } else { TEXT });
                }
                Look::Found(found, on) => {
                    if *on || hot {
                        c.fill(r, 10.0, if *on { rgb(0x4e86c8, 0.5) } else { white(0.09) });
                    }
                    let side = (r.h - 16.0).min(40.0);
                    paint_found(c, drawer, found, Rect::new(r.x + 10.0, r.center_y() - side / 2.0, side, side));
                    let x = r.x + 22.0 + side;
                    let text = Rect::new(x, r.center_y() - 20.0, r.right() - x - 10.0, 21.0);
                    c.text(&found.app.name, text, font(14.0, 600, Align::Left), TEXT);
                    c.text(
                        &found.detail,
                        Rect { y: text.bottom() - 1.0, h: 18.0, ..text },
                        font(12.0, 400, Align::Left),
                        TEXT_SOFT,
                    );
                }
                Look::Icon(found) => paint_found(c, drawer, found, r),
                Look::Button(text, main) => {
                    let color = match (*main, hot) {
                        (true, false) => rgb(0x5aa9ff, 1.0),
                        (true, true) => rgb(0x7cbcff, 1.0),
                        (false, false) => white(0.12),
                        (false, true) => white(0.2),
                    };
                    c.fill(r, 9.0, color);
                    c.text(text, r, font(14.0, 600, Align::Center), if *main { rgb(0x07121f, 1.0) } else { TEXT });
                }
                Look::Round(path, line) => {
                    if hot {
                        c.fill(r, 10.0, white(0.14));
                    }
                    c.symbol(path, r.inset(r.w * 0.24), 24.0, TEXT, *line);
                }
                Look::Switch { symbol, name, state, on } => {
                    c.fill(r, 12.0, white(if hot { 0.14 } else { 0.08 }));
                    let tile = Rect::new(r.x + 12.0, r.center_y() - 19.0, 38.0, 38.0);
                    c.fill(tile, 10.0, if *on { rgb(0x5aa9ff, 1.0) } else { white(0.13) });
                    c.symbol(symbol, tile.inset(8.5), 24.0, if *on { rgb(0x07121f, 1.0) } else { TEXT }, 2.0);
                    let text = Rect::new(tile.right() + 11.0, r.center_y() - 20.0, r.right() - tile.right() - 19.0, 21.0);
                    c.text(name, text, font(14.0, 600, Align::Left), TEXT);
                    c.text(state, Rect { y: text.bottom() - 1.0, h: 18.0, ..text }, font(12.0, 400, Align::Left), TEXT_SOFT);
                }
                Look::Slider(symbol, value) => {
                    c.fill(r, 11.0, white(if hot { 0.17 } else { 0.12 }));
                    let done = Rect { w: (r.w * value).max(r.h), ..r };
                    c.fill(done, 11.0, rgb(0x5aa9ff, 1.0));
                    c.fill(Rect::new(done.right() - 9.0, r.y + 9.0, 4.0, r.h - 18.0), 2.0, white(0.95));
                    c.symbol(symbol, Rect::new(r.x + 11.0, r.center_y() - 10.0, 20.0, 20.0), 24.0, rgb(0x07121f, 1.0), 2.0);
                }
                Look::Toggle(text, on) => {
                    if hot {
                        c.fill(r, 9.0, white(0.08));
                    }
                    c.text(text, Rect::new(r.x + 10.0, r.y, r.w - 70.0, r.h), ROW_FONT, TEXT);
                    let track = Rect::new(r.right() - 52.0, r.center_y() - 11.0, 42.0, 22.0);
                    c.fill(track, 11.0, if *on { rgb(0x5aa9ff, 1.0) } else { white(0.18) });
                    let x = if *on { track.right() - 19.0 } else { track.x + 3.0 };
                    c.fill(Rect::new(x, track.y + 3.0, 16.0, 16.0), 8.0, white(1.0));
                }
                Look::Movable { symbol, name, used, held } => {
                    c.fill(
                        r,
                        12.0,
                        white(if *held {
                            0.26
                        } else if hot {
                            0.16
                        } else if *used {
                            0.1
                        } else {
                            0.05
                        }),
                    );
                    let sign = Rect::new(r.x + 14.0, r.center_y() - 10.0, 20.0, 20.0);
                    c.symbol(symbol, sign, 24.0, if *used { TEXT } else { TEXT_SOFT }, 2.0);
                    let text = Rect::new(r.x + 44.0, r.y, r.w - 80.0, r.h);
                    c.text(name, text, font(14.0, 600, Align::Left), if *used { TEXT } else { TEXT_SOFT });
                }
                Look::Badge(plus) => {
                    let disc = r.inset(5.0);
                    let color = if *plus { rgb(0x5aa9ff, 1.0) } else { white(if hot { 0.4 } else { 0.22 }) };
                    c.fill(disc, disc.w / 2.0, color);
                    let ink = if *plus { rgb(0x07121f, 1.0) } else { TEXT };
                    c.symbol(if *plus { symbols::PLUS } else { "M6 12h12" }, disc.inset(3.5), 24.0, ink, 3.2);
                }
                Look::Track(value) => {
                    let line = Rect::new(r.x, r.center_y() - 2.5, r.w, 5.0);
                    c.fill(line, 2.5, white(0.2));
                    let done = line.w * value.clamp(0.0, 1.0);
                    c.fill(Rect { w: done.max(5.0), ..line }, 2.5, ACCENT);
                    let side = if hot { 15.0 } else { 12.0 };
                    c.fill(Rect::new(r.x + done - side / 2.0, r.center_y() - side / 2.0, side, side), side / 2.0, white(1.0));
                }
                Look::Video => {
                    c.fill(r, 6.0, rgb(0, 1.0));
                    if let Some(still) = (drawer.pictures)("preview") {
                        c.picture_inside(&still, r, 6.0);
                    }
                }
                Look::Card => c.fill(r, 12.0, white(if hot { 0.14 } else { 0.08 })),
                Look::Picture(name, radius) => match (drawer.pictures)(name) {
                    Some(picture) => c.picture_inside(&picture, r, *radius),
                    None if name == "song" => {
                        c.fill_gradient(r, *radius, rgb(0xff7a97, 1.0), rgb(0xd4144e, 1.0));
                        c.symbol(symbols::group_symbol("music"), r.inset(r.w * 0.2), 24.0, TEXT, 2.0);
                    }
                    None => c.fill(r, *radius, white(0.1)),
                },
                Look::Day { number, faded, today } => {
                    let side = r.h.min(r.w) - 4.0;
                    let disc = Rect::new(r.center_x() - side / 2.0, r.center_y() - side / 2.0, side, side);
                    if *today {
                        c.fill(disc, side / 2.0, rgb(0x5aa9ff, 1.0));
                    }
                    let color = match (*today, *faded) {
                        (true, _) => rgb(0x07121f, 1.0),
                        (_, true) => rgb(0xcdd5e3, 0.4),
                        _ => TEXT,
                    };
                    let weight = if *today { 700 } else { 400 };
                    c.text(&number.to_string(), r, font(14.0, weight, Align::Center), color);
                }
                Look::Glyph(glyph, on) => {
                    if *on || hot {
                        c.fill(r, 9.0, white(if *on { 0.26 } else { 0.13 }));
                    }
                    c.text(&glyph.to_string(), r, Font { face: Face::Icons, ..font(19.0, 400, Align::Center) }, TEXT);
                }
                Look::Pick(app, on) => {
                    if *on || hot {
                        c.fill(r.inset(2.0), 11.0, if *on { rgb(0x5aa9ff, 0.25) } else { white(0.1) });
                    }
                    (drawer.icons)(c, app, Rect::new(r.center_x() - 22.0, r.y + 11.0, 44.0, 44.0));
                    let name = Rect::new(r.x + 6.0, r.y + 60.0, r.w - 12.0, 20.0);
                    c.text(&app.name, name, font(13.0, 400, Align::Center), TEXT);
                    if *on {
                        let tick = Rect::new(r.right() - 28.0, r.y + 7.0, 20.0, 20.0);
                        c.fill(tick, 10.0, rgb(0x5aa9ff, 1.0));
                        c.symbol(symbols::CHECK, tick.inset(4.0), 24.0, rgb(0x07121f, 1.0), 3.2);
                    }
                }
                Look::Window(picture, title, app, on) => {
                    if *on || hot {
                        c.fill(r, 13.0, white(if *on { 0.14 } else { 0.07 }));
                    }
                    if *on {
                        c.outline(r, 13.0, ACCENT, 2.5);
                    }
                    (drawer.icons)(c, app, Rect::new(r.x + 12.0, r.y + 11.0, 24.0, 24.0));
                    c.text(title, Rect::new(r.x + 44.0, r.y + 10.0, r.w - 56.0, 26.0), font(14.0, 600, Align::Left), TEXT);
                    let view = Rect::new(r.x + 12.0, r.y + 46.0, r.w - 24.0, r.h - 58.0);
                    match (drawer.pictures)(picture) {
                        Some(picture) => c.picture_inside(&picture, view, 7.0),
                        None => {
                            c.fill(view, 8.0, white(0.06));
                            let icon = Rect::new(view.center_x() - 28.0, view.center_y() - 28.0, 56.0, 56.0);
                            (drawer.icons)(c, app, icon);
                        }
                    }
                }
                Look::Bar => c.fill(r, 2.0, white(0.3)),
                Look::Lines(lines, first) => {
                    c.fill(r, 10.0, rgb(0x0d111b, 0.72));
                    let shown = ((r.h - 20.0) / LINE) as usize;
                    // Room for the largest line number.
                    let digits = lines.len().to_string().len().max(3) as f32;
                    let side = digits * 7.6 + 14.0;
                    for (i, line) in lines.iter().enumerate().skip(*first).take(shown) {
                        let y = r.y + 10.0 + LINE * (i - first) as f32;
                        let number = Font { face: Face::Mono, ..font(13.0, 400, Align::Right) };
                        c.text(&(i + 1).to_string(), Rect::new(r.x, y, side, LINE), number, rgb(0x8b95a8, 0.75));
                        let place = Rect::new(r.x + side + 16.0, y, r.w - side - 28.0, LINE);
                        c.text(line, place, Font { face: Face::Mono, ..font(13.5, 400, Align::Left) }, TEXT);
                    }
                }
                Look::Tray(index) => {
                    if hot {
                        c.fill(r, 9.0, white(0.14));
                    }
                    if let Some(icon) = (drawer.pictures)(&format!("tray:{index}")) {
                        let side = (r.w * 0.5).round();
                        c.picture(&icon, Rect::new(r.center_x() - side / 2.0, r.center_y() - side / 2.0, side, side), 0.0, 1.0);
                    }
                }
            }
        }
    }
}

fn paint_found(c: &Canvas, drawer: &Drawer, found: &Found, r: Rect) {
    let (symbol, color) = match found.sort {
        Sort::App | Sort::File | Sort::Folder => return (drawer.icons)(c, &found.app, r),
        Sort::Setting => (symbols::group_symbol("settings"), "graphite"),
        Sort::Sum => (symbols::SUM, "orange"),
        Sort::Web => (symbols::group_symbol("web"), "blue"),
    };
    let (top, bottom) = symbols::group_color(color);
    c.fill_gradient(r, r.w * 0.23, rgb(top, 1.0), rgb(bottom, 1.0));
    c.edge_light(r, r.w * 0.23, 0.45, 0.1);
    c.symbol(symbol, r.inset(r.w * 0.2), 24.0, white(1.0), 2.0);
}
