//! The switches in the quick settings: Wi-Fi, Bluetooth, brightness and dark mode.
//!
//! Asking the hardware can take a moment, so that happens on a thread of its own. It is started
//! when the quick settings open for the first time and sleeps the rest of the time.

use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Devices::Radios::*;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::WinRT::*;
use windows::Win32::System::Wmi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// `None` means: this computer has no such thing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controls {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    /// The name of the network that leads to the internet.
    pub network: String,
    /// 0 to 1. Only built-in screens can be controlled this way.
    pub brightness: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Set {
    Refresh,
    Wifi(bool),
    Bluetooth(bool),
    Brightness(f32),
}

pub struct Control {
    orders: Sender<Set>,
    pub states: Receiver<Controls>,
}

impl Control {
    /// `ready` is called on the other thread whenever something arrived in `states`.
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (orders, inbox) = channel();
        let (send, states) = channel();
        std::thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let screen = Brightness::connect().ok();
            while let Ok(mut order) = inbox.recv() {
                // A slider sends many values quickly; only the last one matters.
                while let Set::Brightness(_) = order {
                    match inbox.try_recv() {
                        Ok(next @ Set::Brightness(_)) => order = next,
                        Ok(next) => {
                            carry_out(order, screen.as_ref());
                            order = next;
                        }
                        Err(_) => break,
                    }
                }
                carry_out(order, screen.as_ref());
                if matches!(order, Set::Brightness(_)) {
                    continue; // the slider already shows it
                }
                if send.send(read(screen.as_ref())).is_err() {
                    return;
                }
                ready();
            }
        });
        Self { orders, states }
    }

    pub fn set(&self, order: Set) {
        let _ = self.orders.send(order);
    }
}

fn carry_out(order: Set, screen: Option<&Brightness>) {
    let _ = match order {
        Set::Refresh => Ok(()),
        Set::Wifi(on) => switch(RadioKind::WiFi, on),
        Set::Bluetooth(on) => switch(RadioKind::Bluetooth, on),
        Set::Brightness(value) => screen.map_or(Ok(()), |s| s.set(value)),
    };
}

fn read(screen: Option<&Brightness>) -> Controls {
    let radios = radios().unwrap_or_default();
    let state = |kind| radios.iter().find(|r| r.Kind() == Ok(kind)).map(|r| r.State() == Ok(RadioState::On));
    Controls {
        wifi: state(RadioKind::WiFi),
        bluetooth: state(RadioKind::Bluetooth),
        network: NetworkInformation::GetInternetConnectionProfile()
            .and_then(|p| p.ProfileName())
            .map(|n| n.to_string_lossy())
            .unwrap_or_default(),
        brightness: screen.and_then(|s| s.get().ok()),
    }
}

fn radios() -> Result<Vec<Radio>> {
    Ok(Radio::GetRadiosAsync()?.join()?.into_iter().collect())
}

fn switch(kind: RadioKind, on: bool) -> Result<()> {
    if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
        return Err(E_ACCESSDENIED.into());
    }
    let wanted = if on { RadioState::On } else { RadioState::Off };
    for radio in radios()?.iter().filter(|r| r.Kind() == Ok(kind)) {
        radio.SetStateAsync(wanted)?.join()?;
    }
    Ok(())
}

/// The brightness of a laptop's own screen, through the interface Windows itself uses (WMI).
struct Brightness {
    services: IWbemServices,
}

impl Brightness {
    fn connect() -> Result<Self> {
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let none = BSTR::new();
            let services = locator.ConnectServer(&BSTR::from("ROOT\\WMI"), &none, &none, &none, 0, &none, None)?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(Self { services })
        }
    }

    fn first(&self, class: &str) -> Result<IWbemClassObject> {
        unsafe {
            let query = BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE"));
            let how = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
            let all = self.services.ExecQuery(&BSTR::from("WQL"), &query, how, None)?;
            let mut out = [None];
            let mut count = 0;
            all.Next(3000, &mut out, &mut count).ok()?;
            out[0].take().ok_or_else(|| E_FAIL.into())
        }
    }

    fn get(&self) -> Result<f32> {
        let screen = self.first("WmiMonitorBrightness")?;
        let mut value = VARIANT::default();
        unsafe { screen.Get(w!("CurrentBrightness"), 0, &mut value, None, None)? };
        // Windows hands out this 0 to 100 number as a byte.
        let percent = unsafe { value.Anonymous.Anonymous.Anonymous.bVal };
        Ok(percent as f32 / 100.0)
    }

    fn set(&self, value: f32) -> Result<()> {
        unsafe {
            let screen = self.first("WmiMonitorBrightnessMethods")?;
            let mut path = VARIANT::default();
            screen.Get(w!("__PATH"), 0, &mut path, None, None)?;
            let mut class = None;
            let name = BSTR::from("WmiMonitorBrightnessMethods");
            self.services.GetObject(&name, WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
            let mut inputs = None;
            class.ok_or(E_FAIL)?.GetMethod(w!("WmiSetBrightness"), 0, &mut inputs, std::ptr::null_mut())?;
            let inputs = inputs.ok_or(E_FAIL)?.SpawnInstance(0)?;
            inputs.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            inputs.Put(w!("Brightness"), 0, &VARIANT::from((value.clamp(0.0, 1.0) * 100.0) as u8), 0)?;
            let path = BSTR::try_from(&path)?;
            self.services.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &inputs, None, None)
        }
    }
}

const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

pub fn is_dark() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            THEME,
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut _ as _),
            Some(&mut size),
        );
    }
    light == 0
}

/// Changes the same two values as the switch in Windows' settings, and tells all apps.
pub fn set_dark(on: bool) {
    let light = !on as u32;
    unsafe {
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, THEME, name, REG_DWORD.0, Some(&light as *const _ as _), 4);
        }
        let what = w!("ImmersiveColorSet");
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.0 as isize));
    }
}
