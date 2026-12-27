//! The bar slides out of view while nobody uses it, and comes back at the edge of the screen.

use super::*;

/// How long a slide takes, in seconds.
const TIME: f32 = 0.22;
/// How long the mouse has to be somewhere else before the bar leaves.
const PATIENCE: Duration = Duration::from_millis(450);

impl Ui {
    /// Brings the bar back, or keeps it a little longer.
    pub(super) fn reveal(&mut self) {
        self.last_use = self.last_use.max(Instant::now());
        self.edge.hide();
        if self.hidden || self.away > 0.0 {
            self.hidden = false;
            self.dirty = true;
        }
        if self.config.auto_hide {
            unsafe {
                SetTimer(Some(self.host), TIMER_HIDE, 150, None);
            }
        }
    }

    pub(super) fn is_away(&self) -> bool {
        self.hidden && self.away >= 1.0
    }

    /// Moves the bar in or out a little. Returns whether it is on its way.
    pub(super) fn slide_bar(&mut self, dt: f32) -> bool {
        let goal = if self.hidden { 1.0 } else { 0.0 };
        if self.away == goal {
            return false;
        }
        let step = if self.animate { dt / TIME } else { 1.0 };
        self.away = if self.hidden { (self.away + step).min(1.0) } else { (self.away - step).max(0.0) };
        if self.is_away() {
            self.bar_layer.hide();
            self.bar_shadow.layer.hide();
            self.show_edge();
        }
        true
    }

    /// How many pixels below its normal place the bar is right now.
    pub(super) fn way_down(&self) -> i32 {
        // Starts slowly when it leaves and arrives slowly when it comes back.
        let whole = (self.bar.layout.height + MARGIN) * self.screen.scale;
        (self.away * self.away * whole) as i32
    }

    /// Looks every moment whether the bar is still needed. Only runs while the bar is visible.
    pub(super) fn maybe_hide(&mut self) {
        let busy = self.press.is_some()
            || self.windows_taskbar
            || self.countdown.as_ref().is_some_and(|c| c.over)
            || self.panel.as_ref().is_some_and(|p| matches!(p.place, Place::Above(_)))
            || self.pointer_at_bar();
        if busy {
            self.last_use = self.last_use.max(Instant::now());
        }
        let stop = !self.config.auto_hide;
        if stop || Instant::now().saturating_duration_since(self.last_use) > PATIENCE {
            unsafe {
                let _ = KillTimer(Some(self.host), TIMER_HIDE);
            }
            if !stop {
                self.hidden = true;
                self.dirty = true;
                self.bar.hover = None;
                self.hide_tip();
            }
        }
    }

    /// The bar with a little space around it, and the whole edge of the screen: whoever brought the
    /// bar up at one end of the edge still wants it. Otherwise it would leave and come right back.
    fn pointer_at_bar(&self) -> bool {
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) }.is_err() {
            return false;
        }
        let near = (12.0 * self.screen.scale) as i32;
        let width = (self.bar.width() * self.screen.scale) as i32;
        let inside = p.x >= self.bar_x - near && p.x < self.bar_x + width + near;
        (inside && p.y >= self.bar_y - near && p.y <= self.screen.full.bottom) || self.is_at_edge(p)
    }

    fn is_at_edge(&self, p: POINT) -> bool {
        let all = self.screen.full;
        (all.bottom - 3..=all.bottom).contains(&p.y) && p.x >= all.left && p.x < all.right
    }

    /// The line is two pixels high and as good as invisible, but the mouse can touch it.
    pub(super) fn show_edge(&mut self) {
        if self.fullscreen {
            return;
        }
        let width = self.screen.width();
        self.edge.paint(&self.painter, width, 2, 1.0, |c| c.fill(Rect::new(0.0, 0.0, width as f32, 2.0), 0.0, rgb(0, 0.005)));
        self.edge.show(self.screen.full.left, self.screen.full.bottom - 2, 1.0);
        let _ = unsafe { GetCursorPos(&mut self.edge_mouse) };
    }

    pub(super) fn handle_edge(&mut self, m: Message) {
        // Passing by on the way to something else should not bring the bar up.
        // Windows also reports a mouse that rests while a window appears under it.
        let mut p = POINT::default();
        let moved = unsafe { GetCursorPos(&mut p) }.is_ok() && p != self.edge_mouse;
        if m.id == WM_MOUSEMOVE && moved {
            unsafe {
                SetTimer(Some(self.host), TIMER_EDGE, 90, None);
            }
        }
    }

    pub(super) fn edge_reached(&mut self) {
        let mut p = POINT::default();
        unsafe {
            let _ = KillTimer(Some(self.host), TIMER_EDGE);
            let _ = GetCursorPos(&mut p);
        }
        if self.is_at_edge(p) {
            // Time to get from the edge to the bar.
            self.reveal();
            self.last_use = Instant::now() + Duration::from_millis(500);
        }
    }

    /// With auto-hide, windows get the whole screen. Without it, the strip under the bar stays
    /// free, like Windows does it for its own taskbar.
    pub(super) fn reserve_space(&mut self) {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.host,
            uCallbackMessage: WM_APPBAR,
            uEdge: ABE_BOTTOM,
            rc: self.screen.full,
            ..Default::default()
        };
        let height = ((self.bar.layout.height.max(1.0) + MARGIN + 8.0) * self.screen.scale).round() as i32;
        data.rc.top = data.rc.bottom - if self.config.auto_hide { 0 } else { height };
        if self.reserved == Some(data.rc) {
            return;
        }
        unsafe {
            // Being registered also makes Windows report fullscreen apps, so it is always done.
            if self.reserved.is_none() {
                SHAppBarMessage(ABM_NEW, &mut data);
            }
            self.reserved = Some(data.rc);
            SHAppBarMessage(ABM_SETPOS, &mut data);
        }
    }
}
