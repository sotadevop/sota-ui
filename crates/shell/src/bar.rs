//! How the bar looks: everything on it, and how it moves.

use crate::paint::*;
use crate::status::{Network, Status};
use sotaui_core::config::{App, Group, GroupIcon, Item, Shown};
use sotaui_core::glyphs;
use sotaui_core::layout::*;
use sotaui_core::symbols;
use std::collections::HashMap;

/// The logo on the Start button is a little smaller than its button.
pub const START_INSET: f32 = 1.0;

/// One icon on the bar: a pinned app or group, or a running app that is not pinned.
#[derive(Clone, Debug)]
pub struct Slot {
    /// Stays the same while the icon moves around, so it can glide to its new place.
    pub key: String,
    pub item: Item,
    pub windows: Vec<isize>,
    pub active: bool,
    pub attention: bool,
}

/// Where an icon is right now, on its way to where it should be.
#[derive(Clone, Copy, Debug)]
struct Motion {
    x: f32,
    size: f32,
    lift: f32,
    /// Width of the little line under the icon.
    mark: f32,
}

/// Moves `value` towards `goal`; returns whether it is still on the way.
fn ease(value: &mut f32, goal: f32, dt: f32, near: f32) -> bool {
    *value += (goal - *value) * (1.0 - (-18.0 * dt).exp());
    if (goal - *value).abs() < near {
        *value = goal;
    }
    *value != goal
}

#[derive(Default)]
pub struct Bar {
    pub layout: Layout,
    /// The glass pieces as drawn, which follow `layout` smoothly.
    pub pieces: Vec<Rect>,
    motion: HashMap<String, Motion>,
    pub hover: Option<sotaui_core::layout::Part>,
}

/// What a live item shows.
pub enum LiveView<'a> {
    Song(&'a crate::media::Song, Option<&'a Picture>),
    Small { symbol: &'static str, text: String, color: Color },
}

/// Everything needed to draw the bar once.
pub struct Scene<'a> {
    pub slots: &'a [Slot],
    pub status: &'a Status,
    pub shown: &'a Shown,
    /// There are notifications nobody has looked at yet.
    pub news: bool,
    pub live: Vec<LiveView<'a>>,
    pub start: Option<&'a Picture>,
    pub wallpaper: Option<&'a Picture>,
    /// The part of the screen a piece covers, from 0 to 1.
    pub on_screen: &'a dyn Fn(Rect) -> Rect,
    pub icons: &'a dyn Fn(&Canvas, &App, Rect),
    pub group_picture: &'a dyn Fn(&str) -> Option<Picture>,
    /// The icon being dragged is not drawn on the bar.
    pub dragged: Option<usize>,
    pub target: Option<usize>,
    pub insert_at: Option<usize>,
}

impl Bar {
    pub fn width(&self) -> f32 {
        self.pieces.last().map_or(0.0, Rect::right)
    }

    /// Moves everything a little. Returns whether there is more movement to come.
    pub fn advance(&mut self, slots: &[Slot], dt: f32, animate: bool) -> bool {
        let dt = if animate { dt } else { 1000.0 };
        let mut moving = false;
        if self.pieces.len() != self.layout.pieces.len() {
            self.pieces = self.layout.pieces.clone();
        }
        for (now, goal) in self.pieces.iter_mut().zip(&self.layout.pieces) {
            moving |= ease(&mut now.x, goal.x, dt, 0.3) | ease(&mut now.w, goal.w, dt, 0.3);
            (now.y, now.h) = (goal.y, goal.h);
        }
        self.motion.retain(|key, _| key.starts_with('#') || slots.iter().any(|s| s.key == *key));
        for (i, slot) in slots.iter().enumerate() {
            let Some(place) = self.layout.items.get(i) else { break };
            let start = Motion { x: place.x, size: if animate { 0.4 } else { 1.0 }, lift: 0.0, mark: 0.0 };
            let m = self.motion.entry(slot.key.clone()).or_insert(start);
            let mark = match (slot.active, slot.windows.is_empty()) {
                (true, _) => 20.0,
                (_, false) => 5.0,
                _ => 0.0,
            };
            let lift = if self.hover == Some(sotaui_core::layout::Part::Item(i)) { 1.0 } else { 0.0 };
            moving |= ease(&mut m.x, place.x, dt, 0.3)
                | ease(&mut m.size, 1.0, dt, 0.005)
                | ease(&mut m.lift, lift, dt, 0.005)
                | ease(&mut m.mark, mark, dt, 0.1);
        }
        {
            let m = self.motion.entry("#start".into()).or_insert(Motion { x: 0.0, size: 1.0, lift: 0.0, mark: 0.0 });
            moving |= ease(&mut m.lift, if self.hover == Some(Part::Start) { 1.0 } else { 0.0 }, dt, 0.005);
        }
        moving
    }

