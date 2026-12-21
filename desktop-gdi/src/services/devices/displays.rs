//! Active WMI panels and physical DDC/CI handles are matched afresh for every write.
//! Never retain a physical handle across an unplug or guess on a mirrored output.
use serde_json::{json, Value};
use std::{collections::BTreeMap, ptr::null_mut, thread, time::Duration};
use windows::{
    core::{w, Result as ComResult, BSTR, PCWSTR},
    Win32::System::{Com::*, Ole::*, Variant::*, Wmi::*},
};
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::{HANDLE, RECT},
    Graphics::Gdi::*,
};

type Panels = BTreeMap<String, Panel>;
#[derive(Default)]
struct Panel {
    id: String,
    name: String,
    primary: bool,
    internal: bool,
    value: Option<u32>,
    levels: Vec<u16>,
    instance: String,
    path: String,
    ddc: Option<HANDLE>,
    min: u32,
    max: u32,
    vcp: bool,
}
fn normalize(s: &str) -> String {
    if let Some(s) = s.strip_prefix(r"\\?\") {
        return s
            .split('#')
            .take(3)
            .collect::<Vec<_>>()
            .join("\\")
            .to_uppercase();
    }
    s.rsplit_once('_')
        .filter(|(_, n)| n.parse::<u32>().is_ok())
        .map_or(s, |(p, _)| p)
        .to_uppercase()
}
fn panel<'a>(ps: &'a mut Panels, path: &str) -> &'a mut Panel {
    let id = normalize(path);
    ps.entry(id.clone()).or_insert_with(|| Panel {
        name: id.split('\\').nth(1).unwrap_or(&id).into(),
        id,
        ..Default::default()
    })
}
fn get(o: &IWbemClassObject, key: PCWSTR) -> Option<VARIANT> {
    let mut v = VARIANT::default();
    unsafe { o.Get(key, 0, &mut v, None, None) }.ok()?;
    Some(v)
}
fn text(o: &IWbemClassObject, key: PCWSTR) -> Option<String> {
    let v = get(o, key)?;
    BSTR::try_from(&v)
        .ok()
        .map(|b| b.to_string())
        .filter(|s| !s.is_empty())
}
fn number(v: &VARIANT) -> Option<u32> {
    u32::try_from(v)
        .ok()
        .or_else(|| i32::try_from(v).ok().map(|n| n as u32))
}
fn array(o: &IWbemClassObject, key: PCWSTR) -> Vec<u16> {
    let Some(v) = get(o, key) else { return vec![] };
    unsafe {
        let vt = v.Anonymous.Anonymous.vt;
        if !(vt == VT_ARRAY | VT_UI1
            || vt == VT_ARRAY | VT_UI2
            || vt == VT_ARRAY | VT_I4
            || vt == VT_ARRAY | VT_I2)
        {
            return vec![];
        }
        let a = v.Anonymous.Anonymous.Anonymous.parray;
        if a.is_null() || SafeArrayGetDim(a) != 1 || SafeArrayGetElemsize(a) > 4 {
            return vec![];
        }
        let (Ok(l), Ok(h)) = (SafeArrayGetLBound(a, 1), SafeArrayGetUBound(a, 1)) else {
            return vec![];
        };
        (l..=h)
            .take(1024)
            .filter_map(|i| {
                let mut n = 0u32;
                SafeArrayGetElement(a, &i, (&mut n as *mut u32).cast())
                    .ok()
                    .map(|_| n as u16)
            })
            .collect()
    }
}
fn connect() -> ComResult<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let empty = BSTR::default();
        let svc = locator.ConnectServer(
            &BSTR::from(r"ROOT\WMI"),
            &empty,
            &empty,
            &empty,
            WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
            &empty,
            None,
        )?;
        CoSetProxyBlanket(
            &svc,
            10,
            0,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(svc)
    }
}
fn query(
    s: &IWbemServices,
    class: &str,
    mut apply: impl FnMut(String, &IWbemClassObject),
) -> ComResult<()> {
    let sql = format!("SELECT * FROM {class} WHERE Active = TRUE");
    let rows = unsafe {
        s.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(sql.as_str()),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?
    };
    for _ in 0..256 {
        let mut set = [None];
        let mut count = 0;
        unsafe { rows.Next(1800, &mut set, &mut count) }.ok()?;
        let Some(o) = set[0].take() else { break };
        if let Some(instance) = text(&o, w!("InstanceName")) {
            apply(instance, &o)
        }
    }
    Ok(())
}
fn scan(s: &IWbemServices, ps: &mut Panels) {
    let _ = query(s, "WmiMonitorConnectionParams", |id, o| {
        panel(ps, &id).internal = matches!(
            get(o, w!("VideoOutputTechnology"))
                .as_ref()
                .and_then(number),
            Some(0x80000000 | 6 | 11 | 13)
        );
    });
    let _ = query(s, "WmiMonitorID", |id, o| {
        let name = wide(&array(o, w!("UserFriendlyName")));
        if !name.trim().is_empty() {
            panel(ps, &id).name = name.trim().to_owned();
        }
    });
    let _ = query(s, "WmiMonitorBrightness", |id, o| {
        let p = panel(ps, &id);
        p.instance = id;
        p.internal = true;
        p.value = get(o, w!("CurrentBrightness"))
            .as_ref()
            .and_then(number)
            .filter(|&n| n <= 100);
        p.levels = array(o, w!("Level"));
    });
    let _ = query(s, "WmiMonitorBrightnessMethods", |id, o| {
        let p = panel(ps, &id);
        if p.instance.eq_ignore_ascii_case(&id) {
            p.path = text(o, w!("__PATH")).unwrap_or_default();
        }
    });
}
fn write_wmi(s: &IWbemServices, path: &str, value: u8) -> ComResult<bool> {
    unsafe {
        let mut class = None;
        let flags = WBEM_FLAG_RETURN_WBEM_COMPLETE;
        s.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            flags,
            None,
            Some(&mut class),
            None,
        )?;
        let mut signature = None;
        let Some(o) = class else { return Ok(false) };
        o.GetMethod(w!("WmiSetBrightness"), 0, &mut signature, null_mut())?;
        let Some(sig) = signature else {
            return Ok(false);
        };
        let args = sig.SpawnInstance(0)?;
        args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        args.Put(w!("Brightness"), 0, &VARIANT::from(value), 0)?;
        let mut output = None;
        s.ExecMethod(
            &BSTR::from(path),
            &BSTR::from("WmiSetBrightness"),
            flags,
            None,
            &args,
            Some(&mut output),
            None,
        )?;
        let result = output.and_then(|o| get(&o, w!("ReturnValue")));
        Ok(result.as_ref().is_none_or(|v| {
            if v.Anonymous.Anonymous.vt == VT_BOOL {
                bool::try_from(v).unwrap_or(false)
            } else {
                number(v).is_none_or(|n| n == 0)
            }
        }))
    }
}
fn wide(v: &[u16]) -> String {
    String::from_utf16_lossy(&v[..v.iter().position(|&x| x == 0).unwrap_or(v.len())])
}
struct Physical(Vec<PHYSICAL_MONITOR>);
impl Drop for Physical {
    fn drop(&mut self) {
        unsafe {
            DestroyPhysicalMonitors(self.0.len() as u32, self.0.as_ptr());
        }
    }
}
unsafe extern "system" fn record(h: HMONITOR, _: HDC, _: *mut RECT, data: isize) -> i32 {
    (*(data as *mut Vec<HMONITOR>)).push(h);
    1
}
unsafe fn desktop(h: HMONITOR, ps: &mut Panels) -> Option<Physical> {
    let mut m = MONITORINFOEXW::default();
    m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(h, &mut m.monitorInfo) == 0 {
        return None;
    }
    let mut group = vec![];
    for i in 0..128 {
        let mut d = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        if EnumDisplayDevicesW(m.szDevice.as_ptr(), i, &mut d, 1) == 0 {
            break;
        }
        if d.StateFlags & 1 != 0 && d.DeviceID[0] != 0 {
            group.push(panel(ps, &wide(&d.DeviceID)).id.clone())
        }
    }
    if group.is_empty() {
        let dev = wide(&m.szDevice);
        let p = panel(ps, &dev);
        p.name = format!("显示器 {}", dev.trim_start_matches(r"\\.\DISPLAY"));
        group.push(p.id.clone());
    }
    for id in &group {
        ps.get_mut(id)?.primary = m.monitorInfo.dwFlags & 1 != 0;
    }
    if group.iter().all(|id| ps[id].internal) {
        return None;
    }
    let mut count = 0;
    if GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut count) == 0 || !(1..=256).contains(&count) {
        return None;
    }
    let mut list = vec![PHYSICAL_MONITOR::default(); count as usize];
    if GetPhysicalMonitorsFromHMONITOR(h, count, list.as_mut_ptr()) == 0 {
        return None;
    }
    let phys = Physical(list);
    for id in &group {
        let p = &ps[id];
        if p.internal {
            continue;
        }
        if count == 1 && group.len() == 1 {
            ps.get_mut(id)?.ddc = Some(phys.0[0].hPhysicalMonitor);
            continue;
        }
        if group
            .iter()
            .filter(|k| ps[*k].name.eq_ignore_ascii_case(&p.name))
            .count()
            != 1
        {
            continue;
        }
        let mut hits = phys.0.iter().filter(|d| {
            let desc = d.szPhysicalMonitorDescription;
            wide(&desc).eq_ignore_ascii_case(&p.name)
        });
        if let Some(d) = hits.next().filter(|_| hits.next().is_none()) {
            ps.get_mut(id)?.ddc = Some(d.hPhysicalMonitor)
        }
    }
    Some(phys)
}
fn percent(n: u32, min: u32, max: u32) -> Option<u32> {
    (min < max && (min..=max).contains(&n))
        .then(|| (100. * (n - min) as f64 / (max - min) as f64).round_ties_even() as u32)
}
impl Panel {
    fn external(&mut self) -> Option<u32> {
        unsafe {
            let h = self.ddc?;
            let mut raw = 0;
            let mut kind = 0;
            if !self.vcp && GetMonitorBrightness(h, &mut self.min, &mut raw, &mut self.max) != 0 {
                if let Some(n) = percent(raw, self.min, self.max) {
                    return Some(n);
                }
            }
            self.min = 0;
            if GetVCPFeatureAndVCPFeatureReply(h, 0x10, &mut kind, &mut raw, &mut self.max) == 0 {
                return None;
            }
            self.vcp = true;
            percent(raw, 0, self.max)
        }
    }
    fn writable(&self) -> bool {
        self.value.is_some()
            && if self.internal {
                !self.path.is_empty()
            } else {
                self.ddc.is_some()
            }
    }
    fn set(&mut self, mut target: u32, wmi: Option<&IWbemServices>) -> Option<&'static str> {
        if !self.writable() {
            return Some("not-writable");
        }
        if self.value == Some(target) {
            return None;
        }
        let accepted = if self.internal {
            if let Some(&n) = self
                .levels
                .iter()
                .filter(|n| **n <= 100)
                .min_by_key(|n| target.abs_diff(**n as u32))
            {
                target = n as u32
            }
            wmi.is_some_and(|s| write_wmi(s, &self.path, target as u8).unwrap_or(false))
        } else {
            unsafe {
                let h = self.ddc.unwrap();
                let raw = self.min
                    + ((self.max - self.min) as f64 * target as f64 / 100.).round_ties_even()
                        as u32;
                target = percent(raw, self.min, self.max).unwrap_or(target);
                (!self.vcp && SetMonitorBrightness(h, raw) != 0)
                    || ((self.vcp || self.min == 0) && SetVCPFeature(h, 0x10, raw) != 0)
            }
        };
        for ms in [90, 170, 300, 480] {
            thread::sleep(Duration::from_millis(ms));
            self.value = if self.internal {
                let mut v = None;
                if let Some(s) = wmi {
                    let _ = query(s, "WmiMonitorBrightness", |name, o| {
                        if name.eq_ignore_ascii_case(&self.instance) {
                            v = get(o, w!("CurrentBrightness")).as_ref().and_then(number)
                        }
                    });
                }
                v
            } else {
                self.external()
            };
            if self.value == Some(target) {
                return (!accepted).then_some("write-failed");
            }
        }
        Some(if !accepted {
            "write-failed"
        } else if self.value.is_none() {
            "readback-failed"
        } else {
            "readback-mismatch"
        })
    }
}
fn apply(panels: &mut [Panel], req: &Value, wmi: Option<&IWbemServices>) -> Option<&'static str> {
    let relative = req["action"] == "adjust";
    if req["action"] == "list" {
        return None;
    }
    if !relative && req["action"] != "set" {
        return Some("invalid-command");
    }
    let Some(p) = panels.iter_mut().find(|p| {
        if relative {
            p.primary
        } else {
            req["id"] == p.id
        }
    }) else {
        return Some("not-found");
    };
    let target = if relative {
        let Some(current) = p.value else {
            return Some("not-writable");
        };
        req["delta"]
            .as_i64()
            .filter(|&n| n != 0 && (-100..=100).contains(&n))
            .map(|n| (current as i64 + n).clamp(0, 100))
    } else {
        req["value"].as_i64().filter(|n| (0..=100).contains(n))
    };
    match target {
        Some(n) => p.set(n as u32, wmi),
        None => Some("invalid-value"),
    }
}
pub fn run(req: &Value) -> Value {
    let mut ps = Panels::new();
    let wmi = connect().ok();
    if let Some(s) = &wmi {
        scan(s, &mut ps);
    }
    let mut monitors = Vec::<HMONITOR>::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(record),
            (&mut monitors as *mut Vec<HMONITOR>) as isize,
        );
    }
    let _owners: Vec<_> = monitors
        .into_iter()
        .filter_map(|m| unsafe { desktop(m, &mut ps) })
        .collect();
    let mut panels: Vec<_> = ps.into_values().collect();
    panels.sort_by_key(|p| (!p.primary, p.name.clone()));
    for p in &mut panels {
        if !p.internal {
            p.value = p.external()
        }
    }
    let error = apply(&mut panels, req, wmi.as_ref());
    let items:Vec<_>=panels.iter().map(|p|json!({"id":p.id,"name":p.name,"primary":p.primary,"internal":p.internal,"value":p.value,"writable":p.writable(),"method":if p.internal{"WMI"}else{"DDC/CI"}})).collect();
    json!({"items":items,"error":error})
}
#[test]
fn monitor_mapping() {
    assert_eq!(
        normalize(r"\\?\DISPLAY#Foo#123#{bar}"),
        normalize(r"DISPLAY\FOO\123_0")
    );
    assert_eq!(percent(42, 42, 42), None);
    assert_eq!(percent(70, 20, 120), Some(50));
    let mut a = [Panel::default()];
    assert_eq!(
        apply(&mut a, &json!({"action":"adjust","delta":10}), None),
        Some("not-found")
    );
}
