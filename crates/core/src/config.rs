//! The settings file. It is written by the app, but stays readable for people.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

/// How the taskbar is split up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarLayout {
    /// One centred bar with everything in it.
    #[default]
    OneBar,
    /// Apps on the left, now playing and the clock in a second piece right next to it.
    TwoPieces,
}

/// The keys that open the search in the middle of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKeys {
    #[default]
    CtrlSpace,
    AltSpace,
}

/// Something that can be started: a shortcut, an exe, or `shell:AppsFolder\<app id>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub name: String,
    pub target: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GroupIcon {
    /// Small copies of the first four apps.
    #[default]
    Apps,
    /// A white symbol on a coloured tile. `symbol` and `color` are names from `symbols.rs`.
    Symbol { symbol: String, color: String },
    /// A picture or icon file.
    Picture { path: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub apps: Vec<App>,
    #[serde(default)]
    pub icon: GroupIcon,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    App(App),
    Group(Group),
}

/// What the right end of the bar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub network: bool,
    pub sound: bool,
    pub battery: bool,
    pub battery_percent: bool,
    /// One symbol for the quick settings, like on a Mac.
    pub controls: bool,
    pub time: bool,
    pub seconds: bool,
    pub date: bool,
    /// The dot that says there are new notifications.
    pub news: bool,
    /// Signs while an app uses the microphone or the camera.
    pub microphone: bool,
    pub camera: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            network: true,
            sound: true,
            battery: true,
            battery_percent: false,
            controls: false,
            time: true,
            seconds: false,
            date: true,
            news: true,
            microphone: true,
            camera: true,
        }
    }
}

/// Something in the quick settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quick {
    Wifi,
    Bluetooth,
    DarkMode,
    Sound,
    Microphone,
    NightLight,
    Focus,
    KeepAwake,
    Screenshot,
    Lock,
    Project,
    Hotspot,
    Vpn,
    EnergySaver,
    TaskManager,
    Brightness,
    Volume,
    Playing,
    BackgroundApps,
}

impl Quick {
    pub const ALL: [Quick; 19] = [
        Quick::Wifi,
        Quick::Bluetooth,
        Quick::DarkMode,
        Quick::Sound,
        Quick::Microphone,
        Quick::NightLight,
        Quick::Focus,
        Quick::KeepAwake,
        Quick::Screenshot,
        Quick::Lock,
        Quick::Project,
        Quick::Hotspot,
        Quick::Vpn,
        Quick::EnergySaver,
        Quick::TaskManager,
        Quick::Brightness,
        Quick::Volume,
        Quick::Playing,
        Quick::BackgroundApps,
    ];

    pub fn usual() -> Vec<Quick> {
        use Quick::*;
        vec![Wifi, Bluetooth, DarkMode, Sound, NightLight, Focus, Brightness, Volume, Playing, BackgroundApps]
    }

    /// Takes the whole width instead of half of it.
    pub fn is_wide(self) -> bool {
        matches!(self, Quick::Brightness | Quick::Volume | Quick::Playing | Quick::BackgroundApps)
    }
}

