//! What is in the larger panels: Start, search, quick settings, calendar, the app chooser and
//! the window switcher. Only sizes and places; `panel.rs` draws them.

use crate::catalog::{Found, Sort};
use crate::control::Controls;
use crate::media::Song;
use crate::paint::Align;
use crate::panel::{Action, Content, LINE, Look, Part, Slider, Switch, part, scroll_bar};
use crate::status::Status;
use sotaui_core::calendar::{self, Day};
use sotaui_core::config::{App, Group};
use sotaui_core::layout::Rect;
use sotaui_core::symbols;
use std::sync::Arc;

fn text(text: impl Into<String>, size: f32, weight: i32, align: Align, soft: bool) -> Look {
    Look::Text(text.into(), size, weight, align, soft)
}

// -------------------------------------------------------------------- search

pub const SEARCH_WIDTH: f32 = 760.0;
const SEARCH_FIELD: f32 = 66.0;
const FOUND_ROW: f32 = 52.0;
/// The largest size the search can grow to: the field, seven results and the web row.
pub const SEARCH_ROOM: (f32, f32) = (SEARCH_WIDTH, SEARCH_FIELD + 8.0 * FOUND_ROW + 17.0);

pub fn search(typed: &str, keys: &str, found: &[Found], chosen: usize) -> Content {
    let hint = "Search apps, files and settings";
    let mut parts = vec![
        part(Rect::new(24.0, 0.0, SEARCH_WIDTH - 150.0, SEARCH_FIELD), Look::Field { text: typed.into(), hint, big: true }, None),
        part(Rect::new(SEARCH_WIDTH - 124.0, 0.0, 100.0, SEARCH_FIELD), text(keys, 12.0, 600, Align::Right, true), None),
    ];
    if found.is_empty() {
        return Content { width: SEARCH_WIDTH, height: SEARCH_FIELD, radius: 18.0, parts };
    }
    parts.push(part(Rect::new(0.0, SEARCH_FIELD, SEARCH_WIDTH, 1.0), Look::Line, None));
    let list = 410.0;
    rows(&mut parts, Rect::new(8.0, SEARCH_FIELD + 9.0, list - 16.0, 0.0), found, chosen);
    // The preview keeps the panel at a steady height, so it does not jump while typing.
    let height = SEARCH_FIELD + 17.0 + FOUND_ROW * found.len().max(7) as f32;
    parts.push(part(Rect::new(list, SEARCH_FIELD, 1.0, height - SEARCH_FIELD), Look::Line, None));
    if let Some(best) = found.get(chosen) {
        let x = list + 24.0;
        let w = SEARCH_WIDTH - x - 24.0;
        let y = SEARCH_FIELD + 26.0;
        parts.push(part(Rect::new(x + w / 2.0 - 44.0, y, 88.0, 88.0), Look::Icon(best.clone()), None));
        parts.push(part(Rect::new(x, y + 100.0, w, 28.0), text(&best.app.name, 18.0, 600, Align::Center, false), None));
        parts.push(part(Rect::new(x, y + 128.0, w, 20.0), text(&best.detail, 13.0, 400, Align::Center, true), None));
        for (i, (name, action)) in choices(best).into_iter().enumerate() {
            let r = Rect::new(x, y + 166.0 + 46.0 * i as f32, w, 38.0);
            parts.push(part(r, Look::Button(name.into(), i == 0), Some(action)));
        }
    }
    Content { width: SEARCH_WIDTH, height, radius: 18.0, parts }
}

/// What can be done with a result. The first one also happens on Enter.
pub fn choices(found: &Found) -> Vec<(&'static str, Action)> {
    let target = found.app.target.clone();
    match found.sort {
        Sort::App => vec![
            ("Open", Action::Launch(target)),
            ("Keep in taskbar", Action::Pin(found.app.clone())),
            ("Add to a group", Action::ChooseGroup(found.app.clone())),
        ],
        Sort::File | Sort::Folder => {
            vec![("Open", Action::Launch(target.clone())), ("Show in folder", Action::ShowInFolder(target))]
        }
        Sort::Setting | Sort::Web => vec![("Open", Action::Launch(target))],
        Sort::Sum => vec![("Copy the result", Action::Copy(target))],
    }
}

