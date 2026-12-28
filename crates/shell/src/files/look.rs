//! Where everything in the file explorer's window is, and how it looks. The list of files itself
//! is drawn by Windows.

use super::details::Facts;
use crate::paint::*;
use sotaui_core::config::App;
use sotaui_core::layout::Rect;
use sotaui_core::symbols;
use sotaui_core::tree::Row;

pub const TITLE: f32 = 44.0;
/// The address and, below it, the row of buttons for files.
pub const TOOLS: f32 = 50.0 + ROW;
const ROW: f32 = 40.0;
pub const SIDE: f32 = 212.0;
pub const FOOT: f32 = 28.0;
const WINDOW_BUTTON: f32 = 46.0;
const SEARCH_WIDTH: f32 = 230.0;
/// The pane with the details of the selected file.
const PANE: f32 = 280.0;

const MINIMIZE: &str = "M7 12h10";
const MAXIMIZE: &str = "M7.5 7.5h9v9h-9z";
const RESTORE: &str = "M7 9.5h7.5V17H7zM9.5 9.5V7H17v7.5h-2.5";
const NEW_FOLDER: &str = "M3 18V7a1 1 0 0 1 1-1h5l2 2.5h8a1 1 0 0 1 1 1V11M3 18a1 1 0 0 0 1 1h8M18 14v7M14.5 17.5h7";
/// Buttons that cannot do anything right now.
const OFF: Color = rgb(0xcdd5e3, 0.3);
/// A window with a pane on the right.
const DETAILS: &str = "M4 5h16v14H4zM14 5v14M16.5 9h1M16.5 12h1";
const CHEVRON: &str = "M10 8l4 4l-4 4";
const UNFOLDED: &str = "M8 10l4 4l4-4";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Back,
    Forward,
    Up,
    Refresh,
    NewFolder,
    Edit(Edit),
    View,
    /// Shows or hides the details.
    Details,
    /// The window with everything about the selected file.
    Properties,
    /// Lets the user type a path.
    Address,
    Search,
    Crumb(usize),
    Place(usize),
    ThisPc,
    /// Opens or closes a folder on the left.
    Unfold(usize),
    Tab(usize),
    CloseTab(usize),
    NewTab,
    Minimize,
    Maximize,
    Close,
}

/// What the buttons do with the selected files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
}

impl Edit {
    /// The name Windows has for it, the same in every language.
    pub fn verb(self) -> &'static str {
        match self {
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::Rename => "rename",
            Self::Delete => "delete",
        }
    }
}

/// Which of the buttons can do something right now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Able {
    pub cut: bool,
    pub copy: bool,
    pub paste: bool,
    pub rename: bool,
    pub delete: bool,
}

