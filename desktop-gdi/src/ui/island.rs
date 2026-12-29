//! One active face and one short interruption. No animation timer when settled.
use super::*;
#[derive(Default)]
pub(super) struct State {
    pub anchor: f32,
    pub limits: (f32, f32),
    pub drag_from: Option<f32>,
    pub forecast_due: Option<Instant>,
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
    // A dynamic island is one surface, not a calendar button in the side lists.
    // Keep the pointer offset through changes to the face or the transport width.
    fn island_drop(&self, origin: f32, dx: f32) -> Option<f32> {
        if dx.abs() <= 7.
            || !(0.0..self.h).contains(&self.point.1)
            || !(0.0..self.w).contains(&self.point.0)
        {
            return None;
        }
        let (left, right) = self.island.limits;
        let x = (origin + dx).clamp(left, right);
        let mid = self.w * 0.5;
        Some(
            if self.data["prefs"]["barDragSnap"] != false && (x - mid).abs() <= 14. {
                mid
            } else {
                x
            },
        )
    }
    pub(super) fn position_island(
        &mut self,
        layout: &V,
        width: f32,
        transport: f32,
        badge: bool,
    ) -> f32 {
        let mid = self.w * 0.5;
        let mut left = 12.;
        let mut right = self.w - 12.;
        // Only the side controls have been drawn so far.
        for hit in &self.hits {
            if hit.r.cx() < mid {
                left = (hit.r.0 + hit.r.2 + 12.).max(left);
            } else {
                right = (hit.r.0 - 12.).min(right);
            }
        }
        self.island.limits = (
            (left + (width + transport) * 0.5).min(mid),
            (right - (width - transport) * 0.5 - if badge { 28. } else { 0. }).max(mid),
        );
        let saved = layout["islandX"]
            .as_f64()
            .filter(|x| (0.0..=1.0).contains(x))
            .unwrap_or(0.5);
        let (lo, hi) = self.island.limits;
        let mut x = (saved as f32 * self.w).clamp(lo, hi);
        if let (Some(start), Some((_, down, _))) = (self.island.drag_from, &self.pressed) {
            x = self.island_drop(start, self.point.0 - down).unwrap_or(x);
        }
        self.island.anchor = x;
        x
    }
    pub(super) fn finish_island_drag(&mut self, start: f32, dx: f32) {
        let Some(x) = self.island_drop(start, dx) else {
            return;
        };
        if (x - start).abs() < 0.5 {
            return;
        }
        let mut layout = self.data["prefs"]["barLayout"].clone();
        if x == self.w * 0.5 {
            if let Some(obj) = layout.as_object_mut() {
                obj.remove("islandX");
            }
        } else {
            layout["islandX"] = json!(x / self.w);
        }
        self.call("pref", json!({"barLayout":layout}));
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
        if d["download"]["complete"] == true && self.data["download"]["complete"] != true {
            self.notify("下载完成");
            self.island.event = "download";
            self.until = Instant::now() + Duration::from_millis(6500);
        } else if d["download"].is_object() && !self.data["download"].is_object() {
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
        } else if d["message"].is_object() && d["prefs"]["islandAlerts"] == true {
            mode = "message";
            label = s(&d["message"]["app"]).into();
        } else if d["download"]["complete"] == true {
            // Keep the action under the pointer when an audio endpoint reports a change.
            mode = "download";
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
                    json!({"mode":"media","x":self.island.anchor,"expanded":true}),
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
                if device["low"] == true {
                    label = "蓝牙设备电量低".into();
                }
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
            "download" if d["download"]["complete"] == true => {
                label = "下载完成".into();
                detail = "点击暂存".into();
                "download"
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
    fn dragging_island_keeps_activity_and_calendar_layout() {
        let _runtime = Runtime::start().unwrap();
        for scale in [1., 1.25, 1.5, 2.] {
            let mut cfg = crate::model::Config::default();
            let p = &mut cfg.prefs;
            p["motion"] = json!(false);
            p["islandWeather"] = json!(false);
            p["barDragSnap"] = json!(scale != 1.5);
            if scale != 1. {
                p["barLayout"]["positions"] = json!({"brightness":0.83});
            }
            let original = p["barLayout"].clone();
            let mut v = View::new(
                Source {
                    role: Role::Finder,
                    generation: 1,
                },
                None,
            );
            v.w = 1600.;
            v.h = 39.;
            v.scale = scale;
            v.canvas
                .begin((v.w * scale) as i32, (v.h * scale) as i32, scale)
                .unwrap();
            let draw = |v: &mut View, prefs: &V| {
                let data = json!({"prefs":prefs,"active":"桌面"});
                v.update(data.clone());
                v.hits.clear();
                v.finder(&data, 0.016);
                v.hits
                    .iter()
                    .find(|h| h.id == "island-time")
                    .unwrap()
                    .clone()
            };
            let clock = draw(&mut v, &cfg.prefs);
            let x = (clock.r.cx() * scale).round() as i32;
            let y = (clock.r.cy() * scale).round() as i32;
            let end = x + (160. * scale) as i32;
            let send = |v: &mut View, i| v.input(i, std::ptr::null_mut());
            for cancel in [
                Input::CancelPress,
                Input::Up(x, y + 120),
                Input::Up(end, y + 120),
                Input::Up(-1, y),
                Input::Up(x, y),
            ] {
                send(&mut v, Input::Down(x, y));
                send(&mut v, Input::Move(end, y));
                send(&mut v, cancel);
                assert!(
                    platform::poll().is_none(),
                    "cancelled drag changed preferences"
                );
            }
            send(&mut v, Input::Down(x, y));
            send(&mut v, Input::Move(end, y));
            send(&mut v, Input::Up(end, y));
            let Some(Event::Message(_, m)) = platform::poll() else {
                panic!("missing position")
            };
            assert_eq!(m["cmd"], "pref");
            assert!(
                cfg.apply(&m["arg"]) && cfg.island(),
                "drag disabled the island"
            );
            for key in ["hidden", "left", "right", "positions"] {
                assert_eq!(cfg.prefs["barLayout"][key], original[key]);
            }
            let clock = draw(&mut v, &cfg.prefs);
            assert!((n(&clock.arg["x"]) - 960.).abs() < 1.);
            let x = (clock.r.cx() * scale).round() as i32;
            send(&mut v, Input::Down(x, y));
            send(&mut v, Input::Up(x, y));
            let Some(Event::Message(_, m)) = platform::poll() else {
                panic!("missing click")
            };
            assert_eq!(m["arg"]["mode"], "calendar");
            assert!((n(&m["arg"]["x"]) - 960.).abs() < 1.);
            // A fast release can arrive with no intermediate WM_MOUSEMOVE.
            send(&mut v, Input::Down(x, y));
            send(&mut v, Input::Up(x - (152. * scale) as i32, y));
            let Some(Event::Message(_, m)) = platform::poll() else {
                panic!("missing return drag")
            };
            assert!(cfg.apply(&m["arg"]) && cfg.island());
            let clock = draw(&mut v, &cfg.prefs);
            if cfg.on("barDragSnap") {
                assert_eq!(cfg.prefs["barLayout"], original);
                assert_eq!(n(&clock.arg["x"]), 800.);
            } else {
                assert!((n(&clock.arg["x"]) - 808.).abs() < 1.);
            }
        }
    }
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
