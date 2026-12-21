//! Two bounded lanes inside the process. Core Audio callbacks only post
//! invalidations. No endpoint object leaves the MTA that created it.
//! The endpoint notification pattern follows ZhangStudyLife/LumaDock
//! app/src/win_devices.rs at 6b2e9566 (MIT).
use super::live::{wait, Apartment, Publisher};
use crate::Result;
use serde_json::{json, Value};
use std::{
    ptr::null,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread,
};
use windows::{
    core::{Result as ComResult, PCWSTR},
    Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    Foundation::TypedEventHandler,
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::Com::{CoCreateInstance, CLSCTX_ALL},
    },
};

#[windows::core::implement(IAudioEndpointVolumeCallback)]
struct Change(Publisher);
impl IAudioEndpointVolumeCallback_Impl for Change_Impl {
    fn OnNotify(&self, _data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> ComResult<()> {
        (self.0)(json!({"event":"audio"}));
        Ok(())
    }
}
#[windows::core::implement(IMMNotificationClient)]
struct Routes(Publisher, Arc<AtomicBool>);
impl IMMNotificationClient_Impl for Routes_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> ComResult<()> {
        (self.0)(json!({"event":"routes"}));
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> ComResult<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> ComResult<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> ComResult<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> ComResult<()> {
        if flow == eRender && role == eMultimedia {
            self.1.store(true, Ordering::Release);
            (self.0)(json!({"event":"audio"}));
        }
        Ok(())
    }
}

struct Audio {
    devices: IMMDeviceEnumerator,
    routes: Option<IMMNotificationClient>,
    changed: Arc<AtomicBool>,
    listener: IAudioEndpointVolumeCallback,
    listening: Option<IAudioEndpointVolume>,
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.detach();
        if let Some(routes) = &self.routes {
            unsafe {
                let _ = self.devices.UnregisterEndpointNotificationCallback(routes);
            }
        }
    }
}
impl Audio {
    fn new(notify: Publisher) -> ComResult<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let changed = Arc::new(AtomicBool::new(true));
            let routes: IMMNotificationClient = Routes(notify.clone(), changed.clone()).into();
            let routes = devices
                .RegisterEndpointNotificationCallback(&routes)
                .ok()
                .map(|_| routes);
            Ok(Self {
                devices,
                routes,
                changed,
                listener: Change(notify).into(),
                listening: None,
            })
        }
    }
    fn detach(&mut self) {
        if let Some(volume) = self.listening.take() {
            unsafe {
                let _ = volume.UnregisterControlChangeNotify(&self.listener);
            }
        }
    }
    fn apply(&mut self, line: &str) -> Result<Value> {
        let action = parse_audio(line).ok_or("无效的音量操作")?;
        // Resolve the default endpoint again before every write, even if the
        // operating system has not delivered the route notification yet.
        let fresh = self.changed.swap(false, Ordering::AcqRel);
        unsafe {
            let device = self.devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            if fresh || self.listening.is_none() {
                self.detach();
                if self.routes.is_some()
                    && volume.RegisterControlChangeNotify(&self.listener).is_ok()
                {
                    self.listening = Some(volume.clone());
                }
            }
            match action {
                AudioAction::Read => {}
                AudioAction::Set(n) => {
                    volume.SetMasterVolumeLevelScalar(n as f32 / 100., null())?
                }
                AudioAction::Mute(b) => volume.SetMute(b, null())?,
            }
            let level = (f64::from(volume.GetMasterVolumeLevelScalar()?) * 100.)
                .round()
                .clamp(0., 100.) as u32;
            Ok(
                json!({"volume":level,"muted":volume.GetMute()?.as_bool(),"error":null,"watching":self.listening.is_some()}),
            )
        }
    }
}
#[derive(Debug, PartialEq)]
enum AudioAction {
    Read,
    Set(u8),
    Mute(bool),
}
fn parse_audio(line: &str) -> Option<AudioAction> {
    match line {
        "get" => Some(AudioAction::Read),
        "mute 0" => Some(AudioAction::Mute(false)),
        "mute 1" => Some(AudioAction::Mute(true)),
        _ => line
            .strip_prefix("volume ")?
            .parse::<u8>()
            .ok()
            .filter(|v| *v <= 100)
            .map(AudioAction::Set),
    }
}

