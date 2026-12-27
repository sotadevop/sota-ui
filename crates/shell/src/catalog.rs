//! Finds apps, settings and files for the Start menu and the search.
//!
//! Runs on its own thread. The file list is made when the search opens and thrown away when it
//! closes, so nothing runs in the background and nothing about your files is ever written down.

use crate::apps;
use crate::win;
use sotaui_core::config::App;
use sotaui_core::find;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    App,
    Setting,
    File,
    Folder,
    /// The result of a sum.
    Sum,
    /// Looks it up in the browser.
    Web,
}

/// One result.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub app: App,
    pub detail: String,
    pub sort: Sort,
}

pub enum Ask {
    /// All installed apps.
    Apps,
    /// The files used last.
    Recent,
    Find(String),
    /// The search is closed; forget the files.
    Forget,
}

pub enum Answer {
    Apps(Arc<Vec<App>>),
    Recent(Vec<Found>),
    /// What was looked for, and what was found.
    Found(String, Vec<Found>),
}

pub struct Catalog {
    ask: Sender<Ask>,
    pub answers: Receiver<Answer>,
}

impl Catalog {
    /// `ready` is called on the other thread whenever something arrived in `answers`.
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel();
        let (send, answers) = channel();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            run(&asked, |answer| {
                let ok = send.send(answer).is_ok();
                ready();
                ok
            });
        });
        Self { ask, answers }
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.ask.send(ask);
    }
}

fn run(asked: &Receiver<Ask>, tell: impl Fn(Answer) -> bool) {
    let mut apps = Arc::new(Vec::new());
    let mut files: Option<Files> = None;
    let mut typed = String::new();
    loop {
        // While the file list is not complete, look for new questions but do not wait for them.
        let walking = files.as_ref().is_some_and(|f| !f.waiting.is_empty());
        let next = if walking {
            match asked.try_recv() {
                Ok(ask) => Some(ask),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match asked.recv() {
                Ok(ask) => Some(ask),
                Err(_) => return,
            }
        };
        let ok = match next {
            None => {
                let f = files.as_mut().expect("only walking with a list");
                let done = f.step();
                !done || typed.is_empty() || tell(Answer::Found(typed.clone(), results(&typed, &apps, f)))
            }
            Some(Ask::Apps) => {
                apps = Arc::new(all_apps());
                tell(Answer::Apps(apps.clone()))
            }
            Some(Ask::Recent) => tell(Answer::Recent(recent())),
            Some(Ask::Find(text)) => {
                typed = text;
                if apps.is_empty() {
                    apps = Arc::new(all_apps());
                }
                let f = files.get_or_insert_with(Files::new);
                tell(Answer::Found(typed.clone(), results(&typed, &apps, f)))
            }
            Some(Ask::Forget) => {
                files = None;
                typed.clear();
                true
            }
        };
        if !ok {
            return;
        }
    }
}

// -------------------------------------------------------------------- results

const MOST: usize = 7;

fn results(typed: &str, apps: &[App], files: &Files) -> Vec<Found> {
    let text = typed.trim().to_lowercase();
    if text.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u32, Found)> = Vec::new();
    for app in apps {
        if let Some(score) = find::score(&app.name.to_lowercase(), &text) {
            // An app is what people look for most often.
            found.push((score + 150, Found { app: app.clone(), detail: "App".into(), sort: Sort::App }));
        }
    }
    for (name, more, page) in SETTINGS {
        let score = find::score(&name.to_lowercase(), &text);
        let score = score.or_else(|| find::score(more, &text).map(|s| s / 2));
        if let Some(score) = score {
            let app = App { name: name.to_string(), target: format!("ms-settings:{page}") };
            found.push((score + 50, Found { app, detail: "Settings".into(), sort: Sort::Setting }));
        }
    }
    found.extend(files.find(&text));
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.app.name.len().cmp(&b.1.app.name.len())));
    let mut out: Vec<Found> = found.into_iter().take(MOST).map(|f| f.1).collect();
    if let Some(value) = find::calculate(typed) {
        let value = find::number(value);
        out.insert(0, Found { app: App { name: value.clone(), target: value }, detail: typed.trim().into(), sort: Sort::Sum });
        out.truncate(MOST);
    }
    let web = App { name: format!("Search the web for \"{}\"", typed.trim()), target: web_address(typed.trim()) };
    out.push(Found { app: web, detail: "Opens your browser".into(), sort: Sort::Web });
    out
}

