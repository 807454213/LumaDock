//! All user-facing surfaces share a native painter and a single STA.
//! Pixels are redrawn only for changed state, input or a scheduled animation.
mod aurora;
mod bar;
mod bluetooth;
mod buttons;
mod canvas;
mod devices;
mod dock;
mod dock_settings;
mod duo;
use duo::Finish;
mod cluster;
mod interaction;
mod island;
mod material;
mod motion;
mod optics;
mod panel;
mod reminders;
mod scenic;
mod settings;
mod studio;
mod symbols;
mod timer;
mod wave;
mod weather;
use crate::{
    model::{geometry::Rect, views::Role},
    platform::{self, Event, Source},
    Result,
};
use buttons::Button;
pub use canvas::Runtime;
use canvas::{Canvas, R};
use serde_json::{json, Value as V};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use studio::Ink;
use windows_sys::Win32::Foundation::HWND;
const INK: u32 = 0xff192943;
const MUTED: u32 = 0xff526780;
const BLUE: u32 = 0xff176dee;
const WHITE: u32 = 0xffffffff;
fn s(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
fn n(v: &V) -> f32 {
    v.as_f64().unwrap_or_default() as f32
}
fn list(v: &V) -> &[V] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn label(v: &V, default: &str) -> String {
    v.as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
        .into()
}
fn glyph(id: &str) -> &'static str {
    match id {
        "find" => "\u{E721}",
        "tools" => "\u{ECAA}",
        "backup" => "\u{E74E}",
        "share" => "\u{E72D}",
        "menu" => "\u{E7E8}",
        "active" => "\u{E8B7}",
        "desktop" => "\u{E7E7}",
        "folders" => "\u{E8B7}",
        "shelf" => "\u{E7B8}",
        "settings" => "\u{E713}",
        "calculator" => "\u{E8EF}",
        "screenshot" => "\u{E8C8}",
        "awake" => "\u{E7F4}",
        "brightness" => "\u{E706}",
        "wifi" => "\u{E701}",
        "bluetooth" => "\u{E702}",
        "volume" => "\u{E767}",
        "mute" => "\u{E74F}",
        "battery" => "\u{E83F}",
        "controls" => "\u{E9E9}",
        "calendar" => "\u{E787}",
        "power" => "\u{E7E8}",
        "lock" => "\u{E72E}",
        "restart" => "\u{E777}",
        "sleep" => "\u{E708}",
        "trash" => "\u{E74D}",
        "media" => "\u{E8D6}",
        "play" => "\u{E768}",
        "pause" => "\u{E769}",
        "previous" => "\u{E892}",
        "next" => "\u{E893}",
        "add" => "\u{E710}",
        "back" => "\u{E72B}",
        "close" => "\u{E711}",
        "input" => "\u{E720}",
        "connect" => "\u{E73E}",
        "hotspot" => "\u{EC09}",
        "update" => "\u{E896}",
        "screen" => "\u{E7F4}",
        "file" => "\u{E8A5}",
        "pin" => "\u{E718}",
        "right" => "\u{E76C}",
        "left" => "\u{E76B}",
        "timer" => "\u{E916}",
        "sun" => "\u{E706}",
        _ => "\u{E71D}",
    }
}
pub enum Input {
    Move(i32, i32),
    Down(i32, i32),
    Up(i32, i32),
    CancelPress,
    Right(i32, i32),
    Middle(i32, i32),
    Wheel(i32, i32, i32),
    Leave,
    Over(i32, i32),
    Out,
    Files(i32, i32, Vec<String>),
    Char(u16),
}
#[derive(Clone)]
pub struct Hit {
    pub r: R,
    pub id: String,
    cmd: &'static str,
    arg: V,
}
pub struct View {
    pub canvas: Canvas,
    fx: motion::Effects,
    pub hits: Vec<Hit>,
    source: Source,
    data: V,
    scale: f32,
    w: f32,
    h: f32,
    dirty: bool,
    focus: bool,
    deadline: Option<Instant>,
    retry: Option<(Instant, u8)>,
    bluetooth_due: Option<Instant>,
    last: Option<Instant>,
    period: Duration,
    next_frame: Option<Instant>,
    dock_weights: Vec<wave::Slot>,
    balance_icons: bool,
    dock_brands: HashMap<String, Option<(usize, &'static str)>>,
    epoch: Instant,
    pub frames: u64,
    #[cfg(feature = "verification")]
    pub paint_ms: f64,
    seq: u64,
    requests: HashMap<u64, (String, u64)>,
    frame: u64,
    point: (f32, f32),
    pressed: Option<(Hit, f32, f32)>,
    hover: String,
    over: String,
    drag_time: Instant,
    dock_join: Option<(String, Instant)>,
    hover_time: Instant,
    tab: String,
    scroll: f32,
    limit: f32,
    extra: V,
    edit: String,
    buffer: Vec<u16>,
    island: island::State,
    toast: String,
    until: Instant,
    click: String,
    click_time: Instant,
    pill: f32,
    slide: f32,
    zoom: f32,
    tip: Option<usize>,
    preview_page: usize,
    previews: Vec<(String, [i32; 4])>,
    drag_wake: Option<(String, Instant, bool)>,
    media_key: String,
    selection: Vec<String>,
}
impl View {
    #[cfg(feature = "verification")]
    pub fn has_press(&self) -> bool {
        self.pressed.is_some()
    }