    fn lift(&self, key: &str) -> f32 {
        self.motion.get(key).map_or(0.0, |m| m.lift)
    }

    pub fn paint(&self, c: &Canvas, scene: &Scene) {
        let l = &self.layout;
        let k = l.scale;
        for piece in &self.pieces {
            let behind = scene.wallpaper.map(|w| (w, (scene.on_screen)(*piece)));
            c.glass(*piece, BAR_RADIUS * k, behind, (rgb(0x242b3b, 0.93), rgb(0x181e2b, 0.94)));
        }
        for line in &l.lines {
            c.fill(*line, 0.0, white(0.22));
        }

        self.raised(c, l.start, self.lift("#start"), 1.0, || {
            if let Some(logo) = scene.start {
                c.picture(logo, l.start.inset(START_INSET * k), 0.0, 1.0);
            }
        });

        for (i, slot) in scene.slots.iter().enumerate() {
            let (Some(place), Some(m)) = (l.items.get(i), self.motion.get(&slot.key)) else { continue };
            if scene.dragged == Some(i) {
                continue;
            }
            let r = Rect { x: m.x, ..*place };
            let aimed = scene.target == Some(i);
            self.raised(c, r, m.lift, if aimed { 1.14 } else { m.size }, || {
                if aimed {
                    c.outline(r.inset(-4.0 * k), (TILE_RADIUS + 4.0) * k, rgb(0x7cc0ff, 0.75), 4.0 * k);
                }
                paint_item(c, scene, &slot.item, r);
            });
            if m.mark > 0.0 {
                let mark = Rect::new(r.center_x() - m.mark * k / 2.0, r.bottom() + 4.0 * k, m.mark * k, 4.0 * k);
                let color = if slot.attention {
                    rgb(0xff9b54, 1.0)
                } else if slot.active {
                    ACCENT
                } else {
                    white(0.75)
                };
                c.fill(mark, 2.0 * k, color);
            }
        }
        if let Some(at) = scene.insert_at {
            let x = match l.items.get(at) {
                Some(r) => r.x - GAP / 2.0 * k,
                None => l.items.last().map_or(l.start.right() + GAP * k, |r| r.right() + GAP / 2.0 * k),
            };
            c.fill(Rect::new(x - 2.0 * k, 12.0 * k, 4.0 * k, 52.0 * k), 2.0 * k, ACCENT);
        }
        for (i, (r, view)) in l.live.iter().zip(&scene.live).enumerate() {
            let hot = self.hover == Some(Part::Live(i));
            match view {
                LiveView::Song(song, art) => self.paint_song(c, *r, k, song, *art, hot),
                LiveView::Small { symbol, text, color } => {
                    c.fill(*r, TILE_RADIUS * k, white(if hot { 0.16 } else { 0.1 }));
                    c.symbol(symbol, Rect::new(r.x + 13.0 * k, r.center_y() - 12.0 * k, 24.0 * k, 24.0 * k), 24.0, *color, 2.0);
                    let words = Rect::new(r.x + 45.0 * k, r.y, r.w - 51.0 * k, r.h);
                    c.text(text, words, font(15.0 * k, 600, Align::Left), TEXT);
                }
            }
        }
        self.paint_status(c, l, k, scene.status, scene.shown);
        if scene.news && scene.shown.news {
            // Without a clock, the dot sits on the symbols.
            let clock = if l.clock().w > 0.0 { l.clock() } else { l.status };
            c.fill(Rect::new(clock.right() - 7.0 * k, clock.y + 7.0 * k, 7.0 * k, 7.0 * k), 3.5 * k, ACCENT);
        }
    }

    /// Hovered icons rise by 5 and grow by 8 percent.
    fn raised(&self, c: &Canvas, r: Rect, lift: f32, size: f32, paint: impl FnOnce()) {
        c.lifted(r, size * (1.0 + 0.08 * lift), 5.0 * lift * self.layout.scale, paint);
    }

