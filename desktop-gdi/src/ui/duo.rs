//! Split themes use the existing transparent DIBs. No extra windows, screen
//! capture, timers, or per-theme bitmaps.
use super::*;
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Finish {
    #[default]
    Classic,
    Sea,
    Matte,
    Moon,
}
impl Finish {
    pub(super) fn get(p: &V) -> Self {
        match s(&p["theme"]) {
            "sea" => Self::Sea,
            "matte" => Self::Matte,
            "moon" => Self::Moon,
            _ => Self::Classic,
        }
    }
    pub(super) fn split(self) -> bool {
        self != Self::Classic
    }
    pub(super) fn lime(self) -> bool {
        matches!(self, Self::Matte | Self::Moon)
    }
    pub(super) fn accent(self) -> u32 {
        if self.lime() {
            0xffc5fa85
        } else {
            BLUE
        }
    }
    pub(super) fn over_accent(self) -> u32 {
        if self.lime() {
            0xff162516
        } else {
            WHITE
        }
    }
    pub(super) fn capsule(self) -> (u32, u32, u32) {
        match self {
            Self::Sea => (0xff09151d, 0xff03080d, WHITE),
            Self::Moon => (0xf3293355, 0xeb111931, WHITE),
            _ => (0xff181b25, 0xff0e111b, WHITE),
        }
    }
}
impl Canvas {
    pub(super) fn use_finish(&mut self, p: &V) {
        let finish = Finish::get(p);
        if self.finish != finish {
            self.finish = finish;
            if let Some(studio) = self.studio.borrow_mut().as_mut() {
                studio.paper = Default::default();
            }
        }
        self.night = finish.lime() || p["theme"] == "night";
    }
    pub(super) fn split_surface(&self, r: R, rad: f32, style: Finish, opacity: f32, bar: bool) {
        if r.2 <= 1. || r.3 <= 1. || opacity <= 0. {
            return;
        }
        let radius = rad.min(r.2.min(r.3) * 0.5);
        let flat = style == Finish::Matte;
        let (hi, lo) = match style {
            Finish::Sea if bar => (0x23668c, 0x0b3858),
            Finish::Sea => (0xccefff, 0x6fb1d1),
            Finish::Matte => (0x161a25, 0x0c101a),
            _ if bar => (0x34436d, 0x111935),
            _ => (0x515e8b, 0x212b50),
        };
        let amount = (opacity / 100.).clamp(0., 1.);
        let lift = if flat {
            7.
        } else if bar {
            3.8
        } else {
            1.7
        };
        let alpha = ((1. - (1. - amount).powf(lift)) * 255.).round() as u32;
        let shine = (amount * 3.).min(1.);
        self.gradient(r, radius, hi | (alpha << 24), lo | (alpha << 24));
        if !flat {
            self.rim(r, radius, 0.49 * shine);
            self.illuminate(
                r,
                R(r.0 + 2., r.1 - 1., r.2 * 0.75, 4.5),
                radius,
                Ink::Edge,
                0.55 * shine,
            );
        }
        self.edge(
            r,
            radius,
            motion::tint(if flat { 0x50ffffff } else { 0xa0ffffff }, shine),
        );
    }
    pub(super) fn duo_paper(&self, r: R, radius: f32) {
        let (a, b) = match self.finish {
            Finish::Sea => (0xf0f2fbff, 0xe2c4e3fb),
            Finish::Matte => (0xff131823, 0xfe10131d),
            _ => (0xed2e3b5b, 0xef19203d),
        };
        self.gradient(r, radius, a, b);
        if self.finish != Finish::Matte {
            self.rim(r, radius, 0.45);
            self.illuminate(
                r,
                R(r.0 + 6., r.1 - 2., r.2 * 0.7, 6.),
                radius,
                Ink::Edge,
                0.64,
            );
        }
        self.edge(
            r,
            radius,
            if self.finish == Finish::Matte {
                0x45ffffff
            } else {
                0x90ffffff
            },
        );
    }
}
pub(super) fn split_plates(glass: R, side: bool, mid: f32) -> Option<[R; 2]> {
    let (start, len) = if side {
        (glass.1, glass.3)
    } else {
        (glass.0, glass.2)
    };
    let gap = 4.;
    let a = mid - gap - start;
    let b = start + len - mid - gap;
    if a < 26. || b < 26. {
        return None;
    }
    Some(if side {
        [
            R(glass.0, start, glass.2, a),
            R(glass.0, mid + gap, glass.2, b),
        ]
    } else {
        [
            R(start, glass.1, a, glass.3),
            R(mid + gap, glass.1, b, glass.3),
        ]
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gap_follows_the_magnified_boundary_both_axes() {
        let r = R(5., 14., 370., 75.);
        let [a, b] = split_plates(r, false, 219.).unwrap();
        assert_eq!((a.0 + a.2, b.0, b.0 + b.2), (215., 223., 375.));
        let [a, b] = split_plates(R(14., 5., 75., 370.), true, 219.).unwrap();
        assert_eq!((a.1 + a.3, b.1, b.1 + b.3), (215., 223., 375.));
        assert!(split_plates(r, false, 4.).is_none());
    }
}
// These controls keep the existing device actions and the detail shortcuts.
// The filled track follows the pointer without waiting for a device response.
pub(super) fn level_at(r: R, point: (f32, f32), vertical: bool) -> f32 {
    if vertical {
        ((r.1 + r.3 - point.1) / r.3.max(1.)).clamp(0., 1.)
    } else {
        ((point.0 - r.0) / r.2.max(1.)).clamp(0., 1.)
    }
}
impl View {
    fn level(&mut self, dev: &V, k: &str, r: R, vertical: bool) {
        let id = format!("slide-{k}");
        let v = &dev[k];
        let (track, icon, num) = if vertical {
            (
                R(r.0, r.1 + 27., r.2, r.3 - 58.),
                R(r.0, r.1 + r.3 - 31., r.2, 31.),
                R(r.0, r.1, r.2, 27.),
            )
        } else {
            (
                R(r.0 + 42., r.1, r.2 - 104., r.3),
                R(r.0, r.1, 42., r.3),
                R(r.0 + r.2 - 62., r.1, 62., r.3),
            )
        };
        let held = self.pressed.as_ref().is_some_and(|q| q.0.id == id);
        let f = if held {
            level_at(track, self.point, vertical)
        } else {
            (n(v) / 100.).clamp(0., 1.)
        };
        let finish = self.canvas.finish;
        let rad: f32 = if vertical { 17. } else { 13. };
        self.canvas
            .fill(r, rad, self.canvas.tone(0x30054b82, 0x75090e20));
        let fill = if vertical {
            let h = r.3 * f;
            R(r.0, r.1 + r.3 - h, r.2, h)
        } else {
            R(r.0, r.1, r.2 * f, r.3)
        };
        let color = self.canvas.tone(
            0xf1fbffff,
            if finish == Finish::Matte {
                0xff494f60
            } else {
                0x55e1ebff
            },
        );
        if f > 0. {
            self.canvas
                .fill(fill, rad.min(fill.2.min(fill.3) * 0.5), color);
        }
        if !vertical {
            let x = (r.0 + r.2 * f).clamp(r.0 + 4., r.0 + r.2 - 4.);
            self.canvas.fill(
                R(x - 1.5, r.cy() - 8., 3., 16.),
                1.5,
                if finish == Finish::Matte {
                    WHITE
                } else {
                    finish.accent()
                },
            );
            self.icon(R(num.0 + 39., num.1, 20., num.3), "right", 11., MUTED);
        }
        self.canvas.edge(
            r,
            rad,
            if self.hot(r) {
                0xbbffffff
            } else {
                self.canvas.tone(0xaaffffff, 0x2fffffff)
            },
        );
        let caption = if v.is_number() || held {
            format!("{:.0}%", f * 100.)
        } else {
            "—".to_owned()
        };
        self.canvas.text(
            if vertical {
                num
            } else {
                R(num.0 - 1., num.1, 43., num.3)
            },
            &caption,
            12.,
            INK,
            3,
            1,
        );
        self.icon(
            icon,
            if k == "volume" && dev["muted"] == true {
                "mute"
            } else {
                k
            },
            18.,
            if vertical { finish.accent() } else { INK },
        );
        self.hit(icon, k, "center-page", json!(k));
        self.hit(num, &format!("{k}-details"), "center-page", json!(k));
        self.hit(track,&id,"slider",json!({"lo":0,"hi":100,"step":1,"cmd":"device","field":"value","param":{"key":k},"vertical":vertical}));
    }
    pub(super) fn duo_controls(&mut self, d: &V, y: f32) -> f32 {
        let w = self.w;
        let dev = &d["devices"];
        let finish = self.canvas.finish;
        let vertical = d["prefs"]["verticalControls"] == true && w >= 320.;
        let wide = w - 46.;
        for (i, id) in ["wifi", "bluetooth", "hotspot", "awake"]
            .into_iter()
            .enumerate()
        {
            let r = if vertical && i < 2 {
                R(23., y + i as f32 * 68., wide - 124., 60.)
            } else {
                R(
                    23. + (i % 2) as f32 * (wide + 8.) * 0.5,
                    y + (i / 2) as f32 * if vertical { 136. } else { 68. },
                    (wide - 8.) * 0.5,
                    60.,
                )
            };
            let on = if i == 2 {
                d["hotspot"]["enabled"] == true
            } else {
                dev[id] == true
            };
            let hot = self.hot(r);
            let matte = finish == Finish::Matte;
            let solid = matte && on;
            if solid {
                self.canvas
                    .fill(r, 15., if i == 1 { 0xffd6edb6 } else { finish.accent() });
                if hot {
                    self.canvas.fill(r, 15., 0x23ffffff);
                }
            } else {
                self.canvas.inset(r, 16., hot);
                if on && finish == Finish::Moon {
                    self.canvas.fill(r, 16., 0x17c5fa85);
                    self.canvas.edge(r, 16., 0x70d2ff9c);
                }
            }
            let key = format!("toggle-{id}");
            let factor = self.tap_factor(&key);
            let icon = R(r.0 + 10., r.cy() - 16., 32., 32.).zoom(factor);
            if !matte {
                if on {
                    self.canvas.gradient(
                        icon,
                        16.,
                        if finish.lime() {
                            0xffe7ffc4
                        } else {
                            0xff139dff
                        },
                        finish.accent(),
                    );
                    self.canvas.edge(icon, 16., 0x80ffffff);
                } else {
                    self.canvas
                        .fill(icon, 16., self.canvas.tone(0x220e375c, 0x28ffffff));
                }
            }
            let ink = if solid { finish.over_accent() } else { INK };
            self.icon(
                icon,
                if i == 3 { "screen" } else { id },
                19. * factor,
                if on { finish.over_accent() } else { MUTED },
            );
            let offset = if matte { 47. } else { 50. };
            self.canvas.text(
                R(r.0 + offset, r.1 + 8., r.2 - offset - 22., 22.),
                ["Wi-Fi", "蓝牙", "移动热点", "保持常亮"][i],
                13.5,
                ink,
                1,
                0,
            );
            self.canvas.text(
                R(r.0 + offset, r.1 + 30., r.2 - offset - 20., 19.),
                if on { "已开启" } else { "已关闭" },
                11.5,
                if solid {
                    0xff365429
                } else if on {
                    0xff1766ce
                } else {
                    MUTED
                },
                0,
                0,
            );
            if i != 3 {
                self.icon(
                    R(r.0 + r.2 - 23., r.1, 18., r.3),
                    "right",
                    11.,
                    if solid { 0xff365429 } else { MUTED },
                );
                if i == 2 {
                    self.hit(r, id, "center-action", json!("hotspot-settings"))
                } else {
                    self.hit(r, id, "center-page", json!(id))
                }
            } else if r.2 >= 147. {
                let b = R(r.0 + r.2 - 34., r.cy() - 7., 23., 14.);
                self.canvas
                    .fill(b, 7., if solid { 0xff224421 } else { 0x61597591 });
                self.canvas.fill(
                    R(b.0 + if on { 11. } else { 2. }, b.1 + 2., 10., 10.),
                    5.,
                    WHITE,
                );
            }
            let hit = if i == 3 { r } else { R(r.0, r.1, offset, r.3) };
            if i == 2 {
                self.hit(hit, &key, "hotspot", json!(!on))
            } else {
                self.hit(hit, &key, "device", json!({"key":id,"value":!on}))
            }
        }
        for (i, k) in ["brightness", "volume"].into_iter().enumerate() {
            let r = if vertical {
                R(w - 139. + i as f32 * 62., y, 54., 128.)
            } else {
                R(23., y + 139. + i as f32 * 49., wide, 41.)
            };
            self.level(dev, k, r, vertical);
        }
        y + if vertical { 208. } else { 239. }
    }
    pub(super) fn music_trace(&self, r: R, m: &V) {
        // Static decoration. Use playback progress only when the media session
        // supplies a real timeline. Never start a separate audio sampler.
        let duration = if m["percent"] == true {
            100.
        } else {
            n(&m["duration"])
        };
        let played = if duration > 0. {
            (n(&m["position"]) / duration).clamp(0., 1.)
        } else {
            0.
        };
        let bars = (r.2 / 3.8).floor().max(1.) as usize;
        let seed = s(&m["title"])
            .bytes()
            .fold(1u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        for i in 0..bars {
            let f = i as f32 / bars as f32;
            let h = 3.
                + ((i as u32 + 1).wrapping_mul(2654435761) ^ seed)
                    .rotate_left(9)
                    .count_ones()
                    .abs_diff(13)
                    .min(9) as f32
                    * 1.45;
            self.canvas.fill(
                R(r.0 + r.2 * f, r.cy() - h / 2., 2., h),
                1.,
                if f < played {
                    self.canvas.finish.accent()
                } else {
                    self.canvas.tone(0x60325f91, 0x58d5e8ff)
                },
            );
        }
    }
}
#[cfg(test)]
mod level_tests {
    use super::*;
    #[test]
    fn slider_directions_and_clamping() {
        let r = R(30., 25., 100., 80.);
        for (x, y, v) in [
            (23., 200., 0.),
            (55., 85., 0.25),
            (90., 57., 0.6),
            (190., 8., 1.),
        ] {
            assert_eq!(level_at(r, (x, y), false), v);
            assert_eq!(level_at(r, (x, y), true), v);
        }
    }
}
