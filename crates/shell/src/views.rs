//! What is in the larger panels: Start, search, quick settings, calendar, the app chooser and
//! the window switcher. Only sizes and places; `panel.rs` draws them.

use crate::catalog::{Found, Sort};
use crate::control::Controls;
use crate::media::Song;
use crate::paint::Align;
use crate::panel::{Action, Content, LINE, Look, OnBar, Part, Power, Slider, Switch, part, scroll_bar};
use crate::status::Status;
use sotaui_core::calendar::{self, Day};
use sotaui_core::config::{App, BarLayout, Group, Quick, Shown};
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

pub struct QuickView<'a> {
    pub controls: &'a Controls,
    pub status: &'a Status,
    pub dark: bool,
    /// `None` without a microphone.
    pub microphone: Option<bool>,
    pub awake: bool,
    pub song: Option<&'a Song>,
    /// The number of background apps.
    pub tray: usize,
    pub chosen: &'a [Quick],
    pub editing: bool,
    /// The one being dragged.
    pub held: Option<Quick>,
}

const QUICK_WIDTH: f32 = 396.0;

/// The symbol and name of something in the quick settings.
fn quick_name(quick: Quick) -> (&'static str, &'static str) {
    match quick {
        Quick::Wifi => (symbols::WIFI, "Wi-Fi"),
        Quick::Bluetooth => (symbols::BLUETOOTH, "Bluetooth"),
        Quick::DarkMode => (symbols::CONTRAST, "Dark mode"),
        Quick::Sound => (symbols::SPEAKER, "Sound"),
        Quick::Microphone => (symbols::MICROPHONE, "Microphone"),
        Quick::NightLight => (symbols::SUN, "Night light"),
        Quick::Focus => (symbols::MOON, "Focus"),
        Quick::KeepAwake => (symbols::CUP, "Keep awake"),
        Quick::Screenshot => (symbols::SHOT, "Screenshot"),
        Quick::Lock => (symbols::LOCK, "Lock"),
        Quick::Project => (symbols::SCREENS, "Screens"),
        Quick::Hotspot => (symbols::HOTSPOT, "Hotspot"),
        Quick::Vpn => (symbols::SHIELD, "VPN"),
        Quick::EnergySaver => (symbols::LEAF, "Energy saver"),
        Quick::TaskManager => (symbols::GAUGE, "Task Manager"),
        Quick::Brightness => (symbols::SUN, "Brightness"),
        Quick::Volume => (symbols::SPEAKER, "Volume"),
        Quick::Playing => (symbols::group_symbol("music"), "Now playing"),
        Quick::BackgroundApps => (symbols::CONTROLS, "Background apps"),
    }
}

/// The state and action of a small tile. `None` when this computer has no such thing.
fn quick_tile(q: &QuickView, quick: Quick) -> Option<(String, bool, Action)> {
    let on_off = |on: bool| if on { "On" } else { "Off" }.to_string();
    let switch = |on: bool, what| Some((on_off(on), on, Action::Switch(what)));
    // Windows has no way for other apps to switch these, so they open the right page.
    let page = |name: &str| Some(("Open settings".to_string(), false, Action::Launch(format!("ms-settings:{name}"))));
    match quick {
        Quick::Wifi => {
            let on = q.controls.wifi?;
            let name = if on && !q.controls.network.is_empty() { q.controls.network.clone() } else { on_off(on) };
            Some((name, on, Action::Switch(Switch::Wifi)))
        }
        Quick::Bluetooth => switch(q.controls.bluetooth?, Switch::Bluetooth),
        Quick::DarkMode => switch(q.dark, Switch::Dark),
        Quick::Sound => {
            let on = q.status.volume.is_some();
            Some((if on { "On" } else { "Muted" }.into(), on, Action::Switch(Switch::Mute)))
        }
        Quick::Microphone => {
            let on = q.microphone?;
            Some((if on { "On" } else { "Muted" }.into(), on, Action::Switch(Switch::Microphone)))
        }
        Quick::KeepAwake => switch(q.awake, Switch::KeepAwake),
        Quick::Screenshot => Some(("Choose an area".into(), false, Action::Launch("ms-screenclip:".into()))),
        Quick::Lock => Some(("Lock the screen".into(), false, Action::Power(Power::Lock))),
        Quick::TaskManager => Some(("Open".into(), false, Action::Launch("taskmgr.exe".into()))),
        Quick::NightLight => page("nightlight"),
        Quick::Focus => page("quiethours"),
        Quick::Project => page("display"),
        Quick::Hotspot => page("network-mobilehotspot"),
        Quick::Vpn => page("network-vpn"),
        Quick::EnergySaver => page("powersleep"),
        Quick::Brightness | Quick::Volume | Quick::Playing | Quick::BackgroundApps => None,
    }
}

