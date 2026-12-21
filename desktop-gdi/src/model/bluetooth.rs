//! Device hints affect presentation only. They never identify a pairing target.
use super::Config;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const CHOICES: [(&str, &str); 9] = [
    ("headphones", "耳机"),
    ("mouse", "鼠标"),
    ("keyboard", "键盘"),
    ("speaker", "音箱"),
    ("gamepad", "手柄"),
    ("phone", "手机"),
    ("computer", "电脑"),
    ("watch", "手表"),
    ("bluetooth", "通用"),
];

pub fn valid(icon: &str) -> bool {
    CHOICES.iter().any(|(key, _)| *key == icon)
}

// Bluetooth SIG Class of Device: major class and its six minor bits.
// Keep ambiguous audio/video and combination HID classes for name fallback.
pub fn classic(class: u32) -> Option<&'static str> {
    let minor = (class >> 2) & 63;
    match ((class >> 8) & 31, minor) {
        (1, _) => Some("computer"),
        (2, _) => Some("phone"),
        (4, 1 | 2 | 6) => Some("headphones"),
        (4, 5 | 8 | 10) => Some("speaker"),
        (5, 1 | 2) => Some("gamepad"),
        (5, 16..=31) => Some("keyboard"),
        (5, 32..=47) => Some("mouse"),
        (7, 1) => Some("watch"),
        _ => None,
    }
}

// GAP Appearance, including LE Audio wearables and HID subcategories.
pub fn appearance(value: u16) -> Option<&'static str> {
    match value {
        0x40..=0x7f => Some("phone"),
        0x80..=0xbf => Some("computer"),
        0xc0..=0xff => Some("watch"),
        0x3c1 => Some("keyboard"),
        0x3c2 => Some("mouse"),
        0x3c3 | 0x3c4 => Some("gamepad"),
        0x841..=0x846 => Some("speaker"),
        0x940..=0x946 => Some("headphones"),
        _ => None,
    }
}

pub fn detect(item: &Value) -> &'static str {
    if let Some((key, _)) = CHOICES.iter().find(|(key, _)| item["deviceIcon"] == *key) {
        return key;
    }
    let n = item["name"].as_str().unwrap_or_default().to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| n.contains(word));
    if has(&[
        "耳机",
        "耳麦",
        "耳塞",
        "buds",
        "airpods",
        "freeclip",
        "headphone",
        "headset",
        "earphone",
        "wh-1000",
        "wf-1000",
    ]) {
        "headphones"
    } else if has(&[
        "鼠标",
        "mouse",
        "trackball",
        "mx master",
        "mx anywhere",
        "mx vertical",
        "m650",
        "pebble m",
    ]) {
        "mouse"
    } else if has(&["键盘", "keyboard", "keychron", "mx keys", "k380", "gk300"]) {
        "keyboard"
    } else if has(&[
        "音箱",
        "音响",
        "扬声器",
        "speaker",
        "soundbar",
        "homepod",
        "jbl flip",
        "jbl charge",
    ]) {
        "speaker"
    } else if has(&[
        "手柄",
        "摇杆",
        "gamepad",
        "joystick",
        "dualsense",
        "dualshock",
        "controller",
        "joy-con",
        "8bitdo",
    ]) {
        "gamepad"
    } else if has(&["手表", "手环", "watch", "smart band", "mi band"]) {
        "watch"
    } else if has(&[
        "电脑",
        "笔记本",
        "laptop",
        "macbook",
        "desktop-",
        "thinkpad",
        "ipad",
    ]) {
        "computer"
    } else if has(&[
        "手机", "iphone", "pixel ", "galaxy s", "galaxy z", "mate ", "nova ",
    ]) || ["xiaomi ", "redmi ", "honor "].iter().any(|p| {
        n.split_once(p)
            .is_some_and(|(_, s)| s.starts_with(|c: char| c.is_ascii_digit()))
    }) {
        "phone"
    } else {
        match item["kind"].as_str() {
            Some("audio") => "headphones",
            Some("phone") => "phone",
            Some("computer") => "computer",
            _ => "bluetooth",
        }
    }
}