    pub fn new(source: Source, section: Option<&str>) -> Self {
        let now = Instant::now();
        Self {
            canvas: Canvas::default(),
            fx: motion::Effects::default(),
            hits: vec![],
            source,
            data: V::Null,
            scale: 1.,
            w: 0.,
            h: 0.,
            dirty: true,
            focus: false,
            deadline: None,
            retry: None,
            bluetooth_due: None,
            last: None,
            period: refresh(),
            next_frame: None,
            dock_weights: vec![],
            balance_icons: false,
            dock_brands: HashMap::new(),
            epoch: now,
            frames: 0,
            #[cfg(feature = "verification")]
            paint_ms: 0.,
            seq: 0,
            requests: HashMap::new(),
            frame: 0,
            point: (-500., -500.),
            pressed: None,
            hover: String::new(),
            over: String::new(),
            drag_time: now,
            dock_join: None,
            hover_time: now,
            tab: section.unwrap_or("general").into(),
            scroll: 0.,
            limit: 0.,
            extra: json!({}),
            edit: String::new(),
            buffer: vec![],
            island: Default::default(),
            toast: String::new(),
            until: now,
            click: String::new(),
            click_time: now,
            pill: 0.,
            slide: 0.,
            zoom: 0.,
            tip: None,
            preview_page: 0,
            previews: Vec::new(),
            drag_wake: None,
            media_key: String::new(),
            selection: vec![],
        }
    }
    pub fn tools_open(&self) -> bool {
        self.tab == "plus"
    }
    pub fn reveal(&mut self, section: Option<&str>, focus: bool) {
        self.focus = focus;
        self.dirty = true;
        if let Some(t) = section {
            self.tab = t.into();
            if t == "plus" {
                self.edit = "quickFind".into();
                self.buffer.clear();
            }
            self.scroll = 0.;
        }
    }
    pub(crate) fn release_panel_buffers(&self) {
        if let Some(studio) = self.canvas.studio.borrow_mut().as_mut() {
            studio.release_panel_buffers();
        }
    }
    pub fn take_focus(&mut self) -> bool {
        std::mem::take(&mut self.focus)
    }
    pub fn update(&mut self, d: V) {
        if self.source.role == Role::Quick
            && d["quickMode"] == "shelf"
            && self.data["shelfPaths"] != d["shelfPaths"]
        {
            self.selection
                .retain(|v| list(&d["shelfPaths"]).iter().any(|p| p == v.as_str()));
            self.extra["missing"] = V::Null;
        }
        let f = d["quickFrame"].as_u64().unwrap_or_default();
        self.fx.enabled = d["prefs"]["motion"] == true;
        self.fx.clicks = self.fx.enabled && d["prefs"]["clickMotion"] == true;
        let new_panel = self.source.role == Role::Quick && self.frame != f;
        if self.fx.enabled
            && (new_panel || (self.source.role == Role::Settings && self.frames == 0))
            && d["folderPreview"] != true
            && (self.focus || d["shelfPreview"] == true)
        {
            self.fx.reveal = Some(Instant::now());
        } else if !self.fx.enabled || new_panel {
            self.fx.reveal = None;
            self.fx.present_at = None;
        }
        if new_panel || !self.fx.enabled {
            self.fx.unfold = if d["island"] == true {
                self.fx.reveal.take()
            } else {
                None
            };
            if self.fx.unfold.is_some() {
                self.fx.present_at = None;
            }
        }
        if self.source.role == Role::Quick {
            let page = s(&d["soundPage"]);
            if !new_panel
                && !page.is_empty()
                && self.fx.sound_tab.as_deref().is_some_and(|x| x != page)
            {
                self.fx.page = Some(Instant::now());
            }
            if self.fx.sound_tab.as_deref() != Some(page) {
                self.fx.sound_tab = Some(page.into());
            }
        }
        if self.frame != f {
            self.fx.previous.clear();
            self.fx.page = None;
            self.click.clear();

            self.buffer.fill(0);
            self.buffer.clear();
            self.frame = f;
            self.extra = json!({});
            self.requests.clear();
            self.bluetooth_due = None;
            self.scroll = 0.;
            self.pressed = None;
            self.hover.clear();
            self.edit.clear();
            self.selection.clear();
            self.media_key.clear();
            self.canvas.release_artwork();
            self.toast.clear();
            self.over.clear();
            if d["forecast"] == true
                && d["quickMode"] == "calendar"
                && !d["alerts"][0]["day"].is_string()
            {
                self.call("weather-week", V::Null);
            }
            if d["quickMode"] == "calendar" && d["alerts"][0]["day"].is_string() {
                self.open_reminders(&chrono::Local::now().date_naive().to_string(), &d["alerts"]);
            }
        }
        if self.source.role == Role::Settings
            && d["updateFocus"] != self.data["updateFocus"]
            && n(&d["updateFocus"]) > 0.
        {
            self.tab = "update".into();
            self.scroll = 0.;
        }
        if self.source.role == Role::Finder
            && self.epoch.elapsed().as_millis() > 2000
            && !self.data.is_null()
        {
            let (a, b) = (&self.data["devices"], &d["devices"]);
            let msg = if n(&d["shelfCount"]) > n(&self.data["shelfCount"]) {
                Some(format!(
                    "已暂存 {} 项",
                    n(&d["shelfCount"]) - n(&self.data["shelfCount"])
                ))
            } else if a["muted"].is_boolean() && b["muted"] == true && a["muted"] != b["muted"] {
                Some("已静音".into())
            } else if a["volume"].is_number()
                && b["volume"].is_number()
                && (a["volume"] != b["volume"] || a["muted"] != b["muted"])
            {
                Some(format!("音量 {}%", b["volume"]))
            } else if a["brightness"].is_number()
                && b["brightness"].is_number()
                && a["brightness"] != b["brightness"]
            {
                Some(format!("亮度 {}%", b["brightness"]))
            } else {
                None
            };
            if let Some(msg) = msg {
                self.notify(&msg);
                self.island.event = if msg.contains("暂存") {
                    "shelf"
                } else if msg.contains("亮度") {
                    "brightness"
                } else {
                    "volume"
                };
            }
        }
        if self.source.role == Role::Finder {
            if self.data["prefs"]["weatherCity"] != d["prefs"]["weatherCity"]
                || d["prefs"]["islandWeather"] != true
            {
                self.extra["sky"] = V::Null;
                self.island.forecast_due = None;
                self.requests.retain(|_, (k, _)| k != "weather-now");
            }
            self.island_events(&d);
        }
        if self.source.role == Role::Finder && self.data == d && self.frames > 0 {
            return;
        }
        if self.source.role == Role::Dock
            && (self.data["items"] != d["items"]
                || self.data["geo"] != d["geo"]
                || self.data["prefs"]["preview"] != d["prefs"]["preview"])
        {
            if self.tip.is_some_and(|i| {
                self.data["items"][i]["wins"] != d["items"][i]["wins"]
                    || self.data["geo"] != d["geo"]
                    || d["prefs"]["preview"] != true
            }) {
                self.forget_tip();
            }
            self.dock_brands.clear();
        }
        self.data = d;
        self.dirty = true;
    }
    fn call(&mut self, cmd: &str, arg: V) {
        self.seq += 1;
        if self.requests.len() > 64 {
            self.requests
                .retain(|k, _| *k > self.seq.saturating_sub(32));
        }
        // Different dates can use different endpoints (archive vs forecast)
        // within the same panel frame. Only accept the latest of each kind.
        if matches!(
            cmd,
            "weather-now" | "weather-day" | "weather-week" | "weather-search"
        ) {
            self.requests.retain(|_, (previous, _)| previous != cmd);
        }
        self.requests.insert(self.seq, (cmd.into(), self.frame));
        platform::send(Event::Message(
            self.source,
            json!({"cmd":cmd,"arg":arg,"seq":self.seq,"frame":self.frame}),
        ));
    }
    fn notify(&mut self, t: &str) {
        self.island.event = "";
        self.toast = t.into();
        self.until = Instant::now() + Duration::from_secs(2);
        self.dirty = true;
    }
    pub fn notice(&mut self, v: V) {
        if v["type"] == "reply" {
            let Some((cmd, frame)) = self.requests.remove(&v["seq"].as_u64().unwrap_or(0)) else {
                return;
            };
            if frame != self.frame {
                return;
            }
            let a = &v["data"];
            if cmd == "shelf-tools" {
                if a["selected"].is_array() {
                    self.selection = a["selected"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect();
                }
                for key in ["missing", "peek"] {
                    if !a[key].is_null() {
                        self.extra[key] = a[key].clone();
                    }
                }
                self.dirty = true;
            }
            match cmd.as_str() {
                "weather-now" => {
                    self.extra["sky"] = a.clone();
                    self.dirty = true;
                }
                "media-cover" | "island-cover" => {
                    if a.is_string() && self.extra["cover-req"] == v["seq"] {
                        self.extra["cover"] = a.clone();
                        self.dirty = true;
                    }
                }
                "calendar-reminder" => self.reminder_result(a),
                "bluetooth-icon" => self.icon_saved(a),
                "weather-day" | "weather-week" | "weather-search" if a.is_null() => {
                    // A missing reply payload means the request finished without
                    // data. Null in the view itself is reserved for loading.
                    self.extra[&cmd] = json!({"failed":true});
                    if cmd == "weather-week" && self.extra["search"] != true {
                        self.extra["weather-reveal"] = json!(true);
                    }
                    self.dirty = true;
                }
                "weather-city" if a == false => self.notify("未能保存城市，请重试"),
                "connections" | "weather-week" | "weather-day" | "weather-search"
                | "weather-city" | "weather-source" => {
                    if !a.is_null() {
                        if cmd == "connections" && self.data["quickMode"] == "bluetooth" {
                            self.bluetooth_due = Some(Instant::now() + Duration::from_secs(12));
                        }
                        if (cmd == "weather-week" && self.extra["search"] != true)
                            || (cmd == "weather-search" && self.extra["search"] == true)
                        {
                            self.extra["weather-reveal"] = json!(true);
                        }
                        self.extra[&cmd] = a.clone();
                        self.dirty = true;
                    }
                }
                "group"
                    if a == true
                        && self.edit == "name"
                        && self.extra["pendingRename"] == v["seq"] =>
                {
                    self.edit.clear();
                    self.buffer.clear();
                    self.dirty = true;
                }
                "folders-drop" | "folder-shortcut" | "shelf-drop" | "shelf" | "shelf-drag"
                | "shelf-tools" | "copy-here" | "trash" | "power" | "group" | "pref"
                | "hardware" | "device" | "media" | "hotspot" => {
                    if let Some(msg) = a["message"]
                        .as_str()
                        .or_else(|| a["error"].as_str())
                        .or_else(|| a.as_str())
                    {
                        if !msg.is_empty() {
                            self.notify(msg)
                        }
                    } else if a == false {
                        self.notify("操作未完成，请重试")
                    } else if cmd == "folders-drop" {
                        self.notify("已收藏文件夹")
                    }
                }
                _ => (),
            }
        } else {
            let k = s(&v["type"]);
            if k == "volume" && !crate::test_launch() {
                #[link(name = "user32")]
                extern "system" {
                    fn MessageBeep(kind: u32) -> i32;
                }
                unsafe {
                    MessageBeep(0xffffffff);
                }
            } else {
                self.extra[k] = v.clone();
                self.dirty = true;
            }
        }
    }
    pub fn refresh_rate(&mut self) {
        self.period = refresh();
        self.next_frame = None;
    }
    pub fn defer_failed_frame(&mut self) -> bool {
        let previous = self.retry.map_or(0, |(_, n)| n);
        let delay = Duration::from_millis(75 << previous.min(6));
        self.retry = Some((Instant::now() + delay, previous.saturating_add(1)));
        self.canvas = Canvas::default();
        self.dirty = true;
        previous == 0
    }
    pub fn retrying(&self) -> bool {
        self.retry.is_some()
    }
    pub fn due(&self) -> bool {
        if let Some((at, _)) = self.retry {
            return Instant::now() >= at;
        }
        self.dirty
            || self.deadline.is_some_and(|t| t <= Instant::now())
            || self.fx.present_at.is_some_and(|t| t <= Instant::now())
    }
    pub fn wait(&self) -> Option<Duration> {
        if let Some((at, _)) = self.retry {
            return Some(at.saturating_duration_since(Instant::now()));
        }
        self.deadline
            .into_iter()
            .chain(self.fx.present_at)
            .min()
            .map(|d| d.saturating_duration_since(Instant::now()))
    }
    fn wake(&mut self, t: Instant) {
        self.deadline = Some(self.deadline.map_or(t, |d| d.min(t)))
    }
    fn later(&mut self, ms: u64) {
        self.wake(Instant::now() + Duration::from_millis(ms))
    }
    fn animate(&mut self) {
        self.wake(
            self.next_frame
                .unwrap_or_else(|| Instant::now() + self.period),
        )
    }
    fn hit(&mut self, r: R, id: &str, cmd: &'static str, arg: V) {
        self.hits.push(Hit {
            r,
            id: id.into(),
            cmd,
            arg,
        })
    }
    fn hot(&self, r: R) -> bool {
        r.has(self.point.0, self.point.1)
    }
    pub fn draw(
        &mut self,
        h: HWND,
        b: Rect,
        scale: f32,
        icons: &HashMap<String, String>,
        items: &[V],
    ) -> Result<()> {
        let tick = Instant::now();
        let compositing = self.fx.present_at.is_some();
        let alpha = self.fx.reveal_frame(tick, self.period);
        if compositing
            && !self.dirty
            && self.deadline.is_none_or(|t| t > tick)
            && self.frames > 0
            && self.scale == scale
            && self.w == b.width as f32 / scale
            && self.h == b.height as f32 / scale
        {
            // No new view state. Only the alpha of this window has changed.
            return self.canvas.present(h, b.x as i32, b.y as i32, alpha);
        }
        self.w = b.width as f32 / scale;
        self.h = b.height as f32 / scale;
        self.scale = scale;
        self.canvas
            .begin(b.width.round() as i32, b.height.round() as i32, scale)?;
        self.hits.clear();
        self.deadline = None;
        self.dirty = false;
        let now = Instant::now();
        let dt = self
            .last
            .map_or(0.016, |t| now.duration_since(t).as_secs_f32().min(0.035));
        self.next_frame = Some(next_tick(self.next_frame, now, self.period));
        self.last = Some(now);
        if self.until <= now {
            self.toast.clear()
        } else {
            self.wake(self.until);
        }
        let d = std::mem::take(&mut self.data);
        self.balance_icons = d["prefs"]["balanceIcons"] == true;
        match self.source.role {
            Role::Finder if d["floating"] == true => {
                self.canvas.clear_for_notification();
                let width = 332f32.min(self.w - 12.);
                let r = R((self.w - width) / 2., 3., width, 32.);
                self.canvas.fill(r, 16., 0xf411141c);
                self.canvas.rim(r, 16., 0.42);
                self.message_cell(r, &d["message"], WHITE);
            }
            Role::Finder => self.finder(&d, dt),
            Role::Dock => self.dock(&d, icons, dt),
            Role::Quick => {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::SetPropW(
                        h,
                        windows_sys::core::w!("LumaNativeFrame"),
                        self.frame as _,
                    );
                }
                self.quick(&d, icons);
            }
            Role::Settings => self.settings(&d, icons, items, dt),
        }
        if !self.toast.is_empty() && matches!(self.source.role, Role::Quick | Role::Settings) {
            let r = R(20., self.h - 50., self.w - 40., 31.);
            self.canvas.fill(r, 14., 0xf01d334d);
            self.canvas.text(r, &self.toast, 12., WHITE, 0, 1);
        }
        if let Some(start) = self.fx.unfold {
            let f = (tick.saturating_duration_since(start).as_secs_f32() / 0.235).min(1.);
            if f < 1. {
                if f < 0.54 && matches!(s(&d["quickMode"]), "timer" | "media") {
                    let alpha = (255. * (1. - motion::ease((f - 0.16) / 0.38))) as u32;
                    self.canvas.fill(
                        R(7., 5., self.w - 14., self.h - 12.),
                        22.,
                        (alpha << 24) | 0x050607,
                    );
                }
                self.canvas.aperture(self.w, self.h, f);
                self.animate();
            } else {
                self.fx.unfold = None;
            }
        }
        self.data = d;
        self.canvas.present(h, b.x as i32, b.y as i32, alpha)?;
        self.retry = None;
        #[cfg(feature = "verification")]
        {
            self.paint_ms = now.elapsed().as_secs_f64() * 1000.;
        }
        self.frames += 1;
        Ok(())
    }
}
// Keep a stable phase through normal wake-up jitter rather than accumulating
// every oversleep. A new interaction after an idle/late frame starts a fresh
// period. Never schedule catch-up bursts and never arm a timer just for this.
fn next_tick(previous: Option<Instant>, now: Instant, period: Duration) -> Instant {
    let phase = previous
        .filter(|t| *t <= now && now.duration_since(*t) <= period / 4)
        .unwrap_or(now);
    phase + period
}
#[test]
fn pacing_does_not_drift_or_spin() {
    let base = Instant::now();
    let period = Duration::from_micros(16667);
    let late = Duration::from_micros(760);
    let mut next = next_tick(None, base, period);
    for i in 1..=500 {
        next = next_tick(Some(next), base + period * i + late, period);
        assert_eq!(next, base + period * (i + 1));
    }
    let resume = next + period * 200;
    assert_eq!(next_tick(Some(next), resume, period), resume + period);
    assert_eq!(
        next_tick(Some(resume + late), resume, period),
        resume + period
    );
}
fn refresh() -> Duration {
    use windows_sys::Win32::Graphics::Dwm::*;
    let mut t = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as _,
        ..Default::default()
    };
    let hz = if unsafe { DwmGetCompositionTimingInfo(std::ptr::null_mut(), &mut t) } == 0 {
        (t.rateRefresh.uiNumerator as f64 / t.rateRefresh.uiDenominator.max(1) as f64)
            .clamp(30., 240.)
    } else {
        60.
    };
    Duration::from_secs_f64(1. / hz)
}