fn rows(parts: &mut Vec<Part>, place: Rect, found: &[Found], chosen: usize) {
    for (i, f) in found.iter().enumerate() {
        let r = Rect::new(place.x, place.y + FOUND_ROW * i as f32, place.w, FOUND_ROW - 2.0);
        let action = choices(f).swap_remove(0).1;
        parts.push(part(r, Look::Found(f.clone(), i == chosen), Some(action)));
    }
}

// -------------------------------------------------------------------- Start

pub const COLUMNS: usize = 6;
const CELL: (f32, f32) = (100.0, 92.0);
pub const ALL_ROWS: usize = 5;

pub struct Start<'a> {
    pub typed: &'a str,
    pub found: &'a [Found],
    pub chosen: usize,
    pub pinned: &'a [App],
    pub recent: &'a [Found],
    pub all: &'a [App],
    /// Shows all apps instead of the pinned ones.
    pub show_all: bool,
    /// How many rows of all apps are scrolled out of view.
    pub first: usize,
    pub user: &'a str,
}

pub fn start(s: &Start) -> Content {
    let width = 24.0 * 2.0 + CELL.0 * COLUMNS as f32;
    let inner = width - 48.0;
    let height = 568.0;
    let mut parts = vec![part(
        Rect::new(24.0, 22.0, inner, 42.0),
        Look::Field { text: s.typed.into(), hint: "Search apps, files and settings", big: false },
        None,
    )];
    let top = 78.0;
    if !s.typed.trim().is_empty() {
        rows(&mut parts, Rect::new(18.0, top, width - 36.0, 0.0), &s.found[..s.found.len().min(8)], s.chosen);
    } else {
        let heading = if s.show_all { "All apps" } else { "Pinned" };
        parts.push(part(Rect::new(28.0, top, 200.0, 32.0), Look::Section(heading), None));
        let other = if s.show_all { "Pinned" } else { "All apps" };
        parts.push(part(
            Rect::new(width - 24.0 - 92.0, top + 1.0, 92.0, 30.0),
            Look::Button(other.into(), false),
            Some(Action::AllApps(!s.show_all)),
        ));
        let y = top + 38.0;
        let apps = |list: &[App], parts: &mut Vec<Part>| {
            for (i, app) in list.iter().enumerate() {
                let r = Rect::new(24.0 + CELL.0 * (i % COLUMNS) as f32, y + CELL.1 * (i / COLUMNS) as f32, CELL.0, CELL.1 - 4.0);
                parts.push(part(r, Look::App(app.clone()), Some(Action::Launch(app.target.clone()))));
            }
        };
        if s.show_all {
            // One row less than would fit, so the last one ends above the line.
            let shown = ALL_ROWS - 1;
            let skip = (s.first * COLUMNS).min(s.all.len());
            let end = (skip + shown * COLUMNS).min(s.all.len());
            apps(&s.all[skip..end], &mut parts);
            let rows = s.all.len().div_ceil(COLUMNS);
            if rows > shown {
                parts.push(scroll_bar(Rect::new(width - 12.0, y, 4.0, shown as f32 * CELL.1), rows, shown, s.first));
            }
        } else {
            apps(&s.pinned[..s.pinned.len().min(3 * COLUMNS)], &mut parts);
            let y = y + 3.0 * CELL.1 + 4.0;
            if !s.recent.is_empty() {
                parts.push(part(Rect::new(28.0, y, 200.0, 28.0), Look::Section("Recent"), None));
                let w = inner / 3.0;
                for (i, f) in s.recent.iter().take(3).enumerate() {
                    let r = Rect::new(24.0 + w * i as f32, y + 30.0, w - 6.0, 50.0);
                    parts.push(part(r, Look::Found(f.clone(), false), Some(Action::Launch(f.app.target.clone()))));
                }
            }
        }
    }
    let y = height - 56.0;
    parts.push(part(Rect::new(0.0, y, width, 1.0), Look::Line, None));
    parts.push(part(Rect::new(28.0, y + 1.0, inner - 110.0, 55.0), text(s.user, 14.0, 600, Align::Left, false), None));
    let settings = Action::Launch("ms-settings:".into());
    let gear = symbols::group_symbol("settings");
    parts.push(part(Rect::new(width - 106.0, y + 8.0, 40.0, 40.0), Look::Round(gear, 1.9), Some(settings)));
    parts.push(part(Rect::new(width - 62.0, y + 8.0, 40.0, 40.0), Look::Round(symbols::POWER, 2.0), Some(Action::PowerMenu)));
    Content { width, height, radius: 18.0, parts }
}