// Store only explicit choices, outside shared preferences. Keep names and
// Windows device addresses out of the saved map and unrelated UI messages.
fn key(id: &str) -> String {
    format!("{:x}", Sha256::digest(id.as_bytes()))
}
const FIELD: &str = "bluetoothIcons";
impl Config {
    pub fn bluetooth_icon(&self, id: &str) -> Option<&str> {
        self.extra
            .get(FIELD)?
            .get(key(id))?
            .as_str()
            .filter(|k| valid(k))
    }
    pub fn set_bluetooth_icon(&mut self, id: &str, icon: &str) {
        if id.is_empty() || id.len() > 1024 {
            return;
        }
        if icon == "auto" {
            if let Some(map) = self.extra.get_mut(FIELD).and_then(Value::as_object_mut) {
                map.remove(&key(id));
                if map.is_empty() {
                    self.extra.remove(FIELD);
                }
            }
        } else if valid(icon) {
            let choices = self.extra.entry(FIELD.into()).or_insert_with(|| json!({}));
            if !choices.is_object() {
                *choices = json!({});
            }
            choices[key(id)] = json!(icon);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_classes_before_names_and_no_false_hid_default() {
        for (class, expected) in [
            (0x0540, "keyboard"),
            (0x0580, "mouse"),
            (0x0508, "gamepad"),
            (0x240418, "headphones"),
            (0x0414, "speaker"),
            (0x0704, "watch"),
            (0x020c, "phone"),
            (0x010c, "computer"),
        ] {
            assert_eq!(classic(class), Some(expected));
        }
        assert_eq!(classic(0x05c0), None);
        for (value, expected) in [
            (0x3c1, "keyboard"),
            (0x3c2, "mouse"),
            (0x3c4, "gamepad"),
            (0x942, "headphones"),
            (0x843, "speaker"),
            (0xc1, "watch"),
            (0x40, "phone"),
            (0x83, "computer"),
        ] {
            assert_eq!(appearance(value), Some(expected));
        }
        assert_eq!(
            detect(&json!({"deviceIcon":"mouse","name":"Keyboard"})),
            "mouse"
        );
        assert_eq!(detect(&json!({"kind":"input","name":"HID"})), "bluetooth");
        for (name, icon) in [
            ("BT5.2 Mouse", "mouse"),
            ("无线键盘", "keyboard"),
            ("耳麦", "headphones"),
            ("Xiaomi Buds 6", "headphones"),
            ("小米音箱", "speaker"),
            ("Xbox Wireless Controller", "gamepad"),
            ("Mi Band 8", "watch"),
            ("Xiaomi 14", "phone"),
            ("iPhone", "phone"),
            ("WH-1000XM5", "headphones"),
        ] {
            assert_eq!(detect(&json!({"name":name})), icon);
        }
    }
    #[test]
    fn explicit_overrides_are_device_local_reversible_and_survive_restart() {
        let mut config = Config::default();
        config.set_bluetooth_icon("device-id-01", "mouse");
        config.set_bluetooth_icon("device-id-02", "keyboard");
        config.set_bluetooth_icon("device-id-02", "bogus");
        let bytes = serde_json::to_vec(&config).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("device-id"));
        let mut c = Config::parse(&bytes).unwrap();
        assert_eq!(c.bluetooth_icon("device-id-01"), Some("mouse"));
        c.set_bluetooth_icon("device-id-01", "auto");
        assert!(c.bluetooth_icon("device-id-01").is_none());
        assert_eq!(c.bluetooth_icon("device-id-02"), Some("keyboard"));
        c.set_bluetooth_icon("device-id-02", "auto");
        assert_eq!(c, Config::default());
    }
}
