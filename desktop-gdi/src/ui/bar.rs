use super::*;
use chrono::{Datelike, Local, Timelike};
use windows_sys::Win32::System::Power::*;
fn supply() -> Option<(u8, bool, bool)> {
    let mut p = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut p) } == 0 || p.ACLineStatus > 1 {
        return None;
    }
    Some((
        p.BatteryLifePercent,
        p.ACLineStatus == 1,
        p.ACLineStatus == 1 && p.BatteryFlag != 255 && p.BatteryFlag & 8 != 0,
    ))
}
pub(super) fn power() -> (u8, bool) {
    supply().map_or((255, false), |(level, ac, _)| (level, ac))
}
pub(super) fn glass(c: &mut Canvas, r: R, radius: f32, p: &V, bar: bool) {
    let a = n(&p[if bar { "barOpacity" } else { "dockOpacity" }]);
    if a < 0.1 {
        return;
    }
    let finish = Finish::get(p);
    if finish.split() {
        return c.split_surface(r, radius, finish, a, bar);
    }
    let (t, b) = match s(&p["theme"]) {
        "dawn" if bar => (0x153970, 0x0e2752),
        "dawn" => (0xd8eaff, 0x82abe4),
        "night" => (0x202d54, 0x0d1636),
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
    if bar && matches!(s(&p["theme"]), "dawn" | "night") {
        c.fill(
            R(r.0, r.1 + r.3 - 1., r.2, 1.),
            0.,
            motion::tint(WHITE, 0.17 * light),
        );
        return;
    }
    let ink = match s(&p["theme"]) {
        "ink" | "night" => Ink::Obsidian,
        "dawn" if !bar => Ink::Pearl,
        "pearl" => Ink::Pearl,
        _ => Ink::Ocean,
    };
    c.illuminate(
        r.pad(0.55),
        r,
        radius,
        ink,
        light * if bar { 0.24 } else { 0.54 },
    );
    c.rim(r, radius, if bar { light * 0.23 } else { light * 0.48 });
    // Broken, directional highlights stay shallow even on long bars.
    let span = (r.2 * 0.59).min(420.);
    c.illuminate(
        r,
        R(r.0 + 2., r.1 - 0.8, span, 3.8),
        radius,
        Ink::Edge,
        light * 0.58,
    );
    c.illuminate(
        r,
        R(r.0 + r.2 - span - 3., r.1 + r.3 - 2.8, span, 3.6),
        radius,
        Ink::Edge,
        light * 0.32,
    );
    c.edge(
        r,
        radius,
        ((light * if bar { 33. } else { 82. }) as u32) << 24 | 0xffffff,
    );
}
pub(super) fn island_colors(theme: &str) -> (u32, u32, u32) {
    match theme {
        "pearl" => (0xfffcfdff, 0xffd6e3f3, INK),
        "aurora" => (0xf51d595e, 0xf21d1549, WHITE),
        "glass" => (0xd03a526b, 0xd122354e, WHITE),
        "sunset" => (0xffa54847, 0xff422037, WHITE),
        _ => (0xff101216, 0xff030407, WHITE),
    }
}
pub(super) fn estimate(t: &str, px: f32) -> f32 {
    t.chars()
        .map(|c| if c.is_ascii() { 0.59 } else { 1. })
        .sum::<f32>()
        * px
}
impl View {
    pub(super) fn cover(&mut self, m: &V, r: R, small: bool) {
        let key = format!(
            "{small}|{}|{}|{}|{}",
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
            let rad = if small { (r.2 / 2.).min(12.) } else { 16. };
            self.canvas.gradient(r, rad, 0xfff48965, 0xff284877);
            if small {
                let sun = r.2 * 0.28;
                self.canvas.fill(
                    R(r.cx() - sun * 0.2, r.cy() - sun, sun, sun),
                    sun,
                    0xffffefbe,
                );
                self.canvas.line(
                    (r.0 + r.2 * 0.17, r.cy()),
                    (r.cx() + 0.15 * r.2, r.1 + 0.8 * r.3),
                    r.2 * 0.15,
                    0xff154568,
                );
                self.canvas.line(
                    (r.cx() - 0.16 * r.2, r.1 + 0.8 * r.3),
                    (r.cx() + 0.34 * r.2, r.cy()),
                    r.2 * 0.16,
                    0xff112841,
                );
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
            self.canvas.rim(r, rad, 0.22);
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
            let id = format!("island-{k}");
            let pulse = self.tap_factor(&id);
            let lift = self.hover_amount(&id, self.hot(a));
            let pulse = pulse
                * if self.fx.enabled {
                    1. + lift * 0.07
                } else {
                    1.
                };
            let middle = i == 1;
            let glow = self.hot(a);
            let enabled = m[*k] == true;
            let d = if big && middle {
                40.
            } else if big {
                30.
            } else {
                a.3.min(size) - 3.
            };
            let d = d * pulse;
            let circle = R(a.cx() - d / 2., a.cy() - d / 2., d, d);
            let panel = self.source.role == Role::Quick;
            let player = panel && fg == WHITE && big && size > 82.;
            if player {
                let bg = if middle && enabled {
                    if glow {
                        0xff185233
                    } else {
                        0xff0e3621
                    }
                } else if glow {
                    0xff313236
                } else {
                    0xff1b1c1f
                };
                self.canvas.fill(
                    R(a.0 + 3., a.1, a.2 - 6., a.3).zoom(pulse.min(1.02)),
                    22.,
                    bg,
                );
            } else if panel && middle && enabled {
                self.canvas.fill(
                    circle,
                    d / 2.,
                    if self.canvas.finish.lime() {
                        self.canvas.finish.accent()
                    } else if big || self.canvas.night {
                        BLUE
                    } else {
                        INK
                    },
                );
            } else if big || glow {
                self.canvas.fill(
                    circle,
                    d / 2.,
                    if glow {
                        0x45889ab0
                    } else {
                        self.canvas.tone(0x96ffffff, 0x219dbef4)
                    },
                );
            }
            let color = if !enabled {
                self.canvas.foreground(MUTED)
            } else if player {
                if middle {
                    0xff8bffb6
                } else {
                    WHITE
                }
            } else if panel && middle {
                self.canvas.finish.over_accent()
            } else {
                self.canvas.foreground(fg)
            };
            if *k == "pause" {
                let h = if big { 16. } else { 10. } * pulse;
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
                    } * pulse,
                    color,
                );
            }
            if enabled {
                self.hit(a, &id, "media", json!({"source":m["source"],"action":k}));
            }
        }
    }
    pub(super) fn quick_hit(&mut self, r: R, key: &str, mode: &str) {
        if key.starts_with("island-") {
            self.hit(
                r,
                key,
                "quick",
                json!({"x":self.island.anchor,"mode":mode,"island":true,"forecast":key=="island-weather"}),
            );
        } else {
            self.hit(r, key, "quick", json!({"x":r.cx(),"mode":mode}));
        }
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
        let finish = Finish::get(p);
        let split = finish.split();
        let plate = R(0., 0., self.w, h);
        if !split && !self.canvas.base_sheet(plate, 11., p, true) {
            glass(&mut self.canvas, plate, 11., p, true);
        }
        let dark = p["theme"] == "pearl" && n(&p["barOpacity"]) > 45.;
        let fg = if dark { INK } else { WHITE };
        let enabled = |id: &str| !list(&l["hidden"]).iter().any(|x| x == id);
        let center = p["centerClock"] == true && enabled("calendar");
        let dynamic = center && p["clockStatus"] == true;
        let music = island::music_on(d);
        if (!music || !dynamic) && !self.media_key.is_empty() {
            self.canvas.release_artwork();
            self.media_key.clear();
            self.extra["cover"] = V::Null;
            self.extra["cover-req"] = V::Null;
        }
        let countdown =
            ((d["deadline"].as_i64().unwrap_or_default() - now.timestamp_millis() + 59999) / 60000)
                .max(0);
        let hover = self.hover.starts_with("island") || self.island.drag_from.is_some();
        let supply = supply();
        #[cfg(feature = "verification")]
        let supply = self.island.test_power.or(supply);
        let (level, ac, charging) = supply.unwrap_or((255, false, false));
        if dynamic && supply.is_some() && self.island.power.replace(ac).is_some_and(|old| old != ac)
        {
            self.notify("供电变化");
            self.island.event = "battery";
        }
        let sky = self.sky_reading(d, dynamic);
        let face = if dynamic {
            self.activity(d, countdown, music, (level, ac, charging))
        } else {
            island::Face {
                mode: "calendar",
                label: String::new(),
                symbol: "",
                detail: String::new(),
                extra: None,
            }
        };
        let mode = face.mode;
        let note = face.label;
        let detail_width = if face.detail.is_empty() {
            0.
        } else {
            estimate(&face.detail, 12.) + 10.
        };
        let tw = estimate(&time, 14.) + if dynamic { 12. } else { 19. };
        let nw = if mode == "message" {
            let alert = &d["message"];
            let summary = estimate(s(&alert["body"]), 11.5)
                .max(estimate(s(&alert["title"]), 12.) + estimate(&note, 12.) + 24.);
            if s(&alert["body"]).is_empty() && s(&alert["title"]).is_empty() {
                estimate(&note, 13.) + 101.
            } else {
                summary.clamp(114., 246.) + 44.
            }
        } else if !note.is_empty() {
            estimate(&note, 12.).min(150.)
                + detail_width
                + 40.
                + if mode == "media" { 19. } else { 0. }
        } else if full.is_empty() {
            0.
        } else {
            estimate(&full, 12.) + if dynamic { 39. } else { 19. }
        };
        let max_width = self.w * 0.45;
        let second = if face.extra == Some("media")
            && matches!(mode, "timer" | "power")
            && max_width >= tw + nw + 152.
        {
            (estimate(s(&m["title"]), 12.).min(89.) + 59.).min(max_width - tw - nw - 5.)
        } else {
            0.
        };
        // Keep one real media target during brief interruptions. A compact
        // badge must dispatch exactly like the title, including long press.
        let badge = if music
            && mode != "media"
            && second == 0.
            && self.over.is_empty()
            && (mode == "message" || !self.toast.is_empty())
            && d["reminderAlert"].is_null()
        {
            Some("media")
        } else {
            face.extra.filter(|_| second == 0. && mode != "message")
        };
        let weather_width = sky.as_ref().map_or(0., |(t, _, _)| estimate(t, 13.) + 27.);
        let weather_width = if !matches!(mode, "calendar" | "media" | "timer" | "power")
            || !self.over.is_empty()
            || d["reminderAlert"].is_object()
            || tw + nw + second + weather_width + if mode == "media" { 85. } else { 8. } > max_width
        {
            0.
        } else {
            weather_width
        };
        let target = (tw + nw + second + weather_width + 5.).min(max_width);
        let resting = if mode == "media" || !self.over.is_empty() {
            target.max((tw + 78.).min(self.w * 0.45))
        } else {
            target
        };
        let target = if mode == "media" && hover {
            (resting + 78.).min(self.w * 0.45)
        } else {
            resting
        };
        if !dynamic || self.pill == 0. || !self.fx.enabled {
            self.pill = target;
            self.fx.velocity = 0.;
        } else {
            let next = motion::spring(self.pill, &mut self.fx.velocity, target, dt);
            self.pill = next.clamp(tw.min(self.w * 0.45), self.w * 0.45);
            if self.pill != target || self.fx.velocity != 0. {
                self.animate();
            }
        }
        let cw = self.pill;
        // Only the transport extends towards the left. The pointer stays on the
        // original clock or song while the spring grows and settles.
        let transport = if mode == "media" {
            (cw - resting).clamp(0., 78.)
        } else {
            0.
        };
        let cy = h * 0.5;
        for side in ["left", "right"] {
            let mut entries = vec![];
            for item in list(&l[side]) {
                let id = s(item);
                if !enabled(id) || (id == "calendar" && center) {
                    continue;
                }
                let text = match id {
                    "calendar" => format!("{full}  {time}"),
                    "active" => {
                        if split
                            && (d["active"] == "桌面"
                                || s(&d["active"]).is_empty()
                                || d["active"] == "Luma Dock")
                        {
                            "LUMA".into()
                        } else if d["active"] == "桌面" {
                            "Luma Dock".into()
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
                let size = if matches!(id, "active" | "calendar") {
                    0.
                } else {
                    n(&p["barIconSize"])
                };
                let numeric = matches!(id, "brightness" | "volume" | "battery");
                let tw = self.canvas.bar_width(&text, numeric);
                let w = n(&p["barGap"]).max(7.)
                    + size
                    + tw
                    + if size > 0. && tw > 0. { 5. } else { 0. };
                entries.push((id, text, size, w, tw, numeric));
            }
            let total: f32 = entries.iter().map(|x| x.3).sum();
            let room = if center {
                (self.w - cw
                    + if side == "left" {
                        -transport
                    } else {
                        transport
                    })
                    * 0.5
                    - 22.
                    - if side == "right" && badge.is_some() {
                        28.
                    } else {
                        0.
                    }
            } else {
                self.w * if side == "left" { 0.42 } else { 0.58 } - 16.
            };
            let scale = (room / total.max(1.)).clamp(0.15, 1.);
            let inset = if split { 16. } else { 12. };
            let mut x = if side == "left" {
                inset
            } else {
                self.w - total * scale - inset
            };
            // Never shrink, steal or move a manually positioned icon for the shortcut.
            let manual = p["barDragSnap"] == false
                && l["positions"]
                    .as_object()
                    .is_some_and(|pos| !pos.is_empty());
            let shortcut = side == "right"
                && (split || matches!(s(&p["theme"]), "dawn" | "night"))
                && room - total > 64.
                && !manual;
            if split && (!entries.is_empty() || shortcut) {
                // Draw compact runs around manually spaced buttons, leaving
                // user-defined gaps transparent. Button hit boxes never move.
                let mut spans = Vec::with_capacity(entries.len() + 1);
                if shortcut {
                    spans.push((x - 47., x));
                }
                let mut cursor = x;
                for (id, _, _, width, _, _) in &entries {
                    let width = *width * scale;
                    let left = if manual && l["positions"][*id].is_number() {
                        (n(&l["positions"][*id]) * self.w - width / 2.)
                            .clamp(0., (self.w - width).max(0.))
                    } else {
                        cursor
                    };
                    spans.push((left, left + width));
                    cursor += width;
                }
                spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                let (mut left, mut right) = spans[0];
                let draw = |lo: f32, hi: f32| {
                    let start = (lo - 6.).max(0.);
                    let rect = R(start, 2., (hi + 6.).min(self.w) - start, h - 4.);
                    self.canvas.split_surface(
                        rect,
                        if finish == Finish::Matte { 11. } else { 16. },
                        finish,
                        n(&p["barOpacity"]),
                        true,
                    );
                };
                for &(lo, hi) in &spans[1..] {
                    if lo > right + 14. {
                        draw(left, right);
                        left = lo;
                    }
                    right = hi.max(right);
                }
                draw(left, right);
            }
            if shortcut {
                let button = R(x - 47., cy - 15., 34., 30.);
                if self.hot(button) {
                    self.canvas.fill(button, 10., 0x31ffffff);
                }
                self.icon(
                    button,
                    if p["theme"] == "night" || finish.lime() {
                        "brightness"
                    } else {
                        "moon"
                    },
                    17.,
                    fg,
                );
                self.canvas
                    .fill(R(x - 7., cy - 8., 1., 16.), 0., 0x44ffffff);
                self.hit(button, "appearance", "appearance", V::Null);
            }
            for (id, text, sz, width, text_width, numeric) in entries {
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
                let hover = self.hover_amount(id, hot);
                let strength = if selected { 1. } else { hover };
                let mut pulse = self.tap_factor(id);
                if strength > 0. {
                    let lens = r.pad(1. + (1. - strength) * 2. + (1. - pulse) * 6.);
                    let (u, v) = if dark {
                        (0x21204d73, 0x38204d73)
                    } else {
                        (0x48ffffff, 0x21ffffff)
                    };
                    self.canvas.gradient(
                        lens,
                        11.,
                        motion::tint(u, strength),
                        motion::tint(v, strength),
                    );
                    self.canvas
                        .rim(lens, 11., if selected { 0.55 } else { 0.34 * strength });
                }
                if hover > 0. && self.fx.enabled && n(&p["barOpacity"]) > 0. {
                    self.canvas.illuminate(
                        r,
                        r.pad(-2.).shift(0., 1.5),
                        13.,
                        Ink::Focus,
                        0.66 * hover,
                    );
                }
                let mut raise = if self.fx.enabled { hover * 0.8 } else { 0. };
                let mut color = fg;
                if split && id == "controls" && selected {
                    self.canvas.fill(
                        r.pad(2.),
                        12.,
                        if finish.lime() {
                            finish.accent()
                        } else {
                            WHITE
                        },
                    );
                    color = if finish.lime() {
                        finish.over_accent()
                    } else {
                        BLUE
                    };
                }
                if (!self.over.is_empty() || self.extra["dragging"]["data"] == true)
                    && matches!(id, "folders" | "shelf")
                {
                    let matched = self.over == id;
                    let t = if self.fx.enabled {
                        (self.drag_time.elapsed().as_secs_f32() / 0.45).min(1.)
                    } else {
                        1.
                    };
                    let wave = if t < 1. {
                        self.animate();
                        (t * std::f32::consts::PI).sin()
                    } else {
                        0.
                    };
                    let u = motion::ease(t * 1.5);
                    let breath = (t * std::f32::consts::TAU).sin() * wave;
                    let mut w = 28. * (0.72 + 0.28 * u) + 1.9 * wave;
                    let mut h = w;
                    if matched {
                        w += 2.2 * breath;
                        h -= 2.2 * breath;
                    }
                    let lens = R(r.cx() - w * 0.5, cy - h * 0.5, w, h);
                    pulse *= 0.88 + 0.12 * u + wave * if matched { 0.14 } else { 0.06 };
                    raise += wave * 1.2;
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
                    if matched && t < 1. {
                        // Trace a moving reflection along the top arc only.
                        self.canvas.arc(
                            lens.pad(1.55),
                            199. + t * 104.,
                            36.,
                            1.5,
                            motion::tint(WHITE, wave),
                        );
                        let x = lens.0 + 4. + (w - 8.) * t;
                        self.canvas.line(
                            (x - 2., cy + 5.),
                            (x + 2., cy - 5.),
                            3.,
                            motion::tint(0x99ffffff, wave),
                        );
                    }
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
                let tw = (text_width * scale).min((r.2 - sz - gap).max(0.));
                let ir = R(r.cx() - (sz + gap + tw) * 0.5 - 1., r.1, sz + 2., r.3);
                let tr = if sz == 0. {
                    r
                } else {
                    R(ir.0 + sz + 1. + gap - 2., r.1, tw + 4., r.3)
                };

                let ir = ir.zoom(pulse).shift(0., -raise);
                let tr = tr.shift(0., -raise + (1. - pulse) * 6.);
                let sz = sz * pulse;
                if id == "menu" {
                    let logo = (sz * 1.25).clamp(1., 24.);
                    if split {
                        let col = if finish.lime() {
                            finish.accent()
                        } else {
                            0xff9affee
                        };
                        let pt = |x: f32, y: f32| (ir.cx() + x * logo, ir.cy() + y * logo);
                        for (a, b, c, d) in [
                            (-0.44, 0.26, -0.12, -0.3),
                            (-0.12, -0.3, 0.19, 0.16),
                            (0.19, 0.16, 0.44, -0.16),
                            (-0.12, 0.32, 0., 0.1),
                            (0., 0.1, 0.12, 0.32),
                        ] {
                            self.canvas.line(pt(a, b), pt(c, d), logo * 0.124, col);
                        }
                    } else {
                        self.brand(R(ir.cx() - logo / 2., ir.cy() - logo / 2., logo, logo));
                    }
                } else if sz > 0. {
                    let ic = if id == "volume" && dev["muted"] == true {
                        "mute"
                    } else {
                        id
                    };
                    if !dark {
                        self.icon(ir.shift(0., 1.), ic, sz, 0x99071930);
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
                            0x93021125,
                            if numeric {
                                3
                            } else if id == "active" {
                                1
                            } else {
                                0
                            },
                            1,
                        );
                    }
                    self.canvas.text(
                        tr,
                        &text,
                        13. * scale,
                        color,
                        if numeric {
                            3
                        } else if id == "active" {
                            1
                        } else {
                            0
                        },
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
        if !dynamic || !matches!(mode, "volume" | "brightness" | "update") {
            self.fx.meter = None;
        }
        if center {
            let height = if dynamic { 31. } else { 28. };
            let anchor = if dynamic {
                self.position_island(l, cw, transport, badge.is_some())
            } else {
                self.w * 0.5
            };
            let a = R(anchor - (cw + transport) / 2., cy - height / 2., cw, height);
            let follow = split && p["matchIsland"] != false;
            if !dynamic {
                if split {
                    self.canvas
                        .split_surface(a, 14., finish, n(&p["barOpacity"]), true);
                }
                let txt = format!("{full}  {time}");
                self.canvas
                    .text(a.shift(0., 1.), &txt, 13., 0xb3112233, 1, 1);
                self.canvas.text(a, &txt, 13., fg, 1, 1);
                self.quick_hit(a, "calendar", "calendar");
                return;
            }
            let obsidian = follow && finish.lime() || !follow && s(&p["islandTheme"]) == "obsidian";
            let (u, v, tc) = if obsidian {
                (0xff07080a, 0xff020304, WHITE)
            } else if follow {
                finish.capsule()
            } else {
                island_colors(s(&p["islandTheme"]))
            };
            let held = self
                .pressed
                .as_ref()
                .is_some_and(|v| v.0.id.starts_with("island-"))
                && self.hot(a);
            let compress = if !self.fx.clicks {
                0.
            } else if held {
                1.
            } else if self.click.starts_with("island-")
                && self.click_time.elapsed().as_millis() < 245
            {
                self.animate();
                (1. - motion::tap(self.click_time.elapsed().as_secs_f32() / 0.245, true)) / 0.11
            } else {
                0.
            };
            let base = a.zoom(1. - compress * 0.035);
            // Time ticks must not restart the reveal. Animate only changes to
            // the activity, track or expanded date/transport state.
            use std::hash::{Hash, Hasher};
            let mut hasher = std::hash::DefaultHasher::new();
            (
                mode,
                hover,
                second > 0.,
                weather_width > 0.,
                d["message"]["id"].as_u64(),
            )
                .hash(&mut hasher);
            if matches!(mode, "media" | "bluetooth" | "battery") {
                note.hash(&mut hasher);
            }
            let fingerprint = hasher.finish();
            let t = match self.fx.island {
                Some((key, start)) if self.fx.enabled && fingerprint == key => {
                    (start.elapsed().as_secs_f32() / 0.2).min(1.)
                }
                last => {
                    let start = if last.is_none() || !self.fx.enabled {
                        Instant::now() - Duration::from_millis(201)
                    } else {
                        Instant::now()
                    };
                    self.fx.island = Some((fingerprint, start));
                    if last.is_some() && self.fx.enabled {
                        0.
                    } else {
                        1.
                    }
                }
            };
            let reveal = motion::ease(t);
            if t < 1. {
                self.animate();
            }
            let offset = (1. - reveal) * 2.6;
            let content = motion::tint(tc, 0.38 + 0.62 * reveal);
            self.canvas.shadow(base, 15.5);
            if d["joined"] == true {
                let neck = R(anchor - 44., cy + 3., 88., self.h - cy - 3.);
                self.canvas.bridge(neck, v);
            }
            if follow || !obsidian || !self.canvas.light(base, 15.5, Ink::Black) {
                self.canvas.gradient(base, 15.5, u, v);
            }
            if t < 1. {
                self.canvas.illuminate(
                    base,
                    R(
                        base.0 + base.2 * (reveal - 0.32),
                        base.1 - 6.,
                        base.2 * 0.46,
                        23.,
                    ),
                    15.5,
                    Ink::Gleam,
                    0.12 * (std::f32::consts::PI * t).sin(),
                );
            }
            let strength = if obsidian { 0.1 } else { 0.42 };
            let accent = match mode {
                "media" if tc != INK => 0xff41db77,
                "timer" | "power" if tc != INK => 0xffffb346,
                _ => island::accent(mode, tc == INK),
            };
            if !obsidian && !follow {
                self.canvas.rim(base, 15.5, strength);
                self.canvas.illuminate(
                    base,
                    R(base.0 + base.2 * 0.11, base.1 - 1.4, base.2 * 0.7, 4.),
                    15.5,
                    Ink::Edge,
                    0.38,
                );
            }
            self.canvas
                .edge(base, 15.5, if hover { 0x36ffffff } else { 0x15ffffff });
            let clock = R(a.0 + cw - tw - 4., a.1, tw, a.3);
            let room = (clock.0 - a.0 - nw + 2.).max(0.);
            let show_second = if room >= second - 1. { second } else { 0. };
            let show_sky = if room >= weather_width + second - 1. {
                weather_width
            } else {
                0.
            };
            if let Some((text, condition, day)) = sky.filter(|_| show_sky > 0.) {
                let r = R(clock.0 - show_sky, a.1, show_sky, a.3);
                scenic::icon(&self.canvas, r.0 + 12., cy, condition, day);
                self.canvas
                    .text(R(r.0 + 24., r.1, r.2 - 23., r.3), &text, 13., tc, 5, 0);
                self.quick_hit(r, "island-weather", "calendar");
            }
            if show_second > 0. {
                let r = R(clock.0 - show_sky - show_second, a.1, show_second, a.3);
                self.cover(m, R(r.0 + 3., cy - 10., 20., 20.), true);
                self.canvas.text(
                    R(r.0 + 28., r.1, r.2 - 53., r.3),
                    s(&m["title"]),
                    12.,
                    tc,
                    0,
                    0,
                );
                self.wave(
                    r.0 + r.2 - 24.,
                    cy,
                    m,
                    if tc == INK { 0xff037544 } else { 0xff41db77 },
                );
                self.quick_hit(r, "island-song", "media");
            }
            let tm = clock.shift(-show_sky - show_second, 0.);

            let left = R(a.0, a.1, tm.0 - a.0, a.3);
            self.quick_hit(
                if note.is_empty() && show_sky == 0. {
                    a
                } else {
                    clock
                },
                "island-time",
                "calendar",
            );
            if mode == "message" {
                self.message_cell(left, &d["message"], content);
            } else if note.is_empty() {
                if show_sky > 0. && left.2 > 5. {
                    self.quick_hit(left, "island-date", "calendar");
                }
                if !full.is_empty() && left.2 > 24. {
                    let face = R(left.0 + 5., cy - 9., 18., 18.).zoom(0.92 + 0.08 * reveal);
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
                        R(left.0 + 25., left.1 + offset, left.2 - 29., left.3),
                        &full,
                        12.,
                        motion::tint(content, 0.915),
                        0,
                        1,
                    );
                }
            } else {
                // Open the transport to the left, keeping the artwork, waveform
                // and clock together. Wait for actual space before enabling hits.
                let icon =
                    R(left.0 + 6. + transport, cy - 10.5, 21., 21.).zoom(0.84 + 0.16 * reveal);
                let mut tx = R(icon.0 + 26., a.1, left.2 - 33. - transport, a.3);
                if mode == "media" {
                    self.cover(m, icon, true);
                    let song = R(left.0 + transport, a.1, (left.2 - transport).max(0.), a.3);
                    self.quick_hit(song, "island-song", "media");
                    if hover && transport >= 74. {
                        self.media_buttons(R(left.0 + 2., a.1, transport - 2., a.3), m, tc);
                    }
                    tx.2 -= 23.;
                    if left.2 > transport + 55. {
                        self.wave(tm.0 - 25., cy, m, accent);
                    }
                } else {
                    let timer_action = if mode == "timer" && hover {
                        let phase = &d["timer"]["phase"];
                        if phase["Running"].is_number() {
                            Some(("pause", "pause"))
                        } else if phase["Paused"].is_number() {
                            Some(("resume", "play"))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let toggle = R(left.0, left.1, 31., left.3);
                    if let Some((_, symbol)) = timer_action {
                        let pressed = self.hot(toggle);
                        self.canvas.fill(
                            icon,
                            11.,
                            motion::tint(accent, if pressed { 1. } else { 0.84 }),
                        );
                        self.icon(
                            icon,
                            symbol,
                            13.,
                            if tc == INK { WHITE } else { 0xff18202d },
                        );
                    } else {
                        if !matches!(mode, "timer" | "power") {
                            self.canvas.fill(icon, 10., motion::tint(accent, 0.16));
                        }
                        self.icon(icon, face.symbol, 16., accent);
                    }
                    if detail_width > 0. {
                        tx.2 -= detail_width;
                        if left.2 > detail_width + 32. {
                            self.canvas.text(
                                R(tm.0 - detail_width - 3., a.1, detail_width, 28.),
                                &face.detail,
                                12.,
                                motion::tint(accent, 0.55 + 0.45 * reveal),
                                3,
                                1,
                            );
                        }
                    }
                    if mode == "update" {
                        self.hit(left, "island-activity", "open-update", V::Null);
                        let level =
                            self.activity_meter(mode, n(&d["updateProgress"]["percent"]), dt);
                        self.canvas
                            .fill(R(tx.0, cy + 10., tx.2.max(0.) * level, 2.), 1., accent);
                    } else if mode == "download" {
                        self.hit(left, "island-activity", "downloads", V::Null);
                    } else if let Some((action, _)) = timer_action {
                        self.hit(
                            toggle,
                            "island-timer-toggle",
                            "island-countdown",
                            json!(action),
                        );
                        self.quick_hit(
                            R(left.0 + 31., left.1, (left.2 - 31.).max(0.), left.3),
                            "island-activity",
                            mode,
                        );
                    } else {
                        self.quick_hit(left, "island-activity", mode);
                    }
                }
                self.canvas.text(
                    tx.shift(0., offset),
                    &note,
                    if mode == "timer" { 13. } else { 12.5 },
                    content,
                    if mode == "timer" { 5 } else { 0 },
                    0,
                );
                if matches!(mode, "volume" | "brightness") && dev[mode].is_number() {
                    let level = self.activity_meter(mode, n(&dev[mode]), dt);
                    self.canvas
                        .fill(R(tx.0, cy + 10., tx.2.max(0.) * level, 2.), 1., accent);
                }
            }
            self.canvas.text(clock, &time, 14., tc, 5, 1);
            if nw > 0. && note.is_empty() {
                self.canvas.fill(
                    R(tm.0 - 1., cy - 1., 2.5, 2.5),
                    2.,
                    tc & 0xffffff | 0x77000000,
                );
            }
            if let Some(extra) = badge {
                let start = *self.fx.badge.get_or_insert_with(Instant::now);
                let t = if self.fx.enabled {
                    (start.elapsed().as_secs_f32() / 0.24).min(1.)
                } else {
                    1.
                };
                if t < 1. {
                    self.animate();
                }
                let join = motion::ease(t);
                let r = R(a.0 + cw + 4. - (1. - join) * 9., cy - 12., 24., 24.)
                    .zoom(0.72 + 0.28 * join);
                self.canvas.shadow(r, 12.);
                self.canvas.gradient(r, 12., u, v);
                self.canvas.rim(r, 12., strength);
                let ink = island::accent(extra, tc == INK);
                self.icon(
                    r,
                    match extra {
                        "power" | "timer" => "timer",
                        "media" => "media",
                        _ => "download",
                    },
                    13.,
                    ink,
                );
                match extra {
                    "update" => self.hit(r, "island-extra", "open-update", V::Null),
                    "download" => self.hit(r, "island-extra", "downloads", V::Null),
                    "media" => self.quick_hit(r, "island-song", "media"),
                    _ => self.quick_hit(r, "island-extra", extra),
                }
            } else {
                self.fx.badge = None;
            }
        }
    }
}
