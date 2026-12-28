//! What happens after a click in a panel, and the live items.

use super::*;
use crate::panel::{OnBar, Power, Switch};
use sotaui_core::{glyphs, symbols};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC};

impl Ui {
    pub(super) fn act(&mut self, action: Action) {
        let index = match &self.panel {
            Some(Panel { shows: Shows::Group(i) | Shows::Picker(i) | Shows::Chooser(i), .. }) => Some(*i),
            _ => None,
        };
        match action {
            Action::Launch(target) => {
                self.close_panel(false);
                win::open(&target);
            }
            Action::Rename => {
                if let (Some(i), Some(p)) = (index, &mut self.panel)
                    && let Some(Item::Group(g)) = self.config.items.get(i)
                {
                    p.state.editing = Some(panel::Naming { text: g.name.clone(), selected: true });
                    self.update_panel();
                }
            }
            Action::OpenGroup(i) => self.open_group(i),
            Action::OpenPicker(i) => {
                self.finish_rename(true);
                self.open_picker(i);
            }
            Action::Tab(tab) => {
                if let Some(p) = &mut self.panel {
                    p.state.tab = tab;
                    p.state.first = 0;
                }
                if tab == IconTab::Apps {
                    self.set_group_icon(index, GroupIcon::Apps);
                }
                self.update_panel();
            }
            Action::Glyph(glyph) => {
                let color = match index.and_then(|i| self.group(i)).map(|g| &g.icon) {
                    Some(GroupIcon::Symbol { color, .. }) => color.clone(),
                    _ => "blue".into(),
                };
                self.set_group_icon(index, GroupIcon::Symbol { symbol: glyphs::save(glyph), color });
            }
            Action::Color(name) => {
                let symbol = match index.and_then(|i| self.group(i)).map(|g| &g.icon) {
                    Some(GroupIcon::Symbol { symbol, .. }) => symbol.clone(),
                    _ => "star".into(),
                };
                self.set_group_icon(index, GroupIcon::Symbol { symbol, color: name.into() });
            }
            Action::ChoosePicture => {
                self.close_panel(false);
                if let Some(path) = choose_picture() {
                    self.set_group_icon(index, GroupIcon::Picture { path });
                }
            }
            Action::OpenAll(i) => {
                let targets: Vec<String> =
                    self.group(i).map(|g| g.apps.iter().map(|a| a.target.clone()).collect()).unwrap_or_default();
                self.close_panel(false);
                targets.iter().for_each(|t| {
                    win::open(t);
                });
            }
            Action::Ungroup(i) => {
                self.close_panel(true);
                self.config.ungroup(i);
                self.save();
            }
            Action::RemoveFromGroup(i, app) => {
                self.close_panel(true);
                self.config.remove_from_group(i, app);
                self.save();
                self.open_group(i);
            }
            Action::TakeOut(i, app) => {
                self.close_panel(true);
                let still_there = self.group(i).is_some_and(|g| g.apps.len() > 1);
                if let Some(app) = self.config.remove_from_group(i, app) {
                    self.config.items.insert(if still_there { i + 1 } else { i }, Item::App(app));
                }
                self.save();
            }
            Action::Activate(id) => {
                self.switching = None;
                self.close_panel(false);
                tasks::activate(HWND(id as _));
            }
            Action::CloseWindows(ids) => {
                self.close_panel(true);
                ids.iter().for_each(|id| tasks::close(HWND(*id as _)));
            }
            Action::Pin(app) => {
                self.close_panel(true);
                self.config.pin(usize::MAX, app);
                self.save();
            }
            Action::Unpin(i) => {
                self.close_panel(true);
                if i < self.config.items.len() {
                    self.config.items.remove(i);
                    self.save();
                }
            }
            Action::Layout(kind) => {
                self.config.layout = kind;
                self.save();
                self.update_panel();
            }
            Action::BarSettings => self.open(Shows::Bar),
            Action::Show(what) => {
                let c = &mut self.config;
                let value = match what {
                    OnBar::Network => &mut c.shown.network,
                    OnBar::Sound => &mut c.shown.sound,
                    OnBar::Battery => &mut c.shown.battery,
                    OnBar::BatteryPercent => &mut c.shown.battery_percent,
                    OnBar::Controls => &mut c.shown.controls,
                    OnBar::Time => &mut c.shown.time,
                    OnBar::Seconds => &mut c.shown.seconds,
                    OnBar::Date => &mut c.shown.date,
                    OnBar::News => &mut c.shown.news,
                    OnBar::Microphone => &mut c.shown.microphone,
                    OnBar::Camera => &mut c.shown.camera,
                    OnBar::Song => &mut c.now_playing,
                };
                *value = !*value;
                self.save();
                self.refresh_status();
                if what == OnBar::Seconds {
                    unsafe {
                        SetTimer(Some(self.host), TIMER_CLOCK, status::until_next_tick(self.config.shown.seconds), None);
                    }
                }
                self.update_panel();
            }
            Action::EditQuick(on) => {
                if let Some(p) = &mut self.panel {
                    p.state.arranging = on;
                }
                self.update_panel();
            }
            Action::GrabQuick(_) => {} // follows the mouse, see `drag_quick`
            Action::AddQuick(quick) => {
                self.config.quick.push(quick);
                self.save();
                self.update_panel();
            }
            Action::RemoveQuick(quick) => {
                self.config.quick.retain(|q| *q != quick);
                self.save();
                self.update_panel();
            }
            Action::UsualQuick => {
                self.config.quick = Quick::usual();
                self.save();
                self.update_panel();
            }
            Action::AllNotices(all) => {
                if let Some(p) = &mut self.panel {
                    (p.state.show_all, p.state.first) = (all, 0);
                }
                self.update_panel();
            }
            Action::OpenNotice(id, target) => {
                self.close_panel(false);
                if !target.is_empty() && win::open(&target) {
                    self.notice_list.retain(|n| n.id != id);
                    self.notices.ask(notices::Ask::Dismiss(id));
                }
            }
            Action::Large(large) => {
                if let Some(p) = &mut self.panel {
                    p.state.show_all = large;
                    p.moved = (0, 0);
                }
                self.update_panel();
            }
            Action::PlayFile => self.peek.play_or_pause(),
            Action::MuteFile => {
                self.peek.toggle_quiet();
                self.media_moved();
            }
            Action::WindowsTaskbar => {
                self.close_panel(true);
                self.windows_taskbar = !self.windows_taskbar;
                if self.windows_taskbar { explorer::restore() } else { explorer::hide() }
            }
            Action::Autostart => {
                self.close_panel(true);
                autostart::set(!autostart::is_on());
            }
            Action::PlayPause => self.player.order(Order::PlayPause),
            Action::Next => {
                self.close_menu();
                self.player.order(Order::Next);
            }
            Action::Previous => {
                self.close_menu();
                self.player.order(Order::Previous);
            }
            Action::Quit => {
                self.close_panel(true);
                self.quit = true;
            }
            Action::AddApps(i) => self.open(Shows::Chooser(i)),
            Action::Toggle(i, app) => {
                let inside = self.group(i).and_then(|g| g.apps.iter().position(|a| a.target.eq_ignore_ascii_case(&app.target)));
                match inside {
                    // An empty group disappears, so the last app stays until there is another one.
                    Some(_) if self.group(i).is_some_and(|g| g.apps.len() == 1) => return,
                    Some(at) => _ = self.config.remove_from_group(i, at),
                    None => self.config.add_to_group(i, app),
                }
                self.save();
                self.update_panel();
            }
            Action::ChooseGroup(app) => {
                let mut entries: Vec<Entry> = Vec::new();
                for (i, item) in self.config.items.iter().enumerate() {
                    if let Item::Group(g) = item {
                        entries.push(panel::row(&g.name, Action::AddToGroup(i, app.clone())));
                    }
                }
                if !entries.is_empty() {
                    entries.push(Entry::Line);
                }
                entries.push(panel::row("New group", Action::NewGroup(app)));
                self.open_menu(None, entries, Place::Pointer);
            }
            Action::AddToGroup(i, app) => {
                self.close_panel(true);
                // An app that already has its own place on the bar moves into the group.
                let own = |x: &Item| matches!(x, Item::App(a) if a.target.eq_ignore_ascii_case(&app.target));
                let before = self.config.items.iter().take(i).filter(|x| own(x)).count();
                self.config.add_to_group(i, app.clone());
                self.config.items.retain(|x| !own(x));
                self.save();
                self.open_group(i - before);
            }
            Action::NewGroup(app) => {
                self.close_panel(true);
                self.config.items.push(Item::Group(Group { name: "Group".into(), apps: vec![app], icon: GroupIcon::Apps }));
                self.save();
                self.open(Shows::Chooser(self.config.items.len() - 1));
            }
            Action::OpenAsAdmin(target) => {
                self.close_panel(false);
                win::open_as_admin(&target);
            }
            Action::ShowInFolder(path) => {
                self.close_panel(false);
                win::show_in_folder(&path);
            }
            Action::Copy(text) => {
                self.close_panel(true);
                win::copy_text(&text);
            }
            Action::PinToStart(app) => {
                self.config.start.get_or_insert_default().push(app);
                self.save();
                self.open(Shows::Start);
            }
            Action::UnpinFromStart(app) => {
                self.config.start.get_or_insert_default().retain(|a| !a.target.eq_ignore_ascii_case(&app.target));
                self.save();
                self.open(Shows::Start);
            }
            Action::AllApps(all) => {
                if let Some(p) = &mut self.panel {
                    (p.state.show_all, p.state.first) = (all, 0);
                }
                self.update_panel();
            }
            Action::PowerMenu => {
                let entries = vec![
                    panel::row("Lock", Action::Power(Power::Lock)),
                    panel::row("Sleep", Action::Power(Power::Sleep)),
                    panel::row("Sign out", Action::Power(Power::SignOut)),
                    Entry::Line,
                    panel::row("Restart", Action::Power(Power::Restart)),
                    panel::row("Shut down", Action::Power(Power::ShutDown)),
                    Entry::Line,
                    panel::row("Close sotaUI", Action::Quit),
                ];
                self.open_menu(None, entries, Place::Pointer);
            }
            Action::Power(what) => {
                self.close_panel(true);
                power(what);
            }
            Action::Switch(what) => self.flip(what),
            Action::Slide(_) => {} // follows the mouse, see `drag_slider`
            Action::Month(by) => {
                if let Some(p) = &mut self.panel {
                    p.state.month = if by == 0 { 0 } else { p.state.month + by };
                }
                self.update_panel();
            }
            Action::Timer(minutes) => {
                self.close_panel(true);
                let end = Instant::now() + Duration::from_secs(minutes as u64 * 60);
                self.countdown = Some(Countdown { end, over: false });
                unsafe {
                    SetTimer(Some(self.host), TIMER_COUNT, 1000, None);
                }
                self.arrange();
            }
            Action::StopTimer => {
                self.stop_timer();
                self.update_panel();
            }
            Action::Settings => {
                let c = &self.config;
                let on = |text: &str, on, setting| Entry::Row(text.into(), on, Action::Set(setting));
                let search = |text: &str, keys| Entry::Row(text.into(), c.search_keys == keys, Action::SearchKeys(keys));
                let entries = vec![
                    search("Search with Ctrl + Space", SearchKeys::CtrlSpace),
                    search("Search with Alt + Space", SearchKeys::AltSpace),
                    Entry::Line,
                    on("Windows key opens this Start menu", c.windows_key, Setting::WindowsKey),
                    on("Alt + Tab shows this window switcher", c.alt_tab, Setting::AltTab),
                    on("Windows key + E opens this file explorer", c.windows_e, Setting::WindowsE),
                    on("Space previews files", c.preview, Setting::Preview),
                    on("Folders open in this file explorer", c.replace_explorer, Setting::ReplaceExplorer),
                    on("Right-click menu on the desktop", c.desktop_menu, Setting::DesktopMenu),
                ];
                self.open_menu(None, entries, Place::Above(self.anchor(None)));
            }
            Action::Set(setting) => {
                self.close_panel(true);
                let c = &mut self.config;
                let value = match setting {
                    Setting::AutoHide => &mut c.auto_hide,
                    Setting::WindowsKey => &mut c.windows_key,
                    Setting::AltTab => &mut c.alt_tab,
                    Setting::WindowsE => &mut c.windows_e,
                    Setting::Preview => &mut c.preview,
                    Setting::ReplaceExplorer => &mut c.replace_explorer,
                    Setting::DesktopMenu => &mut c.desktop_menu,
                };
                *value = !*value;
                self.save();
                self.set_keys();
                self.reveal();
            }
            Action::SearchKeys(keys) => {
                self.close_panel(true);
                self.config.search_keys = keys;
                self.save();
                self.set_keys();
            }
            Action::Dismiss(id) => {
                self.notice_list.retain(|n| n.id != id);
                self.notices.ask(notices::Ask::Dismiss(id));
                self.update_panel();
            }
            Action::DismissAll => {
                self.notice_list.clear();
                self.notices.ask(notices::Ask::DismissAll);
                self.update_panel();
            }
            Action::ClosePreview => self.close_panel(false),
            Action::Tray(i) => {
                if let Some(icon) = self.tray.get(i) {
                    tray::click(icon, false);
                }
            }
        }
    }

