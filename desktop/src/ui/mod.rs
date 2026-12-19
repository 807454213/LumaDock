//! All user-facing surfaces share a native painter and a single STA.
//! Pixels are redrawn only for changed state, input or a scheduled animation.
mod bar;
mod canvas;
mod composition;
mod devices;
mod dock;
mod interaction;
mod material;
mod panel;
mod settings;
mod symbols;
use crate::{
    model::{geometry::Rect, views::Role},
    platform::{self, Event, Source},
    Result,
};
use canvas::{Canvas, R};
pub use composition::Runtime;
use serde_json::{json, Value as V};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use windows_sys::Win32::Foundation::HWND;
const INK: u32 = 0xff122442;
const MUTED: u32 = 0xff516781;
const BLUE: u32 = 0xff1268ee;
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
    Right(i32, i32),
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
    pub hits: Vec<Hit>,
    source: Source,
    data: V,
    scale: f32,
    w: f32,
    h: f32,
    dirty: bool,
    focus: bool,
    deadline: Option<Instant>,
    last: Option<Instant>,
    frame_tick: Option<Instant>,
    period: Duration,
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
    hover_time: Instant,
    tab: String,
    scroll: f32,
    limit: f32,
    extra: V,
    edit: String,
    buffer: Vec<u16>,
    toast: String,
    until: Instant,
    click: String,
    click_time: Instant,
    pill: f32,
    slide: f32,
    zoom: f32,
    tip: Option<usize>,
    media_key: String,
    selection: Vec<String>,
}
impl View {
    pub fn new(source: Source, section: Option<&str>) -> Self {
        let now = Instant::now();
        Self {
            canvas: Canvas::default(),
            hits: vec![],
            source,
            data: V::Null,
            scale: 1.,
            w: 0.,
            h: 0.,
            dirty: true,
            focus: false,
            deadline: None,
            last: None,
            frame_tick: None,
            period: refresh(),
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
            hover_time: now,
            tab: section.unwrap_or("general").into(),
            scroll: 0.,
            limit: 0.,
            extra: json!({}),
            edit: String::new(),
            buffer: vec![],
            toast: String::new(),
            until: now,
            click: String::new(),
            click_time: now,
            pill: 0.,
            slide: 0.,
            zoom: 0.,
            tip: None,
            media_key: String::new(),
            selection: vec![],
        }
    }
    pub fn reveal(&mut self, section: Option<&str>, focus: bool) {
        self.focus = focus;
        self.dirty = true;
        if let Some(t) = section {
            self.tab = t.into();
            self.scroll = 0.;
        }
    }
    pub fn take_focus(&mut self) -> bool {
        std::mem::take(&mut self.focus)
    }
    pub fn update(&mut self, d: V) {
        let f = d["quickFrame"].as_u64().unwrap_or_default();
        if self.frame != f {
            self.buffer.fill(0);
            self.buffer.clear();
            self.frame = f;
            self.extra = json!({});
            self.requests.clear();
            self.scroll = 0.;
            self.pressed = None;
            self.hover.clear();
            self.edit.clear();
            self.selection.clear();
            self.media_key.clear();
            self.toast.clear();
            self.over.clear();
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
                Some("已暂存".into())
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
            }
        }
        if self.source.role == Role::Finder && self.data == d && self.frames > 0 {
            return;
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
        self.requests.insert(self.seq, (cmd.into(), self.frame));
        platform::send(Event::Message(
            self.source,
            json!({"cmd":cmd,"arg":arg,"seq":self.seq,"frame":self.frame}),
        ));
    }
    fn notify(&mut self, t: &str) {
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
            match cmd.as_str() {
                "media-cover" | "island-cover" => {
                    if a.is_string() && self.extra["cover-req"] == v["seq"] {
                        self.extra["cover"] = a.clone();
                        self.dirty = true;
                    }
                }
                "connections" | "weather-week" | "weather-day" | "weather-search"
                | "weather-city" | "weather-source" => {
                    if !a.is_null() {
                        self.extra[&cmd] = a.clone();
                        self.dirty = true;
                    }
                }
                "folders-drop" | "folder-shortcut" | "shelf-drop" | "shelf" | "trash" | "power"
                | "group" | "pref" | "hardware" | "device" | "media" | "hotspot" => {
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
    pub fn refresh_clock(&mut self) {
        self.period = refresh();
        self.dirty = true;
    }
    pub fn reset_graphics(&mut self) {
        self.canvas = Canvas::default();
        self.period = refresh();
        self.dirty = true;
    }
    pub fn due(&self) -> bool {
        self.dirty || self.deadline.is_some_and(|t| t <= Instant::now())
    }
    pub fn wait(&self) -> Option<Duration> {
        self.deadline
            .map(|d| d.saturating_duration_since(Instant::now()))
    }
    fn wake(&mut self, t: Instant) {
        self.deadline = Some(self.deadline.map_or(t, |d| d.min(t)))
    }
    fn later(&mut self, ms: u64) {
        self.wake(Instant::now() + Duration::from_millis(ms))
    }
    fn animate(&mut self) {
        self.wake(self.frame_tick.unwrap_or_else(Instant::now) + self.period)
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
    fn button(&mut self, r: R, key: &str, text: &str, cmd: &'static str, arg: V, active: bool) {
        let hover = self.hot(r);
        let push = hover && self.pressed.as_ref().is_some_and(|q| q.0.id == key);
        let a = if push { r.pad(0.85) } else { r };
        self.canvas.lens(a, 12.0f32.min(a.3 * 0.42), hover, active);
        let tone = if active {
            WHITE
        } else if hover {
            BLUE
        } else {
            INK
        };
        if matches!(text, "‹" | "›" | "×" | "＋") {
            self.icon(
                a,
                match text {
                    "‹" => "left",
                    "›" => "right",
                    "×" => "close",
                    _ => "add",
                },
                12.,
                tone,
            )
        } else {
            self.canvas
                .text(a.pad(1.5), text, 12.5, tone, if active { 1 } else { 0 }, 1);
        }
        self.hit(r, key, cmd, arg);
    }
    pub fn draw(
        &mut self,
        h: HWND,
        b: Rect,
        scale: f32,
        icons: &HashMap<String, String>,
    ) -> Result<()> {
        #[cfg(feature = "verification")]
        let _time = crate::verify::stage(match self.source.role {
            Role::Finder => "finder",
            Role::Dock => "dock",
            Role::Settings => "settings",
            Role::Quick => "quick",
        });
        #[cfg(feature = "verification")]
        let paint_start = Instant::now();
        self.w = b.width as f32 / scale;
        self.h = b.height as f32 / scale;
        self.scale = scale;
        self.canvas
            .begin(h, b.width.round() as i32, b.height.round() as i32, scale)?;
        self.hits.clear();
        self.deadline = None;
        self.dirty = false;
        let now = Instant::now();
        let dt = self
            .last
            .map_or(0.016, |t| now.duration_since(t).as_secs_f32().min(0.035));
        self.last = Some(now);
        let resume = self
            .frame_tick
            .is_none_or(|t| now.saturating_duration_since(t) > self.period * 2);
        self.frame_tick = Some(
            if resume && matches!(self.source.role, Role::Dock | Role::Finder) {
                self.canvas
                    .target()
                    .batch_age()
                    .map(|age| phase_origin(now, self.period, age))
                    .unwrap_or(now)
            } else {
                frame_tick(self.frame_tick, now, self.period)
            },
        );
        if self.until <= now {
            self.toast.clear()
        } else {
            self.wake(self.until);
        }
        let d = std::mem::take(&mut self.data);
        match self.source.role {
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
            Role::Settings => self.settings(&d),
        }
        if !self.toast.is_empty() && matches!(self.source.role, Role::Quick | Role::Settings) {
            let r = R(20., self.h - 50., self.w - 40., 31.);
            self.canvas.fill(r, 14., 0xf01d334d);
            self.canvas.text(r, &self.toast, 12., WHITE, 0, 1);
        }
        self.data = d;
        self.canvas.present()?;
        #[cfg(feature = "verification")]
        {
            self.paint_ms = paint_start.elapsed().as_secs_f64() * 1000.;
        }
        self.frames += 1;
        Ok(())
    }
}
// Hold a gap between drawing and the compositor's previous batch. A clock
// starting right on the boundary can otherwise alternate between skipping a
// batch and submitting twice. Never delay the current frame to adjust phase.
fn phase_origin(now: Instant, period: Duration, age: Duration) -> Instant {
    let p = period.as_secs_f64();
    let delta = 0.30 * p - age.as_secs_f64() % p;
    let offset = if delta < -0.58 * p { delta + p } else { delta };
    if offset >= 0. {
        now + Duration::from_secs_f64(offset)
    } else {
        now - Duration::from_secs_f64(-offset)
    }
}
// Preserve phase across normal scheduler jitter. A late wake or a user press
// outside that window starts a fresh timeline instead of a burst of catch-up frames.
fn frame_tick(last: Option<Instant>, now: Instant, period: Duration) -> Instant {
    last.map(|t| t + period)
        .filter(|t| *t <= now + period / 8 && now <= *t + period / 3)
        .unwrap_or(now)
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
mod rendering_tests {
    use super::*;
    #[test]
    fn cadence_ignores_small_wakeup_jitter_but_skips_old_frames() {
        let epoch = Instant::now();
        let step = Duration::from_micros(16667);
        assert_eq!(frame_tick(None, epoch, step), epoch);
        for i in 1..=120 {
            let previous = epoch + step * (i - 1);
            let wake = epoch + step * i + Duration::from_micros(530);
            assert_eq!(frame_tick(Some(previous), wake, step), epoch + step * i);
        }
        let late = epoch + step * 4;
        assert_eq!(frame_tick(Some(epoch), late, step), late);
        let press = epoch + step / 3;
        assert_eq!(frame_tick(Some(epoch), press, step), press);
    }
    #[test]
    fn first_scheduled_frame_avoids_the_composition_boundary() {
        let now = Instant::now();
        for hz in [30., 60., 75., 120., 144., 165., 240.] {
            let p = Duration::from_secs_f64(1. / hz);
            for n in 0..=300 {
                let age = p.mul_f64(n as f64 / 100.);
                let next = phase_origin(now, p, age) + p;
                let delay = next.duration_since(now);
                assert!(delay >= p.mul_f64(0.41) && delay <= p.mul_f64(1.43));
                let cycles = (delay + age).as_secs_f64() / p.as_secs_f64();
                assert!((cycles.fract() - 0.30).abs() < 0.001);
            }
        }
    }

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