/// Only opened when that row is chosen; nothing is sent while typing.
fn web_address(typed: &str) -> String {
    let mut out = String::from("https://www.google.com/search?q=");
    for b in typed.bytes() {
        if b.is_ascii_alphanumeric() { out.push(b as char) } else { out += &format!("%{b:02X}") }
    }
    out
}

// -------------------------------------------------------------------- files

/// The files in the user's own folders.
struct Files {
    folders: Vec<String>,
    /// Name, place in `folders`, and whether it is a folder itself.
    names: Vec<(Box<str>, u32, bool)>,
    waiting: VecDeque<(PathBuf, u8)>,
}

impl Files {
    fn new() -> Self {
        let mut waiting = VecDeque::new();
        for id in [
            &FOLDERID_Desktop,
            &FOLDERID_Downloads,
            &FOLDERID_Documents,
            &FOLDERID_Pictures,
            &FOLDERID_Music,
            &FOLDERID_Videos,
            &FOLDERID_OneDrive,
        ] {
            if let Some(path) = win::known_folder(id) {
                waiting.push_back((path, 0));
            }
        }
        Self { folders: Vec::new(), names: Vec::new(), waiting }
    }

    /// Reads a few folders. Returns whether that was the last of them.
    fn step(&mut self) -> bool {
        const LIMIT: usize = 150_000;
        for _ in 0..20 {
            let Some((folder, depth)) = self.waiting.pop_front() else { return true };
            let Some(text) = folder.to_str().map(str::to_string) else { continue };
            // Documents can be inside OneDrive, so a folder can come up twice.
            if depth == 0 && self.folders.contains(&text) {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            let place = self.folders.len() as u32;
            self.folders.push(text);
            for entry in entries.flatten() {
                use std::os::windows::fs::MetadataExt;
                let Ok(about) = entry.metadata() else { continue };
                if about.file_attributes() & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 || about.is_symlink() {
                    continue;
                }
                let Ok(name) = entry.file_name().into_string() else { continue };
                // Folders full of files made by programs, not by people.
                if about.is_dir() && depth < 8 && !name.starts_with('.') && name != "node_modules" && name != "target" {
                    self.waiting.push_back((entry.path(), depth + 1));
                }
                self.names.push((name.into(), place, about.is_dir()));
            }
            if self.names.len() > LIMIT {
                self.waiting.clear();
            }
        }
        self.waiting.is_empty()
    }

    fn find(&self, text: &str) -> Vec<(u32, Found)> {
        let mut best: Vec<(u32, usize)> = Vec::new();
        for (i, (name, _, _)) in self.names.iter().enumerate() {
            if let Some(score) = find::score(&name.to_lowercase(), text) {
                best.push((score, i));
            }
        }
        best.sort_by_key(|b| std::cmp::Reverse(b.0));
        let found = |&(score, i): &(u32, usize)| {
            let (name, place, is_folder) = &self.names[i];
            let folder = &self.folders[*place as usize];
            let parent = Path::new(folder).file_name().map_or(folder.clone(), |n| n.to_string_lossy().into_owned());
            let app = App { name: name.to_string(), target: format!("{folder}\\{name}") };
            let (detail, sort) = if *is_folder { (format!("Folder in {parent}"), Sort::Folder) } else { (parent, Sort::File) };
            (score, Found { app, detail, sort })
        };
        best.iter().take(MOST).map(found).collect()
    }
}

/// The three documents opened last, newest first.
fn recent() -> Vec<Found> {
    let Some(folder) = win::known_folder(&FOLDERID_Recent) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut links: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    links.sort_by_key(|l| std::cmp::Reverse(l.0));
    let mut out = Vec::new();
    for (_, link) in links.into_iter().take(20) {
        let Some(path) = link.to_str().and_then(apps::shortcut_target) else { continue };
        let file = Path::new(&path);
        let (Some(name), true) = (file.file_name(), file.is_file()) else { continue };
        let parent = file.parent().and_then(Path::file_name).map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let name = name.to_string_lossy().into_owned();
        out.push(Found { app: App { name, target: path }, detail: parent, sort: Sort::File });
        if out.len() == 3 {
            break;
        }
    }
    out
}

// -------------------------------------------------------------------- apps

/// Everything in Windows' own list of installed apps, sorted by name.
fn all_apps() -> Vec<App> {
    let mut out = apps::apps_folder();
    if out.is_empty() {
        // Without that list, the shortcuts of the Start menu are the next best thing.
        for id in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
            if let Some(folder) = win::known_folder(id) {
                shortcuts(&folder, 0, &mut out);
            }
        }
    }
    out.retain(|a| {
        let name = a.name.to_lowercase();
        !name.is_empty() && !name.contains("uninstall") && !name.contains("deinstall") && !a.target.contains("http")
    });
    if !out.iter().any(|a| a.target.to_lowercase().ends_with("microsoft.windows.explorer")) {
        out.push(apps::files_app());
    }
    out.sort_by_cached_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name && a.target.eq_ignore_ascii_case(&b.target));
    out
}