pub fn quick(q: &QuickView) -> Content {
    if q.editing {
        return edit_quick(q);
    }
    let width = QUICK_WIDTH;
    let (left, full) = (16.0, width - 32.0);
    let half = (full - 10.0) / 2.0;
    let mut parts = Vec::new();
    let mut y = 16.0;
    // Whether the left half of the current row is taken.
    let mut open_row = false;
    for &quick in q.chosen {
        let (symbol, name) = quick_name(quick);
        if !quick.is_wide() {
            let Some((state, on, action)) = quick_tile(q, quick) else { continue };
            let r = Rect::new(if open_row { left + half + 10.0 } else { left }, y, half, 62.0);
            parts.push(part(r, Look::Switch { symbol, name, state, on }, Some(action)));
            if open_row {
                y += 72.0;
            }
            open_row = !open_row;
            continue;
        }
        if std::mem::take(&mut open_row) {
            y += 72.0;
        }
        match quick {
            Quick::Brightness | Quick::Volume => {
                let (value, slider) = match quick {
                    Quick::Volume => (Some(q.status.volume.unwrap_or(0.0)), Slider::Sound),
                    _ => (q.controls.brightness, Slider::Brightness),
                };
                let Some(value) = value else { continue };
                parts.push(part(Rect::new(left + 4.0, y, full, 26.0), Look::Section(name), None));
                let r = Rect::new(left, y + 28.0, full, 38.0);
                parts.push(part(r, Look::Slider(symbol, value), Some(Action::Slide(slider))));
                y += 78.0;
            }
            Quick::Playing => {
                let Some(song) = q.song else { continue };
                let card = Rect::new(left, y, full, 72.0);
                parts.push(part(card, Look::Card, None));
                parts.push(part(Rect::new(left + 12.0, y + 12.0, 48.0, 48.0), Look::Picture("song".into(), 9.0), None));
                let words = Rect::new(left + 72.0, y + 15.0, full - 200.0, 22.0);
                parts.push(part(words, text(&song.title, 14.0, 600, Align::Left, false), None));
                let below = Rect { y: y + 36.0, h: 20.0, ..words };
                parts.push(part(below, text(&song.artist, 12.0, 400, Align::Left, true), None));
                let play = if song.playing { symbols::PAUSE } else { symbols::PLAY };
                let buttons = [(symbols::PREVIOUS, Action::Previous), (play, Action::PlayPause), (symbols::NEXT, Action::Next)];
                for (i, (symbol, action)) in buttons.into_iter().enumerate() {
                    let r = Rect::new(left + full - 124.0 + 39.0 * i as f32, y + 17.0, 38.0, 38.0);
                    parts.push(part(r, Look::Round(symbol, 0.0), Some(action)));
                }
                y += 82.0;
            }
            _ => {
                if q.tray == 0 {
                    continue;
                }
                parts.push(part(Rect::new(left + 4.0, y, full, 26.0), Look::Section(name), None));
                y += 28.0;
                let per_row = 8;
                let size = full / per_row as f32;
                for i in 0..q.tray {
                    let r = Rect::new(left + size * (i % per_row) as f32, y + size * (i / per_row) as f32, size, size);
                    parts.push(part(r, Look::Tray(i), Some(Action::Tray(i))));
                }
                y += size * q.tray.div_ceil(per_row) as f32 + 4.0;
            }
        }
    }
    if open_row {
        y += 72.0;
    }
    parts.push(part(Rect::new(0.0, y, width, 1.0), Look::Line, None));
    let battery = match q.status.battery {
        Some(b) if b.charging => format!("Battery {}%, charging", b.percent),
        Some(b) => format!("Battery {}%", b.percent),
        None => String::new(),
    };
    parts.push(part(Rect::new(left + 4.0, y + 1.0, 170.0, 50.0), text(battery, 13.0, 400, Align::Left, true), None));
    let all = Rect::new(width - 16.0 - 104.0, y + 10.0, 104.0, 32.0);
    parts.push(part(all, Look::Button("All settings".into(), false), Some(Action::Launch("ms-settings:".into()))));
    let edit = Rect::new(all.x - 68.0, all.y, 60.0, all.h);
    parts.push(part(edit, Look::Button("Edit".into(), false), Some(Action::EditQuick(true))));
    Content { width, height: y + 52.0, radius: 18.0, parts }
}