/// Leaves out names this version does not know, instead of giving up on the whole file.
fn known_quick<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Quick>, D::Error> {
    let names = Vec::<serde_json::Value>::deserialize(from)?;
    let mut out: Vec<Quick> = Vec::new();
    for quick in names.into_iter().filter_map(|n| serde_json::from_value(n).ok()) {
        if !out.contains(&quick) {
            out.push(quick);
        }
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub layout: BarLayout,
    pub now_playing: bool,
    pub shown: Shown,
    /// The quick settings, in their order.
    #[serde(deserialize_with = "known_quick")]
    pub quick: Vec<Quick>,
    /// The bar slides away while it is not used, and windows get the whole screen.
    pub auto_hide: bool,
    pub search_keys: SearchKeys,
    /// The Windows key alone opens our Start menu.
    pub windows_key: bool,
    /// Alt+Tab shows our own switcher.
    pub alt_tab: bool,
    /// The Windows key with E opens our own file explorer.
    pub windows_e: bool,
    /// Space shows a preview of the file selected in the file explorer.
    pub preview: bool,
    /// The apps in the Start menu. `None` until it was opened for the first time.
    pub start: Option<Vec<App>>,
    /// False until the pins of the Windows taskbar were copied over once.
    pub pins_imported: bool,
    /// While sotaUI runs, folders open in our own file explorer instead of the one from Windows.
    pub replace_explorer: bool,
    /// The right mouse button on the desktop opens our menu.
    pub desktop_menu: bool,
    pub items: Vec<Item>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            layout: BarLayout::OneBar,
            now_playing: true,
            shown: Shown::default(),
            quick: Quick::usual(),
            auto_hide: true,
            search_keys: SearchKeys::CtrlSpace,
            windows_key: true,
            alt_tab: true,
            windows_e: true,
            preview: true,
            start: None,
            pins_imported: false,
            replace_explorer: true,
            desktop_menu: true,
            items: Vec::new(),
        }
    }
}

/// Reads settings. A missing file gives the defaults. A damaged file is kept as `<name>.broken`, so
/// nobody loses their groups to a typo, and the defaults are used.
fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = fs::read_to_string(path) else { return T::default() };
    match serde_json::from_str(&text) {
        Ok(config) => config,
        Err(_) => {
            let _ = fs::rename(path, path.with_extension("broken"));
            T::default()
        }
    }
}

/// Writes to a second file first and then swaps it in, so a crash or power cut in the middle never
/// leaves half a settings file behind.
fn save<T: Serialize>(config: &T, path: &Path) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let text = serde_json::to_string_pretty(config).map_err(io::Error::other)?;
    let new = path.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(&new, path)
}

/// The settings of the file explorer. They have a file of their own, because it is a program of its
/// own: two programs writing the same file would undo each other's changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesConfig {
    /// The pane on the right with a picture and facts about the selected file.
    pub details: bool,
}

impl Default for FilesConfig {
    fn default() -> Self {
        Self { details: true }
    }
}

impl FilesConfig {
    pub fn load(path: &Path) -> Self {
        load(path)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        save(self, path)
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        load(path)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        save(self, path)
    }

    /// Puts an app on the bar, unless it has a place there already.
    pub fn pin(&mut self, at: usize, app: App) {
        let same = |i: &Item| matches!(i, Item::App(a) if a.target.eq_ignore_ascii_case(&app.target));
        if !self.items.iter().any(same) {
            self.items.insert(at.min(self.items.len()), Item::App(app));
        }
    }

    /// Takes a group apart and puts its apps back on the bar in its place.
    /// Moves something in the quick settings to the place of something else.
    pub fn move_quick(&mut self, what: Quick, to: Quick) {
        let place = |list: &[Quick], q| list.iter().position(|x| *x == q);
        if let (Some(from), Some(to)) = (place(&self.quick, what), place(&self.quick, to)) {
            let moved = self.quick.remove(from);
            self.quick.insert(to, moved);
        }
    }

    pub fn ungroup(&mut self, index: usize) {
        if let Some(Item::Group(group)) = self.items.get(index) {
            let apps: Vec<Item> = group.apps.iter().cloned().map(Item::App).collect();
            self.items.splice(index..=index, apps);
        }
    }

    /// Adds an app to the group at `index`, unless it is in there already.
    pub fn add_to_group(&mut self, index: usize, app: App) {
        if let Some(Item::Group(group)) = self.items.get_mut(index)
            && !group.apps.iter().any(|a| a.target.eq_ignore_ascii_case(&app.target))
        {
            group.apps.push(app);
        }
    }