    /// Closes a menu, but leaves larger panels open.
    fn close_menu(&mut self) {
        if self.panel.as_ref().is_some_and(|p| matches!(p.shows, Shows::Menu(_))) {
            self.close_panel(true);
        }
    }

    /// Switches in the quick settings show their new state right away; if the hardware does not
    /// follow, the answer that comes a moment later corrects them.
    fn flip(&mut self, what: Switch) {
        use crate::control::{self, Set};
        let order = match what {
            Switch::Wifi => {
                let on = !self.controls.wifi.unwrap_or(false);
                self.controls.wifi = Some(on);
                Some(Set::Wifi(on))
            }
            Switch::Bluetooth => {
                let on = !self.controls.bluetooth.unwrap_or(false);
                self.controls.bluetooth = Some(on);
                Some(Set::Bluetooth(on))
            }
            Switch::Dark => {
                control::set_dark(!control::is_dark());
                None
            }
            Switch::Mute => {
                self.reader.toggle_mute();
                self.refresh_status();
                None
            }
            Switch::Microphone => {
                status::set_microphone(!status::microphone_on().unwrap_or(false));
                None
            }
            Switch::KeepAwake => {
                self.awake = !self.awake;
                win::keep_awake(self.awake);
                None
            }
        };
        if let (Some(order), Some(control)) = (order, &self.control) {
            control.set(order);
        }
        self.update_panel();
    }