/// How far a list of apps can be scrolled.
pub fn last_row(apps: usize, shown: usize) -> usize {
    apps.div_ceil(COLUMNS).saturating_sub(shown)
}

/// Ticks apps to put them into a group.
pub fn chooser(index: usize, group: &Group, apps: &[App], typed: &str, first: usize) -> Content {
    let width = 24.0 * 2.0 + CELL.0 * COLUMNS as f32;
    let mut parts = vec![
        part(
            Rect::new(26.0, 16.0, width - 170.0, 34.0),
            text(format!("Apps in {}", group.name), 16.0, 600, Align::Left, false),
            None,
        ),
        part(Rect::new(width - 114.0, 16.0, 90.0, 34.0), Look::Button("Done".into(), true), Some(Action::OpenGroup(index))),
        part(
            Rect::new(24.0, 60.0, width - 48.0, 40.0),
            Look::Field { text: typed.into(), hint: "Search apps", big: false },
            None,
        ),
    ];
    let y = 112.0;
    for (i, app) in apps.iter().skip(first * COLUMNS).take(ALL_ROWS * COLUMNS).enumerate() {
        let r = Rect::new(24.0 + CELL.0 * (i % COLUMNS) as f32, y + CELL.1 * (i / COLUMNS) as f32, CELL.0, CELL.1);
        let inside = group.apps.iter().any(|a| a.target.eq_ignore_ascii_case(&app.target));
        parts.push(part(r, Look::Pick(app.clone(), inside), Some(Action::Toggle(index, app.clone()))));
    }
    let rows = apps.len().div_ceil(COLUMNS);
    if rows > ALL_ROWS {
        parts.push(scroll_bar(Rect::new(width - 12.0, y, 4.0, ALL_ROWS as f32 * CELL.1), rows, ALL_ROWS, first));
    }
    Content { width, height: y + ALL_ROWS as f32 * CELL.1 + 14.0, radius: 18.0, parts }
}

// -------------------------------------------------------------------- quick settings