/// The quick settings while they are being changed: drag to move, minus to remove, plus to add.
fn edit_quick(q: &QuickView) -> Content {
    let width = QUICK_WIDTH;
    let (left, full) = (16.0, width - 32.0);
    let half = (full - 10.0) / 2.0;
    let (tall, step) = (46.0, 54.0);
    let mut parts = vec![part(Rect::new(20.0, 12.0, full, 24.0), Look::Section("Drag to move"), None)];
    let mut y = 42.0;
    let mut flow = |list: &[Quick], used: bool, y: &mut f32| {
        let mut open_row = false;
        for &quick in list {
            let (symbol, name) = quick_name(quick);
            if quick.is_wide() && std::mem::take(&mut open_row) {
                *y += step;
            }
            let x = if open_row { left + half + 10.0 } else { left };
            let r = Rect::new(x, *y, if quick.is_wide() { full } else { half }, tall);
            let badge = Rect::new(r.right() - 36.0, r.center_y() - 15.0, 30.0, 30.0);
            let look = Look::Movable { symbol, name, used, held: q.held == Some(quick) };
            if used {
                parts.push(part(badge, Look::Badge(false), Some(Action::RemoveQuick(quick))));
                parts.push(part(r, look, Some(Action::GrabQuick(quick))));
            } else {
                parts.push(part(badge, Look::Badge(true), Some(Action::AddQuick(quick))));
                parts.push(part(r, look, Some(Action::AddQuick(quick))));
            }
            if quick.is_wide() || open_row {
                *y += step;
            }
            open_row = !quick.is_wide() && !open_row;
        }
        if open_row {
            *y += step;
        }
    };
    flow(q.chosen, true, &mut y);
    let rest: Vec<Quick> = Quick::ALL.into_iter().filter(|x| !q.chosen.contains(x)).collect();
    if !rest.is_empty() {
        let title = y + 2.0;
        y += 32.0;
        flow(&rest, false, &mut y);
        parts.push(part(Rect::new(20.0, title, full, 24.0), Look::Section("More"), None));
    }
    // The signs are part of the cards, so they are drawn after them.
    let (badges, mut others): (Vec<Part>, Vec<Part>) = parts.into_iter().partition(|p| matches!(p.look, Look::Badge(_)));
    parts = Vec::new();
    others.push(part(Rect::new(0.0, y + 2.0, width, 1.0), Look::Line, None));
    let done = Rect::new(width - 16.0 - 84.0, y + 12.0, 84.0, 32.0);
    others.push(part(done, Look::Button("Done".into(), true), Some(Action::EditQuick(false))));
    let usual = Rect::new(left, y + 12.0, 120.0, 32.0);
    others.push(part(usual, Look::Button("Start over".into(), false), Some(Action::UsualQuick)));
    parts.extend(others);
    parts.extend(badges);
    Content { width, height: y + 54.0, radius: 18.0, parts }
}

// -------------------------------------------------------------------- what the bar shows

