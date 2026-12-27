//! Opens, updates and closes the panels, and handles the mouse and keyboard in them.

use super::*;
use crate::catalog::{Answer, Sort};
use crate::views::{self, Month};
use sotaui_core::{calendar, find};

impl Panel {
    /// Panels in the middle grow downwards, the ones above the bar upwards.
    fn grows_down(&self) -> bool {
        self.place == Place::Middle
    }

    /// The part of the picture behind the glass that is really covered, from 0 to 1.
    pub(super) fn seen(&self) -> Rect {
        let (w, h) = (self.content.width / self.room.0, self.content.height / self.room.1);
        Rect::new(0.0, if self.grows_down() { 0.0 } else { 1.0 - h }, w, h)
    }

    /// Whether letters go into a text field.
    fn takes_text(&self) -> bool {
        match self.shows {
            Shows::Start | Shows::Search | Shows::Chooser(_) => true,
            Shows::Picker(_) => self.state.tab == IconTab::Symbol,
            _ => false,
        }
    }

    /// Whether a list of results is shown, where up and down choose a row.
    fn has_results(&self) -> bool {
        matches!(self.shows, Shows::Start | Shows::Search) && !self.state.text.trim().is_empty()
    }
}

impl Ui {
    // ---------------------------------------------------------------- opening

    pub(super) fn open(&mut self, shows: Shows) {
        self.open_with(shows, State { tab: IconTab::Apps, ..Default::default() });
    }

    fn open_with(&mut self, shows: Shows, state: State) {
        match shows {
            Shows::Start => {
                self.fill_start();
                self.catalog.ask(Ask::Apps);
                self.catalog.ask(Ask::Recent);
            }
            Shows::Chooser(_) => self.catalog.ask(Ask::Apps),
            Shows::Calendar => {
                self.seen_notice = self.notice_list.first().map(|n| n.id);
                self.dirty = true;
                self.notices.ask(notices::Ask::Refresh);
            }
            Shows::Quick => {
                self.control
                    .get_or_insert_with(|| Control::new(poster(self.host, WM_CONTROLS)))
                    .set(crate::control::Set::Refresh);
            }
            _ => {}
        }
        let place = match shows {
            Shows::Search | Shows::Switcher | Shows::Preview => Place::Middle,
            Shows::Start => Place::Above(self.anchor(Some(Part::Start))),
            Shows::Quick => Place::Above(self.anchor(Some(Part::Status))),
            Shows::Calendar => Place::Above(self.anchor(Some(Part::Clock))),
            Shows::Group(i) | Shows::Picker(i) | Shows::Chooser(i) => Place::Above(self.anchor(Some(Part::Item(i)))),
            Shows::Menu(part) => Place::Above(self.anchor(part)),
            Shows::Bar => Place::Above(self.anchor(Some(Part::Clock))),
        };
        if let Some(content) = self.content(shows, &state) {
            self.open_panel(shows, state, content, place);
        }
    }

    pub(super) fn open_group(&mut self, index: usize) {
        self.open(Shows::Group(index));
    }

    pub(super) fn open_picker(&mut self, index: usize) {
        let Some(g) = self.group(index) else { return };
        let tab = match g.icon {
            GroupIcon::Apps => IconTab::Apps,
            GroupIcon::Symbol { .. } => IconTab::Symbol,
            GroupIcon::Picture { .. } => IconTab::Picture,
        };
        self.open_with(Shows::Picker(index), State { tab, ..Default::default() });
    }

    pub(super) fn open_menu(&mut self, part: Option<Part>, entries: Vec<Entry>, place: Place) {
        let content = panel::menu(&self.painter, entries);
        self.open_panel(Shows::Menu(part), State::default(), content, place);
    }

    pub(super) fn toggle_search(&mut self) {
        if self.panel.as_ref().is_some_and(|p| p.shows == Shows::Search) {
            self.close_panel(true);
        } else {
            self.open(Shows::Search);
            self.catalog.ask(Ask::Find(String::new())); // starts to collect the files
        }
    }