/// `tray` is the number of background apps.
pub fn quick(controls: &Controls, status: &Status, dark: bool, song: Option<&Song>, tray: usize) -> Content {
    let width = 396.0;
    let (left, half) = (16.0, (width - 32.0 - 10.0) / 2.0);
    let mut parts = Vec::new();
    let mut y = 16.0;
    let state = |on: bool| if on { "On" } else { "Off" }.to_string();
    let open = |page: &str| Action::Launch(format!("ms-settings:{page}"));
    let mut tiles = Vec::new();
    let mut add = |symbol, name, state, on, action| tiles.push((Look::Switch { symbol, name, state, on }, action));
    if let Some(on) = controls.wifi {
        let name = if on && !controls.network.is_empty() { controls.network.clone() } else { state(on) };
        add(symbols::WIFI, "Wi-Fi", name, on, Action::Switch(Switch::Wifi));
    }
    if let Some(on) = controls.bluetooth {
        add(symbols::BLUETOOTH, "Bluetooth", state(on), on, Action::Switch(Switch::Bluetooth));
    }
    add(symbols::CONTRAST, "Dark mode", state(dark), dark, Action::Switch(Switch::Dark));
    let quiet = status.volume.is_none();
    add(symbols::SPEAKER, "Sound", if quiet { "Muted".into() } else { "On".into() }, !quiet, Action::Switch(Switch::Mute));
    // Windows has no way for other apps to switch these two, so they open the right page.
    add(symbols::SUN, "Night light", "Open settings".into(), false, open("nightlight"));
    add(symbols::MOON, "Focus", "Open settings".into(), false, open("quiethours"));
    let rows = tiles.len().div_ceil(2);
    for (i, (look, action)) in tiles.into_iter().enumerate() {
        let r = Rect::new(left + (half + 10.0) * (i % 2) as f32, y + 72.0 * (i / 2) as f32, half, 62.0);
        parts.push(part(r, look, Some(action)));
    }
    y += 72.0 * rows as f32;
    let full = width - 32.0;
    for (name, symbol, value, slider) in [
        ("Brightness", symbols::SUN, controls.brightness, Slider::Brightness),
        ("Volume", symbols::SPEAKER, Some(status.volume.unwrap_or(0.0)), Slider::Sound),
    ] {
        if let Some(value) = value {
            parts.push(part(Rect::new(left + 4.0, y, full, 26.0), Look::Section(name), None));
            let r = Rect::new(left, y + 28.0, full, 38.0);
            parts.push(part(r, Look::Slider(symbol, value), Some(Action::Slide(slider))));
            y += 76.0;
        }
    }
    if let Some(song) = song {
        y += 4.0;
        let card = Rect::new(left, y, full, 72.0);
        parts.push(part(card, Look::Card, None));
        parts.push(part(Rect::new(left + 12.0, y + 12.0, 48.0, 48.0), Look::Picture("song".into(), 9.0), None));
        let words = Rect::new(left + 72.0, y + 15.0, full - 200.0, 22.0);
        parts.push(part(words, text(&song.title, 14.0, 600, Align::Left, false), None));
        parts.push(part(Rect { y: y + 36.0, h: 20.0, ..words }, text(&song.artist, 12.0, 400, Align::Left, true), None));
        let play = if song.playing { symbols::PAUSE } else { symbols::PLAY };
        let buttons = [(symbols::PREVIOUS, Action::Previous), (play, Action::PlayPause), (symbols::NEXT, Action::Next)];
        for (i, (symbol, action)) in buttons.into_iter().enumerate() {
            let r = Rect::new(left + full - 124.0 + 39.0 * i as f32, y + 17.0, 38.0, 38.0);
            parts.push(part(r, Look::Round(symbol, 0.0), Some(action)));
        }
        y += 82.0;
    }
    if tray > 0 {
        parts.push(part(Rect::new(left + 4.0, y, full, 26.0), Look::Section("Background apps"), None));
        y += 28.0;
        let per_row = 8;
        let size = full / per_row as f32;
        for i in 0..tray {
            let r = Rect::new(left + size * (i % per_row) as f32, y + size * (i / per_row) as f32, size, size);
            parts.push(part(r, Look::Tray(i), Some(Action::Tray(i))));
        }
        y += size * tray.div_ceil(per_row) as f32 + 4.0;
    }
    parts.push(part(Rect::new(0.0, y, width, 1.0), Look::Line, None));
    let battery = match status.battery {
        Some(b) if b.charging => format!("Battery {}%, charging", b.percent),
        Some(b) => format!("Battery {}%", b.percent),
        None => String::new(),
    };
    parts.push(part(Rect::new(left + 4.0, y + 1.0, 240.0, 50.0), text(battery, 13.0, 400, Align::Left, true), None));
    let all = Rect::new(width - 16.0 - 104.0, y + 10.0, 104.0, 32.0);
    parts.push(part(all, Look::Button("All settings".into(), false), Some(Action::Launch("ms-settings:".into()))));
    Content { width, height: y + 52.0, radius: 18.0, parts }
}

// -------------------------------------------------------------------- calendar and notifications

/// A message from an app.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub text: String,
    pub time: String,
}

pub struct Month<'a> {
    pub year: i32,
    pub month: u32,
    pub today: Day,
    /// The first day of the week: 0 is Monday.
    pub first: u32,
    /// "December 2026" and "Sunday, 27 December", in the user's language.
    pub title: String,
    pub date: String,
    /// Monday to Sunday, two letters.
    pub names: [String; 7],
    pub notices: &'a [Notice],
    /// Time left on a running timer.
    pub timer: Option<String>,
}

