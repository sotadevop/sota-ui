//! Where everything on the bar goes. All numbers are in design pixels (96 per inch); the Windows
//! side multiplies them by the screen's scale.

use crate::config::BarLayout;

pub const TILE: f32 = 56.0;
pub const GAP: f32 = 10.0;
pub const PAD: f32 = 10.0;
pub const BAR_HEIGHT: f32 = TILE + 2.0 * PAD;
pub const BAR_RADIUS: f32 = 20.0;
pub const TILE_RADIUS: f32 = 13.0;
/// Space between the bar and the bottom of the screen.
pub const MARGIN: f32 = 12.0;
pub const LIVE_WIDTH: f32 = 206.0;
/// A live item that only shows a symbol and a short text.
pub const LIVE_SMALL: f32 = 112.0;
/// Room for a clock with a date.
pub const CLOCK_WIDTH: f32 = 96.0;
/// From one status symbol to the next.
pub const STATUS_STEP: f32 = 29.0;
/// The bar never gets closer than this to the sides of the screen.
const SIDE: f32 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn inset(&self, by: f32) -> Self {
        Self::new(self.x + by, self.y + by, self.w - 2.0 * by, self.h - 2.0 * by)
    }
}

/// What the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Start,
    Item(usize),
    /// One of the live items: a song, a timer...
    Live(usize),
    /// Network, sound and battery.
    Status,
    Clock,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// The glass pieces: one, or two in the split layout.
    pub pieces: Vec<Rect>,
    /// Thin vertical lines.
    pub lines: Vec<Rect>,
    pub start: Rect,
    pub items: Vec<Rect>,
    pub live: Vec<Rect>,
    pub status: Rect,
    clock_width: f32,
    /// Smaller than 1 when there are so many apps that the whole bar has to shrink to fit.
    pub scale: f32,
}

impl Layout {
    /// `live` has the width of each live item (a song, a timer), `status` the widths of the status
    /// symbols and of the clock, `screen` is the width of the screen.
    pub fn new(kind: BarLayout, items: usize, live: &[f32], status: (f32, f32), screen: f32) -> Self {
        let mut out = Self::at_full_size(kind, items, live, status);
        let room = (screen - 2.0 * SIDE).max(1.0);
        if out.width > room {
            out.shrink(room / out.width);
        }
        out
    }

    fn at_full_size(kind: BarLayout, items: usize, live: &[f32], (symbols, clock): (f32, f32)) -> Self {
        let tile = |x: f32| Rect::new(x, PAD, TILE, TILE);
        let line = |x: f32| Rect::new(x, PAD + 8.0, 1.0, TILE - 16.0);
        let mut out = Self { height: BAR_HEIGHT, scale: 1.0, ..Default::default() };
        let mut x = PAD;
        out.start = tile(x);
        x += TILE + GAP;
        if items > 0 {
            out.lines.push(line(x));
            x += 1.0 + GAP;
        }
        for _ in 0..items {
            out.items.push(tile(x));
            x += TILE + GAP;
        }
        match kind {
            BarLayout::OneBar => {
                out.lines.push(line(x));
                x += 1.0 + GAP;
            }
            BarLayout::TwoPieces => {
                x += PAD - GAP;
                out.pieces.push(Rect::new(0.0, 0.0, x, BAR_HEIGHT));
                x += GAP + PAD;
            }
        }
        for width in live {
            out.live.push(Rect::new(x, PAD, *width, TILE));
            x += width + GAP;
        }
        out.status = Rect::new(x, PAD, symbols + clock, TILE);
        out.clock_width = clock;
        x += symbols + clock + PAD;
        let left = out.pieces.last().map_or(0.0, |p| p.right() + GAP);
        out.pieces.push(Rect::new(left, 0.0, x - left, BAR_HEIGHT));
        out.width = x;
        out
    }

    fn shrink(&mut self, by: f32) {
        let fix = |r: &mut Rect| *r = Rect::new(r.x * by, r.y * by, r.w * by, r.h * by);
        self.pieces.iter_mut().for_each(fix);
        self.lines.iter_mut().for_each(fix);
        self.items.iter_mut().for_each(fix);
        self.live.iter_mut().for_each(fix);
        fix(&mut self.start);
        fix(&mut self.status);
        self.width *= by;
        self.height *= by;
        self.scale = by;
    }

    /// The clock takes the right part of the status area.
    pub fn clock(&self) -> Rect {
        let left = self.status.w - self.clock_width * self.scale;
        Rect::new(self.status.x + left, self.status.y, self.status.w - left, self.status.h)
    }

