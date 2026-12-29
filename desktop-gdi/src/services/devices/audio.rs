//! All CoreAudio references, including the lazy input meter, stay in the worker's MTA.
use serde_json::{json, Value};
use std::{collections::BTreeMap, ptr::null, thread, time::Duration};
use windows::{
    core::{IUnknown_Vtbl, Interface, Result, GUID, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Foundation::{PROPERTYKEY, S_OK},
        Media::Audio::{Endpoints::*, *},
        System::Com::{
            CoCreateInstance, CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc,
            CLSCTX_ALL, STGM_READ,
        },
    },
};

pub(super) unsafe fn owned(p: PWSTR) -> Result<String> {
    let v = p.to_string();
    CoTaskMemFree(Some(p.0.cast()));
    Ok(v?)
}
pub(super) fn id(d: &IMMDevice) -> Result<String> {
    unsafe { owned(d.GetId()?) }
}
pub(super) fn property(d: &IMMDevice, key: PROPERTYKEY) -> Result<String> {
    unsafe {
        let v = d.OpenPropertyStore(STGM_READ)?.GetValue(&key)?;
        owned(PropVariantToStringAlloc(&v)?)
    }
}
fn label(d: &IMMDevice, flow: EDataFlow) -> String {
    property(
        d,
        PROPERTYKEY {
            fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
            pid: 14,
        },
    )
    .ok()
    .map(|s| s.trim().to_owned())
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| {
        if flow == eCapture {
            "麦克风"
        } else {
            "音频输出"
        }
        .into()
    })
}
fn default_id(dev: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Option<String> {
    unsafe { dev.GetDefaultAudioEndpoint(flow, role) }
        .and_then(|d| id(&d))
        .ok()
}
pub(super) fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
pub(super) fn endpoints(dev: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<IMMDevice>> {
    unsafe {
        let all = dev.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        Ok((0..all.GetCount()?)
            .filter_map(|i| all.Item(i).ok())
            .collect())
    }
}
struct Meter {
    client: IAudioClient,
    meter: IAudioMeterInformation,
}
impl Drop for Meter {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}
impl Meter {
    fn start(target: &str) -> Option<Self> {
        unsafe {
            let d = enumerator()
                .ok()?
                .GetDefaultAudioEndpoint(eCapture, eMultimedia)
                .ok()?;
            if id(&d).ok()? != target {
                return None;
            }
            let meter = d.Activate(CLSCTX_ALL, None).ok()?;
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None).ok()?;
            let fmt = client.GetMixFormat().ok()?;
            let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1000000, 0, fmt, None);
            CoTaskMemFree(Some(fmt.cast()));
            init.ok()?;
            client.Start().ok()?;
            Some(Self { client, meter })
        }
    }
}
#[derive(Default)]
pub struct Audio {
    target: Option<String>,
    meter: Option<Meter>,
}
impl Audio {
    fn watch(&mut self, target: Option<String>) {
        if self.target != target {
            self.meter = None;
            self.target = target;
        }
    }
    fn peak(&mut self) -> Option<u32> {
        if self.meter.is_none() {
            self.meter = Meter::start(self.target.as_deref()?);
        }
        let v = unsafe { self.meter.as_ref()?.meter.GetPeakValue() }.ok()?;
        Some((v * 100.).round_ties_even().clamp(0., 100.) as u32)
    }
    pub fn run(&mut self, line: &str, req: &Value) -> Value {
        if line == "stop-peak" {
            self.watch(None);
            return json!(true);
        }
        if line == "peak" {
            if let Some(n) = self.peak() {
                return json!(n);
            }
            self.watch(None);
            return json!(-1);
        }
        let Ok(dev) = enumerator() else {
            self.watch(None);
            return json!({"error":"无法读取声音设备"});
        };
        if req["action"] == "quick-mic" {
            let result = (|| -> Result<bool> {
                let mic = unsafe { dev.GetDefaultAudioEndpoint(eCapture, eMultimedia)? };
                let endpoint: IAudioEndpointVolume = unsafe { mic.Activate(CLSCTX_ALL, None)? };
                unsafe {
                    let next = !endpoint.GetMute()?.as_bool();
                    endpoint.SetMute(next, null())?;
                    Ok(endpoint.GetMute()?.as_bool())
                }
            })();
            return json!({"mic":result.ok()});
        }
        if req["action"] == "routes" || req["action"] == "route-set" {
            return routes(&dev, req).unwrap_or(Value::Null);
        }
        if req["page"] == "mixer" {
            self.watch(None);
            return mixer(&dev, req);
        }
        let input = req["page"] == "input";
        let action = req["action"].as_str().unwrap_or("");
        let target = req["id"].as_str().unwrap_or("");
        let mut warning = None;
        if action == "mute-input" {
            warning = Some("默认麦克风已更改，请重试。");
            if let (Ok(d), Some(mute)) = (
                unsafe { dev.GetDefaultAudioEndpoint(eCapture, eMultimedia) },
                req["value"].as_bool(),
            ) {
                if id(&d).as_deref() == Ok(target) {
                    let write = unsafe {
                        d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                            .and_then(|v| v.SetMute(mute, null()))
                    };
                    warning = write.err().map(|_| "无法设置麦克风静音，请检查设备。");
                }
            }
        }
        let (items, error) = list(&dev, eRender, input, (action == "select").then_some(target));
        let (inputs, err) = list(
            &dev,
            eCapture,
            input,
            (action == "select-input").then_some(target),
        );
        self.watch(
            inputs
                .iter()
                .find(|x| input && x["active"] == true && x["muted"] != true)
                .and_then(|x| x["id"].as_str())
                .map(str::to_owned),
        );
        json!({"items":items,"inputs":inputs,"error":error,"inputError":warning.or(err)})
    }
}

