//! What is playing right now, from any app that tells Windows about it (Spotify, browsers...).
//!
//! Runs on its own thread, because asking another app can take a while. It sleeps until Windows
//! reports a change.

use sotaui_core::glass::Image;
use sotaui_core::icon;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::*;
use windows::core::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub art: Option<Image>,
    /// The strongest colour of the art, for the little bars.
    pub accent: Option<[f32; 3]>,
}

pub enum Order {
    /// Something changed; look again.
    Refresh,
    PlayPause,
    Next,
    Previous,
}

pub struct Player {
    orders: Sender<Order>,
    pub songs: Receiver<Option<Song>>,
}

impl Player {
    /// `ready` is called on the other thread whenever something arrived in `songs`.
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (orders, inbox) = channel();
        let (send, songs) = channel();
        let own = orders.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            // Without this Windows feature there is simply never a song.
            if let Ok(manager) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|m| m.join()) {
                let _ = run(&manager, own, inbox, |song| {
                    let _ = send.send(song);
                    ready();
                });
            }
        });
        Self { orders, songs }
    }

    pub fn order(&self, order: Order) {
        let _ = self.orders.send(order);
    }
}

type Session = GlobalSystemMediaTransportControlsSession;

fn run(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    own: Sender<Order>,
    inbox: Receiver<Order>,
    tell: impl Fn(Option<Song>),
) -> Result<()> {
    let wake = own.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = wake.send(Order::Refresh);
        Ok(())
    }))?;
    let mut watched: Option<(Session, i64, i64)> = None;
    let mut last = None;
    let mut order = Order::Refresh;
    loop {
        let session = manager.GetCurrentSession().ok();
        if watched.as_ref().map(|w| &w.0) != session.as_ref() {
            if let Some((old, a, b)) = watched.take() {
                let _ = old.RemoveMediaPropertiesChanged(a);
                let _ = old.RemovePlaybackInfoChanged(b);
            }
            if let Some(new) = &session {
                let (one, two) = (own.clone(), own.clone());
                let a = new.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = one.send(Order::Refresh);
                    Ok(())
                }))?;
                let b = new.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = two.send(Order::Refresh);
                    Ok(())
                }))?;
                watched = Some((new.clone(), a, b));
            }
        }
        if let Some(session) = &session {
            let _ = match order {
                Order::Refresh => Ok(true),
                Order::PlayPause => session.TryTogglePlayPauseAsync().and_then(|a| a.join()),
                Order::Next => session.TrySkipNextAsync().and_then(|a| a.join()),
                Order::Previous => session.TrySkipPreviousAsync().and_then(|a| a.join()),
            };
        }
        let song = session.as_ref().and_then(|s| read(s).ok()).filter(|s| !s.title.is_empty());
        if song != last {
            tell(song.clone());
            last = song;
        }
        let Ok(next) = inbox.recv() else { return Ok(()) };
        order = next;
        // Players often report title, art and state one after the other. Wait for all of it.
        if matches!(order, Order::Refresh) {
            std::thread::sleep(Duration::from_millis(80));
            while let Ok(more) = inbox.try_recv() {
                if !matches!(more, Order::Refresh) {
                    order = more;
                    break;
                }
            }
        }
    }
}

fn read(session: &Session) -> Result<Song> {
    let playing =
        session.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let about = session.TryGetMediaPropertiesAsync()?.join()?;
    let art = about.Thumbnail().ok().and_then(|t| art(&t));
    Ok(Song {
        title: about.Title()?.to_string_lossy(),
        artist: about.Artist()?.to_string_lossy(),
        playing,
        accent: art.as_ref().and_then(icon::accent),
        art,
    })
}

fn art(from: &windows::Storage::Streams::IRandomAccessStreamReference) -> Option<Image> {
    unsafe {
        let stream = from.OpenReadAsync().ok()?.join().ok()?;
        let stream: IStream = CreateStreamOverRandomAccessStream(&stream).ok()?;
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        // Video thumbnails are wide, but the spot on the bar is square.
        crate::apps::decode(&factory, &decoder, 128).map(|i| crate::apps::centered(&i))
    }
}