/// `song` says whether the bar shows what is playing, `battery` whether there is one.
pub fn bar_settings(layout: BarLayout, shown: &Shown, song: bool, battery: bool) -> Content {
    let width = 336.0;
    let full = width - 32.0;
    let mut parts = vec![part(Rect::new(20.0, 14.0, full, 26.0), Look::Title("Customize the bar".into()), None)];
    let half = (full - 8.0) / 2.0;
    for (i, (name, kind)) in [("One bar", BarLayout::OneBar), ("Two pieces", BarLayout::TwoPieces)].into_iter().enumerate() {
        let r = Rect::new(20.0 + half * i as f32, 54.0, half, 36.0);
        parts.push(part(r, Look::Tab(name, layout == kind), Some(Action::Layout(kind))));
    }
    let mut y = 106.0;
    type Row = (&'static str, bool, OnBar);
    let groups: [(&str, Vec<Row>); 3] = [
        (
            "Symbols",
            vec![
                ("Network", shown.network, OnBar::Network),
                ("Sound", shown.sound, OnBar::Sound),
                ("Battery", shown.battery, OnBar::Battery),
                ("Battery percentage", shown.battery_percent, OnBar::BatteryPercent),
                ("Quick settings", shown.controls, OnBar::Controls),
            ],
        ),
        (
            "Clock",
            vec![
                ("Time", shown.time, OnBar::Time),
                ("Seconds", shown.seconds, OnBar::Seconds),
                ("Date", shown.date, OnBar::Date),
                ("Dot for new notifications", shown.news, OnBar::News),
            ],
        ),
        (
            "Live",
            vec![
                ("What is playing", song, OnBar::Song),
                ("Microphone in use", shown.microphone, OnBar::Microphone),
                ("Camera in use", shown.camera, OnBar::Camera),
            ],
        ),
    ];
    for (title, rows) in groups {
        parts.push(part(Rect::new(20.0, y, full, 24.0), Look::Section(title), None));
        y += 26.0;
        for (name, on, what) in rows {
            if !battery && matches!(what, OnBar::Battery | OnBar::BatteryPercent) {
                continue;
            }
            parts.push(part(Rect::new(10.0, y, width - 20.0, 34.0), Look::Toggle(name.into(), on), Some(Action::Show(what))));
            y += 34.0;
        }
        y += 8.0;
    }
    Content { width, height: y + 4.0, radius: 18.0, parts }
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
    /// What opens the app it came from.
    pub target: String,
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
    /// All notifications instead of the calendar, and how many are scrolled out of view.
    pub all: bool,
    pub scrolled: usize,
    /// The height of the screen.
    pub room: f32,
    /// Time left on a running timer.
    pub timer: Option<String>,
}

/// From one notification to the next.
const NOTICE: f32 = 84.0;

/// How many notifications fit on a screen of this height.
pub fn notices_shown(count: usize, room: f32) -> usize {
    count.min((((room - 240.0) / NOTICE) as usize).clamp(3, 9))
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
        let shown = if m.all { notices_shown(m.notices.len(), m.room) } else { 3 };
        let first = if m.all { m.scrolled.min(m.notices.len().saturating_sub(shown)) } else { 0 };
        let top = y;
        for n in m.notices.iter().skip(first).take(shown) {
            let card = Rect::new(16.0, y, full, 76.0);
            parts.push(part(
                Rect::new(card.right() - 32.0, y + 5.0, 28.0, 28.0),
                Look::Round(symbols::CROSS, 2.2),
                Some(Action::Dismiss(n.id)),
            ));
            parts.push(part(card, Look::Card, Some(Action::OpenNotice(n.id, n.target.clone()))));
            let line = Rect::new(card.x + 14.0, y + 8.0, full - 56.0, 18.0);
            parts.push(part(line, text(format!("{}  {}", n.app, n.time), 12.0, 400, Align::Left, true), None));
            let wide = Rect { w: full - 28.0, ..line };
            parts.push(part(Rect { y: y + 27.0, h: 20.0, ..wide }, text(&n.title, 14.0, 600, Align::Left, false), None));
            parts.push(part(Rect { y: y + 47.0, h: 20.0, ..wide }, text(&n.text, 13.0, 400, Align::Left, true), None));
            y += NOTICE;
        }
        if m.all && m.notices.len() > shown {
            let place = Rect::new(width - 10.0, top, 4.0, y - top - 8.0);
            parts.push(scroll_bar(place, m.notices.len(), shown, first));
        }
        if m.notices.len() > 3 {
            let more = if m.all { "Show less".into() } else { format!("Show all {}", m.notices.len()) };
            parts.push(part(Rect::new(16.0, y, full, 32.0), Look::Button(more, false), Some(Action::AllNotices(!m.all))));
            y += 40.0;
        }
        if m.all {
            return Content { width, height: y + 8.0, radius: 18.0, parts };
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
    Media(Media),
}

/// A song or a video.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Media {
    pub video: bool,
    /// Songs can have a cover.
    pub cover: bool,
    /// In seconds.
    pub at: f64,
    pub length: f64,
    pub paused: bool,
    pub quiet: bool,
}

pub struct Preview<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub details: &'a str,
    /// The program that opens this file.
    pub opens_with: &'a str,
    pub inside: &'a Inside,
    /// The page of a PDF, or the first line of a text.
    pub first: usize,
    pub pages: usize,
    /// The size of the picture or video itself.
    pub shape: Option<(f32, f32)>,
    /// The largest size of the panel.
    pub size: (f32, f32),
    pub large: bool,
}

