//! Read only the per-device battery values already held by Windows. No
//! connection, radio inquiry or GATT subscription is required.
use super::Device;
use crate::platform::wide;
use serde_json::json;
use windows_sys::{
    core::GUID,
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::DEVPROP_TYPE_BYTE},
        Foundation::DEVPROPKEY,
    },
};

const LEVEL: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

fn level(node: u32) -> Option<u8> {
    let (mut kind, mut size, mut value) = (0, 1, 0);
    let status =
        unsafe { CM_Get_DevNode_PropertyW(node, &LEVEL, &mut kind, &mut value, &mut size, 0) };
    (status == CR_SUCCESS && kind == DEVPROP_TYPE_BYTE && size == 1 && value <= 100)
        .then_some(value)
}

// Parse only the instance-specific suffix. A service UUID can also contain a
// 12-hex-digit tail. Never bind to it, a partial address or a friendly name.
fn address(id: &str) -> Option<u64> {
    let (_, suffix) = id.rsplit_once('\\')?;
    let mut parts = suffix
        .split(|c: char| !c.is_ascii_hexdigit())
        .filter(|s| s.len() == 12);
    let addr = u64::from_str_radix(parts.next()?, 16).ok()?;
    (parts.next().is_none() && addr != 0).then_some(addr)
}

fn component(label: &str) -> Option<&'static str> {
    let name = label.to_ascii_lowercase();
    let labels = [
        ("left", ["left earbud", "left bud", "左耳"]),
        ("right", ["right earbud", "right bud", "右耳"]),
        ("case", ["charging case", "充电盒", "充电仓"]),
    ];
    let mut found = labels
        .iter()
        .filter(|(_, names)| names.iter().any(|s| name.contains(s)));
    let key = found.next()?.0;
    found.next().is_none().then_some(key)
}
fn battery_component(node: u32) -> Option<&'static str> {
    use windows_sys::Win32::Devices::Properties::{
        DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_FriendlyName, DEVPROP_TYPE_STRING,
    };
    for key in [
        DEVPKEY_Device_FriendlyName,
        DEVPKEY_Device_BusReportedDeviceDesc,
    ] {
        let (mut kind, mut size, mut text) = (0, 512, [0u16; 256]);
        let status = unsafe {
            CM_Get_DevNode_PropertyW(
                node,
                &key,
                &mut kind,
                text.as_mut_ptr().cast(),
                &mut size,
                0,
            )
        };
        if status == CR_SUCCESS && kind == DEVPROP_TYPE_STRING {
            if let Some(key) = component(&crate::platform::text(&text)) {
                return Some(key);
            }
        }
    }
    None
}
pub(super) fn attach(devices: &mut [Device]) {
    let wanted = |d: &Device| {
        d.row["connected"] == true
            && d.address.is_some()
            && (d.row["battery"].is_null()
                || crate::model::bluetooth::detect(&d.row) == "headphones"
                || d.row["kind"] == "audio")
    };
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    for enumerator in ["BTHENUM", "BTHLE", "BTHLEDEVICE", "BTHHFENUM"] {
        if !devices.iter().any(wanted) {
            return;
        }
        let filter = wide(enumerator);
        let mut count = 0;
        if unsafe { CM_Get_Device_ID_List_SizeW(&mut count, filter.as_ptr(), flags) } != CR_SUCCESS
            || !(2..=262144).contains(&count)
        {
            continue;
        }
        let mut ids = vec![0u16; count as usize];
        if unsafe { CM_Get_Device_ID_ListW(filter.as_ptr(), ids.as_mut_ptr(), count, flags) }
            != CR_SUCCESS
        {
            continue;
        }
        for id in ids.split_inclusive(|v| *v == 0) {
            if id.len() <= 1 || id.last() != Some(&0) {
                break;
            }
            let Some(addr) = address(&String::from_utf16_lossy(&id[..id.len() - 1])) else {
                continue;
            };
            let Some(device) = devices
                .iter_mut()
                .find(|d| wanted(d) && d.address == Some(addr))
            else {
                continue;
            };
            let mut node = 0;
            if unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) }
                == CR_SUCCESS
            {
                if let Some(percent) = level(node) {
                    if let Some(key) = battery_component(node) {
                        device.row["levels"][key] = json!(percent);
                    } else if device.row["battery"].is_null() {
                        device.row["battery"] = json!(percent);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_explicit_component_label() {
        assert_eq!(component("Left Earbud"), Some("left"));
        assert_eq!(component("耳机 充电仓"), Some("case"));
        assert_eq!(component("left earbud / right earbud"), None);
        assert_eq!(component("Headphones"), None);
    }
    #[test]
    fn matches_only_device_address_not_uuid_or_similar_name() {
        assert_eq!(
            address(
                r"BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}\9&fff&0&AABBcc112233_C00000000"
            ),
            Some(0xaabbcc112233)
        );
        assert_eq!(
            address(r"BTHLE\DEV_AABBCC112233\9&123&0&AABBCC112233"),
            Some(0xaabbcc112233)
        );
        assert_eq!(
            address(r"BTHENUM\{0000111E-0000-1000-8000-00805f9b34fb}\9&0&FF1122_C00000000"),
            None
        );
        assert_eq!(address(r"BTHLE\X\0&000000000000"), None);
        assert_eq!(address(r"BTHLE\X\0&112233445566_778899AABBCC"), None);
    }
}
