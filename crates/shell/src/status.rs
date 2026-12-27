//! Network, sound, battery and time.

use crate::layer::WM_STATUS;
use sotaui_core::calendar::Day;
use std::ffi::c_void;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Network {
    #[default]
    None,
    Wifi,
    Cable,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub charging: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub network: Network,
    /// 0 to 1; `None` when muted or without speakers.
    pub volume: Option<f32>,
    /// `None` on desktop computers.
    pub battery: Option<Battery>,
    pub time: String,
    pub date: String,
}

pub struct Reader {
    sound: Option<IAudioEndpointVolume>,
    /// Tells the main loop when somebody changes the volume.
    listener: IAudioEndpointVolumeCallback,
}

#[implement(IAudioEndpointVolumeCallback)]
struct Listener(isize);

impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        notify(self.0);
        Ok(())
    }
}

/// Whether the microphone is on. `None` without a microphone.
pub fn microphone_on() -> Option<bool> {
    unsafe { endpoint(eCapture)?.GetMute().ok().map(|quiet| !quiet.as_bool()) }
}

pub fn set_microphone(on: bool) {
    unsafe {
        if let Some(microphone) = endpoint(eCapture) {
            let _ = microphone.SetMute(!on, std::ptr::null());
        }
    }
}

unsafe extern "system" fn network_changed(host: *const c_void, _: *const MIB_IPINTERFACE_ROW, _: MIB_NOTIFICATION_TYPE) {
    notify(host as isize);
}

fn notify(host: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(host as _)), WM_STATUS, WPARAM(0), LPARAM(0));
    }
}

impl Reader {
    /// `host` gets a `WM_STATUS` message whenever the sound or the network changes.
    pub fn new(host: HWND) -> Self {
        let mut handle = HANDLE::default();
        unsafe {
            let _ = NotifyIpInterfaceChange(AF_UNSPEC, Some(network_changed), Some(host.0), 0, &mut handle);
        }
        Self { sound: None, listener: Listener(host.0 as isize).into() }
    }

    pub fn read(&mut self, seconds: bool) -> Status {
        let (time, date) = now(seconds);
        Status { network: network(), volume: self.volume(), battery: battery(), time, date }
    }

    /// Finds the speakers again if they were unplugged.
    fn volume(&mut self) -> Option<f32> {
        unsafe {
            if self.sound.as_ref().is_some_and(|s| s.GetMute().is_err()) {
                self.sound = None;
            }
            if self.sound.is_none() {
                self.sound = endpoint(eRender);
                if let Some(sound) = &self.sound {
                    let _ = sound.RegisterControlChangeNotify(&self.listener);
                }
            }
            let sound = self.sound.as_ref()?;
            if sound.GetMute().ok()?.as_bool() { None } else { sound.GetMasterVolumeLevelScalar().ok() }
        }
    }

    pub fn set_volume(&mut self, value: f32) {
        self.volume();
        if let Some(sound) = &self.sound {
            unsafe {
                let _ = sound.SetMasterVolumeLevelScalar(value.clamp(0.0, 1.0), std::ptr::null());
                let _ = sound.SetMute(false, std::ptr::null());
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        self.volume();
        if let Some(sound) = &self.sound {
            unsafe {
                if let Ok(quiet) = sound.GetMute() {
                    let _ = sound.SetMute(!quiet.as_bool(), std::ptr::null());
                }
            }
        }
    }

    /// Turns the volume up or down a little, for the mouse wheel.
    pub fn change_volume(&mut self, by: f32) {
        self.volume();
        if let Some(sound) = &self.sound {
            unsafe {
                if let Ok(now) = sound.GetMasterVolumeLevelScalar() {
                    let _ = sound.SetMasterVolumeLevelScalar((now + by).clamp(0.0, 1.0), std::ptr::null());
                    let _ = sound.SetMute(false, std::ptr::null());
                }
            }
        }
    }
}

/// The speakers or the microphone that Windows uses.
unsafe fn endpoint(way: EDataFlow) -> Option<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        all.GetDefaultAudioEndpoint(way, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()
    }
}

/// The kind of connection that leads to the internet. Only asks Windows' own table; nothing is
/// sent anywhere. The address just means "anywhere outside".
fn network() -> Network {
    const OUTSIDE: u32 = u32::from_le_bytes([1, 1, 1, 1]);
    unsafe {
        let mut index = 0;
        if GetBestInterface(OUTSIDE, &mut index) != 0 {
            return Network::None;
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: index, ..Default::default() };
        if GetIfEntry2(&mut row).is_err() {
            return Network::None;
        }
        if row.Type == IF_TYPE_IEEE80211 { Network::Wifi } else { Network::Cable }
    }
}

fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    // 128 means "no battery", 255 "unknown".
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100)
        .then_some(Battery { percent: s.BatteryLifePercent, charging: s.ACLineStatus == 1 })
}

