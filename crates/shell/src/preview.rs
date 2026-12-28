//! Loads what the preview shows: pictures, text, pages of a PDF, or at least a large icon.
//!
//! All of it happens on a thread of its own. Files are only read here, never run.

use crate::{apps, selection, status, win};
use sotaui_core::glass::Image;
use sotaui_core::preview;
use std::fs;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::UNIX_EPOCH;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

/// As much of a text file as is read: about five thousand lines.
const TEXT: usize = 256 * 1024;

#[derive(Clone)]
pub enum Body {
    Picture(Image),
    Text(Arc<Vec<String>>),
    /// A song or video, with its cover or a still picture.
    Media {
        video: bool,
        still: Option<Image>,
    },
    /// Something without a picture of its own: its icon and a line of text.
    Icon(&'static str),
}

pub struct Preview {
    pub path: String,
    pub name: String,
    /// Kind, size and date.
    pub details: String,
    /// The program that opens this file.
    pub opens_with: String,
    pub body: Body,
    /// The page that is shown and how many there are, for a PDF.
    pub page: u32,
    pub pages: u32,
}

pub enum Ask {
    /// What is selected in this window? Answered with a preview if it is another file than before.
    Look(isize),
    Page(u32),
    /// The preview was closed.
    Forget,
}

pub enum Answer {
    Show(Box<Preview>),
    Same,
    Nothing,
}

pub struct Previews {
    ask: Sender<(Ask, u32)>,
    pub answers: Receiver<Answer>,
}

impl Previews {
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel::<(Ask, u32)>();
        let (send, answers) = channel();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let mut shown = String::new();
            for (what, size) in asked {
                let answer = match what {
                    Ask::Forget => {
                        shown.clear();
                        continue;
                    }
                    Ask::Page(page) if !shown.is_empty() => Answer::Show(Box::new(load(&shown, size, page))),
                    Ask::Page(_) => continue,
                    Ask::Look(window) => match selection::of(HWND(window as _)) {
                        None => Answer::Nothing,
                        Some(path) if path == shown => Answer::Same,
                        Some(path) => {
                            shown = path;
                            Answer::Show(Box::new(load(&shown, size, 0)))
                        }
                    },
                };
                if send.send(answer).is_err() {
                    break;
                }
                ready();
            }
        });
        Self { ask, answers }
    }

    /// Pictures are made at most `size` pixels large.
    pub fn ask(&self, what: Ask, size: u32) {
        let _ = self.ask.send((what, size));
    }
}

/// Whether the content of a file is not on this computer.
pub fn is_in_cloud(about: &fs::Metadata) -> bool {
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    const OFFLINE: u32 = 0x1000;
    about.file_attributes() & (RECALL_ON_DATA_ACCESS | OFFLINE) != 0
}

fn load(path: &str, size: u32, page: u32) -> Preview {
    let file = Path::new(path);
    let name = file.file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
    let mut out = Preview {
        path: path.into(),
        name,
        details: String::new(),
        opens_with: String::new(),
        body: Body::Icon("No preview for this file"),
        page,
        pages: 1,
    };
    let Ok(about) = fs::metadata(file) else {
        out.body = Body::Icon("This file cannot be opened");
        return out;
    };
    let changed = about.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| status::day_of(d.as_secs()));
    let changed = changed.unwrap_or_default();
    if about.is_dir() {
        let count = fs::read_dir(file).map(|f| f.count()).unwrap_or(0);
        out.details = format!("Folder, {count} {}   {changed}", if count == 1 { "item" } else { "items" });
        out.body = Body::Icon("");
        return out;
    }
    out.details = format!("{}   {}   {changed}", apps::file_type(path), preview::size(about.len()));
    out.opens_with = apps::opens_with(path);
    // Reading a file that is only in the cloud would download it.
    if is_in_cloud(&about) {
        out.body = Body::Icon("Only in the cloud. Open it to download it.");
        return out;
    }
    let kind = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if kind == "pdf"
        && let Ok((image, pages)) = pdf_page(path, size, page)
    {
        (out.body, out.pages) = (Body::Picture(image), pages);
        return out;
    }
    const VIDEOS: [&str; 15] =
        ["mp4", "m4v", "mov", "avi", "wmv", "mkv", "webm", "mpg", "mpeg", "3gp", "3g2", "ts", "m2ts", "mts", "asf"];
    const SONGS: [&str; 11] = ["mp3", "wav", "flac", "m4a", "aac", "wma", "ogg", "opus", "oga", "mka", "aif"];
    let video = VIDEOS.contains(&kind.as_str());
    // ".ts" is also the ending of program code.
    if (video && !(kind == "ts" && text(file, about.len()).is_some())) || SONGS.contains(&kind.as_str()) {
        out.body = Body::Media { video, still: apps::thumbnail(path, if video { size as i32 } else { 512 }) };
        return out;
    }
    if !["pdf", "exe", "dll", "lnk", "zip", "iso"].contains(&kind.as_str())
        && let Some(lines) = text(file, about.len())
    {
        out.body = if lines.is_empty() { Body::Icon("This file is empty") } else { Body::Text(Arc::new(lines)) };
        return out;
    }
    const PICTURES: [&str; 10] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "ico", "heic"];
    let picture = apps::thumbnail(path, size as i32)
        .or_else(|| PICTURES.contains(&kind.as_str()).then(|| apps::load_picture(file, size)).flatten());
    if let Some(picture) = picture {
        out.body = Body::Picture(picture);
    }
    out
}

fn text(file: &Path, length: u64) -> Option<Vec<String>> {
    let mut data = Vec::new();
    fs::File::open(file).ok()?.take(TEXT as u64).read_to_end(&mut data).ok()?;
    preview::lines(&data, data.len() as u64 >= length)
}

/// Draws one page with the PDF reader that is part of Windows.
fn pdf_page(path: &str, size: u32, page: u32) -> windows::core::Result<(Image, u32)> {
    use windows::Data::Pdf::*;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::InMemoryRandomAccessStream;
    use windows::Win32::Foundation::E_FAIL;
    use windows::core::{HSTRING, Interface};
    if cfg!(debug_assertions) && win::is_wine() {
        return Err(E_FAIL.into());
    }
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let document = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let pages = document.PageCount()?;
    let page = document.GetPage(page.min(pages.saturating_sub(1)))?;
    let shape = page.Size()?;
    let by = size as f32 / shape.Width.max(shape.Height).max(1.0);
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth((shape.Width * by) as u32)?;
    options.SetDestinationHeight((shape.Height * by) as u32)?;
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
    let image = apps::read_picture(&stream.cast()?, size).ok_or(E_FAIL)?;
    Ok((image, pages))
}