#[derive(Clone, Debug)]
pub enum Look {
    Tool(&'static str, bool),
    /// A button with a word next to its symbol.
    Worded(&'static str, &'static str, bool),
    /// The same for something that is switched on or off.
    Switch(&'static str, &'static str, bool),
    Line,
    /// The picture of the selected file.
    Picture,
    Name(String),
    Kind(String),
    Fact(String, String),
    WindowButton(&'static str),
    Field,
    Crumb(String, bool),
    Place(Row, bool),
    Fold(bool),
    /// Where in the folders on the left the window is.
    Bar,
    Section(&'static str),
    Tab(App, String, bool),
    Small(&'static str),
    SearchSign,
    /// The words in an empty text field.
    Hint(&'static str),
    Foot(String),
}

#[derive(Clone, Debug)]
pub struct Part {
    pub rect: Rect,
    pub look: Look,
    pub action: Option<Do>,
}

/// Everything the window needs to know to be drawn. Sizes are in design pixels.
pub struct Scene<'a> {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
    pub tabs: &'a [App],
    pub current: usize,
    pub crumbs: &'a [String],
    pub back: bool,
    pub forward: bool,
    pub up: bool,
    pub can_add: bool,
    pub able: Able,
    /// The places on the left with the folders opened there.
    pub rows: &'a [Row],
    /// How many of them are scrolled out of sight.
    pub first_row: usize,
    /// The place that is open.
    pub open: Option<usize>,
    /// The details, unless they are switched off.
    pub details: Option<&'a Facts>,
    pub foot: &'a str,
    pub typing_address: bool,
    /// Whether to say what the search field is for.
    pub search_hint: bool,
}

const CRUMB_FONT: Font = font(14.0, 400, Align::Center);
const ROW_FONT: Font = font(13.0, 400, Align::Left);

/// The list of files.
pub fn list(width: f32, height: f32, details: bool) -> Rect {
    let right = if details && has_room(width) { PANE } else { 8.0 };
    Rect::new(SIDE, TITLE + TOOLS, width - SIDE - right, height - TITLE - TOOLS - FOOT)
}

fn indent(row: &Row) -> f32 {
    12.0 * row.depth.min(6) as f32
}

fn side_height(rows: &[Row]) -> f32 {
    36.0 * (rows.len() + rows.iter().filter(|r| r.first_drive).count()) as f32
}

/// How far the folders on the left can be scrolled.
pub fn last_row(rows: &[Row], height: f32) -> usize {
    let missing = side_height(rows) - (height - TITLE - TOOLS - 10.0);
    ((missing / 36.0).ceil().max(0.0) as usize).min(rows.len().saturating_sub(1))
}

/// In a narrow window the files need the space more than their details.
fn has_room(width: f32) -> bool {
    width >= SIDE + PANE + 380.0
}

pub fn address(width: f32) -> Rect {
    let left = 12.0 + 4.0 * 36.0 + 8.0;
    Rect::new(left, TITLE + 7.0, search(width).x - left - 10.0, 36.0)
}

pub fn search(width: f32) -> Rect {
    let w = SEARCH_WIDTH.min(width * 0.25);
    Rect::new(width - w - 12.0, TITLE + 7.0, w, 36.0)
}

pub fn arrange(s: &Scene, painter: &Painter) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    let mut add = |rect, look, action| out.push(Part { rect, look, action });

    let maximize = if s.maximized { RESTORE } else { MAXIMIZE };
    let buttons = [(MINIMIZE, Do::Minimize), (maximize, Do::Maximize), (symbols::CROSS, Do::Close)];
    for (i, (symbol, action)) in buttons.into_iter().enumerate() {
        let r = Rect::new(s.width - WINDOW_BUTTON * (3 - i) as f32, 0.0, WINDOW_BUTTON, TITLE - 8.0);
        add(r, Look::WindowButton(symbol), Some(action));
    }
    // Some of the title stays free to move the window with.
    let room = s.width - 3.0 * WINDOW_BUTTON - 12.0 - 40.0 - 60.0;
    let wide = (room / s.tabs.len().max(1) as f32).clamp(60.0, 220.0);
    for (i, app) in s.tabs.iter().enumerate() {
        let r = Rect::new(12.0 + wide * i as f32, 8.0, wide - 4.0, TITLE - 8.0);
        if s.tabs.len() > 1 && wide > 90.0 {
            let close = Rect::new(r.right() - 30.0, r.center_y() - 12.0, 24.0, 24.0);
            add(close, Look::Small(symbols::CROSS), Some(Do::CloseTab(i)));
        }
        add(r, Look::Tab(app.clone(), app.name.clone(), i == s.current), Some(Do::Tab(i)));
    }
    let r = Rect::new(14.0 + wide * s.tabs.len() as f32, 10.0, 30.0, 30.0);
    add(r, Look::Small(symbols::PLUS), Some(Do::NewTab));

    let tools = [
        (symbols::LEFT, s.back, Do::Back),
        (symbols::RIGHT, s.forward, Do::Forward),
        (symbols::UP, s.up, Do::Up),
        (symbols::REFRESH, true, Do::Refresh),
    ];
    for (i, (symbol, on, action)) in tools.into_iter().enumerate() {
        let r = Rect::new(12.0 + 36.0 * i as f32, TITLE + 8.0, 34.0, 34.0);
        add(r, Look::Tool(symbol, on), on.then_some(action));
    }
    let field = address(s.width);
    let row = |x: f32, w: f32| Rect::new(x, TITLE + 50.0, w, 32.0);
    let worded = |text: &str| painter.text_width(text, ROW_FONT) + 46.0;
    let mut x = SIDE;
    let r = row(x, worded("New folder"));
    add(r, Look::Worded(NEW_FOLDER, "New folder", s.can_add), s.can_add.then_some(Do::NewFolder));
    x = r.right() + 8.0;
    add(row(x, 1.0), Look::Line, None);
    x += 9.0;
    for (symbol, on, edit) in [
        (symbols::CUT, s.able.cut, Edit::Cut),
        (symbols::COPY, s.able.copy, Edit::Copy),
        (symbols::PASTE, s.able.paste, Edit::Paste),
        (symbols::PENCIL, s.able.rename, Edit::Rename),
        (symbols::TRASH, s.able.delete, Edit::Delete),
    ] {
        add(row(x, 36.0), Look::Tool(symbol, on), on.then_some(Do::Edit(edit)));
        x += 40.0;
    }
    let w = worded("View");
    let view = row(s.width - 12.0 - w, w);
    add(view, Look::Worded(symbols::GRID, "View", true), Some(Do::View));
    if has_room(s.width) {
        let w = worded("Details");
        add(row(view.x - 8.0 - w, w), Look::Switch(DETAILS, "Details", s.details.is_some()), Some(Do::Details));
    }
    if !s.typing_address {
        // The innermost folders matter most, so the outer ones are left out when it gets tight.
        let widths: Vec<f32> = s.crumbs.iter().map(|c| painter.text_width(c, CRUMB_FONT).min(180.0) + 18.0).collect();
        let mut first = 0;
        let whole = |first: usize| widths[first..].iter().map(|w| w + 14.0).sum::<f32>();
        while first + 1 < widths.len() && whole(first) > field.w - 40.0 {
            first += 1;
        }
        let mut x = field.x + 6.0;
        for (i, crumb) in s.crumbs.iter().enumerate().skip(first) {
            let w = widths[i].min(field.right() - x - 6.0);
            let last = i + 1 == s.crumbs.len();
            add(Rect::new(x, field.y + 4.0, w, field.h - 8.0), Look::Crumb(crumb.clone(), last), Some(Do::Crumb(i)));
            x += w + 14.0;
        }
    }
    add(field, Look::Field, Some(Do::Address));
    let field = search(s.width);
    add(Rect::new(field.x + 10.0, field.center_y() - 9.0, 18.0, 18.0), Look::SearchSign, None);
    if s.search_hint {
        add(Rect::new(field.x + 36.0, field.y, field.w - 44.0, field.h), Look::Hint("Search this folder"), None);
    }
    add(field, Look::Field, Some(Do::Search));

    let mut y = TITLE + TOOLS + 2.0;
    let top = y;
    for (i, row) in s.rows.iter().enumerate().skip(s.first_row) {
        if row.first_drive {
            add(Rect::new(20.0, y + 8.0, SIDE - 32.0, 26.0), Look::Section("This PC"), Some(Do::ThisPc));
            y += 36.0;
        }
        if y + 34.0 > s.height - 8.0 {
            break;
        }
        if let Some(opened) = row.opened {
            add(Rect::new(10.0 + indent(row), y + 6.0, 20.0, 22.0), Look::Fold(opened), Some(Do::Unfold(i)));
        }
        add(Rect::new(8.0, y, SIDE - 16.0, 34.0), Look::Place(row.clone(), s.open == Some(i)), Some(Do::Place(i)));
        y += 36.0;
    }
    let last = last_row(s.rows, s.height);
    if last > 0 {
        let space = s.height - 8.0 - top;
        let long = (space * space / side_height(s.rows)).max(30.0);
        let way = s.first_row as f32 / last as f32;
        add(Rect::new(SIDE - 6.0, top + (space - long) * way, 3.0, long), Look::Bar, None);
    }
    add(Rect::new(SIDE + 8.0, s.height - FOOT, 400.0, FOOT), Look::Foot(s.foot.into()), None);

    if let Some(facts) = s.details.filter(|f| !f.path.is_empty() && has_room(s.width)) {
        let (x, w) = (s.width - PANE + 20.0, PANE - 36.0);
        let mut y = TITLE + TOOLS + 8.0;
        let picture = (s.height * 0.26).clamp(90.0, 190.0);
        add(Rect::new(x, y, w, picture), Look::Picture, None);
        y += picture + 14.0;
        add(Rect::new(x, y, w, 24.0), Look::Name(facts.name.clone()), None);
        add(Rect::new(x, y + 24.0, w, 20.0), Look::Kind(facts.kind.clone()), None);
        y += 58.0;
        let button = Rect::new(x - 8.0, s.height - FOOT - 12.0, worded("Properties"), 32.0);
        for (name, text) in &facts.list {
            if y + 24.0 > button.y - 6.0 {
                break;
            }
            add(Rect::new(x, y, w, 24.0), Look::Fact(name.clone(), text.clone()), None);
            y += 26.0;
        }
        add(button, Look::Worded(symbols::INFO, "Properties", true), Some(Do::Properties));
    }
    out
}

pub fn paint(
    c: &Canvas,
    (width, height): (f32, f32),
    parts: &[Part],
    (over, front): (Option<usize>, bool),
    back: u32,
    icon: &dyn Fn(&Canvas, &App, Rect),
    picture: Option<&Picture>,
) {
    // A little lighter at the top. From the list downwards everything has the colour of the list,
    // so the window looks like one piece.
    let lighter = [16, 8, 0].map(|at| ((back >> at & 0xff) * 13 / 10 + 5).min(255) << at).iter().sum();
    let bars = TITLE + TOOLS;
    c.fill(Rect::new(0.0, bars - 1.0, width, height - bars + 1.0), 0.0, rgb(back, 1.0));
    c.fill_gradient(Rect::new(0.0, 0.0, width, bars), 0.0, rgb(lighter, 1.0), rgb(back, 1.0));
    // In the order they are clicked, the first one is on top; so they are drawn the other way.
    for (i, p) in parts.iter().enumerate().rev() {
        let r = p.rect;
        let hot = over == Some(i);
        match &p.look {
            Look::Tool(symbol, on) => {
                if hot {
                    c.fill(r, 9.0, white(0.12));
                }
                let place = Rect::new(r.center_x() - 10.0, r.center_y() - 10.0, 20.0, 20.0);
                c.symbol(symbol, place, 24.0, if *on { TEXT } else { OFF }, 1.9);
            }
            Look::Worded(symbol, text, on) => {
                if hot {
                    c.fill(r, 9.0, white(0.12));
                }
                let color = if *on { TEXT } else { OFF };
                c.symbol(symbol, Rect::new(r.x + 9.0, r.center_y() - 10.0, 20.0, 20.0), 24.0, color, 1.9);
                c.text(text, Rect::new(r.x + 36.0, r.y, r.w - 38.0, r.h), ROW_FONT, color);
            }
            Look::Switch(symbol, text, on) => {
                if *on || hot {
                    c.fill(r, 9.0, white(if hot { 0.16 } else { 0.1 }));
                }
                c.symbol(
                    symbol,
                    Rect::new(r.x + 9.0, r.center_y() - 10.0, 20.0, 20.0),
                    24.0,
                    if *on { ACCENT } else { TEXT },
                    1.9,
                );
                c.text(text, Rect::new(r.x + 36.0, r.y, r.w - 38.0, r.h), ROW_FONT, TEXT);
            }
            Look::Picture => {
                if let Some(picture) = picture {
                    c.picture_inside(picture, r, 8.0);
                }
            }
            Look::Name(text) => c.text(text, r, font(16.0, 600, Align::Left), TEXT),
            Look::Kind(text) => c.text(text, r, ROW_FONT, TEXT_SOFT),
            Look::Fact(name, text) => {
                let left = (r.w * 0.42).round();
                c.text(name, Rect::new(r.x, r.y, left - 8.0, r.h), font(12.0, 400, Align::Left), TEXT_SOFT);
                c.text(text, Rect::new(r.x + left, r.y, r.w - left, r.h), font(12.0, 400, Align::Left), TEXT);
            }
            Look::Line => c.fill(Rect::new(r.x, r.y + 6.0, r.w, r.h - 12.0), 0.0, white(0.14)),
            Look::WindowButton(symbol) => {
                if hot {
                    let color = if p.action == Some(Do::Close) { rgb(0xd8354a, 1.0) } else { white(0.12) };
                    c.fill(r, 0.0, color);
                }
                let place = Rect::new(r.center_x() - 9.0, r.center_y() - 9.0, 18.0, 18.0);
                c.symbol(symbol, place, 24.0, if front || hot { TEXT } else { rgb(0xcdd5e3, 0.5) }, 1.6);
            }
            Look::Field => {
                // The same colour as the text fields inside, which Windows draws.
                c.fill(r, 10.0, rgb(0x303848, 1.0));
            }
            Look::Crumb(text, last) => {
                if hot {
                    c.fill(r, 7.0, white(0.12));
                }
                c.text(text, r.inset(2.0), CRUMB_FONT, if *last { TEXT } else { TEXT_SOFT });
                if !last {
                    c.symbol(CHEVRON, Rect::new(r.right() - 1.0, r.center_y() - 8.0, 16.0, 16.0), 24.0, rgb(0xcdd5e3, 0.6), 1.8);
                }
            }
            Look::Fold(opened) => {
                let place = Rect::new(r.center_x() - 7.0, r.center_y() - 7.0, 14.0, 14.0);
                let symbol = if *opened { UNFOLDED } else { CHEVRON };
                c.symbol(symbol, place, 24.0, if hot { TEXT } else { rgb(0xcdd5e3, 0.55) }, 2.4);
            }
            Look::Bar => c.fill(r, 1.5, white(0.22)),
            Look::Place(row, open) => {
                let left = r.x + indent(row);
                if *open || hot {
                    c.fill(r, 9.0, white(if *open { 0.13 } else { 0.07 }));
                }
                if *open {
                    c.fill(Rect::new(r.x, r.center_y() - 8.0, 3.0, 16.0), 1.5, ACCENT);
                }
                icon(c, &row.app, Rect::new(left + 26.0, r.center_y() - 10.0, 20.0, 20.0));
                let text = Rect::new(left + 54.0, r.y, r.right() - left - 62.0, r.h);
                c.text(&row.app.name, text, font(14.0, 400, Align::Left), TEXT);
            }
            Look::Section(text) => c.text(text, r, font(12.0, 600, Align::Left), if hot { TEXT } else { TEXT_SOFT }),
            Look::Tab(app, name, current) => {
                if *current {
                    c.fill(r, 9.0, white(0.13));
                } else if hot {
                    c.fill(r, 9.0, white(0.07));
                }
                icon(c, app, Rect::new(r.x + 11.0, r.center_y() - 9.0, 18.0, 18.0));
                let color = if *current && front { TEXT } else { TEXT_SOFT };
                c.text(name, Rect::new(r.x + 37.0, r.y, r.w - 68.0, r.h), font(13.0, 600, Align::Left), color);
            }
            Look::Small(symbol) => {
                if hot {
                    c.fill(r, 7.0, white(0.16));
                }
                let place = Rect::new(r.center_x() - 7.5, r.center_y() - 7.5, 15.0, 15.0);
                c.symbol(symbol, place, 24.0, TEXT_SOFT, 2.2);
            }
            Look::Hint(text) => c.text(text, r, font(14.0, 400, Align::Left), rgb(0xcdd5e3, 0.75)),
            Look::SearchSign => c.symbol(symbols::SEARCH, r, 24.0, TEXT_SOFT, 2.0),
            Look::Foot(text) => c.text(text, r, font(12.0, 400, Align::Left), TEXT_SOFT),
        }
    }
}
