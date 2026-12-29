use super::weather::weather_condition;
use super::*;
use crate::model::holidays;
use chrono::{Datelike, Days, Local, Months};

pub(super) const BODY_TOP: f32 = 47.;

// Short badge, selected-day caption, ink and background.
fn schedule_tag(date: chrono::NaiveDate) -> Option<(&'static str, &'static str, u32, u32)> {
    Some(match holidays::duty(date)? {
        holidays::Duty::Rest => ("休", "放假", 0xffb42e4c, 0xffffe6eb),
        holidays::Duty::Work => ("班", "补班", 0xff154b9d, 0xffd4e4ff),
    })
}

// The inset, its controls and the scroll range all use the same body metrics.
// Coordinates below are relative to the top edge of the weather card.
struct WeatherCard {
    height: f32,
    week: usize,
}
impl WeatherCard {
    const TOP: f32 = 262. + 36.;
    const PAD: f32 = 9.;
    const BODY: f32 = Self::PAD + 32. + 9.;
    // Match the calendar's row pitch so auto-reveal doesn't cut a date in half.
    const CITY: f32 = 32.;
    const CITY_LABEL: f32 = 36.;
    const CITY_GAP: f32 = 2.;
    const ROW: f32 = 31.;
    const HEADINGS: f32 = 32.;
    const SUMMARY: f32 = 39.;
    const SOURCE: f32 = 26.;
    fn new(extra: &V, has_city: bool) -> Self {
        let searching = extra["search"] == true;
        let week = if has_city && !searching {
            list(&extra["weather-week"]).len()
        } else {
            0
        };
        let content = if searching {
            let count = list(&extra["weather-search"]).len();
            if count == 0 {
                30.
            } else {
                Self::CITY_LABEL + Self::CITY * count as f32 - Self::CITY_GAP
            }
        } else if has_city {
            Self::SUMMARY
                + if week > 0 {
                    8. + Self::HEADINGS + Self::ROW * week as f32
                } else {
                    0.
                }
                + Self::SOURCE
        } else {
            36.
        };
        Self {
            height: Self::BODY + content + Self::PAD,
            week,
        }
    }
    fn footer(&self) -> f32 {
        self.height - Self::PAD - Self::SOURCE
    }
    fn row(i: usize) -> f32 {
        Self::BODY + Self::SUMMARY + 4. + Self::HEADINGS + i as f32 * Self::ROW
    }
    fn scroll(&self, origin: f32, h: f32, current: f32, reveal: bool) -> f32 {
        let top = origin + Self::TOP;
        let limit = (top + self.height - h + 16.).max(0.);
        // On short displays keep the query controls reachable; the rest
        // stays accessible through the existing panel scroll handler.
        if reveal {
            limit.min((top - 47.).max(0.))
        } else {
            current.min(limit)
        }
    }
}
pub(super) fn name(k: &str) -> &'static str {
    match k {
        "controls" => "控制中心",
        "volume" => "声音",
        "brightness" => "显示器亮度",
        "wifi" => "Wi-Fi",
        "bluetooth" => "蓝牙",
        "media" => "正在播放",
        "calendar" => "日历与天气",
        "folders" => "常用文件夹",
        "shelf" => "文件暂存架",
        "trash" => "回收站",
        "power" => "快捷电源",
        "timer" => "计时器",
        "battery" => "电池与电源",
        "group" => "应用分组",
        "menu" => "电源菜单",
        "active" => "当前应用",
        "desktop" => "通知中心",
        "settings" => "偏好设置",
        _ => "Luma Dock",
    }
}
fn playback_time(m: &V) -> String {
    if m["percent"] == true {
        // Only format the caption. Keep the raw position and seek step intact.
        let percent = m["position"].as_f64().unwrap_or_default();
        format!("{}%", percent.clamp(0., 100.).round() as u8)
    } else {
        let dur = |v: &V| format!("{}:{:02}", n(v) as u32 / 60, n(v) as u32 % 60);
        format!("{}  /  {}", dur(&m["position"]), dur(&m["duration"]))
    }
}

#[test]
fn percentage_is_rounded_only_in_the_caption() {
    for (pos, text) in [(-1., "0%"), (42.4999, "42%"), (42.5, "43%"), (102., "100%")] {
        let m = json!({"position":pos, "percent":true});
        assert_eq!(playback_time(&m), text);
        assert_eq!(m["position"], pos);
    }
    assert_eq!(
        playback_time(&json!({"position":65.4, "duration":179.})),
        "1:05  /  2:59"
    );
}