    /// Removes one app from a group. An empty group disappears.
    pub fn remove_from_group(&mut self, index: usize, app: usize) -> Option<App> {
        let Some(Item::Group(group)) = self.items.get_mut(index) else { return None };
        if app >= group.apps.len() {
            return None;
        }
        let removed = group.apps.remove(app);
        if group.apps.is_empty() {
            self.items.remove(index);
        }
        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn app(name: &str) -> App {
        App { name: name.into(), target: format!("C:\\{name}.lnk") }
    }

    fn with_group() -> Config {
        Config {
            items: vec![
                Item::App(app("a")),
                Item::Group(Group { name: "g".into(), apps: vec![app("b"), app("c")], icon: GroupIcon::Apps }),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn survives_a_round_trip() {
        let folder = std::env::temp_dir().join(format!("sotaui-test-{}", std::process::id()));
        let file = folder.join("settings.json");
        let mut config = with_group();
        config.layout = BarLayout::TwoPieces;
        if let Item::Group(g) = &mut config.items[1] {
            g.icon = GroupIcon::Symbol { symbol: "star".into(), color: "red".into() };
        }
        config.save(&file).unwrap();
        config.save(&file).unwrap(); // replacing an existing file works too
        assert_eq!(Config::load(&file), config);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn keeps_a_damaged_file() {
        let folder = std::env::temp_dir().join(format!("sotaui-broken-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("settings.json");
        fs::write(&file, "{ not json").unwrap();
        assert_eq!(Config::load(&file), Config::default());
        assert_eq!(fs::read_to_string(file.with_extension("broken")).unwrap(), "{ not json");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn missing_fields_use_defaults() {
        let config: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn ungroup_puts_apps_in_place() {
        let mut config = with_group();
        config.ungroup(1);
        assert_eq!(config.items, vec![Item::App(app("a")), Item::App(app("b")), Item::App(app("c"))]);
        config.ungroup(0); // not a group: nothing happens
        assert_eq!(config.items.len(), 3);
    }

    #[test]
    fn pins_only_once() {
        let mut config = with_group();
        config.pin(1, app("x"));
        config.pin(0, app("X"));
        config.pin(99, app("y"));
        assert_eq!(config.items.len(), 4);
        assert_eq!((&config.items[1], &config.items[3]), (&Item::App(app("x")), &Item::App(app("y"))));
    }

    #[test]
    fn group_membership() {
        let mut config = with_group();
        config.add_to_group(1, app("b"));
        config.add_to_group(1, app("d"));
        let Item::Group(g) = &config.items[1] else { panic!() };
        assert_eq!(g.apps.len(), 3);
        for _ in 0..3 {
            assert!(config.remove_from_group(1, 0).is_some());
        }
        assert_eq!(config.items.len(), 1);
        assert!(config.remove_from_group(1, 0).is_none());
    }

    #[test]
    fn quick_settings_survive_other_versions() {
        let c: Config = serde_json::from_str(r#"{"quick": ["volume", "teleport", "wifi", "volume", 7]}"#).unwrap();
        assert_eq!(c.quick, [Quick::Volume, Quick::Wifi]);
        assert_eq!(c.shown, Shown::default());
        for quick in Quick::ALL {
            let name = serde_json::to_value(quick).unwrap();
            assert_eq!(serde_json::from_value::<Quick>(name).unwrap(), quick);
        }
    }

    #[test]
    fn moves_quick_settings() {
        let mut c = Config { quick: vec![Quick::Wifi, Quick::Sound, Quick::Volume], ..Default::default() };
        c.move_quick(Quick::Wifi, Quick::Volume);
        assert_eq!(c.quick, [Quick::Sound, Quick::Volume, Quick::Wifi]);
        c.move_quick(Quick::Wifi, Quick::Sound);
        assert_eq!(c.quick, [Quick::Wifi, Quick::Sound, Quick::Volume]);
        c.move_quick(Quick::Focus, Quick::Sound);
        assert_eq!(c.quick.len(), 3);
    }
}