    /// Every tile also answers to clicks in the gap around it and above and below it, all the way
    /// to the edge of the bar. Small targets are what makes a taskbar feel bad.
    pub fn hit(&self, x: f32, y: f32) -> Option<Part> {
        if !self.pieces.iter().any(|p| p.contains(x, y)) {
            return None;
        }
        let half = GAP / 2.0 * self.scale;
        let over = |r: &Rect| x >= r.x - half && x < r.right() + half;
        if over(&self.start) {
            return Some(Part::Start);
        }
        if let Some(i) = self.items.iter().position(over) {
            return Some(Part::Item(i));
        }
        if let Some(i) = self.live.iter().position(over) {
            return Some(Part::Live(i));
        }
        if over(&self.status) {
            return Some(if x >= self.clock().x { Part::Clock } else { Part::Status });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Network, sound, battery and a clock with a date.
    const FULL: (f32, f32) = (100.0, CLOCK_WIDTH);

    // The widths of the approved mockup without its search button: 304 + 66n for one bar,
    // 313 + 66n for two pieces,
    // plus 216 while something is playing.
    #[test]
    fn widths_match_the_mockup() {
        for n in 1..12 {
            let apps = 66.0 * n as f32;
            assert_eq!(Layout::new(BarLayout::OneBar, n, &[], FULL, 5000.0).width, 304.0 + apps);
            assert_eq!(Layout::new(BarLayout::OneBar, n, &[LIVE_WIDTH], FULL, 5000.0).width, 520.0 + apps);
            assert_eq!(Layout::new(BarLayout::TwoPieces, n, &[], FULL, 5000.0).width, 313.0 + apps);
        }
    }

    #[test]
    fn pieces_have_a_gap() {
        assert_eq!(Layout::new(BarLayout::OneBar, 5, &[LIVE_WIDTH], FULL, 5000.0).pieces.len(), 1);
        let two = Layout::new(BarLayout::TwoPieces, 5, &[LIVE_WIDTH], FULL, 5000.0);
        assert_eq!(two.pieces.len(), 2);
        assert_eq!(two.pieces[1].x - two.pieces[0].right(), GAP);
        assert_eq!(two.hit(two.pieces[0].right() + 5.0, 30.0), None);
        assert_eq!(two.pieces[1].right(), two.width);
        // The last app has the same distance to the edge as the first one.
        assert_eq!(two.pieces[0].right() - two.items[4].right(), PAD);
    }

    #[test]
    fn many_apps_shrink_the_bar() {
        let l = Layout::new(BarLayout::OneBar, 40, &[LIVE_WIDTH], FULL, 1920.0);
        assert!((l.width - 1896.0).abs() < 0.01);
        assert!(l.scale < 1.0 && l.height < BAR_HEIGHT);
        assert!(l.status.right() < l.width);
    }

    #[test]
    fn hits() {
        let l = Layout::new(BarLayout::OneBar, 3, &[LIVE_WIDTH], FULL, 1920.0);
        assert_eq!(l.hit(l.start.x + 1.0, 1.0), Some(Part::Start)); // above the tile still counts
        assert_eq!(l.hit(l.items[2].center_x(), 40.0), Some(Part::Item(2)));
        assert_eq!(l.hit(l.items[1].right() + 4.0, 40.0), Some(Part::Item(1)));
        assert_eq!(l.hit(l.live[0].center_x(), 40.0), Some(Part::Live(0)));
        assert_eq!(l.hit(l.status.x + 5.0, 40.0), Some(Part::Status));
        assert_eq!(l.hit(l.status.right() - 5.0, 40.0), Some(Part::Clock));
        assert_eq!(l.hit(-1.0, 40.0), None);
        assert_eq!(l.hit(40.0, 200.0), None);
    }

    #[test]
    fn no_battery_no_gap() {
        let with = Layout::new(BarLayout::OneBar, 3, &[], FULL, 1920.0);
        let without = Layout::new(BarLayout::OneBar, 3, &[], (100.0 - STATUS_STEP, CLOCK_WIDTH), 1920.0);
        assert_eq!(with.width - without.width, 29.0);
        assert_eq!(with.clock().w, without.clock().w);
    }

    #[test]
    fn no_clock_no_place() {
        let l = Layout::new(BarLayout::OneBar, 3, &[], (FULL.0, 0.0), 1920.0);
        assert_eq!(l.hit(l.status.right() - 5.0, 40.0), Some(Part::Status));
        let l = Layout::new(BarLayout::OneBar, 3, &[], (0.0, CLOCK_WIDTH), 1920.0);
        assert_eq!(l.hit(l.status.x + 5.0, 40.0), Some(Part::Clock));
    }

    #[test]
    fn empty_bar_has_one_line() {
        assert_eq!(Layout::new(BarLayout::OneBar, 0, &[], FULL, 1920.0).lines.len(), 1);
    }
}