    fn paint_song(&self, c: &Canvas, r: Rect, k: f32, song: &crate::media::Song, art: Option<&Picture>, hot: bool) {
        c.fill(r, TILE_RADIUS * k, white(if hot { 0.16 } else { 0.1 }));
        let cover = Rect::new(r.x + 8.0 * k, r.y + 8.0 * k, 40.0 * k, 40.0 * k);
        match art {
            Some(art) => c.picture(art, cover, 9.0 * k, 1.0),
            None => {
                c.fill_gradient(cover, 9.0 * k, rgb(0xff7a97, 1.0), rgb(0xd4144e, 1.0));
                c.symbol(symbols::group_symbol("music"), cover.inset(8.0 * k), 24.0, TEXT, 2.0);
            }
        }
        let text = Rect::new(cover.right() + 11.0 * k, r.y + 8.0 * k, r.w - 110.0 * k, 21.0 * k);
        c.text(&song.title, text, font(15.0 * k, 600, Align::Left), TEXT);
        c.text(&song.artist, Rect { y: text.bottom(), h: 18.0 * k, ..text }, font(13.0 * k, 400, Align::Left), TEXT_SOFT);
        let place = Rect::new(r.right() - 40.0 * k, r.center_y() - 13.0 * k, 26.0 * k, 26.0 * k);
        let [red, green, blue] = song.accent.unwrap_or([1.0, 0.54, 0.47]);
        match (song.playing, hot) {
            (true, false) => {
                let bars = Rect { y: r.center_y() - 11.3 * k, ..place };
                c.symbol(symbols::EQUALIZER, bars, 30.0, [red, green, blue, 1.0], 3.0);
            }
            (true, true) => c.symbol(symbols::PAUSE, place, 24.0, TEXT, 0.0),
            (false, _) => c.symbol(symbols::PLAY, place, 24.0, TEXT, 0.0),
        }
    }

    fn paint_status(&self, c: &Canvas, l: &Layout, k: f32, s: &Status, shown: &Shown) {
        let clock = l.clock();
        let icons = Rect { w: l.status.w - clock.w, ..l.status };
        match self.hover {
            Some(Part::Clock) => c.fill(clock, TILE_RADIUS * k, white(0.12)),
            Some(Part::Status) => c.fill(icons, TILE_RADIUS * k, white(0.12)),
            _ => {}
        }
        let mut x = icons.x + 10.0 * k;
        for sign in signs(shown, s) {
            let place = Rect::new(x, icons.center_y() - 10.0 * k, 20.0 * k, 20.0 * k);
            x += sign.width() * k;
            paint_sign(c, sign, place, k, s);
        }
        // One line alone is in the middle, two share the height.
        let whole = Rect::new(clock.x, clock.y, clock.w - 12.0 * k, clock.h);
        let (time, date) = (font(17.0 * k, 700, Align::Right), font(13.0 * k, 400, Align::Right));
        match (shown.time, shown.date) {
            (true, true) => {
                let upper = Rect { y: clock.y + 7.0 * k, h: 23.0 * k, ..whole };
                c.text(&s.time, upper, time, TEXT);
                c.text(&s.date, Rect { y: upper.bottom() - 1.0 * k, h: 18.0 * k, ..upper }, date, TEXT);
            }
            (true, false) => c.text(&s.time, whole, time, TEXT),
            (false, true) => c.text(&s.date, whole, Font { weight: 600, ..date }, TEXT),
            (false, false) => {}
        }
    }
}

/// One of the small symbols next to the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Network,
    Sound,
    Battery,
    Percent,
    Controls,
}

impl Sign {
    fn width(self) -> f32 {
        if self == Sign::Percent { 41.0 } else { STATUS_STEP }
    }
}

/// The symbols to show. There is always one, because a click on them opens the quick settings.
pub fn signs(shown: &Shown, status: &Status) -> Vec<Sign> {
    let battery = status.battery.is_some();
    let all = [
        (shown.network, Sign::Network),
        (shown.sound, Sign::Sound),
        (shown.battery && battery, Sign::Battery),
        (shown.battery_percent && battery, Sign::Percent),
        (shown.controls, Sign::Controls),
    ];
    let out: Vec<Sign> = all.into_iter().filter(|s| s.0).map(|s| s.1).collect();
    if out.is_empty() { vec![Sign::Controls] } else { out }
}