    /// What belongs into a panel right now. `None` when there is nothing to show any more.
    pub(super) fn content(&self, shows: Shows, s: &State) -> Option<Content> {
        Some(match shows {
            Shows::Group(i) => panel::group(i, self.group(i)?, s.editing.as_ref()),
            Shows::Picker(i) => panel::picker(i, self.group(i)?, s.tab, &s.text, s.first),
            Shows::Chooser(i) => views::chooser(i, self.group(i)?, &self.apps_like(&s.text), &s.text, s.first),
            Shows::Menu(_) => return None,
            Shows::Start => views::start(&views::Start {
                typed: &s.text,
                found: &s.found,
                chosen: s.chosen,
                pinned: self.config.start.as_deref().unwrap_or(&[]),
                recent: &self.recent,
                all: &self.apps,
                show_all: s.show_all,
                first: s.first,
                user: &self.user,
            }),
            Shows::Search => {
                let keys = match self.config.search_keys {
                    SearchKeys::CtrlSpace => "Ctrl + Space",
                    SearchKeys::AltSpace => "Alt + Space",
                };
                views::search(&s.text, keys, &s.found, s.chosen)
            }
            Shows::Quick => views::quick(&views::QuickView {
                controls: &self.controls,
                status: &self.status,
                dark: crate::control::is_dark(),
                microphone: status::microphone_on(),
                awake: self.awake,
                song: self.song.as_ref(),
                tray: self.tray.len(),
                chosen: &self.config.quick,
                editing: s.arranging,
                held: self.panel.as_ref().and_then(|p| Some(p.held?.0)),
            }),
            Shows::Bar => {
                let c = &self.config;
                views::bar_settings(c.layout, &c.shown, c.now_playing, self.status.battery.is_some())
            }
            Shows::Calendar => {
                let today = status::today();
                let (year, month) = calendar::shift(today.year, today.month, s.month);
                let words = status::words(year, month);
                views::month(&Month {
                    year,
                    month,
                    today,
                    first: words.first,
                    title: words.title,
                    date: words.date,
                    names: words.names,
                    notices: &self.notice_list,
                    all: s.show_all,
                    scrolled: s.first,
                    room: self.screen.height() as f32 / self.screen.scale,
                    timer: self.time_left(),
                })
            }
            Shows::Preview => self.peek_content(s)?,
            Shows::Switcher => {
                let s = self.switching.as_ref()?;
                views::switcher(&s.windows, s.chosen, self.screen.width() as f32 / self.screen.scale)
            }
        })
    }

    fn apps_like(&self, typed: &str) -> Vec<App> {
        let typed = typed.trim().to_lowercase();
        if typed.is_empty() {
            return self.apps.to_vec();
        }
        let score = |a: &App| find::score(&a.name.to_lowercase(), &typed);
        let mut found: Vec<(u32, &App)> = self.apps.iter().filter_map(|a| Some((score(a)?, a))).collect();
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        found.into_iter().map(|f| f.1.clone()).collect()
    }

    /// The first time, the Start menu gets the apps from the bar and some that come with Windows.
    fn fill_start(&mut self) {
        if self.config.start.is_some() || self.apps.is_empty() {
            return;
        }
        let mut start: Vec<App> = Vec::new();
        for item in &self.config.items {
            match item {
                Item::App(a) => start.push(a.clone()),
                Item::Group(g) => start.extend(g.apps.iter().cloned()),
            }
        }
        const USUAL: [&str; 14] = [
            "windowscalculator",
            "windowsnotepad",
            "windows.photos",
            "immersivecontrolpanel",
            "windowsstore",
            "windowsterminal",
            "screensketch",
            "paint",
            "windowsalarms",
            "windowscamera",
            "zunemusic",
            "taskmgr",
            "outlookforwindows",
            "todos",
        ];
        for usual in USUAL {
            if let Some(app) = self.apps.iter().find(|a| a.target.to_lowercase().contains(usual)) {
                start.push(app.clone());
            }
        }
        let mut names = HashSet::new();
        start.retain(|a| names.insert(a.name.to_lowercase()));
        start.truncate(3 * views::COLUMNS);
        self.config.start = Some(start);
        let _ = self.config.save(&self.config_file);
    }

