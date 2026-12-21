//! Native WLAN. SSIDs are opaque byte strings. Manual joins use a temporary
//! Windows profile; credentials never go into a file, a notification or a log.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::GUID,
    Win32::{Foundation::HANDLE, Globalization::MultiByteToWideChar, NetworkManagement::WiFi::*},
};
type Result<T> = std::result::Result<T, String>;
struct Client(HANDLE);
impl Drop for Client {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, null());
        }
    }
}
struct Rows(*mut std::ffi::c_void);
impl Drop for Rows {
    fn drop(&mut self) {
        unsafe {
            WlanFreeMemory(self.0);
        }
    }
}
fn check(n: u32) -> Result<()> {
    Err(match n {
        0 => return Ok(()),
        5 => "access-denied",
        1062 => "service-stopped",
        1168 => "not-found",
        0x80342002 => "radio-off",
        _ => return Err(format!("wlan-{n}")),
    }
    .into())
}
fn guid(g: GUID) -> String {
    format!(
        "{:08x}{:04x}{:04x}{:016x}",
        g.data1,
        g.data2,
        g.data3,
        u64::from_be_bytes(g.data4)
    )
}
fn adapters(c: &Client) -> Result<Vec<WLAN_INTERFACE_INFO>> {
    unsafe {
        let mut ptr = null_mut();
        check(WlanEnumInterfaces(c.0, null(), &mut ptr))?;
        if ptr.is_null() {
            return Err("no-adapter".into());
        }
        let _free = Rows(ptr.cast());
        let n = (*ptr).dwNumberOfItems;
        if n == 0 || n > 4096 {
            return Err("no-adapter".into());
        }
        Ok(
            std::slice::from_raw_parts(std::ptr::addr_of!((*ptr).InterfaceInfo).cast(), n as usize)
                .to_vec(),
        )
    }
}
fn title(b: &[u8]) -> String {
    let s = match std::str::from_utf8(b) {
        Ok(x) => x.to_owned(),
        Err(_) => {
            let mut v = [0u16; 64];
            let n = unsafe {
                MultiByteToWideChar(936, 0, b.as_ptr(), b.len() as i32, v.as_mut_ptr(), 64)
            };
            String::from_utf16_lossy(&v[..n.max(0) as usize])
        }
    };
    s.chars()
        .map(|c| if c.is_control() { '�' } else { c })
        .collect()
}
struct Network {
    adapter: GUID,
    ssid: String,
    auth: i32,
    cipher: u32,
    profile: Vec<u16>,
    data: Value,
}
fn describe(adapter: GUID, n: &WLAN_AVAILABLE_NETWORK) -> Option<Network> {
    let bytes = n.dot11Ssid.ucSSID.get(..n.dot11Ssid.uSSIDLength as usize)?;
    if n.dot11BssType != 1 || bytes.is_empty() {
        return None;
    }
    let ssid = bytes.iter().map(|b| format!("{b:02X}")).collect::<String>();
    let auth = n.dot11DefaultAuthAlgorithm;
    let cipher = n.dot11DefaultCipherAlgorithm as u32;
    let key = format!(
        "{}:{ssid}:{auth}:{cipher}:{}",
        guid(adapter),
        n.bSecurityEnabled
    );
    let id = format!("{:X}", Sha256::digest(key.as_bytes()));
    let profile = n
        .strProfileName
        .iter()
        .copied()
        .take_while(|&c| c != 0)
        .collect::<Vec<_>>();
    let saved = n.dwFlags & 2 != 0 && !profile.is_empty();
    let secure = n.bSecurityEnabled != 0;
    let allowed = if secure {
        matches!(auth, 4 | 7 | 9) && (cipher == 4 || cipher == 2 && auth != 9)
    } else {
        auth == 1 && cipher == 0
    };
    let unsupported = n.bNetworkConnectable == 0 || !saved && !allowed;
    let security = match auth {
        1 if secure => "WEP",
        1 => "Open",
        3 => "WPA-Enterprise",
        4 => "WPA-Personal",
        6 => "WPA2-Enterprise",
        7 => "WPA2-Personal",
        8 | 11 => "WPA3-Enterprise",
        9 => "WPA3-Personal",
        10 => "OWE",
        _ => "Other",
    };
    let data = json!({"id":id,"name":title(bytes),"security":security,"signal":n.wlanSignalQuality.min(100),"saved":saved,
        "connected":n.dwFlags&1!=0,"unsupported":unsupported,"secure":secure,"needsPassword":!saved&&!unsupported&&secure});
    Some(Network {
        adapter,
        ssid,
        profile,
        cipher,
        auth,
        data,
    })
}
fn list(c: &Client, ifs: &[WLAN_INTERFACE_INFO]) -> Result<Vec<Network>> {
    let mut out = vec![];
    let mut ok = false;
    let mut last = 1168;
    for a in ifs {
        unsafe {
            let mut p = null_mut();
            last = WlanGetAvailableNetworkList(c.0, &a.InterfaceGuid, 0, null(), &mut p);
            if last != 0 || p.is_null() {
                continue;
            }
            let _free = Rows(p.cast());
            let size = (*p).dwNumberOfItems;
            if size > 65536 {
                continue;
            }
            ok = true;
            let rows =
                std::slice::from_raw_parts(std::ptr::addr_of!((*p).Network).cast(), size as usize);
            out.extend(rows.iter().filter_map(|n| describe(a.InterfaceGuid, n)));
        }
    }
    if !ok {
        check(last)?
    }
    out.sort_by_key(|n| {
        (
            n.data["connected"] != true,
            n.data["saved"] != true,
            std::cmp::Reverse(n.data["signal"].as_u64()),
        )
    });
    let mut ids = HashSet::new();
    out.retain(|n| ids.insert(n.data["id"].to_string()));
    Ok(out)
}
// A callback may arrive late during device removal. Pass a token, never a
// pointer to a worker stack. Retiring the token makes a late callback inert.
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    LazyLock, Mutex,
};
type Replies = std::collections::HashMap<usize, mpsc::SyncSender<String>>;
static SCANS: LazyLock<Mutex<Replies>> = LazyLock::new(Default::default);
static TOKEN: AtomicUsize = AtomicUsize::new(1);
struct Scan(usize);
impl Drop for Scan {
    fn drop(&mut self) {
        if let Ok(mut m) = SCANS.lock() {
            m.remove(&self.0);
        }
    }
}
unsafe extern "system" fn scanned(e: *mut L2_NOTIFICATION_DATA, p: *mut std::ffi::c_void) {
    if !e.is_null()
        && !p.is_null()
        && (*e).NotificationSource == WLAN_NOTIFICATION_SOURCE_ACM
        && matches!((*e).NotificationCode, 7 | 8)
    {
        if let Ok(m) = SCANS.lock() {
            if let Some(tx) = m.get(&(p as usize)) {
                let _ = tx.try_send(guid((*e).InterfaceGuid));
            }
        }
    }
}
fn scan(c: &Client, ifs: &[WLAN_INTERFACE_INFO]) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel::<String>(ifs.len() * 2);
    let mut prev = 0;
    let token = Scan(TOKEN.fetch_add(1, Ordering::Relaxed));
    SCANS
        .lock()
        .map_err(|_| "operation-failed")?
        .insert(token.0, tx);
    unsafe {
        check(WlanRegisterNotification(
            c.0,
            WLAN_NOTIFICATION_SOURCE_ACM,
            0,
            Some(scanned),
            token.0 as *const _,
            null(),
            &mut prev,
        ))?
    }
    let mut pending = HashSet::new();
    let mut err = 0;
    for a in ifs {
        let v = unsafe { WlanScan(c.0, &a.InterfaceGuid, null(), null(), null()) };
        if v == 0 {
            pending.insert(guid(a.InterfaceGuid));
        } else {
            err = v
        }
    }
    let none = pending.is_empty();
    let end = Instant::now() + Duration::from_secs(4);
    while !pending.is_empty() {
        let Ok(id) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) else {
            break;
        };
        pending.remove(&id);
    }
    unsafe {
        WlanRegisterNotification(c.0, 0, 0, None, null(), null(), &mut prev);
    }
    if none {
        check(err)?
    }
    Ok(())
}
fn temporary(n: &Network, password: &str) -> Result<String> {
    let (mut auth, mut cipher, mut shared) = ("open", "none", String::new());
    if n.data["needsPassword"] == true {
        let length = password.encode_utf16().count();
        if length == 0 {
            return Err("password-required".into());
        }
        let hex = length == 64 && password.bytes().all(|b| b.is_ascii_hexdigit()) && n.auth != 9;
        if !hex
            && (!(8..=63).contains(&length)
                || password
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')))
        {
            return Err("invalid-password".into());
        }
        auth = match n.auth {
            9 => "WPA3SAE",
            7 => "WPA2PSK",
            _ => "WPAPSK",
        };
        cipher = if n.cipher == 2 { "TKIP" } else { "AES" };
        let kind = if hex { "networkKey" } else { "passPhrase" };
        let value = password
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;");
        shared=format!("<sharedKey><keyType>{kind}</keyType><protected>false</protected><keyMaterial>{value}</keyMaterial></sharedKey>");
    }
    let key = &n.data["id"].as_str().ok_or("not-found")?[..16];
    let raw = &n.ssid;
    Ok(format!(
        r#"<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>Luma-{key}</name><SSIDConfig><SSID><hex>{raw}</hex></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>manual</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX></authEncryption>{shared}</security></MSM></WLANProfile>"#
    ))
}
fn connect(c: &Client, n: &Network, password: &str) -> Result<()> {
    if n.data["unsupported"] == true {
        return Err("unsupported".into());
    }
    let saved = n.data["saved"] == true;
    let mut profile = if saved {
        n.profile.clone()
    } else {
        temporary(n, password)?.encode_utf16().collect()
    };
    profile.push(0);
    let args = WLAN_CONNECTION_PARAMETERS {
        wlanConnectionMode: if saved { 0 } else { 1 },
        strProfile: profile.as_ptr(),
        dot11BssType: 1,
        ..Default::default()
    };
    let code = unsafe { WlanConnect(c.0, &n.adapter, &args, null()) };
    for ch in &mut profile {
        unsafe { std::ptr::write_volatile(ch, 0) }
    }
    check(code)
}
fn request(req: &Value) -> Result<Vec<Network>> {
    let mut h = null_mut();
    let mut version = 0;
    check(unsafe { WlanOpenHandle(2, null(), &mut version, &mut h) })?;
    let c = Client(h);
    let ifs = adapters(&c)?;
    if req["action"] == "scan" {
        scan(&c, &ifs)?
    }
    let items = list(&c, &ifs)?;
    let join = match req["action"].as_str() {
        Some("list" | "scan") => return Ok(items),
        Some("connect") => true,
        Some("disconnect") => false,
        _ => return Err("invalid-command".into()),
    };
    let n = items
        .iter()
        .find(|n| n.data["id"] == req["id"])
        .ok_or("not-found")?;
    if join {
        if n.data["connected"] == true {
            return Ok(items);
        }
        connect(&c, n, req["password"].as_str().unwrap_or(""))?;
    } else {
        if n.data["connected"] != true {
            return Err("not-connected".into());
        }
        check(unsafe { WlanDisconnect(c.0, &n.adapter, null()) })?;
    }
    let start = Instant::now();
    while start.elapsed().as_millis() < 15000 {
        thread::sleep(Duration::from_millis(350));
        let adapters = adapters(&c)?;
        let now = list(&c, &adapters)?;
        let done = if join {
            now.iter()
                .any(|v| v.data["id"] == n.data["id"] && v.data["connected"] == true)
        } else {
            adapters
                .iter()
                .any(|a| guid(a.InterfaceGuid) == guid(n.adapter) && a.isState == 4)
                && !now
                    .iter()
                    .any(|v| guid(v.adapter) == guid(n.adapter) && v.data["connected"] == true)
        };
        if done {
            return Ok(now);
        }
    }
    Err(if join {
        "connect-timeout"
    } else {
        "disconnect-timeout"
    }
    .into())
}
pub fn run(req: &Value) -> Value {
    match request(req) {
        Ok(items) => json!({"items":items.into_iter().map(|v|v.data).collect::<Vec<_>>()}),
        Err(e) => json!({"items":[],"error":e}),
    }
}
#[test]
fn validates_network_identity() {
    let mut n = WLAN_AVAILABLE_NETWORK {
        dot11BssType: 1,
        bNetworkConnectable: 1,
        bSecurityEnabled: 1,
        dot11DefaultAuthAlgorithm: 7,
        dot11DefaultCipherAlgorithm: 4,
        ..Default::default()
    };
    n.dot11Ssid.uSSIDLength = 33;
    assert!(describe(GUID::default(), &n).is_none());
    n.dot11Ssid.uSSIDLength = 3;
    n.dot11Ssid.ucSSID[..3].copy_from_slice(b"a&b");
    let row = describe(GUID::default(), &n).unwrap();
    assert_eq!(row.data["needsPassword"], true);
    assert!(temporary(&row, "short").is_err());
    let xml = temporary(&row, "test&<>123").unwrap();
    assert!(xml.contains("test&amp;&lt;&gt;123"));
    assert!(xml.contains("<hex>612662</hex>"));
}
