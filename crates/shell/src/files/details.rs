//! What is known about the selected file: a picture and a few facts, such as the size of a photo
//! or the length of a song.
//!
//! Which facts matter for a kind of file is decided by Windows, and so are their names, in the
//! user's language. Reading them can take a while, so it happens on a thread of its own.

use crate::{apps, preview, win};
use sotaui_core::glass::Image;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

/// More would not fit into the pane.
const MOST: usize = 14;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub path: String,
    pub name: String,
    pub kind: String,
    /// The name of a fact and what it says.
    pub list: Vec<(String, String)>,
}

pub struct Details {
    ask: Sender<(String, i32)>,
    pub answers: Receiver<(Facts, Option<Image>)>,
}

impl Details {
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel::<(String, i32)>();
        let (send, answers) = channel();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            while let Ok(mut next) = asked.recv() {
                // Somebody who holds an arrow key only wants to see the last file.
                while let Ok(newer) = asked.try_recv() {
                    next = newer;
                }
                if send.send(load(&next.0, next.1)).is_err() {
                    break;
                }
                ready();
            }
        });
        Self { ask, answers }
    }

    /// The picture is made about `size` pixels large.
    pub fn ask(&self, path: &str, size: i32) {
        let _ = self.ask.send((path.into(), size));
    }
}

fn load(path: &str, size: i32) -> (Facts, Option<Image>) {
    let about = std::fs::metadata(path).ok();
    let is_folder = about.as_ref().is_some_and(|a| a.is_dir());
    // Reading a file that is only in the cloud would download it.
    let in_cloud = about.as_ref().is_some_and(preview::is_in_cloud);
    let picture = if in_cloud || is_folder { None } else { apps::thumbnail(path, size) };
    let picture = picture.or_else(|| apps::load_icon(path, size.min(256), false));
    let name = Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
    let kind = if is_folder { "Folder".into() } else { apps::file_type(path) };
    let mut list = facts(path, in_cloud).unwrap_or_default();
    // Some places, such as folders on other computers, do not answer.
    if let Some(about) = about.filter(|a| list.is_empty() && !a.is_dir()) {
        list.push(("Size".into(), sotaui_core::preview::size(about.len())));
    }
    (Facts { path: path.into(), name, kind, list }, picture)
}

fn facts(path: &str, in_cloud: bool) -> Result<Vec<(String, String)>> {
    let wide = win::wide(path);
    let mut out: Vec<(String, String)> = Vec::new();
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)?;
        let how = if in_cloud { GPS_FASTPROPERTIESONLY } else { GPS_BESTEFFORT };
        let store: IPropertyStore = item.GetPropertyStore(how)?;
        let mut add = |key: &PROPERTYKEY| -> Result<()> {
            let value = store.GetValue(key)?;
            let text = PSFormatForDisplayAlloc(key, &value, PDFF_DEFAULT).ok().and_then(|t| win::take(t));
            let mut about: Option<IPropertyDescription> = None;
            PSGetPropertyDescription(key, &IPropertyDescription::IID, &mut about as *mut _ as _)?;
            let name = about.ok_or(E_FAIL)?.GetDisplayName().ok().and_then(|t| win::take(t));
            // Windows puts invisible signs for the direction of writing into dates.
            let tidy = |t: String| t.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}')).collect::<String>();
            let (Some(name), Some(text)) = (name.map(tidy), text.map(tidy)) else { return Ok(()) };
            if !text.trim().is_empty() && out.len() < MOST && !out.iter().any(|o| o.0 == name) {
                out.push((name, text));
            }
            Ok(())
        };
        for key in [&PKEY_Size, &PKEY_DateModified, &PKEY_DateCreated] {
            let _ = add(key);
        }
        // The ones Windows' own explorer shows for this kind of file.
        if let Ok(list) = item.GetPropertyDescriptionList::<IPropertyDescriptionList>(&PKEY_PropList_PreviewDetails) {
            for i in 0..list.GetCount().unwrap_or(0) {
                let Ok(about) = list.GetAt::<IPropertyDescription>(i) else { continue };
                let mut key = PROPERTYKEY::default();
                if about.GetPropertyKey(&mut key).is_ok() {
                    let _ = add(&key);
                }
            }
        }
    }
    Ok(out)
}

/// Opens the window with all properties of a file.
pub fn show_all(window: HWND, path: &str) {
    let wide = win::wide(path);
    unsafe {
        let _ = SHObjectProperties(Some(window), SHOP_FILEPATH, PCWSTR(wide.as_ptr()), PCWSTR::null());
    }
}