    /// Opens a panel, or replaces the one that is open.
    fn open_panel(&mut self, shows: Shows, state: State, content: Content, place: Place) {
        let scale = self.screen.scale;
        let old = self.panel.take();
        let was_open = old.is_some();
        // The same panel in another size does not slide in again.
        let again = old.as_ref().is_some_and(|p| p.shows == shows);
        if !again && old.as_ref().is_some_and(|p| matches!(p.shows, Shows::Start | Shows::Search)) {
            self.catalog.ask(Ask::Forget);
        }
        let before = match old {
            Some(old) => old.before,
            None => unsafe { GetForegroundWindow() },
        };
        // Something of ours that is only now leaving the screen.
        let leaving = was_open || self.tip.is_visible();
        self.peek_over(shows);
        self.hide_tip();
        if matches!(place, Place::Above(_)) {
            self.reveal();
        }
        let screen = self.screen.full;
        let size = |w: f32, h: f32| ((w * scale).ceil() as i32, (h * scale).ceil() as i32);
        let (width, height) = size(content.width, content.height);
        let side = (12.0 * scale) as i32;
        let gap = (14.0 * scale) as i32;
        let (x, y) = match place {
            Place::Above(anchor) => (self.bar_left() + (anchor * scale) as i32 - width / 2, self.bar_top() - gap - height),
            Place::Middle => {
                let y = if shows == Shows::Search {
                    screen.top + self.screen.height() / 5
                } else {
                    (screen.top + screen.bottom - height) / 2
                };
                ((screen.left + screen.right - width) / 2, y)
            }
            Place::Pointer => {
                let mut p = POINT::default();
                let _ = unsafe { GetCursorPos(&mut p) };
                (p.x - side, p.y - height + side)
            }
        };
        let x = x.min(screen.right - width - side).max(screen.left + side);
        let y = y.min(screen.bottom - height).max(screen.top);
        // Room to grow without a new picture: down for the search, up for the others.
        let room = match shows {
            Shows::Search => views::SEARCH_ROOM,
            Shows::Quick | Shows::Calendar | Shows::Picker(_) => {
                let more = if shows == Shows::Quick { 480.0 } else { 320.0 };
                (content.width, (content.height + more).min((y - screen.top + height) as f32 / scale))
            }
            _ => (content.width, content.height),
        };
        let (room_width, room_height) = size(room.0, room.1);
        let top = if place == Place::Middle { y } else { y + height - room_height };
        // Glass shows what is behind it: a blurred picture of the screen at this moment. Windows
        // needs one more frame until a panel or name that was just closed is really gone.
        // The switcher and the preview have to be there at once, so they use the blurred wallpaper.
        let at_once = matches!(shows, Shows::Switcher | Shows::Preview);
        let behind = if at_once {
            None
        } else {
            if leaving {
                let _ = unsafe { DwmFlush() };
            }
            let picture = Surface::screenshot(x, top, room_width, room_height);
            picture.and_then(|i| self.painter.picture(&glass::frost(&i, 34.0 * scale, 1.7)))
        };
        // The switcher is worked with the keys held down, and the preview with the arrow keys in
        // the list of files, so both leave the keyboard where it is.
        let forward = self.switching.as_ref().is_some_and(|s| s.forward);
        let kind = if at_once && !(shows == Shows::Switcher && forward) { Kind::Bar } else { Kind::Panel };
        let (Ok(layer), Ok(shadow)) = (Layer::new(kind), Shadow::new()) else { return };
        let hwnd = layer.hwnd;
        let opened = Instant::now();
        self.panel = Some(Panel {
            layer,
            shadow,
            shows,
            state,
            place,
            content,
            behind,
            room,
            over: None,
            slide: None,
            held: None,
            grabbed: None,
            moved: (0, 0),
            opened: if again || matches!(shows, Shows::Switcher | Shows::Menu(_) | Shows::Picker(_)) {
                opened.checked_sub(Duration::from_millis(250)).unwrap_or(opened)
            } else {
                opened
            },
            made: opened,
            settled: false,
            before,
            x,
            y,
        });
        self.draw_panel();
        self.button_down = mouse_down();
        unsafe {
            SetTimer(Some(self.host), TIMER_PANEL, 30, None);
        }
        if kind == Kind::Panel {
            tasks::bring_forward(hwnd);
        }
    }

    /// Where the bar is, or will be once it has come back.
    fn bar_top(&self) -> i32 {
        let height = (self.bar.layout.height * self.screen.scale).ceil() as i32;
        self.screen.full.bottom - height - (MARGIN * self.screen.scale).round() as i32
    }