const PREVIEW_HEAD: f32 = 58.0;
const MEDIA_FOOT: f32 = 52.0;

/// How far a text can be scrolled.
pub fn last_line(lines: usize, height: f32) -> usize {
    let shown = ((height - PREVIEW_HEAD - 14.0 - 20.0) / LINE) as usize;
    lines.saturating_sub(shown)
}

/// "3:07", or "1:02:45" for something long.
fn clock(seconds: f64) -> String {
    let s = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Play, the time and the sound, in one row.
fn media_row(parts: &mut Vec<Part>, m: &Media, r: Rect) {
    let symbol = if m.paused { symbols::PLAY } else { symbols::PAUSE };
    let middle = r.center_y();
    parts.push(part(Rect::new(r.x, middle - 18.0, 36.0, 36.0), Look::Round(symbol, 0.0), Some(Action::PlayFile)));
    parts.push(part(Rect::new(r.x + 38.0, middle - 12.0, 52.0, 24.0), text(clock(m.at), 13.0, 600, Align::Right, false), None));
    let track = Rect::new(r.x + 104.0, middle - 14.0, r.w - 104.0 - 108.0, 28.0);
    let way = if m.length > 0.0 { (m.at / m.length) as f32 } else { 0.0 };
    parts.push(part(track, Look::Track(way), Some(Action::Slide(Slider::Time))));
    let end = Rect::new(track.right() + 12.0, middle - 12.0, 56.0, 24.0);
    parts.push(part(end, text(clock(m.length), 13.0, 400, Align::Left, true), None));
    let sound = Rect::new(r.right() - 36.0, middle - 18.0, 36.0, 36.0);
    parts.push(part(sound, Look::Round(if m.quiet { SPEAKER_OFF } else { SPEAKER_ON }, 2.0), Some(Action::MuteFile)));
}

const SPEAKER_ON: &str = "M4 10v4h3.5L12 18V6L7.5 10zM15.5 9.5c1.3 1.4 1.3 3.6 0 5M18 7c2.7 2.8 2.7 7.2 0 10";
const SPEAKER_OFF: &str = "M4 10v4h3.5L12 18V6L7.5 10zM16 9.5l5 5M21 9.5l-5 5";

pub fn preview(p: &Preview) -> Content {
    let (most_wide, most_high) = p.size;
    let foot = if matches!(p.inside, Inside::Media(_)) { MEDIA_FOOT } else { 14.0 };
    let small = matches!(p.inside, Inside::Icon(_)) || matches!(p.inside, Inside::Media(m) if !m.video);
    // The panel takes the shape of what is in it, so there are no empty borders.
    let (width, height) = if p.large {
        (most_wide, most_high)
    } else if small {
        (560.0, if matches!(p.inside, Inside::Icon(_)) { 226.0 } else { 268.0 })
    } else if let Inside::Lines(_) = p.inside {
        (most_wide.min(960.0), most_high)
    } else {
        let (w, h) = p.shape.unwrap_or((1280.0, 720.0));
        let room = (most_wide - 28.0, most_high - PREVIEW_HEAD - foot);
        let mut by = (room.0 / w).min(room.1 / h);
        if matches!(p.inside, Inside::Picture) && p.pages == 1 {
            by = by.min(1.0);
        }
        ((w * by + 28.0).max(480.0).round(), (h * by).max(140.0).round() + PREVIEW_HEAD + foot)
    };
    let body = Rect::new(14.0, PREVIEW_HEAD, width - 28.0, height - PREVIEW_HEAD - foot);
    let mut parts = Vec::new();
    let mut x = width - 50.0;
    parts.push(part(Rect::new(x, 13.0, 34.0, 34.0), Look::Round(symbols::CROSS, 2.2), Some(Action::ClosePreview)));
    if !small {
        x -= 38.0;
        let sign = if p.large { symbols::SHRINK } else { symbols::EXPAND };
        parts.push(part(Rect::new(x, 13.0, 34.0, 34.0), Look::Round(sign, 2.0), Some(Action::Large(!p.large))));
    }
    let open = if p.opens_with.is_empty() { "Open".to_string() } else { format!("Open with {}", p.opens_with) };
    let wide = (open.chars().count() as f32 * 7.6 + 28.0).clamp(84.0, 210.0);
    x -= wide + 10.0;
    parts.push(part(Rect::new(x, 13.0, wide, 34.0), Look::Button(open, false), Some(Action::Launch(p.path.into()))));
    if !small {
        let words = Rect::new(20.0, 9.0, x - 32.0, 22.0);
        parts.push(part(words, text(p.name, 15.0, 600, Align::Left, false), None));
        parts.push(part(Rect { y: 30.0, h: 18.0, ..words }, text(p.details, 12.0, 400, Align::Left, true), None));
    }
    // A large picture of the file on the left, and what is known about it on the right.
    let mut card = |look: Look, words: &str| {
        let side = 128.0;
        parts.push(part(Rect::new(28.0, 66.0, side, side), look, None));
        let r = Rect::new(28.0 + side + 24.0, 78.0, width - side - 80.0, 28.0);
        parts.push(part(r, text(p.name, 18.0, 600, Align::Left, false), None));
        parts.push(part(Rect { y: 110.0, h: 20.0, ..r }, text(p.details, 13.0, 400, Align::Left, true), None));
        parts.push(part(Rect { y: 136.0, h: 20.0, ..r }, text(words, 13.0, 400, Align::Left, true), None));
    };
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
        Inside::Icon(words) => card(file_icon(p), words),
        Inside::Media(m) if m.video => {
            parts.push(part(body, Look::Video, None));
            media_row(&mut parts, m, Rect::new(16.0, body.bottom() + 6.0, width - 32.0, 40.0));
        }
        Inside::Media(m) => {
            card(if m.cover { Look::Picture("preview".into(), 10.0) } else { file_icon(p) }, "");
            media_row(&mut parts, m, Rect::new(16.0, height - 56.0, width - 32.0, 40.0));
        }
    }
    if p.pages > 1 {
        let label = format!("Page {} of {}", p.first + 1, p.pages);
        let r = Rect::new(width / 2.0 - 65.0, body.bottom() - 42.0, 130.0, 30.0);
        parts.push(part(r, Look::Button(label, false), None));
    }
    Content { width, height, radius: if p.large { 0.0 } else { 18.0 }, parts }
}

fn file_icon(p: &Preview) -> Look {
    let app = App { name: p.name.into(), target: p.path.into() };
    Look::Icon(Found { sort: Sort::File, app, detail: String::new() })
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