/// Time and date the way this user's Windows writes them.
fn now(seconds: bool) -> (String, String) {
    unsafe {
        let t = GetLocalTime();
        let mut buffer = [0u16; 64];
        let how = if seconds { TIME_FORMAT_FLAGS(0) } else { TIME_NOSECONDS };
        let n = GetTimeFormatEx(None, how, Some(&t), None, Some(&mut buffer));
        let time = String::from_utf16_lossy(&buffer[..(n.max(1) - 1) as usize]);
        let n = GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), Some(&t), w!("ddd d MMM"), Some(&mut buffer), None);
        (time, String::from_utf16_lossy(&buffer[..(n.max(1) - 1) as usize]))
    }
}

/// The time of day, or the date if it was not today. `when` counts from 1601, as Windows does.
pub fn time_of(when: i64) -> String {
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let file = FILETIME { dwLowDateTime: when as u32, dwHighDateTime: (when >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&file, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
        let mut buffer = [0u16; 64];
        let day = Day { year: local.wYear as i32, month: local.wMonth as u32, day: local.wDay as u32 };
        let n = if day == today() {
            GetTimeFormatEx(None, TIME_NOSECONDS, Some(&local), None, Some(&mut buffer))
        } else {
            GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), Some(&local), w!("d MMM"), Some(&mut buffer), None)
        };
        String::from_utf16_lossy(&buffer[..(n.max(1) - 1) as usize])
    }
}

/// A date in the user's language. `when` counts seconds from 1970.
pub fn day_of(when: u64) -> String {
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let when = (when + 11_644_473_600) * 10_000_000;
    let file = FILETIME { dwLowDateTime: when as u32, dwHighDateTime: (when >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&file, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
        let mut buffer = [0u16; 64];
        let n = GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), Some(&local), w!("d MMM yyyy"), Some(&mut buffer), None);
        String::from_utf16_lossy(&buffer[..(n.max(1) - 1) as usize])
    }
}

/// Milliseconds until the clock has to change.
pub fn until_next_tick(seconds: bool) -> u32 {
    let t = unsafe { GetLocalTime() };
    if seconds {
        return 1000 - (t.wMilliseconds as u32).min(990) + 5;
    }
    60_000 - (t.wSecond as u32 * 1000 + t.wMilliseconds as u32).min(59_900) + 20
}

/// The texts of a calendar page, in the user's language.
pub struct Words {
    pub title: String,
    pub date: String,
    /// Monday to Sunday.
    pub names: [String; 7],
    /// The first day of the week: 0 is Monday.
    pub first: u32,
}

pub fn today() -> Day {
    let t = unsafe { GetLocalTime() };
    Day { year: t.wYear as i32, month: t.wMonth as u32, day: t.wDay as u32 }
}

pub fn words(year: i32, month: u32) -> Words {
    let write = |t: &SYSTEMTIME, how: PCWSTR| unsafe {
        let mut buffer = [0u16; 128];
        let n = GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), Some(t), how, Some(&mut buffer), None);
        String::from_utf16_lossy(&buffer[..(n.max(1) - 1) as usize])
    };
    let info = |kind: u32| unsafe {
        let mut buffer = [0u16; 32];
        GetLocaleInfoEx(None, kind, Some(&mut buffer));
        crate::win::text(&buffer)
    };
    let now = unsafe { GetLocalTime() };
    let page = SYSTEMTIME { wYear: year as u16, wMonth: month as u16, wDay: 1, ..Default::default() };
    Words {
        title: write(&page, w!("MMMM yyyy")),
        date: write(&now, w!("dddd, d MMMM")),
        names: std::array::from_fn(|i| info(LOCALE_SSHORTESTDAYNAME1 + i as u32)),
        first: info(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(0),
    }
}
