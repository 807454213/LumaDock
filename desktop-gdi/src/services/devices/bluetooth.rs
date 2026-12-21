//! Classic Bluetooth, BLE discovery and audio topology share one radio worker.
//! Only Windows displays consent UI. Never pair or connect based on a display name.
mod battery;
use super::{super::live::wait, audio};
use crate::model::bluetooth as icons;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, GUID, HSTRING, PCWSTR},
    Devices::{Bluetooth::BluetoothLEDevice, Enumeration::*},
    Foundation::IPropertyValue,
    Win32::{
        Media::{Audio::*, KernelStreaming::*},
        System::Com::CLSCTX_ALL,
    },
};
use windows_collections::IIterable;
use windows_sys::Win32::{Devices::Bluetooth::*, Foundation::GetLastError};

struct Device {
    row: Value,
    address: Option<u64>,
    info: Option<BLUETOOTH_DEVICE_INFO>,
    filters: Vec<String>,
}
#[derive(Default)]
pub struct Bluetooth {
    nearby: HashMap<String, (DeviceInformation, u16)>,
    expires: Option<Instant>,
}
struct Find(HBLUETOOTH_DEVICE_FIND);
impl Drop for Find {
    fn drop(&mut self) {
        unsafe {
            BluetoothFindDeviceClose(self.0);
        }
    }
}
fn classic(scan: bool) -> Result<Vec<Device>, &'static str> {
    let mut devices = vec![];
    let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as _,
        fReturnAuthenticated: 1,
        fReturnConnected: 1,
        fReturnUnknown: 1,
        fReturnRemembered: 1,
        fIssueInquiry: scan.into(),
        cTimeoutMultiplier: 4,
        ..Default::default()
    };
    let mut d = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as _,
        ..Default::default()
    };
    let h = unsafe { BluetoothFindFirstDevice(&search, &mut d) };
    if h.is_null() {
        return if matches!(unsafe { GetLastError() }, 0 | 259) {
            Ok(devices)
        } else {
            Err("无法读取蓝牙设备，请检查蓝牙开关和适配器。")
        };
    }
    let _guard = Find(h);
    loop {
        let addr = unsafe { d.Address.Anonymous.ullLong };
        let id = format!("{addr:012X}");
        if addr != 0 && !devices.iter().any(|v: &Device| v.row["id"] == id) {
            let paired = d.fAuthenticated != 0;
            let connected = d.fConnected != 0;
            let name = String::from_utf16_lossy(
                &d.szName[..d
                    .szName
                    .iter()
                    .position(|&n| n == 0)
                    .unwrap_or(d.szName.len())],
            );
            let kind = match (d.ulClassofDevice >> 8) & 31 {
                1 => "computer",
                2 => "phone",
                4 => "audio",
                5 => "input",
                _ => "other",
            };
            let mut row = json!({"id":id,"name":if name.trim().is_empty(){"未命名蓝牙设备"}else{name.trim()},"kind":kind,
                "paired":paired,"connected":connected,"canPair":!paired&&!connected,"canConnect":false,"canDisconnect":false});
            if let Some(icon) = icons::classic(d.ulClassofDevice) {
                row["deviceIcon"] = json!(icon);
            }
            devices.push(Device {
                address: Some(addr),
                row,
                info: Some(d),
                filters: vec![],
            });
        }
        if unsafe { BluetoothFindNextDevice(h, &mut d) } == 0 {
            break;
        }
    }
    Ok(devices)
}
/// A cached local lookup only. No pairing, discovery, WinRT or audio topology.
pub(crate) fn connected_classic() -> Option<Vec<Value>> {
    let mut rows = classic(false).ok()?;
    rows.retain(|d| d.row["connected"] == true);
    battery::attach(&mut rows);
    Some(rows.into_iter().map(|d| d.row).collect())
}
fn audio_routes(items: &mut [Device]) -> windows::core::Result<()> {
    unsafe {
        let ep = audio::enumerator()?.EnumAudioEndpoints(eAll, DEVICE_STATE(9))?;
        for i in 0..ep.GetCount()? {
            let Ok(filter) = ep
                .Item(i)
                .and_then(|d| d.Activate::<IDeviceTopology>(CLSCTX_ALL, None))
                .and_then(|t| t.GetConnector(0))
                .and_then(|c| c.GetDeviceIdConnectedTo())
                .and_then(|p| audio::owned(p))
            else {
                continue;
            };
            let upper = filter.to_ascii_uppercase();
            if !upper.contains("BTHENUM") && !upper.contains("BTHHFENUM") {
                continue;
            }
            for item in items.iter_mut() {
                let r = &mut item.row;
                if r["paired"] == true && r["id"].as_str().is_some_and(|id| upper.contains(id)) {
                    if !item.filters.contains(&filter) {
                        item.filters.push(filter.clone())
                    }
                    r["kind"] = json!("audio");
                    r["canConnect"] = json!(r["connected"] != true);
                    r["canDisconnect"] = r["connected"].clone();
                }
            }
        }
        Ok(())
    }
}
fn request(d: &Device, connect: bool) -> bool {
    unsafe {
        let Ok(en) = audio::enumerator() else {
            return false;
        };
        let mut accepted = false;
        let p = KSIDENTIFIER {
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 {
                    Set: GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d),
                    Id: (!connect) as u32,
                    Flags: 1,
                },
            },
        };
        for filter in &d.filters {
            let f: Vec<_> = filter.encode_utf16().chain([0]).collect();
            if let Ok(k) = en
                .GetDevice(PCWSTR(f.as_ptr()))
                .and_then(|d| d.Activate::<IKsControl>(CLSCTX_ALL, None))
            {
                let mut n = 0;
                accepted |= k
                    .KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, null_mut(), 0, &mut n)
                    .is_ok()
            }
        }
        accepted
    }
}
impl Bluetooth {
    fn le_appearance(d: &DeviceInformation) -> u16 {
        d.Properties()
            .and_then(|p| p.Lookup(&HSTRING::from("System.Devices.Aep.Bluetooth.Le.Appearance")))
            .and_then(|v| v.cast::<IPropertyValue>())
            .and_then(|p| p.GetUInt16().or_else(|_| p.GetUInt32().map(|v| v as u16)))
            .unwrap_or_default()
    }
    fn ble(&mut self, items: &mut Vec<Device>, scan: bool) -> crate::Result<()> {
        let selector = BluetoothLEDevice::GetDeviceSelectorFromPairingState(!scan)?;
        let fields = [
            "System.Devices.Aep.IsConnected",
            "System.Devices.Aep.DeviceAddress",
            "System.Devices.Aep.Bluetooth.Le.Appearance",
        ]
        .map(HSTRING::from);
        let props: IIterable<HSTRING> = fields.to_vec().into();
        let op = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
            &selector,
            &props,
            DeviceInformationKind::AssociationEndpoint,
        )?;
        let list = wait(op, if scan { 5 } else { 2 })?;
        for d in list {
            let id = format!("ble:{}", d.Id()?);
            let name = d.Name()?.to_string();
            if scan {
                if !name.trim().is_empty() && d.Pairing()?.CanPair()? {
                    let icon = Self::le_appearance(&d);
                    self.nearby.insert(id, (d, icon));
                }
                continue;
            }
            self.nearby.remove(&id);
            let properties = d.Properties()?;
            let get = |i: usize| {
                properties
                    .Lookup(&fields[i])
                    .and_then(|x| x.cast::<IPropertyValue>())
            };
            let connected = get(0).and_then(|p| p.GetBoolean()).unwrap_or(false);
            let key = get(1)
                .and_then(|p| p.GetString())
                .unwrap_or_default()
                .to_string()
                .replace([':', '-'], "")
                .to_ascii_uppercase();
            let address = (key.len() == 12)
                .then(|| u64::from_str_radix(&key, 16).ok())
                .flatten()
                .filter(|n| *n != 0);
            let appearance = Self::le_appearance(&d);
            let icon = icons::appearance(appearance);
            if let Some(item) = items
                .iter_mut()
                .find(|i| address.is_some() && i.address == address)
            {
                if item.row["deviceIcon"].is_null() && icon.is_some() {
                    item.row["deviceIcon"] = json!(icon);
                }
                continue;
            }
            let mut row = json!({"name":if name.trim().is_empty(){"低功耗蓝牙设备"}else{&name},"id":id,"paired":true,"connected":connected,
            "kind":if appearance>>6==15{"input"}else{"ble"},"canPair":false,"canConnect":false,"canDisconnect":false});
            if let Some(icon) = icon {
                row["deviceIcon"] = json!(icon);
            }
            items.push(Device {
                address,
                row,
                info: None,
                filters: vec![],
            });
        }
        Ok(())
    }
    fn list(&mut self, scan: bool) -> Result<Vec<Device>, &'static str> {
        let mut items = classic(scan)?;
        let _ = audio_routes(&mut items);
        if scan || self.expires.is_none_or(|e| e <= Instant::now()) {
            self.nearby.clear()
        }
        let _ = self.ble(&mut items, false);
        if scan {
            self.expires = Some(Instant::now() + Duration::from_secs(120));
            let _ = self.ble(&mut items, true);
        }
        for (id, (d, appearance)) in &self.nearby {
            if !items.iter().any(|i| i.row["id"] == *id) {
                let mut row = json!({"id":id,"name":d.Name().unwrap_or_default().to_string(),"paired":false,"connected":false,"kind":"ble","canPair":true,"canConnect":false,"canDisconnect":false});
                if let Some(icon) = icons::appearance(*appearance) {
                    row["deviceIcon"] = json!(icon);
                }
                items.push(Device {
                    address: None,
                    row,
                    info: None,
                    filters: vec![],
                });
            }
        }
        Ok(items)
    }
    fn action(&mut self, items: &mut Vec<Device>, req: &Value) -> Result<(), &'static str> {
        let id = req["id"].as_str().ok_or("not-found")?;
        let d = items
            .iter_mut()
            .find(|v| v.row["id"] == id)
            .ok_or("not-found")?;
        let pair = req["action"] == "pair";
        let connect = req["action"] == "connect";
        if pair {
            if d.row["canPair"] != true {
                return Err("此设备暂不支持配对。");
            }
            if let Some((le, _)) = self.nearby.get(id) {
                let op = le
                    .Pairing()
                    .and_then(|p| p.PairAsync())
                    .map_err(|_| "配对未完成或已取消。")?;
                let status = wait(op, 75).ok().and_then(|r| r.Status().ok());
                if !matches!(
                    status,
                    Some(
                        DevicePairingResultStatus::Paired
                            | DevicePairingResultStatus::AlreadyPaired
                    )
                ) {
                    return Err("配对未完成，请检查设备并在 Windows 中确认。");
                }
                self.nearby.remove(id);
            } else {
                let mut info = d.info.ok_or("not-found")?;
                match unsafe {
                    BluetoothAuthenticateDeviceEx(null_mut(), null_mut(), &mut info, null(), 255)
                } {
                    0 => (),
                    1223 => return Err("已取消配对。"),
                    _ => return Err("配对未完成，请让设备进入配对模式后重试。"),
                }
            }
        } else if connect || req["action"] == "disconnect" {
            if d.row["paired"] != true {
                return Err("请先配对设备。");
            }
            if d.row["connected"] == connect {
                return Ok(());
            }
            if d.filters.is_empty() || !request(d, connect) {
                return Err("此设备或驱动不支持直接连接控制，请使用 Windows 蓝牙设置。");
            }
        } else {
            return Err("不支持的蓝牙操作。");
        }
        for _ in 0..12 {
            thread::sleep(Duration::from_millis(450));
            *items = self.list(false)?;
            if items.iter().any(|v| {
                v.row["id"] == id
                    && if pair {
                        v.row["paired"] == true
                    } else {
                        v.row["connected"] == connect
                    }
            }) {
                return Ok(());
            }
        }
        Err("请求已发出，但尚未确认设备状态，请稍后刷新。")
    }
    pub fn run(&mut self, req: &Value) -> Value {
        let mut items = match self.list(req["action"] == "scan") {
            Ok(v) => v,
            Err(e) => return json!({"items":[],"error":e}),
        };
        let error = if req["action"] == "list" || req["action"] == "scan" {
            None
        } else {
            self.action(&mut items, req).err()
        };
        battery::attach(&mut items);
        json!({"items":items.into_iter().map(|i|i.row).collect::<Vec<_>>(),"error":error})
    }
}