pub fn month(m: &Month) -> Content {
    let width = 372.0;
    let full = width - 32.0;
    let mut parts = Vec::new();
    let mut y = 14.0;
    if !m.notices.is_empty() {
        parts.push(part(Rect::new(20.0, y, 200.0, 30.0), Look::Section("Notifications"), None));
        let clear = Rect::new(width - 16.0 - 84.0, y, 84.0, 30.0);
        parts.push(part(clear, Look::Button("Clear all".into(), false), Some(Action::DismissAll)));
        y += 38.0;
        for n in m.notices.iter().take(3) {
            let card = Rect::new(16.0, y, full, 76.0);
            parts.push(part(
                Rect::new(card.right() - 32.0, y + 5.0, 28.0, 28.0),
                Look::Round(symbols::CROSS, 2.2),
                Some(Action::Dismiss(n.id)),
            ));
            parts.push(part(card, Look::Card, None));
            let line = Rect::new(card.x + 14.0, y + 8.0, full - 56.0, 18.0);
            parts.push(part(line, text(format!("{}  {}", n.app, n.time), 12.0, 400, Align::Left, true), None));
            let wide = Rect { w: full - 28.0, ..line };
            parts.push(part(Rect { y: y + 27.0, h: 20.0, ..wide }, text(&n.title, 14.0, 600, Align::Left, false), None));
            parts.push(part(Rect { y: y + 47.0, h: 20.0, ..wide }, text(&n.text, 13.0, 400, Align::Left, true), None));
            y += 84.0;
        }
        if m.notices.len() > 3 {
            let more = format!("and {} more", m.notices.len() - 3);
            parts.push(part(Rect::new(20.0, y - 4.0, full, 20.0), text(more, 12.0, 400, Align::Left, true), None));
            y += 18.0;
        }
        parts.push(part(Rect::new(0.0, y + 4.0, width, 1.0), Look::Line, None));
        y += 14.0;
    }
    parts.push(part(Rect::new(20.0, y, full, 30.0), text(&m.date, 17.0, 600, Align::Left, false), None));
    y += 36.0;
    parts.push(part(Rect::new(20.0, y, 200.0, 34.0), text(&m.title, 14.0, 400, Align::Left, true), Some(Action::Month(0))));
    for (i, (symbol, way)) in [(symbols::LEFT, -1), (symbols::RIGHT, 1)].into_iter().enumerate() {
        let r = Rect::new(width - 16.0 - 72.0 + 36.0 * i as f32, y, 34.0, 34.0);
        parts.push(part(r, Look::Round(symbol, 2.2), Some(Action::Month(way))));
    }
    y += 40.0;
    let cell = full / 7.0;
    for i in 0..7 {
        let name = &m.names[(m.first as usize + i) % 7];
        parts.push(part(Rect::new(16.0 + cell * i as f32, y, cell, 24.0), text(name, 12.0, 600, Align::Center, true), None));
    }
    y += 28.0;
    for (i, d) in calendar::page(m.year, m.month, m.first).into_iter().enumerate() {
        let r = Rect::new(16.0 + cell * (i % 7) as f32, y + 38.0 * (i / 7) as f32, cell, 38.0);
        parts.push(part(r, Look::Day { number: d.day, faded: d.month != m.month, today: d == m.today }, None));
    }
    y += 38.0 * 6.0 + 8.0;
    parts.push(part(Rect::new(0.0, y, width, 1.0), Look::Line, None));
    y += 10.0;
    match &m.timer {
        Some(left) => {
            parts.push(part(
                Rect::new(20.0, y, 200.0, 34.0),
                text(format!("Timer  {left}"), 14.0, 600, Align::Left, false),
                None,
            ));
            let r = Rect::new(width - 16.0 - 84.0, y, 84.0, 34.0);
            parts.push(part(r, Look::Button("Stop".into(), false), Some(Action::StopTimer)));
        }
        None => {
            parts.push(part(Rect::new(20.0, y, 60.0, 34.0), Look::Section("Timer"), None));
            for (i, minutes) in [5, 10, 25, 60].into_iter().enumerate() {
                let r = Rect::new(82.0 + 69.0 * i as f32, y, 64.0, 34.0);
                parts.push(part(r, Look::Button(format!("{minutes} min"), false), Some(Action::Timer(minutes))));
            }
        }
    }
    Content { width, height: y + 48.0, radius: 18.0, parts }
}

// -------------------------------------------------------------------- file preview