#[cfg(feature = "verification")]
impl View {
    pub fn quiet_settings(&self) -> bool {
        self.toast.is_empty() && self.requests.values().all(|(cmd, _)| cmd != "pref")
    }
    pub fn weather_ready(&self) -> bool {
        self.extra["weather-day"]["max"].is_number()
    }
    pub fn song_target(&self) -> bool {
        self.hits
            .iter()
            .any(|h| h.id == "island-song" && h.arg["mode"] == "media")
    }
    #[cfg(feature = "verification")]
    pub fn island_target(&self, key: &str) -> bool {
        self.hits.iter().any(|h| {
            h.id == "island-activity"
                && (if key == "download" {
                    h.cmd == "downloads"
                } else {
                    h.arg["mode"] == key
                })
        })
    }
    pub fn content_fits(&self) -> bool {
        self.limit < 1.
            && self
                .hits
                .iter()
                .all(|t| t.r.1 >= 0. && t.r.1 + t.r.3 <= self.h - 9.)
    }
    pub fn has_day(&self) -> bool {
        self.extra["day"].is_string()
    }
    pub fn offer_id(&self) -> &str {
        &self.over
    }
    pub fn trace_frame(&mut self) {
        self.animate()
    }
}

#[cfg(test)]
mod weather_tests {
    use super::*;