    /// Redraws the open panel after something in it changed.
    pub(super) fn update_panel(&mut self) {
        let Some(p) = &self.panel else { return };
        if matches!(p.shows, Shows::Menu(_)) {
            return;
        }
        let Some(content) = self.content(p.shows, &p.state) else { return self.close_panel(true) };
        // The preview changes its size with every file, and stays in the middle.
        if matches!(p.shows, Shows::Preview | Shows::Switcher) {
            let (scale, screen) = (self.screen.scale, self.screen.full);
            if let Some(p) = &mut self.panel {
                let (w, h) = ((content.width * scale).ceil() as i32, (content.height * scale).ceil() as i32);
                p.x = (screen.left + screen.right - w) / 2 + p.moved.0;
                p.y = (screen.top + screen.bottom - h) / 2 + p.moved.1;
                p.over = p.over.filter(|i| content.parts.get(*i).is_some_and(|part| part.action.is_some()));
                p.content = content;
                p.settled = false;
            }
            return;
        }
        if content.width != p.content.width || content.height > p.room.1 + 0.5 {
            let (shows, state) = (p.shows, p.state.clone());
            return self.open_with_content(shows, state, content);
        }
        if let Some(p) = &mut self.panel {
            if content.height != p.content.height && !p.grows_down() {
                p.y += ((p.content.height * self.screen.scale).ceil() - (content.height * self.screen.scale).ceil()) as i32;
            }
            p.over = p.over.filter(|i| content.parts.get(*i).is_some_and(|part| part.action.is_some()));
            p.content = content;
            p.settled = false;
        }
    }

    fn open_with_content(&mut self, shows: Shows, state: State, content: Content) {
        if let Some(place) = self.panel.as_ref().map(|p| p.place) {
            self.open_panel(shows, state, content, place);
        }
    }

    /// Pictures that panels ask for by name.
    pub(super) fn named_picture(&self, name: &str) -> Option<Picture> {
        match name {
            "song" => return self.art.clone(),
            "preview" => return self.peek.picture.clone(),
            _ => {}
        }
        self.icons.borrow().get(name).cloned().flatten()
    }

    // ---------------------------------------------------------------- answers from other threads

    pub(super) fn take_answers(&mut self) {
        while let Ok(answer) = self.catalog.answers.try_recv() {
            match answer {
                Answer::Apps(apps) => {
                    self.apps = apps;
                    self.fill_start();
                }
                Answer::Recent(recent) => self.recent = recent,
                Answer::Found(typed, found) => {
                    // Answers to something that was typed over in the meantime are of no use.
                    if let Some(p) = &mut self.panel
                        && p.has_results()
                        && p.state.text == typed
                    {
                        p.state.chosen = p.state.chosen.min(found.len().saturating_sub(1));
                        p.state.found = found;
                    }
                }
            }
        }
        if self.panel.as_ref().is_some_and(|p| matches!(p.shows, Shows::Start | Shows::Search | Shows::Chooser(_))) {
            self.update_panel();
        }
    }

    pub(super) fn take_tray(&mut self) {
        self.tray = tray::icons();
        let mut pictures = self.icons.borrow_mut();
        pictures.retain(|name, _| !name.starts_with("tray:"));
        for (i, icon) in self.tray.iter().enumerate() {
            let picture = icon.image.as_ref().and_then(|image| self.painter.picture(image));
            pictures.insert(format!("tray:{i}"), picture);
        }
        drop(pictures);
        self.update_if(Shows::Quick);
    }

    pub(super) fn take_notices(&mut self) {
        while let Ok(list) = self.notices.lists.try_recv() {
            self.notice_list = list;
        }
        if self.panel.as_ref().is_some_and(|p| p.shows == Shows::Calendar) {
            self.seen_notice = self.notice_list.first().map(|n| n.id);
            self.update_panel();
        }
        self.dirty = true;
    }

    pub(super) fn take_controls(&mut self) {
        while let Some(Ok(state)) = self.control.as_ref().map(|c| c.states.try_recv()) {
            self.controls = state;
        }
        self.update_if(Shows::Quick);
    }

    /// Updates the panel if this one is open.
    pub(super) fn update_if(&mut self, shows: Shows) {
        if self.panel.as_ref().is_some_and(|p| p.shows == shows) {
            self.update_panel();
        }
    }

    // ---------------------------------------------------------------- mouse and keyboard

