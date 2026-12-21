use serde_json::{json, Map, Value};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::atomic::{AtomicI32, Ordering},
    thread,
    time::Duration,
};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::LocalFree,
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Power::*,
        },
    },
};

const GROUP: GUID = GUID::from_u128(0xde830923_a562_41af_a086_e3a2c6bad2da);
const THRESHOLD: GUID = GUID::from_u128(0xe69653ca_cf7f_4f05_aa73_cb833fa90ad4);
const EFF: u128 = 0x961cc777_2547_4f9d_8174_7d86181b8a7a;
const PERF: u128 = 0xded574b5_45a0_4f42_8737_46345c09c238;
const BETTER: u128 = 0x3af9b8d9_7c97_431d_ad78_34a8bfea439f;
const LABELS: [&str; 7] = [
    "节电模式",
    "更长的续航时间",
    "平衡",
    "更好的性能",
    "最佳性能",
    "游戏模式",
    "混合现实",
];
fn bits(id: GUID) -> u128 {
    ((id.data1 as u128) << 96)
        | ((id.data2 as u128) << 80)
        | ((id.data3 as u128) << 64)
        | u64::from_be_bytes(id.data4) as u128
}
fn key(id: GUID) -> String {
    format!("{:?}", windows::core::GUID::from_u128(bits(id))).to_ascii_lowercase()
}

