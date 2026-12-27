//! One active face and one short interruption. No animation timer when settled.
use super::*;
#[derive(Default)]
pub(super) struct State {
    pub hold: Option<Instant>,
    pub event: &'static str,
    pub power: Option<bool>,
    selected: Option<(&'static str, Instant)>,
    wheel: i32,
    #[cfg(feature = "verification")]
    pub test_power: Option<(u8, bool, bool)>,
}
pub(super) struct Face<'a> {
    pub mode: &'static str,
    pub label: String,
    pub symbol: &'a str,
    pub detail: String,
    pub extra: Option<&'static str>,
}
const ORDER: [&str; 9] = [
    "timer",
    "media",
    "power",
    "update",
    "download",
    "bluetooth",
    "shelf",
    "battery",
    "calendar",
];
fn available(d: &V, k: &str, shutdown: bool, music: bool) -> bool {
    match k {
        "timer" => d["timer"].is_object(),
        "media" => music,
        "power" => shutdown,
        "update" => d["updateProgress"].is_object(),
        "download" => d["download"].is_object(),
        "bluetooth" => d["accessory"].is_object(),
        "shelf" => n(&d["shelfCount"]) > 0.,
        "calendar" | "battery" => true,
        _ => false,
    }
}
fn primary(d: &V, shutdown: bool, music: bool) -> &'static str {
    ORDER[..5]
        .iter()
        .copied()
        .find(|k| available(d, k, shutdown, music))
        .unwrap_or("calendar")
}
fn step(d: &V, shutdown: bool, music: bool, from: &str, forward: bool) -> &'static str {
    let start = ORDER
        .iter()
        .position(|k| *k == from)
        .unwrap_or(ORDER.len() - 1);
    for n in 1..=ORDER.len() {
        let k = ORDER[(start + if forward { n } else { ORDER.len() - n }) % ORDER.len()];
        if available(d, k, shutdown, music) {
            return k;
        }
    }
    "calendar"
}
fn amount(bytes: u64) -> String {
    if bytes < 1048576 {
        format!("{} KB", bytes.div_ceil(1024))
    } else if bytes < 1073741824 {
        format!("{:.1} MB", bytes as f64 / 1048576.)
    } else {
        format!("{:.2} GB", bytes as f64 / 1073741824.)
    }
}
pub(super) fn accent(mode: &str, pale: bool) -> u32 {
    let (deep, light) = match mode {
        "bluetooth" => (0xff1452bc, 0xff80caff),
        "battery" => (0xff007d59, 0xff65efac),
        "timer" | "power" | "brightness" => (0xff994900, 0xffffca77),
        "download" | "update" => (0xff006985, 0xff6de5ff),
        "folders" | "shelf" => (0xff6542bf, 0xffc7abff),
        "media" => (0xff006354, 0xff84ead5),
        _ => (0xff1c5894, 0xff9acfff),
    };
    if pale {
        deep
    } else {
        light
    }
}
pub(super) fn music_on(d: &V) -> bool {
    d["prefs"]["islandMusic"] == true
        && !s(&d["media"]["title"]).is_empty()
        && !s(&d["media"]["source"]).is_empty()
}
impl View {
    #[cfg(feature = "verification")]
    pub(crate) fn test_supply(&mut self, ac: bool) {
        self.island.power = Some(!ac);
        self.island.test_power = Some((68, ac, ac));
        self.power_changed();
    }
    pub(crate) fn power_changed(&mut self) {
        self.dirty = true;
    }
    pub(super) fn island_events(&mut self, d: &V) {
        if d["prefs"]["clockStatus"] != true || d["prefs"]["centerClock"] != true {
            self.island = State::default();
            self.toast.clear();
            return;
        }
        if d["timer"].is_object() && d["timer"] != self.data["timer"] {
            self.island.selected = None;
            self.toast.clear();
        }
        let accessory = &d["accessory"];
        if accessory["serial"].as_u64().is_some_and(|x| x > 0)
            && accessory["serial"] != self.data["accessory"]["serial"]
            && !self.data.is_null()
        {
            self.notify("已连接");
            self.island.event = "bluetooth";
            self.until = Instant::now() + Duration::from_millis(3100);
        } else if self.island.event == "bluetooth" && accessory.is_null() {
            self.toast.clear();
        }
        if d["download"].is_object() && !self.data["download"].is_object() {
            self.notify("下载中");
            self.island.event = "download";
        } else if self.island.event == "download" && d["download"].is_null() {
            self.toast.clear();
        }
    }
    pub(super) fn cycle_activity(&mut self, delta: i32) {
        self.island.wheel = self.island.wheel.saturating_add(delta);
        if self.island.wheel.abs_diff(0) < 120 {
            return;
        }
        let forward = self.island.wheel < 0;
        self.island.wheel %= 120;
        let d = &self.data;
        let shutdown = d["deadline"].as_i64().unwrap_or(0) > chrono::Utc::now().timestamp_millis();
        let music = music_on(d);
        let current = if !self.toast.is_empty() && ORDER.contains(&self.island.event) {
            self.island.event
        } else {
            self.island
                .selected
                .map_or_else(|| primary(d, shutdown, music), |v| v.0)
        };
        self.island.selected = Some((
            step(d, shutdown, music, current, forward),
            Instant::now() + Duration::from_secs(8),
        ));
        self.island.hold = None;
        self.toast.clear();
        self.dirty = true;
    }
    pub(super) fn activity<'a>(
        &mut self,
        d: &'a V,
        countdown: i64,
        music: bool,
        power: (u8, bool, bool),
    ) -> Face<'a> {
        let shutdown = countdown > 0;
        let normal = primary(d, shutdown, music);
        let now = Instant::now();
        let mut mode = normal;
        if let Some((key, until)) = self.island.selected {
            if now < until && available(d, key, shutdown, music) {
                mode = key;
                self.wake(until)
            } else {
                self.island.selected = None;
            }
        }
        let mut label = String::new();
        let mut detail = String::new();
        if !self.over.is_empty() {
            mode = if self.over == "folders" {
                "folders"
            } else {
                "shelf"
            };
            label = if mode == "folders" {
                "松手收藏文件夹"
            } else {
                "松手暂存"
            }
            .into();
        } else if d["reminderAlert"].is_object() {
            mode = "calendar";
            let alert = &d["reminderAlert"];
            label = s(&alert["title"]).to_owned();
            detail = if n(&alert["count"]) > 1. {
                format!("{} 项", alert["count"])
            } else {
                s(&alert["time"]).to_owned()
            };
        } else if !self.toast.is_empty() {
            mode = match self.island.event {
                "" if self.toast.contains("收藏") => "folders",
                "" => "shelf",
                x => x,
            };
            label = self.toast.clone();
        }
        if let Some(deadline) = self.island.hold {
            if !music || self.pressed.is_none() || !self.over.is_empty() {
                self.island.hold = None;
            } else if now >= deadline {
                self.island.hold = None;
                self.pressed = None;
                self.call(
                    "quick",
                    json!({"mode":"media","x":self.w*0.5,"expanded":true}),
                );
            } else {
                self.wake(deadline);
            }
        }
        let (level, ac, charging) = power;
        let symbol = match mode {
            "calendar" if d["reminderAlert"].is_object() => "desktop",
            "bluetooth" => {
                let device = &d["accessory"];
                label = s(&device["name"]).to_string();
                if label.is_empty() {
                    label = "蓝牙已连接".into();
                }
                if let Some(percent) = device["battery"].as_u64().filter(|&n| n <= 100) {
                    detail = format!("{percent}%");
                } else if !self.toast.is_empty() {
                    detail = "已连接".into();
                }
                s(&device["icon"])
            }
            "timer" => {
                use crate::model::countdown::{clock, Phase};
                let (timer, left) = self.timer_display(d);
                match timer.phase {
                    Phase::Finished => {
                        label = "时间到".into();
                        "timer"
                    }
                    Phase::Paused(_) => {
                        label = clock(left);
                        "pause"
                    }
                    _ => {
                        label = clock(left);
                        "timer"
                    }
                }
            }
            "power" => {
                label = format!("关机 {countdown} 分");
                "timer"
            }
            "battery" => {
                label = if charging {
                    "正在充电"
                } else if ac {
                    "已接通电源"
                } else {
                    "电池供电"
                }
                .into();
                if level <= 100 {
                    detail = format!("{level}%");
                }
                if ac {
                    "charge"
                } else {
                    "battery"
                }
            }
            "download" => {
                let count = d["download"]["count"].as_u64().unwrap_or(1);
                label = if count > 1 {
                    format!("{count} 项下载")
                } else {
                    "下载中".into()
                };
                detail = amount(d["download"]["bytes"].as_u64().unwrap_or(0));
                "download"
            }
            "media" => {
                label = s(&d["media"]["title"]).to_string();
                "media"
            }
            "update" => {
                label = format!("更新 {:.0}%", n(&d["updateProgress"]["percent"]));
                "download"
            }
            "shelf" if label.is_empty() => {
                label = format!("暂存架 {} 项", d["shelfCount"]);
                "shelf"
            }
            "volume" if d["devices"]["muted"] == true => "mute",
            _ => mode,
        };
        let extra = ORDER[..5]
            .iter()
            .copied()
            .find(|&k| k != mode && available(d, k, shutdown, music));
        Face {
            mode,
            label,
            symbol,
            detail,
            extra,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycle_skips_missing_wraps_and_returns_to_live_priority() {
        let mut d = json!({"accessory":{},"shelfCount":2,"updateProgress":{},"download":{}});
        assert_eq!(primary(&d, true, true), "media");
        assert_eq!(primary(&d, false, false), "update");
        d["timer"] = json!({"seconds":60,"phase":{"Running":60000}});
        assert_eq!(primary(&d, true, true), "timer");
        for pair in ORDER.windows(2) {
            assert_eq!(step(&d, true, true, pair[0], true), pair[1]);
            assert_eq!(step(&d, true, true, pair[1], false), pair[0]);
        }
        assert_eq!(step(&d, true, true, "calendar", true), "timer");
        let empty = json!({});
        assert_eq!(step(&empty, false, false, "calendar", true), "battery");
        assert_eq!(primary(&empty, false, false), "calendar");
        assert_eq!(amount(10485760), "10.0 MB");
    }
}