fn filename(t: &str) -> &str {
    t.rsplit(['\\', '/']).find(|q| !q.is_empty()).unwrap_or(t)
}
impl View {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn slider(
        &mut self,
        r: R,
        id: &str,
        value: f32,
        range: [f32; 3],
        cmd: &str,
        key: &str,
        arg: V,
    ) {
        let [lo, hi, step] = range;
        let mut f = ((value - lo) / (hi - lo).max(0.01)).clamp(0., 1.);
        if self.pressed.as_ref().is_some_and(|p| p.0.id == id) {
            f = r.slider_fraction(self.point.0);
        }
        let y = r.cy();
        let len = (r.2 - 28.).max(1.);
        let down = self.pressed.as_ref().is_some_and(|p| p.0.id == id);
        let x = r.0 + 14. + len * f;
        let track = R(r.0 + 5., y - 2.5, r.2 - 10., 5.);
        self.canvas
            .fill(track, 2.5, self.canvas.tone(0x51406992, 0x509bbbdc));
        self.canvas.fill(
            R(track.0, track.1, x - track.0, track.3),
            2.5,
            self.canvas.finish.accent(),
        );
        let approach = self.hover_amount(id, self.hot(r));
        let extra = if self.fx.enabled { approach } else { 0. };
        let knob = R(
            x - 8. - extra,
            y - 8. - extra,
            16. + 2. * extra,
            16. + extra * 2.,
        )
        .pad(if down {
            -1.8
        } else if self.hot(r) {
            -0.6
        } else {
            0.
        });
        let radius = knob.3 * 0.5;
        self.canvas
            .fill(knob.pad(-2.).shift(0., 1.), radius + 2., 0x0d203c66);
        self.canvas
            .fill(knob.pad(-0.7).shift(0., 1.), radius + 0.7, 0x2520416f);
        if !self.canvas.refract_track(knob, down) {
            self.canvas.fill(knob, radius, WHITE);
        }
        self.canvas
            .fill(knob, radius, if down { 0x86ffffff } else { 0xd4ffffff });
        self.canvas.edge(knob, radius, WHITE);
        self.hit(
            r,
            id,
            "slider",
            json!({"lo":lo,"hi":hi,"step":step,"cmd":cmd,"field":key,"param":arg}),
        );
    }
    pub(super) fn entry(&mut self, r: R, key: &str, placeholder: &str, value: &str) {
        let active = self.edit == key;
        self.canvas.fill(
            r,
            10.,
            self.canvas
                .tone(if active { WHITE } else { 0x104a749e }, 0x40243855),
        );
        self.canvas
            .edge(r, 10., if active { BLUE } else { 0x10557598 });
        let mut text = if active { self.field() } else { value.into() };
        if key == "password" {
            text = "•".repeat(text.chars().count());
        }
        if active {
            text.push('│');
        }
        let empty = text.is_empty();
        self.canvas.text(
            R(r.0 + 9., r.1, r.2 - 18., r.3),
            if empty { placeholder } else { &text },
            13.,
            if empty { MUTED } else { INK },
            0,
            0,
        );
        self.hit(
            r,
            key,
            "field",
            json!(if active {
                self.field()
            } else {
                value.to_string()
            }),
        );
    }
    pub(super) fn scroll_end(&mut self, end: f32, top: f32) {
        self.canvas.reset();
        let h = self.h - 15. - top;
        self.limit = (end + self.scroll - self.h + 16.).max(0.);
        if self.scroll > self.limit {
            self.scroll = self.limit;
            self.dirty = true;
        }
        if self.limit > 1. {
            let k = h / (self.limit + h);
            self.canvas.fill(
                R(self.w - 13., top + self.scroll * k, 3., h * k),
                2.,
                0x7092a4bb,
            );
        }
        self.hits.retain(|t| t.r.cy() < self.h - 9.);
    }
    fn island_player(&mut self, d: &V) {
        let m = &d["media"];
        let w = self.w;
        let green = 0xff43dc7d;
        let close = R(w - 50., 15., 28., 28.);
        self.round_icon(close, "close", "close", 11.);
        self.hit(close, "close", "dismiss", V::Null);
        let cover = R(26., 29., 78., 78.);
        self.cover(m, cover, false);
        let title = R(118., 29., w - 173., 29.);
        self.canvas.text(title, s(&m["title"]), 17., WHITE, 1, 0);
        self.canvas.text(
            R(118., 58., w - 151., 22.),
            s(&m["artist"]),
            13.,
            0xd4e2e6ec,
            0,
            0,
        );
        self.canvas.text(
            R(118., 81., w - 174., 20.),
            s(&m["album"]),
            12.,
            0xafa6abb6,
            0,
            0,
        );
        self.wave(w - 48., 91., m, green);
        let timing = m["seek"] == true || n(&m["duration"]) > 0. || m["percent"] == true;
        if timing {
            let rail = R(21., 120., w - 42., 32.);
            let seek = m["seek"] == true;
            let lo = n(&m["seekMin"]);
            let max = if seek {
                n(&m["seekMax"])
            } else if m["percent"] == true {
                100.
            } else {
                n(&m["duration"])
            };
            let pressed = self.pressed.as_ref().is_some_and(|p| p.0.id == "seek");
            let f = if pressed {
                rail.slider_fraction(self.point.0)
            } else {
                ((n(&m["position"]) - lo) / (max - lo).max(0.1)).clamp(0., 1.)
            };
            let track = R(rail.0 + 14., rail.cy() - 2.25, rail.2 - 28., 4.5);
            let x = track.0 + track.2 * f;
            self.canvas.fill(track, 2.25, 0xff292c30);
            self.canvas
                .fill(R(track.0, track.1, x - track.0, track.3), 2.25, green);
            if seek {
                if self.hot(rail) || pressed {
                    self.canvas
                        .fill(R(x - 5., rail.cy() - 5., 10., 10.), 5., WHITE);
                }
                let mut param = m.clone();
                param["action"] = json!("seek");
                self.hit(rail,"seek","slider",json!({"lo":lo,"hi":max,"step":0.1,"cmd":"media","field":"seconds","param":param}));
            }
            let stamp = |t: f32| format!("{}:{:02}", t as u32 / 60, t as u32 % 60);
            let value = lo + f * (max - lo);
            let percent = m["percent"] == true;
            let left = if percent {
                format!("{value:.0}%")
            } else {
                stamp(value)
            };
            self.canvas
                .text(R(track.0, 146., 100., 21.), &left, 12., 0xffb9bdc3, 3, 0);
            if !percent {
                self.canvas.text(
                    R(w - track.0 - 100., 146., 100., 21.),
                    &stamp(n(&m["duration"])),
                    12.,
                    0xffb9bdc3,
                    3,
                    2,
                );
            }
        }
        self.media_buttons(R(24., self.h - 72., w - 48., 44.), m, WHITE);
    }
    pub(super) fn quick(&mut self, d: &V, icons: &HashMap<String, String>) {
        let k = s(&d["quickMode"]);
        let w = self.w;
        let bg = R(7., 5., w - 14., self.h - 12.);
        let joined = d["island"] == true;
        let ink = joined && matches!(k, "media" | "timer");
        if joined {
            let p = &d["prefs"];
            let finish = Finish::get(p);
            let c = if finish.split() && p["matchIsland"] != false {
                if finish.lime() {
                    0xff020304
                } else {
                    finish.capsule().1
                }
            } else {
                bar::island_colors(s(&p["islandTheme"])).1
            };
            self.canvas.bridge(R(w * 0.5 - 43., -1., 86., 7.), c);
        }
        // Very short desktops retain the scrollable calendar layout. Missing
        // observations must not masquerade as live temperatures.
        let reminding = k == "calendar" && self.extra["reminderDay"].is_string();
        if k == "calendar" && !reminding && self.has_weather_detail() {
            self.canvas.night = false;
            self.weather_detail(d, bg);
            return;
        }
        self.canvas.use_finish(&d["prefs"]);
        if ink {
            self.canvas.night = true;
            self.canvas.finish = Finish::Matte;
            self.canvas.shadow(bg, 22.);
            self.canvas.gradient(bg, 22., 0xff050607, 0xff08090b);
            if k == "media"
                && d["expanded"] != true
                && !s(&d["media"]["source"]).is_empty()
                && self.h >= 201.
            {
                self.island_player(d);
                return;
            }
        } else {
            self.canvas.paper(bg, false);
        }
        let selecting = k == "bluetooth" && self.extra["btPick"].is_object();
        let back = reminding || selecting || d["fromCenter"] == true || d["soundPage"] == "mixer";
        let ir = R(20., 12., 32., 32.);
        if back {
            self.round_icon(ir, "back", "back", 14.);
            self.hit(
                ir,
                "back",
                if selecting { "bt-back" } else { "escape" },
                V::Null,
            );
        }
        let x = if back { 60. } else { 26. };
        if k == "group" {
            let title = s(&d["group"]["name"]);
            let editing = self.edit == "name";
            let r = R(24., 13., w - 162., 31.);
            if editing {
                self.entry(r, "name", "文件夹名称", title);
            } else {
                self.canvas.text(r, title, 17., INK, 1, 0);
                self.hit(r, "name", "field", json!(title));
            }
            self.button(
                R(w - 133., 13., 78., 31.),
                "rename",
                if editing { "完成" } else { "重命名" },
                if editing { "rename" } else { "edit-group" },
                json!(title),
                if editing {
                    Button::Accent
                } else {
                    Button::Link
                },
            );
        } else {
            self.canvas.text(
                R(
                    x,
                    11.,
                    w - x - if k == "controls" { 155. } else { 58. },
                    36.,
                ),
                if reminding {
                    "日历提醒"
                } else if selecting {
                    "设备图标"
                } else {
                    name(k)
                },
                if w > 300. { 17. } else { 15. },
                INK,
                1,
                0,
            );
        }
        let close = R(w - 51., 14., 28., 28.);
        self.round_icon(close, "close", "close", 11.);
        self.hit(close, "close", "dismiss", V::Null);
        if k == "controls" {
            let (battery, ac) = super::bar::power();
            let a = R(w - 86., 14., 28., 28.);
            self.round_icon(a, "settings", "settings", 15.);
            self.hit(a, "settings", "center-action", json!("settings"));
            let b = R(w - 168., 14., 75., 28.);
            self.canvas.fill(
                b.pad(2.),
                12.,
                self.canvas.tone(
                    if self.hot(b) { 0xffd6e8ff } else { 0xadffffff },
                    0x2691afe8,
                ),
            );
            self.icon(
                R(b.0 + 4., b.1, 26., 28.),
                "battery",
                18.,
                if ac { 0xff06876a } else { INK },
            );
            let pct = if battery <= 100 {
                format!("{battery}%")
            } else {
                "电源".into()
            };
            self.canvas
                .text(R(b.0 + 28., b.1, 41., 28.), &pct, 12.5, INK, 3, 1);
            self.hit(b, "battery", "center-page", json!("battery"));
        }
        let radio = !selecting && matches!(k, "bluetooth" | "wifi");
        if radio {
            self.radio_header(k, d["devices"][k] == true, x);
        }
        if k == "brightness" {
            self.refresh_button(
                "refresh",
                "刷新显示器",
                "hardware",
                json!({"mode":k,"action":"list"}),
            );
        }
        let header = self.hits.len();
        self.canvas
            .clip(R(12., BODY_TOP, w - 24., self.h - BODY_TOP - 12.));
        let y = 51. - self.scroll;
        let end = match k {
            "bluetooth" if selecting => self.icon_picker(y),
            "calendar" if reminding => self.reminder_page(d, y),
            "calendar" => self.calendar(d, y),
            "timer" => self.timer_page(d, y),
            "controls" | "volume" | "brightness" | "battery" | "wifi" | "bluetooth" => {
                self.devices(d, k, y)
            }
            "folders" => {
                let rows = list(&d["folderPaths"]);
                let preview = d["folderPreview"] == true;
                let cols = if rows.len() > 1 { 2 } else { 1 };
                let width = (w - 38.) / cols as f32;
                let row = if preview { 46. } else { 52. };
                for (i, v) in rows.iter().enumerate() {
                    let path = s(v);
                    let r = R(
                        18. + (i % cols) as f32 * width,
                        y + (i / cols) as f32 * row,
                        width - 6.,
                        row - 6.,
                    );
                    if r.1 < 0. || r.1 > self.h {
                        continue;
                    }
                    self.canvas.inset(r, 11., self.hot(r));
                    self.icon(
                        R(r.0 + 6., r.1, 21., if preview { 25. } else { r.3 }),
                        "folders",
                        17.,
                        BLUE,
                    );
                    self.canvas.text(
                        R(
                            r.0 + 29.,
                            r.1,
                            r.2 - if preview { 34. } else { 53. },
                            if preview { 25. } else { r.3 },
                        ),
                        filename(path),
                        12.,
                        INK,
                        1,
                        0,
                    );
                    if preview {
                        self.canvas.text(
                            R(r.0 + 9., r.1 + 21., r.2 - 17., 20.),
                            path,
                            10.,
                            MUTED,
                            0,
                            0,
                        );
                    }
                    self.hit(
                        r,
                        &format!("folder:{i}"),
                        "folder-shortcut",
                        json!({"action":"open","path":path}),
                    );
                    if !preview {
                        let del = R(r.0 + r.2 - 24., r.1, 24., r.3);
                        self.icon(del, "close", 10., MUTED);
                        self.hit(
                            del,
                            &format!("remove:{i}"),
                            "folder-shortcut",
                            json!({"action":"remove","path":path}),
                        );
                    }
                }
                let y = y
                    + rows.len().div_ceil(cols) as f32 * row
                    + if preview || rows.is_empty() { 0. } else { 7. };
                if preview {
                    self.canvas.text(
                        R(17., y, w - 34., 28.),
                        "拖到目录复制 · 拖到空白处收藏文件夹",
                        12.,
                        BLUE,
                        1,
                        1,
                    );
                } else {
                    self.button(
                        R(18., y, 92., 25.),
                        "add",
                        "＋ 添加目录",
                        "folder-shortcut",
                        json!({"action":"add"}),
                        Button::Accent,
                    );
                    self.canvas.text(
                        R(114., y, w - 133., 25.),
                        s(&d["activeFolderShortcut"]),
                        11.,
                        MUTED,
                        0,
                        2,
                    );
                }
                y + 26.
            }
            "shelf" => {
                for (i, (title, action)) in [
                    ("＋ 文件", "add"),
                    ("＋ 文件夹", "folder"),
                    ("整理", "shelf-tools"),
                    ("清空", "clear"),
                ]
                .iter()
                .enumerate()
                {
                    self.button(
                        R(20. + i as f32 * (w - 36.) / 4., y, (w - 55.) / 4., 31.),
                        action,
                        title,
                        if *action == "shelf-tools" {
                            "shelf-tools"
                        } else {
                            "shelf"
                        },
                        json!({"action":action}),
                        if *action == "clear" {
                            Button::Danger
                        } else {
                            Button::Accent
                        },
                    );
                }
                let mut yy = y + 42.;
                let rows = list(&d["shelfPaths"]);
                if rows.is_empty() {
                    self.icon(R(25., yy + 31., w - 50., 48.), "shelf", 33., BLUE);
                    self.canvas.text(
                        R(25., yy + 79., w - 50., 32.),
                        "拖入文件或文件夹",
                        14.,
                        MUTED,
                        1,
                        1,
                    );
                }
                if !rows.is_empty() {
                    self.canvas.inset(
                        R(19., yy, w - 38., 55. * rows.len() as f32 - 1.),
                        16.,
                        false,
                    );
                }
                for (i, path) in rows.iter().enumerate() {
                    let r = R(19., yy, w - 38., 51.);
                    yy += 55.;
                    if !(-10.0..self.h).contains(&r.1) {
                        continue;
                    }
                    let marked = self.selection.iter().any(|x| x == path);
                    if marked || self.hot(r) {
                        self.canvas.fill(r.pad(2.), 12., 0x2882a7e2);
                    }
                    if marked {
                        self.canvas.outline(r, 14., 1.5, BLUE);
                    }
                    let a = R(21., r.1, 33., 49.);
                    let invalid = list(&self.extra["missing"]).contains(path);
                    self.icon(
                        a,
                        if marked { "connect" } else { "file" },
                        16.,
                        if invalid { 0xffe45745 } else { BLUE },
                    );
                    self.canvas.text(
                        R(55., r.1 + 3., w - 108., 23.),
                        filename(s(path)),
                        13.,
                        INK,
                        1,
                        0,
                    );
                    self.canvas.text(
                        R(55., r.1 + 24., w - 108., 21.),
                        if invalid {
                            "暂时无法访问 · 请检查路径"
                        } else {
                            s(path)
                        },
                        11.,
                        if invalid { 0xffe45745 } else { MUTED },
                        0,
                        0,
                    );
                    self.hit(
                        r,
                        &format!("file:{i}"),
                        "shelf",
                        json!({"action":"locate","path":path}),
                    );
                    self.hit(a, &format!("multi:{i}"), "multi", path.clone());
                    let del = R(w - 52., r.1 + 9., 32., 32.);
                    self.icon(del, "close", 11., MUTED);
                    self.hit(
                        del,
                        &format!("remove:{i}"),
                        "shelf",
                        json!({"action":"remove","path":path}),
                    );
                }
                self.canvas.text(
                    R(
                        20.,
                        yy.max(if rows.is_empty() { y + 160. } else { y + 99. }),
                        w - 40.,
                        26.,
                    ),
                    "点图标多选 · 空格预览 · 移除不删除原件",
                    11.,
                    MUTED,
                    0,
                    1,
                );
                yy + 28.
            }
            "power" => {
                for (i, (id, t)) in [
                    ("lock", "锁屏"),
                    ("sleep", "睡眠"),
                    ("restart", "重启"),
                    ("shutdown", "关机"),
                ]
                .iter()
                .enumerate()
                {
                    let r = R(21. + i as f32 * (w - 36.) / 4., y, (w - 60.) / 4., 62.);
                    self.shortcut(
                        r,
                        id,
                        if *id == "shutdown" { "power" } else { id },
                        t,
                        i == 3,
                    );
                    self.hit(r, id, "power", json!({"action":id}));
                }
                let goal = d["deadline"].as_i64().unwrap_or(0);
                let left = (goal - Local::now().timestamp_millis() + 59999) / 60000;
                self.canvas.text(
                    R(21., y + 74., w - 42., 27.),
                    if left > 0 {
                        "已安排关机"
                    } else {
                        "定时关机"
                    },
                    14.,
                    INK,
                    1,
                    0,
                );
                if left > 0 {
                    self.button(
                        R(21., y + 106., w - 42., 38.),
                        "cancel",
                        &format!("还剩 {left} 分钟 · 取消关机"),
                        "power",
                        json!({"action":"cancel"}),
                        Button::Accent,
                    );
                    self.later(30000);
                } else {
                    for (i, t) in [15, 30, 60, 120].iter().enumerate() {
                        self.button(
                            R(
                                21. + i as f32 * (w - 36.) / 4.,
                                y + 106.,
                                (w - 60.) / 4.,
                                32.,
                            ),
                            &t.to_string(),
                            &format!("{t} 分"),
                            "power",
                            json!({"action":"schedule","minutes":t}),
                            Button::Neutral,
                        );
                    }
                    self.entry(
                        R(21., y + 148., w - 157., 34.),
                        "minutes",
                        "自定义分钟数",
                        "",
                    );
                    self.button(
                        R(w - 128., y + 148., 107., 34.),
                        "schedule",
                        "开始计时",
                        "schedule",
                        V::Null,
                        Button::Accent,
                    );
                }
                y + if left > 0 { 150. } else { 187. }
            }
            "trash" => {
                self.canvas.text(
                    R(22., y, w - 44., 36.),
                    "可拖入项目，移入前会要求确认",
                    12.,
                    MUTED,
                    0,
                    0,
                );
                for (i, (t, id)) in [("打开回收站", "open"), ("清空回收站…", "empty")]
                    .iter()
                    .enumerate()
                {
                    self.button(
                        R(
                            22. + i as f32 * (w - 36.) * 0.5,
                            y + 40.,
                            (w - 52.) * 0.5,
                            39.,
                        ),
                        id,
                        t,
                        "trash",
                        json!(id),
                        if i == 0 {
                            Button::Accent
                        } else {
                            Button::Danger
                        },
                    );
                }
                y + 85.
            }
            "group" => {
                let members = list(&d["group"]["members"]);
                let width = (w - 36.) / 4.;
                let size = (width - 20.).clamp(22., 46.);
                let first = y + 3.;
                for (i, item) in members.iter().enumerate() {
                    let row = first + (i / 4) as f32 * 90.;
                    let cell = R(18. + (i % 4) as f32 * width, row, width, 84.);
                    if cell.1 + cell.3 < BODY_TOP || cell.1 > self.h {
                        continue;
                    }
                    let hot = self.hot(cell);
                    if hot {
                        self.canvas.fill(
                            cell.pad(1.),
                            15.,
                            self.canvas.tone(0x19176dee, 0x285a9aff),
                        );
                    }
                    let icon = R(cell.cx() - size / 2., row + 8., size, size);
                    self.tile(
                        icon,
                        item,
                        icons,
                        s(&d["prefs"]["dockPack"]),
                        if hot { 1. } else { 0. },
                    );
                    self.canvas.text(
                        R(cell.0 + 3., row + 58., width - 6., 21.),
                        s(&item["name"]),
                        12.,
                        INK,
                        0,
                        1,
                    );
                    self.hit(cell, &format!("member:{i}"), "open", item["path"].clone());
                    if hot {
                        let remove = R(cell.0 + width - 24., row, 23., 23.);
                        self.canvas.fill(
                            remove.pad(2.),
                            10.,
                            self.canvas.tone(0xfff8fbff, 0xff334564),
                        );
                        self.canvas.edge(remove.pad(2.), 10., 0x665c79a6);
                        self.canvas.fill(
                            R(remove.cx() - 4.5, remove.cy() - 0.85, 9., 1.7),
                            1.,
                            self.canvas.tone(INK, WHITE),
                        );
                        self.hit(
                            remove,
                            &format!("extract:{i}"),
                            "group",
                            json!({"action":"extract","source":item["path"]}),
                        );
                    }
                }
                let bottom = first + members.len().div_ceil(4) as f32 * 90.;
                self.canvas
                    .fill(R(25., bottom, w - 50., 1.), 0., 0x265c79a6);
                let hint = if !self.over.is_empty() {
                    "松开加入文件夹".to_owned()
                } else {
                    format!("{} 个项目  ·  拖入添加，右键移出", members.len())
                };
                self.canvas
                    .text(R(26., bottom + 2., w - 140., 30.), &hint, 11.5, MUTED, 0, 0);
                self.button(
                    R(w - 110., bottom + 3., 90., 28.),
                    "dissolve",
                    "解散分组",
                    "group",
                    json!({"action":"dissolve"}),
                    Button::Danger,
                );
                bottom + 32.
            }
            "media" => {
                let m = &d["media"];
                if s(&m["source"]).is_empty() {
                    self.canvas
                        .text(R(22., y, w - 44., 47.), "暂无播放内容", 14., MUTED, 0, 1);
                    y + 55.
                } else {
                    let expanded = d["expanded"] == true;
                    let extra = if expanded { 146. } else { 0. };
                    let size = if expanded { 124. } else { 87. };
                    let cover = if expanded {
                        R((w - size) / 2., y + 11., size, size)
                    } else {
                        R(27., y + 7., size, size)
                    };
                    let x = if expanded { 28. } else { cover.0 + size + 13. };
                    let tw = w - x - 27.;
                    let top = y + if expanded { 146. } else { 0. };
                    if expanded {
                        let scene = R(22., y, w - 44., 146.);
                        self.canvas.scenery(scene, 16., self.canvas.night);
                        self.canvas.fill(scene, 16., 0x40122142);
                    }
                    self.canvas.shadow(cover, 16.);
                    self.cover(m, cover, false);
                    self.canvas
                        .text(R(x, top + 4., tw, 30.), s(&m["title"]), 16., INK, 1, 0);
                    self.canvas
                        .text(R(x, top + 34., tw, 22.), s(&m["artist"]), 13., MUTED, 0, 0);
                    self.canvas.text(
                        R(x, top + 57., if expanded { tw - 118. } else { tw }, 24.),
                        s(&m["album"]),
                        12.,
                        MUTED,
                        0,
                        0,
                    );
                    let can_time =
                        m["seek"] == true || n(&m["duration"]) > 0. || m["percent"] == true;
                    if expanded && can_time {
                        let note = playback_time(m);
                        self.canvas
                            .text(R(w - 145., top + 57., 117., 24.), &note, 12., BLUE, 3, 2);
                    }
                    let y = y + extra;
                    let controls = if expanded && can_time {
                        y + 139.
                    } else {
                        y + 112.
                    };
                    self.media_buttons(R(w / 2. - 100., controls, 200., 48.), m, INK);
                    let rail = R(24., if expanded { y + 92. } else { y + 168. }, w - 48., 30.);
                    if m["seek"] == true {
                        let mut a = m.clone();
                        a["action"] = json!("seek");
                        self.slider(
                            rail,
                            "seek",
                            n(&m["position"]),
                            [n(&m["seekMin"]), n(&m["seekMax"]), 0.1],
                            "media",
                            "seconds",
                            a,
                        );
                        if !expanded {
                            let note = playback_time(m);
                            self.canvas.text(
                                R(22., y + 198., w - 44., 22.),
                                &note,
                                12.,
                                MUTED,
                                0,
                                1,
                            );
                        }
                    } else if expanded && can_time {
                        let pos = (n(&m["position"]) / n(&m["duration"]).max(1.)).clamp(0., 1.);
                        self.canvas
                            .fill(R(rail.0, rail.cy() - 2., rail.2, 4.), 2., 0x267899c9);
                        self.canvas
                            .fill(R(rail.0, rail.cy() - 2., rail.2 * pos, 4.), 2., BLUE);
                    }
                    y + if expanded && can_time {
                        190.
                    } else if m["seek"] == true {
                        222.
                    } else {
                        169.
                    }
                }
            }
            _ => y,
        };
        let mut index = 0;
        self.hits.retain_mut(|item| {
            index += 1;
            if index <= header {
                return true;
            }
            if item.r.cy() < BODY_TOP {
                return false;
            }
            // Clip hit targets to the same edge as the scrollable content.
            if item.r.1 < BODY_TOP {
                item.r.3 -= BODY_TOP - item.r.1;
                item.r.1 = BODY_TOP;
            }
            true
        });
        self.scroll_end(end, BODY_TOP);
        if k == "shelf" && self.extra["peek"].is_object() {
            let peek = &self.extra["peek"];
            let boxr = R(16., 48., w - 32., self.h - 65.);
            self.canvas.fill(boxr, 16., 0xff152337);
            let dim = (boxr.3 - 66.).min(boxr.2 - 36.).max(36.);
            self.canvas.artwork(
                R(boxr.cx() - dim / 2., boxr.1 + 7., dim, dim),
                s(&peek["path"]),
                s(&peek["image"]),
                false,
            );
            self.canvas.text(
                R(31., self.h - 72., w - 62., 22.),
                filename(s(&peek["path"])),
                13.,
                WHITE,
                1,
                1,
            );
            self.canvas.text(
                R(31., self.h - 49., w - 62., 22.),
                s(&peek["info"]),
                11.,
                0xffb0c8e0,
                0,
                1,
            );
            self.hit(boxr, "peek-dismiss", "peek-dismiss", V::Null);
        }
        if !self.over.is_empty() {
            self.canvas.edge(bg.pad(2.), 20., BLUE);
        }
    }
    fn calendar(&mut self, d: &V, y: f32) -> f32 {
        const FESTIVE: u32 = 0xffb52e51;
        let city = s(&d["prefs"]["weatherCity"]["name"]);
        let card = WeatherCard::new(&self.extra, !city.is_empty());
        let origin = y + self.scroll;
        let reveal = self.extra["weather-reveal"].take() == true;
        self.scroll = card.scroll(origin, self.h, self.scroll, reveal);
        let y = origin - self.scroll;
        let now = Local::now();
        self.later(60_002 - now.timestamp_millis().rem_euclid(60000) as u64);
        let today = now.date_naive();
        let shift = self.extra["month"].as_i64().unwrap_or(0).clamp(-1200, 1200);
        let t = today.with_day(1).unwrap();
        let m = if shift >= 0 {
            t + Months::new(shift as u32)
        } else {
            t - Months::new((-shift) as u32)
        };
        let first = m - Days::new(m.weekday().num_days_from_monday() as u64);
        let w = self.w;
        self.canvas.text(
            R(23., y, 156., 32.),
            &m.format("%Y 年 %-m 月").to_string(),
            16.,
            INK,
            1,
            0,
        );
        for (i, (b, t)) in [("‹", shift - 1), ("今天", 0), ("›", shift + 1)]
            .iter()
            .enumerate()
        {
            self.button(
                R(w - 154. + 44. * i as f32, y, 41., 30.),
                &format!("month{i}"),
                b,
                "month",
                json!(t),
                if i == 1 {
                    Button::Accent
                } else {
                    Button::Neutral
                },
            );
        }
        let cw = (w - 40.) / 7.;
        let day = label(&self.extra["day"], &today.to_string());
        let selected_day = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").unwrap_or(today);
        let grid = R(19., y + 34., w - 38., 222.);
        self.canvas
            .fill(grid, 16., self.canvas.tone(0x36ffffff, 0x0cffffff));
        self.canvas.fill(
            R(20. + cw * 5., y + 36., cw * 2. - 2., 218.),
            14.,
            0x0c2675ef,
        );
        for (i, t) in ["一", "二", "三", "四", "五", "六", "日"]
            .iter()
            .enumerate()
        {
            self.canvas.text(
                R(20. + i as f32 * cw, y + 36., cw, 23.),
                t,
                11.,
                if i >= 5 { 0xff396cab } else { MUTED },
                0,
                1,
            );
        }
        for i in 0..42 {
            let a = first + Days::new(i);
            let r = R(
                20. + (i % 7) as f32 * cw,
                y + 60. + (i / 7) as f32 * 32.,
                cw,
                31.,
            );
            let selected = a == selected_day;
            let holiday = holidays::on(a);
            let schedule = schedule_tag(a);
            if selected || self.hot(r) {
                let width = if holiday.is_some() || schedule.is_some() {
                    (cw - 4.).min(42.)
                } else {
                    28.
                };
                let tile = if holiday.is_some() {
                    R(r.cx() - width / 2., r.1, width, 30.5)
                } else {
                    R(r.cx() - width / 2., r.1 - 1., width, 24.)
                };
                if selected {
                    self.canvas
                        .fill(tile, if holiday.is_some() { 10. } else { 12. }, BLUE)
                } else {
                    self.canvas.fill(tile, 11., 0x191776ed)
                }
            }
            // Keep all day numbers on the same baseline, even across adjacent festivals.
            let number_width = if let Some((symbol, _, ink, bg)) = schedule {
                let offset = if a.day() < 10 { 1. } else { 4. };
                let badge = R(r.cx() + offset, r.1 + 4., 14., 14.);
                self.canvas.fill(
                    badge,
                    4.,
                    self.canvas.tone(
                        if selected { WHITE } else { bg },
                        if selected { 0xff192f57 } else { 0xff3a3f62 },
                    ),
                );
                self.canvas.text(badge, symbol, 10.5, ink, 1, 1);
                cw - 14.
            } else {
                cw
            };
            self.canvas.text(
                R(r.0, r.1 + 2., number_width, 17.),
                &a.day().to_string(),
                13.5,
                if selected {
                    WHITE
                } else if a == today {
                    BLUE
                } else if a.month() != m.month() {
                    0xff91a1b7
                } else {
                    INK
                },
                if selected { 5 } else { 4 },
                1,
            );
            if let Some(h) = holiday {
                self.canvas.text(
                    R(r.0, r.1 + 17., cw, 14.),
                    h.label(),
                    10.,
                    if selected {
                        WHITE
                    } else if a.month() == m.month() {
                        FESTIVE
                    } else {
                        0xff995d71
                    },
                    0,
                    1,
                );
            }
            let date = a.to_string();
            if list(&d["reminders"]).iter().any(|row| row["day"] == date) {
                let dot = if holiday.is_some() {
                    R(r.0 + 2., r.1 + 2., 4., 4.)
                } else {
                    R(r.cx() - 2., r.1 + 24., 4., 4.)
                };
                self.canvas
                    .fill(dot, 2., self.canvas.tone(0xffdb600b, 0xffffb574));
            }
            self.hit(r, &format!("date{i}"), "day", json!(date));
        }
        let weekday = ["一", "二", "三", "四", "五", "六", "日"]
            [selected_day.weekday().num_days_from_monday() as usize];
        let card_top = y + WeatherCard::TOP;
        let y = card_top - 36.;

        let holiday = holidays::on(selected_day);
        let crowded =
            holiday.is_some_and(|h| h.also.is_some()) && schedule_tag(selected_day).is_some();
        let caption = if crowded {
            selected_day.format("%-m月%-d日").to_string()
        } else {
            format!("{}日  星期{weekday}", selected_day.format("%-m月%-d"))
        };
        self.canvas
            .text(R(25., y + 1., w - 50., 34.), &caption, 13.5, INK, 1, 0);
        let schedule = schedule_tag(selected_day);
        let distance = crate::model::reminders::relative(selected_day, today);
        let distance_width = self.canvas.bar_width(&distance, false).max(30.) + 6.;
        let distance_x = w - 58. - distance_width;
        let mut x = if crowded { 95. } else { 137. };
        if let Some((_, caption, ink, bg)) = schedule {
            let tag = R(x, y + 7., 36., 22.);
            self.canvas.fill(tag, 11., self.canvas.tone(bg, 0xff3a3f62));
            self.canvas.text(tag, caption, 12., ink, 1, 1);
            x += 40.;
        }
        if let Some(h) = holiday {
            let (names, size) = match h.also {
                Some(other) if schedule.is_some() => (format!("{}·{other}", h.name), 11.),
                Some(other) => (format!("{} · {other}", h.name), 12.),
                None => (h.name.to_owned(), 12.),
            };
            let width =
                (names.chars().count() as f32 * size + 14.).min((distance_x - x - 3.).max(1.));
            let tag = R(x, y + 7., width, 22.);
            self.canvas
                .fill(tag, 11., self.canvas.tone(0xffffe6eb, 0x33ff5068));
            self.canvas.text(tag, &names, size, FESTIVE, 1, 1);
        }
        if !city.is_empty()
            && self.extra["search"] != true
            && self.extra["weather-key"] != json!([city, day])
        {
            self.extra["weather-key"] = json!([city, day]);
            self.extra["weather-day"] = V::Null;
            self.call("weather-day", json!(day));
        }
        self.canvas.text(
            R(distance_x, y + 1., distance_width, 34.),
            &distance,
            12.,
            if selected_day < today { MUTED } else { BLUE },
            1,
            2,
        );
        let bell = R(w - 53., y + 2., 32., 32.);
        let saved = list(&d["reminders"]).iter().any(|r| r["day"] == day);
        self.canvas.fill(
            bell.pad(3.),
            13.,
            if self.hot(bell) || saved {
                BLUE
            } else {
                0x201877ff
            },
        );
        self.icon(
            bell,
            "desktop",
            16.,
            if self.hot(bell) || saved { WHITE } else { BLUE },
        );
        if !saved && selected_day >= today {
            let x = bell.cx() + 7.;
            let cy = bell.cy() - 6.;
            self.canvas.fill(R(x - 4., cy - 4., 8., 8.), 4., BLUE);
            self.canvas.line((x - 2., cy), (x + 2., cy), 1.2, WHITE);
            self.canvas.line((x, cy - 2.), (x, cy + 2.), 1.2, WHITE);
        }
        self.hit(bell, "reminder", "reminder-open", json!(day));
        let scene = self.extra["search"] != true
            && !city.is_empty()
            && self.extra["weather-day"]["max"].is_number()
            && card.week == 0
            && self.extra["weather-week"]["failed"] != true;
        let card_rect = R(20., card_top, w - 40., card.height);
        if scene {
            self.canvas.scenery(card_rect, 17., self.canvas.night);
            self.canvas.gradient(card_rect, 17., 0x4716254a, 0x0f152041);
            self.canvas.gradient(card_rect, 17., 0x00102846, 0xdd071530);
            self.canvas.edge(card_rect, 17., 0x4fffffff);
            for button in [
                R(29., card_top + 9., w - 190., 32.),
                R(w - 151., card_top + 13., 48., 24.),
                R(w - 89., card_top + 13., 56., 24.),
            ] {
                self.canvas
                    .fill(button, 11., self.canvas.tone(0xdaffffff, 0xdd1a2c48));
            }
        } else {
            self.canvas.inset(card_rect, 18., false);
        }
        let y = card_top + WeatherCard::PAD;
        self.entry(
            R(29., y, w - 190., 32.),
            "query",
            if city.is_empty() {
                "搜索天气城市"
            } else {
                city
            },
            "",
        );
        self.button(
            R(w - 155., y, 56., 32.),
            "search",
            "查询",
            "search",
            V::Null,
            Button::Accent,
        );
        self.button(
            R(w - 93., y, 64., 32.),
            "week",
            if self.week_pending() {
                "加载中"
            } else if card.week > 0 {
                "收起"
            } else if self.extra["weather-week"]["failed"] == true {
                "重试七天"
            } else {
                "七天"
            },
            "weather-week",
            V::Null,
            Button::Neutral,
        );
        let body = card_top + WeatherCard::BODY;
        if self.extra["search"] == true {
            let found = self.extra["weather-search"].take();
            if !list(&found).is_empty() {
                self.canvas.text(
                    R(34., body, w - 68., WeatherCard::CITY_LABEL),
                    "选择城市",
                    12.,
                    INK,
                    1,
                    0,
                );
            }
            for (i, a) in list(&found).iter().enumerate() {
                self.button(
                    R(
                        29.,
                        body + WeatherCard::CITY_LABEL + i as f32 * WeatherCard::CITY,
                        w - 58.,
                        WeatherCard::CITY - WeatherCard::CITY_GAP,
                    ),
                    &format!("city{i}"),
                    &format!("{}  {}", s(&a["name"]), s(&a["region"])),
                    "city",
                    a.clone(),
                    Button::Row(false),
                );
            }
            if list(&found).is_empty() {
                self.canvas.text(
                    R(29., body, w - 58., 30.),
                    if found["failed"] == true {
                        "城市查询失败，请重新查询"
                    } else if found.is_null() {
                        "正在查询…"
                    } else {
                        "未找到城市"
                    },
                    12.,
                    MUTED,
                    0,
                    1,
                );
            }
            self.extra["weather-search"] = found;
        } else if !city.is_empty() {
            let v = &self.extra["weather-day"];
            if v["max"].is_number() {
                let (condition, icon) = weather_condition(&v["code"]);
                let row = body + if scene { 6. } else { 0. };
                icon.draw(&self.canvas, R(34., row, 25., 34.));
                let ink = if scene { WHITE } else { INK };
                self.canvas
                    .text(R(65., row, 87., 34.), condition, 14., ink, 1, 0);
                let temps = format!("{}°  –  {}°", v["min"], v["max"]);
                self.canvas
                    .text(R(150., row, w - 186., 34.), &temps, 15., ink, 5, 2);
            } else if v["failed"] == true {
                self.canvas.text(
                    R(32., body, w - 129., 34.),
                    &format!("{day}   天气获取失败"),
                    13.,
                    MUTED,
                    0,
                    1,
                );
                self.button(
                    R(w - 91., body + 4., 60., 26.),
                    "weather-retry",
                    "重试",
                    "weather-retry",
                    V::Null,
                    Button::Accent,
                );
            } else {
                let note = label(&v["message"], "等待天气数据");
                self.canvas.text(
                    R(27., body, w - 54., 34.),
                    &format!("{day}   {note}"),
                    13.,
                    INK,
                    1,
                    1,
                );
            }
            let width = w - 68.;
            let columns = |top: f32| {
                move |left: f32, right: f32| {
                    R(
                        34. + left * width,
                        top,
                        (right - left) * width,
                        WeatherCard::ROW,
                    )
                }
            };
            if card.week > 0 {
                self.canvas.fill(
                    R(34., body + WeatherCard::SUMMARY - 1., width, 1.),
                    0.,
                    0x20426894,
                );
                let col = columns(card_top + WeatherCard::row(0) - WeatherCard::HEADINGS);
                self.canvas.text(col(0., 0.30), "未来七天", 12., INK, 1, 0);
                self.canvas
                    .text(col(0.30, 0.68), "最低 / 最高", 11.5, MUTED, 0, 1);
                self.canvas.text(col(0.78, 1.), "天气", 11.5, MUTED, 0, 0);
            }
            for (i, row) in list(&self.extra["weather-week"]).iter().enumerate() {
                let col = columns(card_top + WeatherCard::row(i));
                let v = &row["weather"];
                self.canvas
                    .text(col(0., 0.30), s(&row["date"]), 12., MUTED, 0, 0);
                if v["max"].is_number() {
                    self.canvas.text(
                        col(0.30, 0.68),
                        &format!("{}° ~ {}°", v["min"], v["max"]),
                        12.,
                        INK,
                        1,
                        1,
                    );
                    let (condition, icon) = weather_condition(&v["code"]);
                    let caption = col(0.78, 1.);
                    icon.draw(&self.canvas, R(caption.0 - 25., caption.1, 20., caption.3));
                    self.canvas.text(caption, condition, 12., MUTED, 0, 0);
                } else {
                    self.canvas
                        .text(col(0.30, 1.), "暂无天气数据", 12., MUTED, 0, 1);
                }
            }
            let mut footer = R(29., card_top + card.footer(), w - 58., WeatherCard::SOURCE);
            let failed = self.extra["weather-week"]["failed"] == true;
            if failed {
                // Keep the month header in place when a weekly request fails.
                let source_w = 106.;
                self.canvas.text(
                    R(footer.0, footer.1, footer.2 - source_w - 6., footer.3),
                    "七天预报暂时无法获取",
                    12.,
                    MUTED,
                    0,
                    1,
                );
                footer.0 += footer.2 - source_w;
                footer.2 = source_w;
            }
            if scene {
                let link = R(footer.0, footer.1 + 3., footer.2, footer.3);
                self.canvas
                    .text(link, "天气数据  ·  Open-Meteo", 11.5, WHITE, 0, 1);
                self.hit(link, "source", "weather-source", V::Null);
            } else {
                self.button(
                    footer,
                    "source",
                    if failed {
                        "Open-Meteo"
                    } else {
                        "天气数据  ·  Open-Meteo"
                    },
                    "weather-source",
                    V::Null,
                    Button::Link,
                );
            }
        } else {
            self.canvas.text(
                R(29., body, w - 58., 36.),
                "选择城市即可查看天气和未来七天预报",
                12.,
                MUTED,
                0,
                1,
            );
        }
        card_top + card.height
    }
}