    fn text_changed(&mut self) {
        let Some(p) = &mut self.panel else { return };
        p.state.first = 0;
        p.state.chosen = 0;
        p.over = None;
        if matches!(p.shows, Shows::Start | Shows::Search) {
            if p.state.text.trim().is_empty() {
                p.state.found.clear();
            }
            self.catalog.ask(Ask::Find(p.state.text.clone()));
        }
        self.update_panel();
    }

    /// Moves the slider to the mouse.
    fn drag_slider(&mut self, x: f32) {
        let Some(p) = &self.panel else { return };
        let Some(slider) = p.slide else { return };
        let Some(r) = p.content.parts.iter().find(|p| p.action == Some(Action::Slide(slider))).map(|p| p.rect) else { return };
        // The handle is a little inside the end of the coloured part.
        let value = ((x - r.x) / r.w).clamp(0.0, 1.0);
        match slider {
            Slider::Sound => {
                self.reader.set_volume(value);
                self.refresh_status();
            }
            Slider::Brightness => {
                // Zero would turn some screens completely black.
                self.controls.brightness = Some(value.max(0.02));
                if let Some(c) = &self.control {
                    c.set(crate::control::Set::Brightness(value.max(0.02)));
                }
            }
            Slider::Time => {
                self.peek.go_to(value as f64);
                return self.media_moved();
            }
        }
        self.update_panel();
    }

    /// Changes the place of the quick setting that is held with the one under the mouse.
    fn drag_quick(&mut self, x: f32, y: f32) {
        let Some(p) = &mut self.panel else { return };
        let Some((held, last)) = &mut p.held else { return };
        let below = p.content.parts.iter().find_map(|p| match p.action {
            Some(Action::GrabQuick(q)) if p.rect.contains(x, y) => Some(q),
            _ => None,
        });
        match below {
            // After a change the other one can be under the mouse again. It has to leave first.
            Some(q) if q != *held && Some(q) != *last => {
                *last = Some(q);
                let held = *held;
                self.config.move_quick(held, q);
                self.update_panel();
            }
            Some(q) if q == *held => *last = None,
            _ => {}
        }
    }