fn routes(dev: &IMMDeviceEnumerator, req: &Value) -> Result<Value> {
    let current = unsafe { dev.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
    let from = id(&current)?;
    let mut rows = Vec::new();
    for d in endpoints(dev, eRender)? {
        if let Ok(key) = id(&d) {
            rows.push(json!({"id":key,"name":label(&d,eRender)}));
        }
    }
    if req["action"] == "route-set" {
        if req["from"] != from {
            return Ok(Value::Null);
        }
        if let Some(to) = req["to"]
            .as_str()
            .filter(|t| *t != from && rows.iter().any(|r| r["id"] == *t))
        {
            if select(dev, eRender, to)?.is_some() {
                return Ok(Value::Null);
            }
        }
    }
    let output = unsafe { dev.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
    let selected = id(&output)?;
    let level: IAudioEndpointVolume = unsafe { output.Activate(CLSCTX_ALL, None)? };
    if req["action"] == "route-set" && req["to"] == selected {
        if let Some(percent) = req["level"].as_u64().filter(|n| *n <= 100) {
            unsafe {
                level.SetMasterVolumeLevelScalar(percent as f32 / 100., null())?;
            }
        }
    }
    let pct = unsafe { level.GetMasterVolumeLevelScalar()? };
    Ok(json!({"id":selected,"level":(pct*100.).round()as u32,"rows":rows}))
}
// Same Windows policy interface and ABI as native/Audio.cs, used only for a
// validated active endpoint. Do not change a separate communications route.
#[repr(C)]
pub struct PolicyVtable {
    base: IUnknown_Vtbl,
    unused: [usize; 10],
    set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
}
windows_core::imp::define_interface!(Policy, PolicyVtable, 0xf8679f50_850a_41cf_9c72_430f290290c8);
fn select(
    dev: &IMMDeviceEnumerator,
    flow: EDataFlow,
    target: &str,
) -> Result<Option<&'static str>> {
    let get = |role| default_id(dev, flow, role);
    let previous = get(eCommunications);
    let policy: Policy = unsafe {
        CoCreateInstance(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_ALL,
        )?
    };
    let set = |s: &str, role| unsafe {
        let name: Vec<u16> = s.encode_utf16().chain([0]).collect();
        (policy.vtable().set)(policy.as_raw(), PCWSTR(name.as_ptr()), role).ok()
    };
    let mut error = None;
    for role in [eConsole, eMultimedia] {
        if get(role).as_deref() != Some(target) {
            if let Err(e) = set(target, role) {
                error = Some(e);
                break;
            }
        }
    }
    let confirmed = || {
        [eConsole, eMultimedia]
            .iter()
            .all(|&role| get(role).as_deref() == Some(target))
    };
    for _ in 0..10 {
        if confirmed() || error.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    if let Some(old) = previous
        .as_deref()
        .filter(|s| *s != target && get(eCommunications).as_deref() == Some(target))
    {
        set(old, eCommunications)?;
    }
    if get(eCommunications) != previous {
        return Ok(Some("通信设备发生变化，请在 Windows 声音设置中核对。"));
    }
    if let Some(e) = error {
        return Err(e);
    }
    Ok((!confirmed()).then_some("未能确认新的默认设备，请检查设备连接。"))
}
fn list(
    dev: &IMMDeviceEnumerator,
    flow: EDataFlow,
    input: bool,
    choose: Option<&str>,
) -> (Vec<Value>, Option<&'static str>) {
    let mut error = None;
    let Ok(mut ds) = endpoints(dev, flow) else {
        return (
            vec![],
            Some(if flow == eCapture {
                "无法读取输入设备，请检查设备连接。"
            } else {
                "无法读取播放设备，请检查设备连接。"
            }),
        );
    };
    if let Some(target) = choose {
        if ds.iter().any(|d| id(d).ok().as_deref() == Some(target)) {
            error = select(dev, flow, target)
                .unwrap_or(Some("Windows 未能切换默认设备，请在系统声音设置中选择。"));
            if let Ok(fresh) = endpoints(dev, flow) {
                ds = fresh
            }
        } else {
            error = Some("所选设备已不可用，请刷新列表。")
        }
    }
    let current = default_id(dev, flow, eMultimedia);
    let mut items = vec![];
    let mut meters = vec![];
    let mut names = BTreeMap::<String, Vec<usize>>::new();
    for d in ds {
        let Ok(key) = id(&d) else { continue };
        let active = current.as_ref() == Some(&key);
        let name = label(&d, flow);
        let mut item = json!({"id":key,"name":name,"active":active,"playing":false});
        if input && flow == eCapture && active {
            item["muted"] = json!(unsafe {
                d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                    .and_then(|v| v.GetMute())
                    .ok()
                    .map(|b| b.as_bool())
            });
        }
        if !input && flow == eRender {
            if let Ok(m) = unsafe { d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None) } {
                meters.push((items.len(), m))
            }
        }
        names
            .entry(name.to_lowercase())
            .or_default()
            .push(items.len());
        items.push(item);
    }
    if !meters.is_empty() {
        for i in 0..5 {
            if i > 0 {
                thread::sleep(Duration::from_millis(15))
            }
            for (j, m) in &meters {
                if items[*j]["playing"] != true
                    && unsafe { m.GetPeakValue() }.is_ok_and(|p| p > 0.0001)
                {
                    items[*j]["playing"] = json!(true)
                }
            }
        }
    }
    for a in names.values_mut().filter(|a| a.len() > 1) {
        a.sort_by_key(|&i| items[i]["id"].as_str().unwrap_or(""));
        for (n, &i) in a.iter().enumerate() {
            items[i]["name"] = json!(format!(
                "{} · {}",
                items[i]["name"].as_str().unwrap_or(""),
                n + 1
            ))
        }
    }
    items.sort_by_key(|v| {
        (
            v["active"] != true,
            v["name"].as_str().unwrap_or("").to_lowercase(),
        )
    });
    (items, error)
}

fn identity(s: &IAudioSessionControl2) -> Result<(String, String)> {
    unsafe {
        if s.IsSystemSoundsSession() == S_OK {
            return Ok(("system".into(), "系统声音".into()));
        }
        let pid = s.GetProcessId()?;
        if pid == 0 {
            return Ok((
                format!("session:{}", owned(s.GetSessionIdentifier()?)?),
                "音频应用".into(),
            ));
        }
        use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !h.is_null() {
            let mut buf = [0u16; 32768];
            let mut n = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
            CloseHandle(h);
            if ok != 0 {
                let path = String::from_utf16_lossy(&buf[..n as usize]);
                let name = std::path::Path::new(&path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                return Ok((format!("app:{}", path.to_lowercase()), name));
            }
        }
        // A system-managed app can have a mixable session but no readable
        // image path. Keep the per-PID key and use only the display label.
        let name = crate::platform::process_label(pid).unwrap_or_else(|| format!("音频应用 {pid}"));
        Ok((format!("pid:{pid}"), name))
    }
}

fn levels(v: &ISimpleAudioVolume, write: bool, req: &Value) -> Result<(u32, bool)> {
    unsafe {
        if write {
            if req["action"] == "app-volume" {
                if let Some(n) = req["value"].as_u64().filter(|n| *n <= 100) {
                    v.SetMasterVolume(n as f32 / 100., null())?;
                }
            } else if req["action"] == "app-mute" {
                if let Some(b) = req["value"].as_bool() {
                    v.SetMute(b, null())?;
                }
            }
        }
        Ok((
            (v.GetMasterVolume()? * 100.).round_ties_even() as u32,
            v.GetMute()?.as_bool(),
        ))
    }
}
fn mixer(dev: &IMMDeviceEnumerator, req: &Value) -> Value {
    let mut apps = BTreeMap::new();
    let mut readable = false;
    let mut failed = false;
    let default = default_id(dev, eRender, eMultimedia);
    let target = req["id"].as_str().unwrap_or("");
    for d in endpoints(dev, eRender).unwrap_or_default() {
        unsafe {
            let preferred = default.is_some() && id(&d).ok() == default;
            let Ok(sessions) = d
                .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                .and_then(|m| m.GetSessionEnumerator())
            else {
                continue;
            };
            let Ok(count) = sessions.GetCount() else {
                continue;
            };
            readable = true;
            for j in 0..count {
                let Ok(s) = sessions
                    .GetSession(j)
                    .and_then(|s| s.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                let Ok(state) = s.GetState() else { continue };
                if state == AudioSessionStateExpired {
                    continue;
                }
                let Ok((key, name)) = identity(&s) else {
                    continue;
                };
                let Ok((value, muted)) = s
                    .cast::<ISimpleAudioVolume>()
                    .and_then(|v| levels(&v, key == target, req))
                else {
                    failed |= target == key;
                    continue;
                };
                let active = state == AudioSessionStateActive;
                let rank = (active, preferred);
                if apps.get(&key).is_some_and(|(old, _)| *old >= rank) {
                    continue;
                }
                let data =
                    json!({"id":key,"name":name,"value":value,"muted":muted,"active":active});
                apps.insert(key, (rank, data));
            }
        }
    }
    let err = if !readable {
        Some("无法读取播放设备，请检查连接后刷新。")
    } else if failed {
        Some("部分目标会话无法调节，请重试。")
    } else if req["action"] != "list" && !apps.contains_key(target) {
        Some("应用已退出或音频会话已变更。")
    } else {
        None
    };
    let mut sessions: Vec<_> = apps.into_values().map(|(_, v)| v).collect();
    sessions.sort_by_key(|v| {
        (
            v["active"] != true,
            v["name"].as_str().unwrap_or("").to_owned(),
        )
    });
    json!({"sessions":sessions,"mixerError":err})
}