#[cfg(test)]
mod weather_layout_tests {
    use super::*;
    #[test]
    fn weather_codes_distinguish_precipitation_clouds_and_missing_data() {
        for (code, expected) in [
            (0, "晴"),
            (2, "多云"),
            (3, "阴"),
            (45, "雾"),
            (61, "小雨"),
            (65, "大雨"),
            (67, "冻雨"),
            (73, "中雪"),
            (80, "阵雨"),
            (95, "雷暴"),
            (99, "雷暴伴冰雹"),
        ] {
            assert_eq!(weather_condition(&json!(code)).0, expected);
        }
        assert_eq!(weather_condition(&json!(2.0)).0, "多云");
        for bad in [
            V::Null,
            json!(-1),
            json!(4),
            json!(3.5),
            json!("0"),
            json!(100),
        ] {
            assert_eq!(weather_condition(&bad).0, "未知");
        }
    }
    #[test]
    fn failed_week_does_not_scroll_the_month_header_out_of_view() {
        let failed = WeatherCard::new(&json!({"weather-week":{"failed":true}}), true);
        let retry = WeatherCard::new(&json!({"weather-week":null}), true);
        assert_eq!(failed.week, 0);
        assert_eq!(failed.height, retry.height);
        assert_eq!(failed.scroll(51., 492., 0., true), 0.);
        assert_eq!(retry.footer(), WeatherCard::BODY + WeatherCard::SUMMARY);
    }
    #[test]
    fn card_encloses_every_row_and_source_and_collapses() {
        for count in 0..=7 {
            let c = WeatherCard::new(&json!({"weather-week":vec![V::Null;count]}), true);
            assert!(c.footer() >= WeatherCard::BODY + 34.);
            for i in 0..count {
                assert!(WeatherCard::row(i) + WeatherCard::ROW <= c.footer());
            }
            let y = 51. + WeatherCard::TOP;
            let scroll = c.scroll(51., 492., 0., true);
            assert!(y - scroll >= 47. && y + c.height - scroll <= 476.);
            if count == 0 {
                assert_eq!(c.scroll(51., 492., 230., false), 0.);
            }
            let short = c.scroll(51., 300., 0., true);
            assert!(y - short >= 47.);
        }
    }
    #[test]
    fn city_results_replace_forecast_and_fit_inside_the_card() {
        for count in 1..=8 {
            let c = WeatherCard::new(
                &json!({"search":true,"weather-search":vec![V::Null;count],"weather-week":[{},{}]}),
                true,
            );
            assert_eq!(c.week, 0);
            assert!(
                WeatherCard::BODY
                    + WeatherCard::CITY_LABEL
                    + (count - 1) as f32 * WeatherCard::CITY
                    + 30.
                    + WeatherCard::PAD
                    <= c.height
            );
            let scroll = c.scroll(51., 492., 0., true);
            let first = 51. + 60. - scroll;
            for row in 0..6 {
                let top = first + row as f32 * 32.;
                assert!(top >= 47. || top + 25. <= 47., "cut date at {top}");
            }
        }
    }
}