    pub(super) fn handle_panel(&mut self, m: Message) {
        let scale = self.screen.scale;
        let (px, py) = m.point();
        let (x, y) = (px as f32 / scale, py as f32 / scale);
        let Some(p) = &mut self.panel else { return };
        match m.id {
            // Another window is in front now. Right after opening, that is only the keyboard moving
            // around, and `watch_clicks` closes the panel when the user clicks somewhere else.
            WM_ACTIVATE if m.w & 0xffff == 0 && p.made.elapsed() > Duration::from_millis(400) => {
                self.close_panel(false);
            }
            WM_MOUSEMOVE if p.slide.is_some() => self.drag_slider(x),
            WM_MOUSEMOVE if p.held.is_some() => self.drag_quick(x, y),
            WM_MOUSEMOVE if p.grabbed.is_some() => {
                let (gx, gy) = p.grabbed.unwrap_or_default();
                let by = (px - gx, py - gy);
                p.moved = (p.moved.0 + by.0, p.moved.1 + by.1);
                (p.x, p.y) = (p.x + by.0, p.y + by.1);
                p.settled = false;
            }
            WM_MOUSEMOVE => {
                let over = p.content.hit(x, y);
                if over != p.over {
                    p.over = over;
                    p.settled = false;
                    let tray = over.map(|i| &p.content.parts[i]).and_then(|part| match part.look {
                        panel::Look::Tray(i) => Some((i, part.rect)),
                        _ => None,
                    });
                    let (left, top) = (p.x, p.y);
                    let name = tray.and_then(|(i, r)| Some((tray::name(self.tray.get(i)?), r)));
                    match name.filter(|n| !n.0.is_empty()) {
                        Some((name, r)) => {
                            let at = |v: f32| (v * scale) as i32;
                            self.show_words(&name, left + at(r.center_x()), top + at(r.y));
                        }
                        None => self.hide_tip(),
                    }
                    let Some(p) = &mut self.panel else { return };
                    // In a list of results the mouse chooses, like the arrow keys do.
                    if let (true, Some(i)) = (p.has_results(), over)
                        && let panel::Look::Found(..) = &p.content.parts[i].look
                    {
                        let row = p.content.parts[..i].iter().filter(|p| matches!(p.look, panel::Look::Found(..))).count();
                        if row != p.state.chosen {
                            p.state.chosen = row;
                            self.update_panel();
                        }
                    }
                }
            }
            WM_LBUTTONDOWN => {
                let action = p.content.hit(x, y).and_then(|i| p.content.parts[i].action.clone());
                match action {
                    Some(Action::Slide(slider)) => p.slide = Some(slider),
                    Some(Action::GrabQuick(quick)) => p.held = Some((quick, None)),
                    None if p.shows == Shows::Preview && !p.state.show_all => p.grabbed = Some((px, py)),
                    _ => return,
                }
                unsafe {
                    SetCapture(p.layer.hwnd);
                }
                match p.slide {
                    Some(_) => self.drag_slider(x),
                    None => self.update_panel(),
                }
            }
            WM_LBUTTONUP if p.slide.is_some() || p.held.is_some() || p.grabbed.is_some() => {
                (p.slide, p.grabbed) = (None, None);
                let moved = p.held.take().is_some();
                unsafe {
                    let _ = ReleaseCapture();
                }
                if moved {
                    self.save();
                    self.update_panel();
                }
            }
            WM_CAPTURECHANGED => (p.slide, p.held, p.grabbed) = (None, None, None),
            WM_LBUTTONUP => {
                let action = p.content.hit(x, y).and_then(|i| p.content.parts[i].action.clone());
                if action != Some(Action::Rename) {
                    self.finish_rename(true);
                }
                if let Some(action) = action {
                    self.act(action);
                }
            }
            WM_RBUTTONUP => self.right_click(x, y),
            WM_MOUSEWHEEL => {
                let up = (m.w >> 16 & 0xffff) as i16 > 0;
                let rows = match p.shows {
                    Shows::Start if p.state.show_all && p.state.text.is_empty() => {
                        views::last_row(self.apps.len(), views::ALL_ROWS - 1)
                    }
                    Shows::Chooser(_) => {
                        let text = p.state.text.clone();
                        views::last_row(self.apps_like(&text).len(), views::ALL_ROWS)
                    }
                    Shows::Preview => return self.scroll_preview(up),
                    Shows::Calendar if p.state.show_all => {
                        let room = self.screen.height() as f32 / scale;
                        let count = self.notice_list.len();
                        count - views::notices_shown(count, room)
                    }
                    Shows::Picker(_) if p.state.tab == IconTab::Symbol => panel::glyph_rows(&p.state.text),
                    _ => return,
                };
                if let Some(p) = &mut self.panel {
                    let first = if up { p.state.first.saturating_sub(1) } else { (p.state.first + 1).min(rows) };
                    if first != p.state.first {
                        p.state.first = first;
                        self.update_panel();
                    }
                }
            }
            WM_KEYDOWN => {
                let key = VIRTUAL_KEY(m.w as u16);
                if let Some(name) = &mut p.state.editing {
                    // Moving the cursor keeps the old name, to add to it.
                    if [VK_LEFT, VK_RIGHT, VK_HOME, VK_END].contains(&key) {
                        name.selected = false;
                        self.update_panel();
                    }
                    return;
                }
                let way = match key {
                    VK_LEFT => (-1, 0),
                    VK_RIGHT => (1, 0),
                    VK_UP => (0, -1),
                    VK_DOWN => (0, 1),
                    _ => return,
                };
                if p.has_results() {
                    let last = p.state.found.len().saturating_sub(1);
                    let chosen = p.state.chosen as i32 + way.1;
                    p.state.chosen = chosen.clamp(0, last as i32) as usize;
                    p.over = None;
                    return self.update_panel();
                }
                p.over = p.content.step(p.over, way);
                p.settled = false;
            }
            WM_CHAR => self.letter_typed(m.w as u32),
            _ => {}
        }
    }

