//! The glass panels above the bar: an opened group, its icon picker, and menus.
//!
//! A panel is just a list of `Part`s with a place, a look and what happens on a click. Drawing
//! and clicking both use that list, so they can never disagree.

use crate::paint::*;
use sotaui_core::config::{App, BarLayout, Group, GroupIcon};
use sotaui_core::layout::Rect;
use sotaui_core::symbols;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconTab {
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
    Symbol(&'static str),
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
    NowPlaying,
    WindowsTaskbar,
    Autostart,
    Next,
    Previous,
    Quit,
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
    Symbol(&'static str, bool),
    Color(u32, u32, bool),
    Hint(&'static str),
    Row(String, bool),
    Line,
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

fn part(rect: Rect, look: Look, action: Option<Action>) -> Part {
    Part { rect, look, action }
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

/// Chooses a group's icon.
pub fn picker(index: usize, group: &Group, tab: IconTab) -> Content {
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
            let size = (inner - 5.0 * 6.0) / 6.0;
            for (i, (name, path)) in symbols::GROUP_SYMBOLS.iter().enumerate() {
                let r = Rect::new(16.0 + (size + 6.0) * (i % 6) as f32, y + 56.0 * (i / 6) as f32, size, 50.0);
                parts.push(part(r, Look::Symbol(path, *name == now), Some(Action::Symbol(name))));
            }
            y += 56.0 * symbols::GROUP_SYMBOLS.len().div_ceil(6) as f32 + 4.0;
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
        self.parts.iter().position(|p| p.action.is_some() && p.rect.contains(x, y))
    }

    /// The next part for an arrow key: `(1, 0)` is right, `(0, -1)` is up.
    pub fn step(&self, from: Option<usize>, (dx, dy): (i32, i32)) -> Option<usize> {
        let usable = || self.parts.iter().enumerate().filter(|(_, p)| p.action.is_some());
        let first_app = || usable().find(|(_, p)| matches!(p.look, Look::App(_))).or_else(|| usable().next());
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

    pub fn paint(
        &self,
        c: &Canvas,
        painter: &Painter,
        behind: Option<&Picture>,
        over: Option<usize>,
        icons: &dyn Fn(&Canvas, &App, Rect),
    ) {
        let all = Rect::new(0.0, 0.0, self.width, self.height);
        let whole = Rect::new(0.0, 0.0, 1.0, 1.0);
        c.glass(all, self.radius, behind.map(|p| (p, whole)), (rgb(0x282f3f, 0.84), rgb(0x161b27, 0.88)));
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
                    icons(c, app, Rect::new(r.x + 20.0, r.y + 11.0, 48.0, 48.0));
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
                Look::Symbol(path, on) => {
                    c.fill(
                        r,
                        11.0,
                        white(if *on {
                            0.26
                        } else if hot {
                            0.15
                        } else {
                            0.07
                        }),
                    );
                    let place = Rect::new(r.center_x() - 13.0, r.center_y() - 13.0, 26.0, 26.0);
                    c.symbol(path, place, 24.0, TEXT, 1.8);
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
            }
        }
    }
}
