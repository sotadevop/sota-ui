//! The settings file. It is written by the app, but stays readable for people.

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub layout: BarLayout,
    pub now_playing: bool,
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
    /// False until our own file explorer was put on the bar once.
    pub files_added: bool,
    pub items: Vec<Item>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            layout: BarLayout::OneBar,
            now_playing: true,
            auto_hide: true,
            search_keys: SearchKeys::CtrlSpace,
            windows_key: true,
            alt_tab: true,
            windows_e: true,
            preview: true,
            start: None,
            pins_imported: false,
            files_added: false,
            items: Vec::new(),
        }
    }
}

impl Config {
    /// Reads the settings. A missing file gives the defaults. A damaged file is kept as
    /// `<name>.broken`, so nobody loses their groups to a typo, and the defaults are used.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else { return Self::default() };
        match serde_json::from_str(&text) {
            Ok(config) => config,
            Err(_) => {
                let _ = fs::rename(path, path.with_extension("broken"));
                Self::default()
            }
        }
    }

    /// Writes to a second file first and then swaps it in, so a crash or power cut in the middle
    /// never leaves half a settings file behind.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let new = path.with_extension("new");
        fs::write(&new, text)?;
        fs::rename(&new, path)
    }

    /// Puts an app on the bar, unless it has a place there already.
    pub fn pin(&mut self, at: usize, app: App) {
        let same = |i: &Item| matches!(i, Item::App(a) if a.target.eq_ignore_ascii_case(&app.target));
        if !self.items.iter().any(same) {
            self.items.insert(at.min(self.items.len()), Item::App(app));
        }
    }

    /// Takes a group apart and puts its apps back on the bar in its place.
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
}