// Optional on older Windows. Never make the entire shell depend on an optional import.
unsafe fn proc(name: &'static std::ffi::CStr) -> windows_sys::Win32::Foundation::FARPROC {
    GetProcAddress(
        GetModuleHandleW(windows_sys::core::w!("powrprof.dll")),
        name.as_ptr().cast(),
    )
}
static CURRENT: AtomicI32 = AtomicI32::new(-1);
unsafe extern "system" fn changed(mode: i32, _: *mut c_void) {
    CURRENT.store(mode, Ordering::Release)
}
pub struct Subscription(*mut c_void);
impl Subscription {
    pub fn new() -> Self {
        unsafe {
            type Register = unsafe extern "system" fn(
                u32,
                unsafe extern "system" fn(i32, *mut c_void),
                *mut c_void,
                *mut *mut c_void,
            ) -> i32;
            let mut handle = null_mut();
            CURRENT.store(-1, Ordering::Release);
            if let (Some(f), Some(_)) = (
                proc(c"PowerRegisterForEffectivePowerModeNotifications"),
                proc(c"PowerUnregisterFromEffectivePowerModeNotifications"),
            ) {
                let register: Register = std::mem::transmute(f);
                for version in [2, 1] {
                    if register(version, changed, null_mut(), &mut handle) >= 0 {
                        for _ in 0..50 {
                            if CURRENT.load(Ordering::Acquire) >= 0 {
                                break;
                            }
                            thread::sleep(Duration::from_millis(10));
                        }
                        return Self(handle);
                    }
                }
            }
            Self(null_mut())
        }
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                if let Some(f) = proc(c"PowerUnregisterFromEffectivePowerModeNotifications") {
                    let unregister: unsafe extern "system" fn(*mut c_void) -> i32 =
                        std::mem::transmute(f);
                    unregister(self.0);
                }
            }
        }
    }
}
fn overlay(f: &'static std::ffi::CStr, id: &mut GUID) -> bool {
    unsafe {
        let Some(p) = proc(f) else { return false };
        let call: unsafe extern "system" fn(*mut GUID) -> u32 = std::mem::transmute(p);
        call(id) == 0
    }
}
fn scheme() -> GUID {
    unsafe {
        let mut ptr = null_mut();
        if PowerGetActiveScheme(null_mut(), &mut ptr) != 0 || ptr.is_null() {
            return GUID::default();
        }
        let id = *ptr;
        LocalFree(ptr.cast());
        id
    }
}
fn name(id: &GUID) -> String {
    unsafe {
        let mut len = 0;
        PowerReadFriendlyName(null_mut(), id, null(), null(), null_mut(), &mut len);
        if (2..=65536).contains(&len) {
            let mut b = vec![0u16; len.div_ceil(2) as usize];
            if PowerReadFriendlyName(
                null_mut(),
                id,
                null(),
                null(),
                b.as_mut_ptr().cast(),
                &mut len,
            ) == 0
            {
                let n = b.iter().position(|&x| x == 0).unwrap_or(b.len());
                let s = String::from_utf16_lossy(&b[..n]);
                if !s.trim().is_empty() {
                    return s;
                }
            }
        }
        "未知".into()
    }
}
fn plans() -> Map<String, Value> {
    let mut m = Map::new();
    for i in 0..256 {
        let mut id = GUID::default();
        let mut size = 16;
        if unsafe {
            PowerEnumerate(
                null_mut(),
                null(),
                null(),
                16,
                i,
                (&mut id as *mut GUID).cast(),
                &mut size,
            )
        } != 0
            || size != 16
        {
            break;
        }
        m.insert(key(id), json!(name(&id)));
    }
    m
}
fn mode_id(id: Option<u128>) -> i32 {
    match id {
        Some(EFF) => 1,
        Some(BETTER) => 3,
        Some(PERF) => 4,
        _ => -1,
    }
}
fn read() -> (GUID, Value) {
    let mut p = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut p) } != 0;
    let battery = ok && p.BatteryFlag != 128;
    let saver = ok && p.SystemStatusFlag == 1;
    let mut id = GUID::default();
    let actual = overlay(c"PowerGetActualOverlayScheme", &mut id).then(|| bits(id));
    let effective = overlay(c"PowerGetEffectiveOverlayScheme", &mut id).then(|| bits(id));
    let profile = match actual {
        Some(0 | BETTER) => Some("balanced"),
        Some(EFF) => Some("efficiency"),
        Some(PERF) => Some("performance"),
        _ => None,
    };
    let mode = CURRENT.load(Ordering::Acquire);
    let (eff, act) = (mode_id(effective), mode_id(actual));
    let (mode, source) = if (0..7).contains(&mode) {
        (
            mode,
            if mode == eff || mode == act {
                "系统有效模式与电源滑块"
            } else {
                "系统有效电源模式"
            },
        )
    } else if saver {
        (0, "系统节电状态")
    } else if eff >= 0 {
        (eff, "系统生效的电源滑块")
    } else if act >= 0 {
        (act, "系统电源滑块")
    } else {
        (-1, "系统未提供工作模式")
    };
    let active = scheme();
    let mut threshold = 0;
    let readable = battery
        && bits(active) != 0
        && unsafe {
            PowerReadDCValueIndex(null_mut(), &active, &GROUP, &THRESHOLD, &mut threshold)
        } == 0
        && threshold <= 100;
    let ac = (ok && p.ACLineStatus <= 1).then_some(p.ACLineStatus == 1);
    let mut data = json!({"schemeId":key(active),"plans":plans(),"scheme":name(&active),"mode":LABELS.get(mode as usize).unwrap_or(&"未知"),"source":source,
        "profile":profile,"threshold":readable.then_some(threshold),"ac":ac,"saver":ok.then_some(saver),
        "percent":(battery&&p.BatteryLifePercent<=100).then_some(p.BatteryLifePercent),
        "minutes":(battery&&ac==Some(false)&&p.BatteryLifeTime!=u32::MAX).then_some(p.BatteryLifeTime.div_ceil(60))});
    if ac.is_none() {
        data["error"] = json!("无法确定当前供电来源")
    }
    (active, data)
}
fn apply(active: GUID, state: &Value, req: &Value) -> Option<(&'static str, bool)> {
    let id = req["id"].as_str()?;
    unsafe {
        match req["action"].as_str()? {
            "mode" if state["profile"].is_string() && state["saver"] != true => {
                let mut target = GUID::from_u128(match id {
                    "efficiency" => EFF,
                    "performance" => PERF,
                    "balanced" => 0,
                    _ => return None,
                });
                Some((
                    "profile",
                    overlay(c"PowerSetActiveOverlayScheme", &mut target),
                ))
            }
            "scheme" if state["plans"].get(id).is_some() => {
                let target = GUID::from_u128(u128::from_str_radix(&id.replace('-', ""), 16).ok()?);
                Some(("schemeId", PowerSetActiveScheme(null_mut(), &target) == 0))
            }
            "threshold" if state["threshold"].is_number() => {
                let n = id.parse::<u32>().ok().filter(|n| *n <= 100)?;
                Some((
                    "threshold",
                    PowerWriteDCValueIndex(null_mut(), &active, &GROUP, &THRESHOLD, n) == 0
                        && bits(scheme()) == bits(active)
                        && PowerSetActiveScheme(null_mut(), &active) == 0,
                ))
            }
            _ => None,
        }
    }
}
pub fn run(req: &Value) -> Value {
    let (active, mut v) = read();
    if req["action"] == "list" {
        return v;
    }
    if bits(active) == 0 || v["schemeId"] != req["scheme"] {
        v["error"] = json!("电源计划已变化，请重试。");
        return v;
    }
    let Some((field, ok)) = apply(active, &v, req) else {
        v["error"] = json!("当前电源状态不支持此操作。");
        return v;
    };
    for _ in 0..5 {
        if ok {
            thread::sleep(Duration::from_millis(120))
        }
        v = read().1;
        if !ok {
            break;
        }
        if v[field] == req["id"]
            || v[field].as_u64().is_some_and(|n| {
                req["id"].as_str().and_then(|id| id.parse::<u64>().ok()) == Some(n)
            })
        {
            return v;
        }
    }
    v["error"] = json!("Windows 未确认更改，已显示实际电源设置。");
    v
}
#[test]
fn plan_keys_are_stable() {
    assert_eq!(key(GROUP), "de830923-a562-41af-a086-e3a2c6bad2da");
    assert_eq!(mode_id(Some(0)), -1);
}
