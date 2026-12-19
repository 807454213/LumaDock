use super::*;
use chrono::{Datelike, Local, Timelike};
use windows_sys::Win32::System::Power::*;
pub(super) fn power() -> (u8, bool) {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe {
        GetSystemPowerStatus(&mut p);
    }
    (p.BatteryLifePercent, p.ACLineStatus == 1)
}
pub(super) fn glass(c: &mut Canvas, r: R, radius: f32, p: &V, bar: bool) {
    let a = n(&p[if bar { "barOpacity" } else { "dockOpacity" }]);
    if a < 0.1 {
        return;
    }
    let (t, b) = match s(&p["theme"]) {
        "pearl" => (0xf6fbff, 0xc6dafa),
        "ink" => (0x2c2e3b, 0x0e1018),
        _ if bar => (0x1e3b57, 0x132c43),
        _ => (0x435e7c, 0x203752),
    };
    let alpha = (a * 2.55).round() as u32;
    let light = (a / 48.).sqrt().min(1.);
    if !bar {
        c.shadow(r, radius);
    }
    c.gradient(r, radius, t | (alpha << 24), b | (alpha << 24));
    c.rim(r, radius, if bar { light * 0.49 } else { light * 0.88 });
    c.edge(
        r,
        radius,
        ((light * if bar { 46. } else { 98. }) as u32) << 24 | 0xffffff,
    );
}
pub(super) fn island_colors(theme: &str) -> (u32, u32, u32) {
    match theme {
        "pearl" => (0xfffcfdff, 0xffd6e3f3, INK),
        "aurora" => (0xf51d595e, 0xf21d1549, WHITE),
        "glass" => (0xc45d7891, 0xc81c324f, WHITE),
        "sunset" => (0xffa54847, 0xff422037, WHITE),
        _ => (0xff101216, 0xff030407, WHITE),
    }
}
fn estimate(t: &str, px: f32) -> f32 {
    t.chars()
        .map(|c| if c.is_ascii() { 0.59 } else { 1. })
        .sum::<f32>()
        * px
}
impl View {
    pub(super) fn cover(&mut self, m: &V, r: R, small: bool) {
        let key = format!(
            "{}|{}|{}|{}",
            m["source"], m["title"], m["artist"], m["album"]
        );
        if self.media_key != key {
            self.media_key = key;
            self.extra["cover"] = V::Null;
            self.call(
                if small { "island-cover" } else { "media-cover" },
                m.clone(),
            );
            self.extra["cover-req"] = json!(self.seq);
        }
        if !self
            .canvas
            .artwork(r, &self.media_key, s(&self.extra["cover"]), small)
        {
            let rad = if small { r.2 / 2. } else { 16. };
            self.canvas.gradient(r, rad, 0xff826ee6, 0xff344990);
            if small {
                self.canvas.fill(r.pad(5.), 7., 0x38ffffff);
                self.canvas.fill(r.pad(7.2), 4., 0xffe8dbff);
            } else {
                self.canvas.fill(r.pad(8.), r.2 * 0.5, 0xed101532);
                for i in 0..5 {
                    self.canvas
                        .edge(r.pad(10. + i as f32 * 3.5), r.2 * 0.5, 0x284a94c4);
                }
                self.canvas
                    .gradient(r.pad(r.2 * 0.34), 20., 0xfff29db2, 0xff956aed);
                self.canvas.fill(r.pad(r.2 * 0.46), 4., 0xee10152b);
            }
            self.canvas.rim(r, rad, 0.47);
        }
    }
    pub(super) fn media_buttons(&mut self, r: R, m: &V, fg: u32) {
        let size = r.2 / 3.;
        for (i, k) in [
            "previous",
            if m["playing"] == true {
                "pause"
            } else {
                "play"
            },
            "next",
        ]
        .iter()
        .enumerate()
        {
            let a = R(r.0 + i as f32 * size, r.1, size, r.3);
            let big = r.3 >= 40.;
            let middle = i == 1;
            let glow = self.hot(a);
            let enabled = m[*k] == true;
            let d = if big && middle {
                48.
            } else if big {
                37.
            } else {
                a.3.min(size) - 3.
            };
            let circle = R(a.cx() - d / 2., a.cy() - d / 2., d, d);
            if big {
                self.canvas.lens(
                    if glow && self.pressed.is_some() {
                        circle.pad(1.)
                    } else {
                        circle
                    },
                    26.,
                    glow,
                    middle && enabled,
                );
            } else if glow {
                self.canvas.fill(circle, d, 0x45889ab0);
            }
            let color = if !enabled {
                MUTED
            } else if big && middle {
                WHITE
            } else {
                fg
            };
            if *k == "pause" {
                let h = if big { 16. } else { 10. };
                for side in [-1., 1.] {
                    self.canvas.fill(
                        R(
                            a.cx() + side * h * 0.22 - h * 0.12,
                            a.cy() - h * 0.5,
                            h * 0.24,
                            h,
                        ),
                        1.3,
                        color,
                    )
                }
            } else {
                self.icon(
                    a,
                    k,
                    if big {
                        if middle {
                            19.
                        } else {
                            16.
                        }
                    } else {
                        (size * 0.52).min(18.)
                    },
                    color,
                );
            }
            if enabled {
                self.hit(
                    a,
                    &format!("island-{k}"),
                    "media",
                    json!({"source":m["source"],"action":k}),
                );
            }
        }
    }
    pub(super) fn quick_hit(&mut self, r: R, key: &str, mode: &str) {
        self.hit(r, key, "quick", json!({"x":r.cx(),"mode":mode}));
    }
    pub(super) fn finder(&mut self, d: &V, dt: f32) {
        let p = &d["prefs"];
        let l = &p["barLayout"];
        let dev = &d["devices"];
        let m = &d["media"];
        let now = Local::now();
        let delay = if p["showSeconds"] == true {
            1000
        } else {
            60000 - now.second() as u64 * 1000
        };
        self.later(delay - now.timestamp_subsec_millis() as u64 + 4);
        let time = now
            .format(match (p["timeFormat"] == "12", p["showSeconds"] == true) {
                (true, true) => "%I:%M:%S %p",
                (true, false) => "%I:%M %p",
                (false, true) => "%H:%M:%S",
                _ => "%H:%M",
            })
            .to_string();
        let day = now
            .format(match s(&p["dateFormat"]) {
                "iso" => "%Y-%m-%d",
                "md" => "%-m.%-d",
                "long" => "%Y年%-m月%-d日",
                "slash" => "%Y/%m/%d",
                "none" => "",
                _ => "%-m月%-d日",
            })
            .to_string();
        let week = ["一", "二", "三", "四", "五", "六", "日"]
            [now.weekday().num_days_from_monday() as usize];
        let full = if self.hover.starts_with("island") || self.hover == "calendar" {
            format!("{}  星期{}", now.format("%Y年%-m月%-d日"), week)
        } else if p["showWeekday"] == true {
            format!("{day}  周{week}")
        } else {
            day
        };
        let h = self.h - 5.;
        glass(&mut self.canvas, R(0., 0., self.w, h), 11., p, true);
        let dark = p["theme"] == "pearl" && n(&p["barOpacity"]) > 45.;
        let fg = if dark { INK } else { WHITE };
        let enabled = |id: &str| !list(&l["hidden"]).iter().any(|x| x == id);
        let center = p["centerClock"] == true && enabled("calendar");
        let dynamic = center && p["clockStatus"] == true;
        let music =
            p["islandMusic"] == true && !s(&m["title"]).is_empty() && !s(&m["source"]).is_empty();
        let countdown =
            ((d["deadline"].as_i64().unwrap_or_default() - now.timestamp_millis() + 59999) / 60000)
                .max(0);
        let update = d["updateProgress"].is_object();
        let mut note = String::new();
        let mut mode = "calendar";
        let hover = self.hover.starts_with("island");
        if dynamic {
            if !self.over.is_empty() {
                mode = if self.over == "folders" {
                    "folders"
                } else {
                    "shelf"
                };
                note = if mode == "folders" {
                    "松手收藏文件夹"
                } else {
                    "松手暂存"
                }
                .into();
            } else if !self.toast.is_empty() {
                note = self.toast.clone();
                mode = if note.contains("收藏") {
                    "folders"
                } else if note.contains("暂存") {
                    "shelf"
                } else if note.contains("亮度") {
                    "brightness"
                } else {
                    "volume"
                }
            } else if music {
                note = s(&m["title"]).into();
                mode = "media";
            } else if countdown > 0 {
                note = format!("关机 {countdown} 分");
                mode = "power";
            } else if update {
                note = format!("更新 {}%", d["updateProgress"]["percent"]);
                mode = "update";
            }
        }
        let tw = estimate(&time, 14.) + 19.;
        let nw = if !note.is_empty() {
            estimate(&note, 12.).min(150.)
                + 40.
                + if mode == "media" {
                    if hover {
                        78.
                    } else {
                        22.
                    }
                } else {
                    0.
                }
        } else if full.is_empty() {
            0.
        } else {
            estimate(&full, 12.) + if dynamic { 39. } else { 19. }
        };
        let target = (tw + nw + 5.).min(self.w * 0.45);
        let target = if mode == "media" || !self.over.is_empty() {
            target.max((tw + 78.).min(self.w * 0.45))
        } else {
            target
        };
        if !dynamic || self.pill == 0. || p["motion"] != true || (target - self.pill).abs() < 0.6 {
            self.pill = target;
        } else {
            self.pill += (target - self.pill) * (1. - (-dt * 26.).exp());
            self.animate();
        }
        let cw = self.pill;
        let cy = h * 0.5;
        let (level, ac) = power();
        if let Some(old) = self.extra["ac"].as_bool() {
            if old != ac {
                self.notify(if ac { "接通电源" } else { "电池供电" })
            }
        }
        self.extra["ac"] = json!(ac);
        for side in ["left", "right"] {
            let mut entries = vec![];
            for item in list(&l[side]) {
                let id = s(item);
                if !enabled(id) || (id == "calendar" && center) {
                    continue;
                }
                let text = match id {
                    "settings" => "偏好设置".into(),
                    "desktop" => "通知中心".into(),
                    "calendar" => format!("{full}  {time}"),
                    "active" => {
                        if d["active"] == "桌面" {
                            "访达".into()
                        } else {
                            label(&d["active"], "Luma Dock")
                        }
                    }
                    "brightness" | "volume"
                        if p[format!("{id}Percent")] == true && dev[id].is_number() =>
                    {
                        format!("{}%", dev[id])
                    }
                    "battery" if p["batteryPercent"] == true && level <= 100 => format!("{level}%"),
                    _ => String::new(),
                };
                let size = if matches!(id, "active" | "settings" | "calendar") {
                    0.
                } else {
                    n(&p["barIconSize"])
                };
                let w = n(&p["barGap"]).max(7.)
                    + size
                    + if text.is_empty() {
                        0.
                    } else {
                        estimate(&text, 13.).min(190.) + 6.
                    };
                entries.push((id, text, size, w));
            }
            let total: f32 = entries.iter().map(|x| x.3).sum();
            let room = if center {
                (self.w - cw) * 0.5 - 22.
            } else {
                self.w * if side == "left" { 0.42 } else { 0.58 } - 16.
            };
            let scale = (room / total.max(1.)).clamp(0.15, 1.);
            let mut x = if side == "left" {
                12.
            } else {
                self.w - total * scale - 12.
            };
            for (id, text, sz, width) in entries {
                let width = width * scale;
                let sz = sz
                    * scale
                    * match s(&p["devicePack"]) {
                        "tabler" => 0.88,
                        "fluent" => 1.1,
                        _ => 1.,
                    };
                let mut r = R(x, cy - 15., width, 30.);
                x += width;
                if p["barDragSnap"] == false && l["positions"][id].is_number() {
                    r.0 = (n(&l["positions"][id]) * self.w - width / 2.)
                        .clamp(0., (self.w - width).max(0.));
                }
                let selected = d["quickMode"] == id;
                let hot = self.hot(r);
                if hot || selected {
                    self.canvas
                        .fill(r, 8., if dark { 0x20204d73 } else { 0x30ffffff });
                }
                let mut color = fg;
                if (!self.over.is_empty() || self.extra["dragging"]["data"] == true)
                    && matches!(id, "folders" | "shelf")
                {
                    let matched = self.over == id;
                    let t = self.drag_time.elapsed().as_secs_f32() / 0.34;
                    let v = if t < 1. && p["motion"] == true {
                        self.animate();
                        (t * std::f32::consts::PI).sin() * 1.7
                    } else {
                        0.
                    };
                    let lens = R(r.cx() - 14., cy - 14., 28., 28.).pad(-v);
                    let accent = if id == "folders" {
                        0xffffd069
                    } else {
                        0xff76ddff
                    };
                    self.canvas.gradient(
                        lens,
                        16.,
                        if matched { 0xfffff9de } else { 0xff416586 },
                        if matched { accent } else { 0xff112544 },
                    );
                    self.canvas.rim(lens, 16., 0.92);
                    self.canvas.edge(lens, 16., 0xdde9faff);
                    color = if matched { INK } else { accent };
                    if matched {
                        let b = R(r.cx() + 6., 0., 13., 13.);
                        self.canvas.fill(b, 7., INK);
                        self.canvas.text(b, "+", 12., WHITE, 3, 1);
                    }
                }
                let gap = if text.is_empty() || sz == 0. {
                    0.
                } else {
                    6. * scale
                };
                let tw = if text.is_empty() {
                    0.
                } else {
                    (estimate(&text, 13.).min(190.) * scale).min((r.2 - sz - gap).max(0.))
                };
                let ir = R(r.cx() - (sz + gap + tw) * 0.5 - 1., r.1, sz + 2., r.3);
                let tr = if sz == 0. {
                    r
                } else {
                    R(ir.0 + sz + 1. + gap - 2., r.1, tw + 4., r.3)
                };
                let numeric = matches!(id, "volume" | "brightness" | "battery");
                if sz > 0. {
                    let ic = if id == "volume" && dev["muted"] == true {
                        "mute"
                    } else {
                        id
                    };
                    if !dark {
                        self.icon(ir.shift(0., 1.), ic, sz, 0xc80a1a31);
                    }
                    if p["devicePack"] == "duotone" && self.over.is_empty() {
                        let accent = if dark { 0x500067d9 } else { 0x716bcdff };
                        self.icon(ir.shift(0.9, 0.95), ic, sz, accent);
                    }
                    self.icon(ir, ic, sz, color);
                    if p["devicePack"] == "solid" {
                        self.icon(ir.shift(0.55, 0.), ic, sz, color);
                    }
                    if id == "shelf" && n(&d["shelfCount"]) > 0. && self.over.is_empty() {
                        self.canvas.fill(R(ir.0 + sz, 5., 6., 6.), 4., 0xff65dfff);
                    }
                }
                if !text.is_empty() {
                    if !dark {
                        self.canvas.text(
                            tr.shift(0., 1.),
                            &text,
                            13. * scale,
                            0xd5021225,
                            if numeric { 3 } else { 1 },
                            1,
                        );
                    }
                    self.canvas.text(
                        tr,
                        &text,
                        13. * scale,
                        color,
                        if numeric { 3 } else { 1 },
                        1,
                    );
                    if id == "active" && p["barDragSnap"] != false {
                        self.canvas.fill(
                            R(r.0 + r.2 - 0.5, cy - 7., 1., 14.),
                            0.5,
                            if dark { 0x33182950 } else { 0x52ffffff },
                        );
                    }
                }
                match id {
                    "desktop" | "settings" => self.hit(
                        r,
                        id,
                        "system",
                        json!(if id == "desktop" {
                            "notifications"
                        } else {
                            "settings"
                        }),
                    ),
                    "active" => self.hit(r, id, "noop", V::Null),
                    _ => self.quick_hit(r, id, if id == "menu" { "power" } else { id }),
                }
            }
        }
        if center {
            let a = R((self.w - cw) / 2., cy - 14., cw, 28.);
            if !dynamic {
                let txt = format!("{full}  {time}");
                self.canvas
                    .text(a.shift(0., 1.), &txt, 13., 0xb3112233, 1, 1);
                self.canvas.text(a, &txt, 13., fg, 1, 1);
                self.quick_hit(a, "calendar", "calendar");
                return;
            }
            let (u, v, tc) = island_colors(s(&p["islandTheme"]));
            let base = if self.pressed.is_some() && self.hot(a) {
                a.pad(0.9)
            } else {
                a
            };
            self.canvas.shadow(base, 14.);
            self.canvas
                .fill(base.pad(-0.4).shift(0., 1.), 14.5, 0x38101c33);
            self.canvas.gradient(base, 14., u, v);
            let strength = match s(&p["islandTheme"]) {
                "obsidian" => 0.18,
                "glass" => 0.94,
                "pearl" => 0.8,
                _ => 0.48,
            };
            self.canvas.rim(base, 14., strength);
            self.canvas
                .edge(base, 14., if hover { 0x5fffffff } else { 0x23ffffff });
            let tm = R(a.0 + cw - tw - 3., a.1, tw, a.3);
            let left = R(a.0, a.1, tm.0 - a.0, a.3);
            self.quick_hit(
                if note.is_empty() { a } else { tm },
                "island-time",
                "calendar",
            );
            if note.is_empty() {
                if !full.is_empty() {
                    let face = R(left.0 + 5., cy - 9., 18., 18.);
                    let pale = tc == INK;
                    let dial = if pale { WHITE } else { 0xff151e31 };
                    self.canvas.gradient(
                        face,
                        10.,
                        if pale { 0xff33587b } else { WHITE },
                        if pale { 0xff12203b } else { 0xffd9e5fa },
                    );
                    for (angle, len, width) in [
                        (
                            now.hour() as f32 * 30. + now.minute() as f32 * 0.5,
                            4.3,
                            1.45,
                        ),
                        (now.minute() as f32 * 6., 6.2, 1.12),
                    ] {
                        let (sn, cs) = angle.to_radians().sin_cos();
                        self.canvas.line(
                            (face.cx(), cy),
                            (face.cx() + len * sn, cy - len * cs),
                            width,
                            dial,
                        );
                    }
                    self.canvas
                        .fill(R(face.cx() - 1.18, cy - 1.18, 2.36, 2.36), 1.2, 0xffef684d);
                    self.canvas.text(
                        R(left.0 + 25., left.1, left.2 - 29., left.3),
                        &full,
                        12.,
                        tc & 0xffffff | 0xe9000000,
                        0,
                        1,
                    );
                }
            } else {
                let icon = R(left.0 + 5., a.1 + 4., 20., 20.);
                let mut tx = R(icon.0 + 23., a.1, left.2 - 30., 28.);
                if mode == "media" {
                    self.cover(m, icon, true);
                    self.quick_hit(left, "island-song", "media");
                    if hover {
                        tx.2 -= 76.;
                        self.media_buttons(R(tm.0 - 76., a.1, 76., 28.), m, tc);
                    } else {
                        tx.2 -= 21.;
                        let anim = m["playing"] == true && p["motion"] == true;
                        for i in 0..4 {
                            let v = if anim {
                                (self.epoch.elapsed().as_secs_f32() * 7. + i as f32 * 1.43).sin()
                                    * 4.
                            } else if i % 2 == 0 {
                                -2.
                            } else {
                                1.
                            };
                            self.canvas.fill(
                                R(tm.0 - 19. + i as f32 * 4., cy - 4. - v * 0.5, 2.4, 8. + v),
                                2.,
                                0xff84ead5,
                            );
                        }
                        if anim {
                            self.later(48);
                        }
                    }
                } else {
                    self.icon(icon, mode, 14., tc);
                    if mode == "update" {
                        self.hit(left, "island-activity", "open-update", V::Null);
                        self.canvas.fill(
                            R(
                                tx.0,
                                cy + 10.,
                                tx.2 * n(&d["updateProgress"]["percent"]) / 100.,
                                2.,
                            ),
                            1.,
                            0xff61ccfc,
                        );
                    } else {
                        self.quick_hit(left, "island-activity", mode);
                    }
                }
                self.canvas.text(tx, &note, 12., tc, 0, 0);
                if matches!(mode, "volume" | "brightness") && dev[mode].is_number() {
                    self.canvas.fill(
                        R(tx.0, cy + 10., tx.2 * n(&dev[mode]) / 100., 2.),
                        1.,
                        0xff61ccfc,
                    );
                }
            }
            self.canvas.text(tm, &time, 14., tc, 5, 1);
            if nw > 0. {
                self.canvas.fill(
                    R(tm.0 - 1., cy - 1., 2.5, 2.5),
                    2.,
                    tc & 0xffffff | 0x77000000,
                );
            }
            if (mode == "media" && (countdown > 0 || update)) || (mode == "power" && update) {
                let r = R(a.0 + cw + 4., cy - 12., 24., 24.);
                self.canvas.shadow(r, 12.);
                self.canvas.gradient(r, 12., u, v);
                self.canvas.rim(r, 12., strength);
                if countdown > 0 && mode != "power" {
                    self.icon(r, "timer", 13., tc);
                    self.quick_hit(r, "island-extra", "power")
                } else {
                    self.icon(r, "update", 13., tc);
                    self.hit(r, "island-extra", "open-update", V::Null);
                }
            }
        }
    }
}