    fn calendar() -> View {
        View::new(
            Source {
                role: Role::Quick,
                generation: 1,
            },
            None,
        )
    }
    fn request(view: &mut View, cmd: &str, arg: &str) -> u64 {
        view.call(cmd, json!(arg));
        assert!(matches!(platform::poll(), Some(Event::Message(_, _))));
        view.seq
    }
    #[test]
    fn late_archive_reply_cannot_replace_a_newer_day_or_cancel_the_week() {
        let mut view = calendar();
        let old = request(&mut view, "weather-day", "2020-01-01");
        let week = request(&mut view, "weather-week", "");
        let current = request(&mut view, "weather-day", "2026-12-21");
        view.notice(json!({"type":"reply","seq":current,"data":{"max":12}}));
        view.notice(json!({"type":"reply","seq":old,"data":{"max":-3}}));
        view.notice(json!({"type":"reply","seq":week,"data":[{"date":"2026-12-21"}]}));
        assert_eq!(view.extra["weather-day"]["max"], 12);
        assert_eq!(view.extra["weather-week"].as_array().unwrap().len(), 1);
        assert!(view.requests.is_empty());
    }
    #[test]
    fn hourly_weather_navigates_midnight_and_sparse_days_without_another_request() {
        // Keep GDI+ alive for this test even when other render tests finish first.
        let _runtime = Runtime::start().unwrap();
        for scale in [1., 1.25, 1.5, 2.] {
            let mut view = calendar();
            view.w = 372.;
            view.h = 492.;
            view.scale = scale;
            let data = json!({"quickMode":"calendar","prefs":{"weatherCity":{"name":"杭州"}}});
            let mut sparse = vec![V::Null; 24];
            sparse[0] = json!({"temperature_2m":-11,"is_day":0,"weather_code":71});
            sparse[23] = sparse[0].clone();
            view.extra = json!({"day":"2026-12-15","month":-1,"weather-week":[
                {"date":"2026-12-31","current":{"time":"2026-12-31T23:45","temperature_2m":1},"timeline":vec![json!({"temperature_2m":1});24],
                "hours":[{"date":"2027-01-01","time":"00:00","temperature_2m":-11}]},
                {"date":"2027-01-01","timeline":sparse},
                {"date":"2027-01-02"}
            ]});
            view.canvas
                .begin((view.w * scale) as i32, (view.h * scale) as i32, scale)
                .unwrap();
            view.quick(&data, &HashMap::new());
            let target = |id: &str| {
                view.hits
                    .iter()
                    .find(|h| h.id == id)
                    .unwrap()
                    .arg
                    .as_u64()
                    .unwrap() as usize
            };
            assert_eq!(target("hourly"), 23);
            let tomorrow = target("slot-1");
            assert_eq!(tomorrow, 24);
            assert!(!view.hits.iter().any(|h| h.id == "forecast-2"));
            view.select_hour(tomorrow);
            view.hits.clear();
            view.quick(&data, &HashMap::new());
            assert_eq!(view.extra["weather-hour"], 24);
            assert!(view.hits.iter().any(|h| h.id == "hour-row-0"));
            assert!(!view
                .hits
                .iter()
                .any(|h| matches!(h.id.as_str(), "chart-1" | "period-1" | "hour-row-1")));
            assert!(view.hits.iter().all(|t| t.r.0 >= 0.
                && t.r.0 + t.r.2 <= view.w
                && t.r.1 >= 0.
                && t.r.1 + t.r.3 <= view.h - 9.));
            assert!(view.shift_hours(-120));
            assert_eq!(view.extra["weather-hour"], 47);
            assert!(view.shift_hours(120));
            assert_eq!(view.extra["weather-hour"], 24);
            assert!(view.back_to_calendar() && view.has_weather_detail());
            assert!(!view.shift_hours(-120));
            assert!(view.back_to_calendar() && !view.has_weather_detail());
            assert_eq!(view.extra["day"], "2026-12-15");
            assert_eq!(view.extra["month"], -1);
            assert!(view.requests.is_empty());
        }
    }
    #[test]
    fn weather_detail_preserves_selection_and_uses_only_visible_controls() {
        let _runtime = Runtime::start().unwrap();
        for scale in [1., 1.25, 1.5, 2.] {
            let mut view = calendar();
            view.w = 372.;
            view.h = 492.;
            view.scale = scale;
            view.data = json!({"quickMode":"calendar","prefs":{"weatherCity":{"name":"测试城市"}}});
            view.extra = json!({"day":"2026-12-21","month":-2,"weather-week":[{
                "current":{"time":"2026-12-22T18:30","temperature_2m":-20,"weather_code":96,"is_day":0},
                "date":"2026-12-22","weather":{"min":-21,"max":-20,"code":96}
            }]});
            view.canvas
                .begin((view.w * scale) as i32, (view.h * scale) as i32, scale)
                .unwrap();
            view.quick(&view.data.clone(), &HashMap::new());
            assert!(view.hits.iter().all(|t| t.r.0 >= 0.
                && t.r.0 + t.r.2 <= view.w
                && t.r.1 >= 0.
                && t.r.1 + t.r.3 <= view.h - 9.));
            assert_eq!(
                view.hits.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
                ["source", "week", "close"]
            );
            view.h = 310.;
            assert!(!view.has_weather_detail());
            assert!(view.back_to_calendar());
            assert_eq!(view.extra["day"], "2026-12-21");
            assert_eq!(view.extra["month"], -2);
            assert!(!view.back_to_calendar());
        }
    }
    #[test]
    fn failed_weather_requests_leave_loading_and_can_be_retried() {
        let mut view = calendar();
        for cmd in ["weather-search", "weather-day", "weather-week"] {
            let seq = request(&mut view, cmd, "test");
            view.notice(json!({"type":"reply","seq":seq,"data":null}));
            assert_eq!(view.extra[cmd]["failed"], true);
            let retry = request(&mut view, cmd, "test");
            let data = if cmd == "weather-day" {
                json!({"max":18})
            } else {
                json!([])
            };
            view.notice(json!({"type":"reply","seq":retry,"data":data}));
            assert_eq!(view.extra[cmd], data);
        }
    }
}

#[cfg(test)]
mod slider_tests {
    use super::*;
    #[test]
    fn slider_hit_testing_matches_the_thumb_and_end_stops() {
        for w in [98., 204., 478.] {
            let rect = R(34., 0., w, 30.);
            for (x, expected) in [(0., 0.), (14., 0.), (w / 2., 0.5), (w - 14., 1.), (w, 1.)] {
                assert!((rect.slider_fraction(rect.0 + x) - expected).abs() < f32::EPSILON);
            }
        }
    }
}