#[derive(Default)]
struct Radios(Vec<(Radio, i64)>);
impl Radios {
    fn clear(&mut self) {
        for (device, token) in self.0.drain(..) {
            let _ = device.RemoveStateChanged(token);
        }
    }
    fn run(&mut self, line: &str, notify: &Publisher) -> Result<Value> {
        let desired = match line {
            "radios" => None,
            "wifi 1" => Some((RadioKind::WiFi, RadioState::On)),
            "wifi 0" => Some((RadioKind::WiFi, RadioState::Off)),
            "bluetooth 1" => Some((RadioKind::Bluetooth, RadioState::On)),
            "bluetooth 0" => Some((RadioKind::Bluetooth, RadioState::Off)),
            _ => return Err("无效的无线设备操作".into()),
        };
        let all = wait(Radio::GetRadiosAsync()?, 8)?;
        let mut devices = Vec::new();
        for i in 0..all.Size()? {
            let device = all.GetAt(i)?;
            if let Ok(kind) = device.Kind() {
                if matches!(kind, RadioKind::WiFi | RadioKind::Bluetooth) {
                    devices.push((device, kind));
                }
            }
        }
        self.clear();
        for (device, _) in &devices {
            let signal = notify.clone();
            if let Ok(id) = device.StateChanged(&TypedEventHandler::new(move |_, _| {
                signal(json!({"event":"radios"}));
                Ok(())
            })) {
                self.0.push((device.clone(), id));
            }
        }
        let mut error = None;
        if let Some((kind, target)) = desired {
            let matches: Vec<_> = devices
                .iter()
                .filter(|(_, k)| *k == kind)
                .map(|(d, _)| d)
                .collect();
            let pending: Vec<_> = matches
                .iter()
                .filter(|radio| radio.State().ok() != Some(target))
                .collect();
            if matches.is_empty() {
                error = Some("没有找到设备");
            } else if !pending.is_empty() {
                // A passive status read must never show a permission prompt.
                if wait(Radio::RequestAccessAsync()?, 15)? != RadioAccessStatus::Allowed {
                    error = Some("Windows 未授予无线设备控制权限");
                } else {
                    for radio in pending {
                        if wait(radio.SetStateAsync(target)?, 15)? != RadioAccessStatus::Allowed {
                            error = Some("Windows 拒绝了无线设备切换");
                        }
                    }
                }
            }
        }
        let read = |kind| {
            radio_state(
                devices
                    .iter()
                    .filter(|(_, k)| *k == kind)
                    .filter_map(|(d, _)| d.State().ok()),
            )
        };
        Ok(
            json!({"wifi":read(RadioKind::WiFi),"bluetooth":read(RadioKind::Bluetooth),"error":error}),
        )
    }
}
impl Drop for Radios {
    fn drop(&mut self) {
        self.clear();
    }
}
fn radio_state(states: impl Iterator<Item = RadioState>) -> Option<bool> {
    let mut off = None;
    for state in states {
        if state == RadioState::On {
            return Some(true);
        }
        if matches!(state, RadioState::Off | RadioState::Disabled) {
            off = Some(false);
        }
    }
    off
}

type Request = (u64, String);
fn start(radio: bool, notify: Publisher) -> SyncSender<Request> {
    let (send, commands) = mpsc::sync_channel::<Request>(1);
    // The dispatcher never joins a thread that might be inside a Windows
    // consent dialog. Closing its sender retires the lane after the call.
    thread::spawn(move || {
        let _apartment = Apartment::start();
        let mut devices = Radios::default();
        let mut endpoint = None;
        for (id, line) in commands {
            let value = if radio {
                devices.run(&line, &notify).unwrap_or_else(
                    |_| json!({"wifi":null,"bluetooth":null,"error":"无线设备不可用"}),
                )
            } else {
                let mut run = || -> Result<Value> {
                    if endpoint.is_none() {
                        endpoint = Some(Audio::new(notify.clone())?);
                    }
                    endpoint.as_mut().unwrap().apply(&line)
                };
                run().unwrap_or_else(|_|{
                    endpoint=None;
                    json!({"volume":null,"muted":null,"error":"无法访问默认播放设备。","watching":false})
                })
            };
            notify(json!({"id":id,"result":value}));
        }
    });
    send
}
pub(super) fn serve(commands: Receiver<String>, notify: Publisher) {
    let audio = start(false, notify.clone());
    let radios = start(true, notify.clone());
    for wire in commands {
        let mut parts = wire.splitn(3, ' ');
        let Some(id) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        let queue = match parts.next() {
            Some("av") => &audio,
            Some("radio") => &radios,
            _ => continue,
        };
        if queue
            .try_send((id, parts.next().unwrap_or_default().to_string()))
            .is_err()
        {
            notify(json!({"id":id,"result":null}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validated_actions_and_aggregate_state() {
        assert_eq!(parse_audio("volume 0"), Some(AudioAction::Set(0)));
        assert_eq!(parse_audio("volume 100"), Some(AudioAction::Set(100)));
        for line in ["volume -1", "volume 101", "mute 4", "volume 5 2", "wifi 0"] {
            assert_eq!(parse_audio(line), None);
        }
        assert_eq!(radio_state([].into_iter()), None);
        assert_eq!(
            radio_state([RadioState::Unknown, RadioState::Disabled].into_iter()),
            Some(false)
        );
        assert_eq!(
            radio_state([RadioState::Off, RadioState::On].into_iter()),
            Some(true)
        );
    }
}