/// The widths of the symbols and of the clock.
pub fn status_widths(painter: &Painter, shown: &Shown, status: &Status) -> (f32, f32) {
    let symbols = 13.0 + signs(shown, status).iter().map(|s| s.width()).sum::<f32>();
    let time = if shown.time { painter.text_width(&status.time, font(17.0, 700, Align::Right)) } else { 0.0 };
    let date = if shown.date { painter.text_width(&status.date, font(13.0, 600, Align::Right)) } else { 0.0 };
    let clock = match (shown.time, shown.date) {
        (false, false) => 0.0,
        // A steady width, so the bar does not move a little every day.
        (_, true) => (time.max(date) + 24.0).max(CLOCK_WIDTH),
        (true, false) => time + 24.0,
    };
    (symbols, (clock / 4.0).ceil() * 4.0)
}

fn paint_sign(c: &Canvas, sign: Sign, r: Rect, k: f32, s: &Status) {
    match sign {
        Sign::Network => {
            let net = match s.network {
                Network::Wifi => symbols::WIFI,
                Network::Cable => symbols::CABLE,
                Network::None => symbols::OFFLINE,
            };
            c.symbol(net, r, 24.0, TEXT, 1.9);
        }
        Sign::Sound => {
            c.symbol(symbols::SPEAKER, r, 24.0, TEXT, 1.9);
            match s.volume {
                None => c.symbol(symbols::SOUND_OFF, r, 24.0, TEXT, 1.9),
                Some(v) => {
                    if v > 0.0 {
                        c.symbol(symbols::SOUND_LOW, r, 24.0, TEXT, 1.9);
                    }
                    c.symbol(symbols::SOUND_HIGH, r, 24.0, if v > 0.5 { TEXT } else { white(0.3) }, 1.9);
                }
            }
        }
        Sign::Battery => {
            let Some(b) = s.battery else { return };
            let u = r.w / 24.0;
            c.symbol(symbols::BATTERY, r, 24.0, TEXT, 1.9);
            let full = Rect::new(r.x + 4.2 * u, r.y + 10.2 * u, 12.6 * u * (b.percent as f32 / 100.0), 3.6 * u);
            let color = if b.charging {
                rgb(0x6fe09a, 1.0)
            } else if b.percent <= 20 {
                rgb(0xff7d80, 1.0)
            } else {
                TEXT
            };
            c.fill(full, 1.0 * u, color);
        }
        Sign::Percent => {
            if let Some(b) = s.battery {
                let place = Rect::new(r.x - 3.0 * k, r.y, 40.0 * k, r.h);
                c.text(&format!("{}%", b.percent), place, font(13.0 * k, 600, Align::Left), TEXT);
            }
        }
        Sign::Controls => c.symbol(symbols::CONTROLS, r, 24.0, TEXT, 1.9),
    }
}

/// Draws an app or group icon into a tile. Also used for the icon under the mouse while dragging.
pub fn paint_item(c: &Canvas, scene: &Scene, item: &Item, r: Rect) {
    match item {
        // Windows icons have all kinds of shapes, so they get a little air instead of a tile.
        Item::App(app) => (scene.icons)(c, app, r.inset(r.w * 0.05)),
        Item::Group(group) => paint_group(c, scene, group, r),
    }
}

fn paint_group(c: &Canvas, scene: &Scene, group: &Group, r: Rect) {
    let k = r.w / TILE;
    let radius = TILE_RADIUS * k;
    match &group.icon {
        GroupIcon::Symbol { symbol, color } => {
            let (top, bottom) = symbols::group_color(color);
            c.fill_gradient(r, radius, rgb(top, 1.0), rgb(bottom, 1.0));
            c.edge_light(r, radius, 0.45, 0.1);
            match glyphs::read(symbol) {
                Some(glyph) => {
                    let icons = Font { face: Face::Icons, ..font(30.0 * k, 400, Align::Center) };
                    c.text(&glyph.to_string(), r, icons, white(1.0));
                }
                None => c.symbol(symbols::group_symbol(symbol), r.inset(11.0 * k), 24.0, white(1.0), 1.8),
            }
        }
        GroupIcon::Picture { path } => match (scene.group_picture)(path) {
            Some(picture) => c.picture(&picture, r, radius, 1.0),
            None => c.fill(r, radius, white(0.19)),
        },
        GroupIcon::Apps => {
            c.fill(r, radius, white(0.19));
            c.edge_light(r, radius, 0.3, 0.1);
            for (i, app) in group.apps.iter().take(4).enumerate() {
                let (column, row) = ((i % 2) as f32, (i / 2) as f32);
                let small = Rect::new(r.x + (6.0 + 23.0 * column) * k, r.y + (6.0 + 23.0 * row) * k, 21.0 * k, 21.0 * k);
                (scene.icons)(c, app, small);
            }
        }
    }
}