pub enum Inside {
    /// The picture has the name "preview".
    Picture,
    Lines(Arc<Vec<String>>),
    Icon(&'static str),
}

pub struct Preview<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub details: &'a str,
    pub inside: &'a Inside,
    /// The page of a PDF, or the first line of a text.
    pub first: usize,
    pub pages: usize,
    pub size: (f32, f32),
}

const PREVIEW_HEAD: f32 = 58.0;

/// How far a text can be scrolled.
pub fn last_line(lines: usize, height: f32) -> usize {
    let shown = ((height - PREVIEW_HEAD - 14.0 - 20.0) / LINE) as usize;
    lines.saturating_sub(shown)
}

pub fn preview(p: &Preview) -> Content {
    let (width, height) = p.size;
    let body = Rect::new(14.0, PREVIEW_HEAD, width - 28.0, height - PREVIEW_HEAD - 14.0);
    let words = Rect::new(20.0, 9.0, width - 230.0, 22.0);
    let mut parts = vec![
        part(words, text(p.name, 15.0, 600, Align::Left, false), None),
        part(Rect { y: 30.0, h: 18.0, ..words }, text(p.details, 12.0, 400, Align::Left, true), None),
        part(Rect::new(width - 150.0, 13.0, 92.0, 34.0), Look::Button("Open".into(), true), Some(Action::Launch(p.path.into()))),
        part(Rect::new(width - 50.0, 13.0, 34.0, 34.0), Look::Round(symbols::CROSS, 2.2), Some(Action::ClosePreview)),
    ];
    match p.inside {
        Inside::Picture => parts.push(part(body, Look::Picture("preview".into(), 6.0), None)),
        Inside::Lines(lines) => {
            parts.push(part(body, Look::Lines(lines.clone(), p.first), None));
            let shown = ((body.h - 20.0) / LINE) as usize;
            if lines.len() > shown {
                let place = Rect::new(body.right() - 9.0, body.y + 10.0, 4.0, body.h - 20.0);
                parts.push(scroll_bar(place, lines.len(), shown, p.first));
            }
        }
        Inside::Icon(words) => {
            let app = App { name: p.name.into(), target: p.path.into() };
            let found = Found { sort: Sort::File, app, detail: String::new() };
            let y = body.center_y() - 86.0;
            parts.push(part(Rect::new(width / 2.0 - 64.0, y, 128.0, 128.0), Look::Icon(found), None));
            parts.push(part(Rect::new(body.x, y + 144.0, body.w, 24.0), text(*words, 14.0, 400, Align::Center, true), None));
        }
    }
    if p.pages > 1 {
        let label = format!("Page {} of {}", p.first + 1, p.pages);
        let r = Rect::new(width / 2.0 - 65.0, body.bottom() - 42.0, 130.0, 30.0);
        parts.push(part(r, Look::Button(label, false), None));
    }
    Content { width, height, radius: 18.0, parts }
}

// -------------------------------------------------------------------- window switcher

pub struct Open {
    pub id: isize,
    pub title: String,
    pub app: App,
}

/// `room` is the width of the screen.
pub fn switcher(windows: &[Open], chosen: usize, room: f32) -> Content {
    let (w, h) = (244.0, 206.0);
    let columns = (((room - 80.0) / w) as usize).clamp(1, 6).min(windows.len().max(1));
    // With very many windows, the rows around the chosen one are shown.
    let rows = windows.len().div_ceil(columns);
    let shown = rows.min(3);
    let first = (chosen / columns).saturating_sub(1).min(rows - shown.min(rows));
    let mut parts = Vec::new();
    for (i, open) in windows.iter().enumerate().skip(first * columns).take(shown * columns) {
        let (column, row) = (i % columns, i / columns - first);
        let r = Rect::new(12.0 + w * column as f32, 12.0 + h * row as f32, w, h);
        let look = Look::Window(format!("window:{}", open.id), open.title.clone(), open.app.clone(), i == chosen);
        parts.push(part(r.inset(4.0), look, Some(Action::Activate(open.id))));
    }
    Content { width: 24.0 + w * columns as f32, height: 24.0 + h * shown as f32, radius: 20.0, parts }
}