fn shortcuts(folder: &Path, depth: u8, out: &mut Vec<App>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 4 {
                shortcuts(&path, depth + 1, out);
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            && let Some(path) = path.to_str()
        {
            out.push(apps::from_path(path));
        }
    }
}

/// Name, other words to find it by (English and German, lower case), and the page.
/// The addresses are the ones Microsoft documents under "Launch Windows Settings".
const SETTINGS: [(&str, &str, &str); 44] = [
    ("Settings", "einstellungen system", ""),
    ("Bluetooth and devices", "geräte headphones kopfhörer pair koppeln", "bluetooth"),
    ("Wi-Fi", "wlan wifi internet netzwerk", "network-wifi"),
    ("Network and internet", "netzwerk status", "network-status"),
    ("VPN", "", "network-vpn"),
    ("Airplane mode", "flugmodus", "network-airplanemode"),
    ("Mobile hotspot", "tethering", "network-mobilehotspot"),
    ("Proxy", "", "network-proxy"),
    ("Display", "bildschirm anzeige monitor resolution auflösung hdr scale skalierung refresh hz", "display"),
    ("Night light", "nachtmodus blue light", "nightlight"),
    ("Sound", "audio ton lautstärke speakers lautsprecher microphone mikrofon", "sound"),
    ("Volume mixer", "lautstärkemixer apps", "apps-volume"),
    ("Notifications", "benachrichtigungen toast", "notifications"),
    ("Focus", "fokus konzentration quiet", "quiethours"),
    ("Power and battery", "energie akku sleep standby", "powersleep"),
    ("Storage", "speicher disk festplatte clean", "storagesense"),
    ("Multitasking", "snap alt tab desktops", "multitasking"),
    ("About this PC", "info specs name system", "about"),
    ("Clipboard", "zwischenablage", "clipboard"),
    ("Projecting to this PC", "projizieren cast", "project"),
    ("Background", "hintergrund wallpaper", "personalization-background"),
    ("Colors", "farben dark mode dunkel accent", "colors"),
    ("Themes", "designs", "themes"),
    ("Lock screen", "sperrbildschirm", "lockscreen"),
    ("Taskbar settings", "taskleiste", "taskbar"),
    ("Fonts", "schriftarten", "fonts"),
    ("Installed apps", "uninstall deinstallieren programme remove", "appsfeatures"),
    ("Default apps", "standard apps browser", "defaultapps"),
    ("Startup apps", "autostart", "startupapps"),
    ("Your info", "account konto profile", "yourinfo"),
    ("Sign-in options", "anmeldung pin password passwort hello", "signinoptions"),
    ("Date and time", "datum uhrzeit zone", "dateandtime"),
    ("Language and region", "sprache tastatur keyboard layout", "regionlanguage"),
    ("Typing", "eingabe autocorrect", "typing"),
    ("Mouse", "maus pointer speed zeiger", "mousetouchpad"),
    ("Touchpad", "gesten gestures", "devices-touchpad"),
    ("Printers and scanners", "drucker", "printers"),
    ("Game Mode", "spielmodus gaming", "gaming-gamemode"),
    ("Game Bar", "gaming xbox", "gaming-gamebar"),
    ("Camera privacy", "kamera datenschutz", "privacy-webcam"),
    ("Microphone privacy", "mikrofon datenschutz", "privacy-microphone"),
    ("Windows Security", "virus defender firewall sicherheit", "windowsdefender"),
    ("Windows Update", "aktualisierung", "windowsupdate"),
    ("Text size", "schriftgröße accessibility bedienungshilfen", "easeofaccess-display"),
];