    /// Tells Windows and `keys.rs` which keys to report.
    pub(super) fn set_keys(&mut self) {
        let c = &self.config;
        let flag = |on: bool, what: u32| if on { what } else { 0 };
        let all = flag(c.windows_key, keys::WINDOWS_KEY)
            | flag(c.alt_tab, keys::ALT_TAB)
            | flag(c.windows_e, keys::WINDOWS_E)
            | flag(c.preview, keys::SPACE);
        keys::want(all);
        takeover::ON.store(c.replace_explorer, std::sync::atomic::Ordering::Relaxed);
        desktop::listen(c.desktop_menu && !self.fullscreen);
        desktop::keep_ready(c.desktop_menu);
        let with = match c.search_keys {
            SearchKeys::CtrlSpace => MOD_CONTROL,
            SearchKeys::AltSpace => MOD_ALT,
        };
        unsafe {
            let _ = UnregisterHotKey(Some(self.host), HOTKEY_SEARCH);
            let _ = RegisterHotKey(Some(self.host), HOTKEY_SEARCH, with | MOD_NOREPEAT, VK_SPACE.0 as u32);
            for (id, with) in [(HOTKEY_SWITCH, MOD_ALT), (HOTKEY_SWITCH_BACK, MOD_ALT | MOD_SHIFT)] {
                let _ = UnregisterHotKey(Some(self.host), id);
                if self.config.alt_tab {
                    let _ = RegisterHotKey(Some(self.host), id, with, VK_TAB.0 as u32);
                }
            }
        }
    }