    fn letter_typed(&mut self, code: u32) {
        let Some(p) = &mut self.panel else { return };
        let Some(c) = char::from_u32(code) else { return };
        if let Some(name) = &mut p.state.editing {
            match c {
                '\x1b' => return self.finish_rename(false),
                '\r' => return self.finish_rename(true),
                '\x08' => {
                    if std::mem::take(&mut name.selected) {
                        name.text.clear();
                    }
                    name.text.pop();
                }
                c if !c.is_control() && (name.selected || name.text.chars().count() < 40) => {
                    if std::mem::take(&mut name.selected) {
                        name.text.clear();
                    }
                    name.text.push(c);
                }
                _ => return,
            }
            return self.update_panel();
        }
        match c {
            // The first press empties the field, the next one closes the panel.
            '\x1b' if p.takes_text() && !p.state.text.is_empty() && p.shows != Shows::Search => {
                p.state.text.clear();
                self.text_changed();
            }
            '\x1b' => self.close_panel(true),
            '\r' => {
                let over = p.over.and_then(|i| p.content.parts[i].action.clone());
                let chosen = if p.has_results() { p.state.found.get(p.state.chosen) } else { None };
                let best = chosen.map(|f| views::choices(f).swap_remove(0).1);
                if let Some(action) = best.or(over) {
                    self.act(action);
                }
            }
            _ if !p.takes_text() => {}
            '\x08' => {
                p.state.text.pop();
                self.text_changed();
            }
            // Ctrl+Backspace removes a word.
            '\x7f' => {
                let text = p.state.text.trim_end();
                p.state.text = text.rfind(' ').map_or(String::new(), |i| text[..=i].to_string());
                self.text_changed();
            }
            // Ctrl+V
            '\x16' => {
                if let Some(text) = win::pasted_text() {
                    p.state.text.extend(text.chars().filter(|c| !c.is_control()).take(200));
                    self.text_changed();
                }
            }
            c if !c.is_control() && p.state.text.chars().count() < 200 => {
                // The key that opened the search can still be on its way.
                if c != ' ' || !p.state.text.is_empty() {
                    p.state.text.push(c);
                    self.text_changed();
                }
            }
            _ => {}
        }
    }

    fn right_click(&mut self, x: f32, y: f32) {
        let Some(p) = &self.panel else { return };
        let Some(i) = p.content.hit(x, y) else { return };
        let look = p.content.parts[i].look.clone();
        match (p.shows, look) {
            // An app inside a group.
            (Shows::Group(group), panel::Look::App(app)) => {
                let index = p.content.parts[..i].iter().filter(|p| matches!(p.look, panel::Look::App(_))).count();
                let entries = vec![
                    panel::row("Open", Action::Launch(app.target.clone())),
                    panel::row("Move to the taskbar", Action::TakeOut(group, index)),
                    panel::row("Remove from group", Action::RemoveFromGroup(group, index)),
                ];
                self.open_menu(Some(Part::Item(group)), entries, Place::Above(self.anchor(Some(Part::Item(group)))));
            }
            (Shows::Start, panel::Look::App(app)) => self.app_menu(app),
            (Shows::Quick, panel::Look::Tray(i)) => {
                if let Some(icon) = self.tray.get(i) {
                    tray::click(icon, true);
                }
            }
            (Shows::Start | Shows::Search, panel::Look::Found(f, _)) => match f.sort {
                Sort::App => self.app_menu(f.app),
                Sort::File | Sort::Folder => {
                    let entries = vec![
                        panel::row("Open", Action::Launch(f.app.target.clone())),
                        panel::row("Show in folder", Action::ShowInFolder(f.app.target.clone())),
                        panel::row("Copy the path", Action::Copy(f.app.target.clone())),
                        panel::row("Keep in taskbar", Action::Pin(f.app)),
                    ];
                    self.open_menu(None, entries, Place::Pointer);
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn app_menu(&mut self, app: App) {
        let same = |a: &App| a.target.eq_ignore_ascii_case(&app.target);
        let in_start = self.config.start.as_ref().is_some_and(|s| s.iter().any(same));
        let entries = vec![
            panel::row("Open", Action::Launch(app.target.clone())),
            panel::row("Run as administrator", Action::OpenAsAdmin(app.target.clone())),
            Entry::Line,
            if in_start {
                panel::row("Remove from Start", Action::UnpinFromStart(app.clone()))
            } else {
                panel::row("Keep in Start", Action::PinToStart(app.clone()))
            },
            panel::row("Keep in taskbar", Action::Pin(app.clone())),
            panel::row("Add to a group...", Action::ChooseGroup(app)),
            Entry::Line,
            panel::row("Uninstall...", Action::Launch("ms-settings:appsfeatures".into())),
        ];
        self.open_menu(None, entries, Place::Pointer);
    }
}
