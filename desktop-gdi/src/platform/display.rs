//! The display selection persisted by Electron is Chromium's decimal
//! DisplayInfo identifier, not a GDI display name. Keep that wire format.
//! Algorithm: chromium/ui/display/win/display_info.cc and
//! base/third_party/superfasthash. Notices in licenses/{Chromium,SuperFastHash}-BSD.txt.
use super::{text, Monitor};
use std::collections::HashMap;
use windows_sys::Win32::{Devices::Display::*, Foundation::ERROR_INSUFFICIENT_BUFFER};

// Paul Hsieh's SuperFastHash, for reproducing legacy display IDs only.
fn display_number(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut h = bytes.len() as u32;
    let word = |v: &[u8]| u16::from_le_bytes([v[0], v[1]]) as u32;
    let mut chunks = bytes.chunks_exact(4);
    for item in &mut chunks {
        h = h.wrapping_add(word(item));
        h ^= (h << 16) ^ (word(&item[2..]) << 11);
        h = h.wrapping_add(h >> 11);
    }
    let tail = chunks.remainder();
    match tail {
        [_, _, b] => {
            h = h.wrapping_add(word(tail));
            h ^= h << 16;
            h ^= (*b as i8 as u32) << 18;
            h = h.wrapping_add(h >> 11);
        }
        [_, _] => {
            h = h.wrapping_add(word(tail));
            h ^= h << 11;
            h = h.wrapping_add(h >> 17);
        }
        [b] => {
            h = h.wrapping_add(*b as i8 as u32);
            h ^= h << 10;
            h = h.wrapping_add(h >> 1);
        }
        _ => {}
    }
    for (x, y) in [(3, 5), (4, 17), (25, 6)] {
        h ^= h << x;
        h = h.wrapping_add(h >> y);
    }
    h.to_string()
}

fn active_paths() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    let mut result = Vec::new();
    // A display may be added between the two calls.
    for _ in 0..3 {
        let mut n = 0;
        let mut m = 0;
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n, &mut m) != 0
                || n == 0
                || n > 1024
                || m > 4096
            {
                break;
            }
            result.resize(n as usize, DISPLAYCONFIG_PATH_INFO::default());
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
            let code = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut n,
                result.as_mut_ptr(),
                &mut m,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            );
            if code == 0 {
                result.truncate(n as usize);
                return result;
            }
            if code != ERROR_INSUFFICIENT_BUFFER {
                break;
            }
        }
    }
    vec![]
}

pub(super) fn identify(displays: &mut [Monitor]) {
    let mut names = HashMap::new();
    for info in active_paths() {
        let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: info.sourceInfo.adapterId,
                id: info.sourceInfo.id,
            },
            ..Default::default()
        };
        if unsafe { DisplayConfigGetDeviceInfo(&mut src.header) } != 0 {
            continue;
        }
        let target = info.targetInfo;
        let mut dst = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                adapterId: target.adapterId,
                id: target.id,
            },
            ..Default::default()
        };
        let label = if unsafe { DisplayConfigGetDeviceInfo(&mut dst.header) } == 0 {
            text(&dst.monitorFriendlyDeviceName)
        } else {
            String::new()
        };
        let source = text(&src.viewGdiDeviceName);
        let key = format!(
            "{}/{}/{}",
            target.adapterId.LowPart, target.adapterId.HighPart, target.id
        );
        names.entry(source).or_insert((key, label));
    }
    for (i, screen) in displays.iter_mut().enumerate() {
        if let Some((key, label)) = names.get(&screen.id) {
            screen.id = display_number(key);
            if !label.is_empty() {
                screen.name = label.clone();
            }
        } else {
            screen.id = display_number(&screen.id);
        }
        screen.name = format!("{} · {}", i + 1, screen.name);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn monitor_identifiers() {
        let monitors = crate::platform::monitors();
        let ids: Vec<_> = monitors.iter().map(|s| s.id.clone()).collect();
        assert!(ids.iter().all(|id| id.parse::<u32>().is_ok()));
        // Optional cross-host check from the reference driver's timing.json.
        // Monitor order can differ, but saved IDs must address the same set.
        if let Some(path) = std::env::var_os("LUMA_REFERENCE_DISPLAYS") {
            let data = std::fs::read(path).expect("cannot read reference benchmark");
            let reference: serde_json::Value = serde_json::from_slice(&data).unwrap();
            let mut expected: Vec<String> =
                serde_json::from_value(reference["displays"].clone()).unwrap();
            let mut actual = ids;
            actual.sort();
            expected.sort();
            assert!(
                !actual.is_empty() && actual == expected,
                "monitor ID mismatch with v0.17.5"
            );
        }
    }
}
