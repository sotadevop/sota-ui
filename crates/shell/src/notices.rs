//! The notifications that Windows keeps in its list.
//!
//! Windows lets other programs read them only with the user's permission (Settings, Privacy,
//! Notifications). Without it the calendar simply has no such section.

use crate::views::Notice;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;
use windows::Win32::System::WinRT::*;
use windows::core::*;

pub enum Ask {
    Refresh,
    Dismiss(u32),
    DismissAll,
}

pub struct Notices {
    ask: Sender<Ask>,
    pub lists: Receiver<Vec<Notice>>,
}

impl Notices {
    /// `ready` is called on the other thread whenever something arrived in `lists`.
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel();
        let (send, lists) = channel();
        std::thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let Ok(listener) = listen() else { return };
            let mut last = Vec::new();
            while let Ok(ask) = asked.recv() {
                let _ = match ask {
                    Ask::Refresh => Ok(()),
                    Ask::Dismiss(id) => listener.RemoveNotification(id),
                    Ask::DismissAll => listener.ClearNotifications(),
                };
                let list = read(&listener).unwrap_or_default();
                if list != last {
                    last = list.clone();
                    if send.send(list).is_err() {
                        return;
                    }
                    ready();
                }
            }
        });
        Self { ask, lists }
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.ask.send(ask);
    }
}

fn listen() -> Result<UserNotificationListener> {
    let listener = UserNotificationListener::Current()?;
    if listener.RequestAccessAsync()?.join()? != UserNotificationListenerAccessStatus::Allowed {
        return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
    }
    Ok(listener)
}

/// Newest first.
fn read(listener: &UserNotificationListener) -> Result<Vec<Notice>> {
    let mut out: Vec<(i64, Notice)> = Vec::new();
    for n in listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()? {
        if let Ok(notice) = one(&n) {
            out.push(notice);
        }
    }
    out.sort_by_key(|n| std::cmp::Reverse(n.0));
    Ok(out.into_iter().map(|n| n.1).collect())
}

fn one(n: &UserNotification) -> Result<(i64, Notice)> {
    let when = n.CreationTime()?.universal_time;
    let info = n.AppInfo();
    let id = info.as_ref().ok().and_then(|a| a.AppUserModelId().ok()).unwrap_or_default().to_string_lossy();
    let target = if id.is_empty() { String::new() } else { format!("{}{id}", crate::apps::APPS_FOLDER) };
    let app = info.and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).unwrap_or_default();
    let toast = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let mut texts = toast.GetTextElements()?.into_iter().filter_map(|t| Some(t.Text().ok()?.to_string_lossy()));
    let title = texts.next().unwrap_or_default();
    let text = texts.collect::<Vec<_>>().join(" ").replace(['\r', '\n'], " ");
    let time = crate::status::time_of(when);
    Ok((when, Notice { id: n.Id()?, app: app.to_string_lossy(), title, text, time, target }))
}