    // ---------------------------------------------------------------- live items

    pub(super) fn live_now(&self) -> Vec<Live> {
        let mut out = Vec::new();
        if !self.in_use.camera.is_empty() && self.config.shown.camera {
            out.push(Live::Camera);
        }
        if !self.in_use.microphone.is_empty() && self.config.shown.microphone {
            out.push(Live::Microphone);
        }
        if self.countdown.is_some() {
            out.push(Live::Timer);
        }
        if self.song.is_some() && self.config.now_playing {
            out.push(Live::Song);
        }
        out
    }

    pub(super) fn live_view(&self, live: Live) -> LiveView<'_> {
        let small = |symbol, text: String, color| LiveView::Small { symbol, text, color: rgb(color, 1.0) };
        match (live, &self.song) {
            (Live::Song, Some(song)) => LiveView::Song(song, self.art.as_ref()),
            (Live::Timer, _) => {
                let over = self.countdown.as_ref().is_some_and(|c| c.over);
                small(symbols::TIMER, self.time_left().unwrap_or_default(), if over { 0xff9b54 } else { 0x7cc0ff })
            }
            (Live::Camera, _) => small(symbols::CAMERA, "In use".into(), 0x6fe09a),
            _ => small(symbols::MICROPHONE, "In use".into(), 0xffaa5e),
        }
    }

    pub(super) fn time_left(&self) -> Option<String> {
        let c = self.countdown.as_ref()?;
        if c.over {
            return Some("Done".into());
        }
        // Rounded up, so a new timer starts with its full time.
        let left = c.end.saturating_duration_since(Instant::now()).as_millis().div_ceil(1000);
        Some(if left >= 3600 {
            format!("{}:{:02}:{:02}", left / 3600, left / 60 % 60, left % 60)
        } else {
            format!("{}:{:02}", left / 60, left % 60)
        })
    }

    pub(super) fn count_down(&mut self) {
        let Some(c) = &mut self.countdown else { return self.stop_timer() };
        if !c.over && Instant::now() >= c.end {
            c.over = true;
            unsafe {
                let _ = KillTimer(Some(self.host), TIMER_COUNT);
                let _ = PlaySoundW(w!("Notification.Looping.Alarm"), None, SND_ALIAS | SND_ASYNC);
            }
            // The bar comes up and stays until the timer is clicked.
            self.reveal();
        }
        self.dirty = true;
        self.update_if(Shows::Calendar);
    }

    pub(super) fn stop_timer(&mut self) {
        self.countdown = None;
        unsafe {
            let _ = KillTimer(Some(self.host), TIMER_COUNT);
            let _ = PlaySoundW(None, None, SND_ASYNC);
        }
        self.arrange();
    }

    fn set_group_icon(&mut self, index: Option<usize>, icon: GroupIcon) {
        if let Some(Item::Group(g)) = index.and_then(|i| self.config.items.get_mut(i)) {
            g.icon = icon;
            self.save();
            self.update_panel();
        }
    }
}

fn power(what: Power) {
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Power::SetSuspendState;
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;
    // Windows' own tool. Apps with unsaved work can still ask, because nothing is forced.
    let shutdown = |options: &[&str]| {
        if let Some(tool) = win::system_program("shutdown.exe") {
            let _ = std::process::Command::new(tool).args(options).creation_flags(CREATE_NO_WINDOW.0).spawn();
        }
    };
    match what {
        Power::Lock => _ = unsafe { LockWorkStation() },
        Power::Sleep => _ = unsafe { SetSuspendState(0, 0, 0) },
        Power::SignOut => shutdown(&["/l"]),
        Power::Restart => shutdown(&["/r", "/t", "0"]),
        Power::ShutDown => shutdown(&["/s", "/t", "0"]),
    }
}
