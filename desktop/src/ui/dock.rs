use super::*;
use chrono::{Datelike, Local};
impl View {
    pub(super) fn tile(&mut self, r: R, item: &V, icons: &HashMap<String, String>, pack: &str) {
        let path = s(&item["path"]);
        let all = list(&item["members"]);
        let radius = r.2 * 0.244;
        if !all.is_empty() {
            self.canvas.gradient(r, radius, 0xffd6e8ff, 0xff7e99bc);
            self.canvas.edge(r, radius, 0xc2ffffff);
            let step = r.2 * 0.44;
            for (i, t) in all.iter().take(4).enumerate() {
                self.tile(
                    R(
                        r.0 + r.2 * 0.08 + (i % 2) as f32 * step,
                        r.1 + r.2 * 0.08 + (i / 2) as f32 * step,
                        step * 0.91,
                        step * 0.91,
                    ),
                    t,
                    icons,
                    "original",
                );
            }
            return;
        }
        let (top, bot) = match pack {
            "aurora" => (0xff6ce6ed, 0xff6559db),
            "night" => (0xff344158, 0xff0b172d),
            "mono" => (0xff455568, 0xff243042),
            _ => (0xfffdfefe, 0xffdfebfa),
        };
        let styled = pack != "original";
        if styled {
            self.canvas.shadow(r, radius);
            self.canvas.gradient(r, radius, top, bot);
            self.canvas.rim(r, radius, 0.6);
            self.canvas.edge(r, radius, 0x99ffffff);
        }
        if pack != "mono"
            && self.canvas.image(
                if styled { r.pad(r.2 * 0.105) } else { r },
                path,
                icons.get(path).map_or("", String::as_str),
            )
        {
            return;
        }
        if !styled {
            self.canvas.gradient(r, radius, 0xff79a8fe, 0xff285bce);
        }
        let name = label(&item["name"], "L");
        self.canvas.text(
            r,
            &name.chars().take(1).collect::<String>(),
            r.2 * 0.5,
            if pack == "porcelain" { INK } else { WHITE },
            1,
            1,
        );
    }
    pub(super) fn builtin(&mut self, tile: R, id: &str, pack: &str) {
        let z = tile.2;
        let radius = z * 0.25;
        let dark = matches!(pack, "night" | "mono");
        let (top, bottom) = match (id, pack) {
            (_, "mono") => (0xff536479, 0xff202d40),
            (_, "night") => (0xff34445a, 0xff101928),
            ("calendar", _) => (WHITE, 0xfff5f9ff),
            (_, "porcelain") => (WHITE, 0xffcfdef0),
            (_, "aurora") => (0xff66e6ef, 0xff5746c3),
            ("settings", _) => (0xff56c3ff, 0xff274fce),
            _ => (0xffebf8ff, 0xffa5c2da),
        };
        self.canvas.shadow(tile, radius);
        self.canvas.gradient(tile, radius, top, bottom);
        let fg = if dark || pack == "aurora" || id == "settings" && pack != "porcelain" {
            WHITE
        } else {
            0xff395575
        };
        if id == "calendar" {
            let now = Local::now();
            let cap = R(tile.0, tile.1, z, z * 0.335);
            self.canvas.clip(cap);
            self.canvas.gradient(
                tile,
                radius,
                if dark { 0xff953845 } else { 0xffff675e },
                0xffcf1335,
            );
            self.canvas.reset();
            self.canvas.text(
                cap,
                [
                    "星期一",
                    "星期二",
                    "星期三",
                    "星期四",
                    "星期五",
                    "星期六",
                    "星期日",
                ][now.weekday().num_days_from_monday() as usize],
                (z * 0.194).max(7.),
                WHITE,
                1,
                1,
            );
            self.canvas.text(
                R(tile.0, tile.1 + z * 0.27, z, z * 0.70),
                &now.day().to_string(),
                z * 0.53,
                if dark { WHITE } else { 0xff192132 },
                3,
                1,
            );
            self.later(60000)
        } else if id == "settings" {
            for (dy, dx) in [(0.36, 0.40), (0.64, 0.61)] {
                let y = tile.1 + dy * z;
                let x = tile.0 + dx * z;
                self.canvas
                    .line((tile.0 + z * 0.25, y), (x - 0.07 * z, y), 0.048 * z, fg);
                self.canvas
                    .line((x + 0.07 * z, y), (tile.0 + z * 0.75, y), 0.048 * z, fg);
                self.canvas.outline(
                    R(x - z * 0.093, y - z * 0.093, z * 0.186, z * 0.186),
                    z,
                    z * 0.047,
                    fg,
                );
            }
        } else {
            self.icon(tile, id, z * 0.615, fg);
        }
        self.canvas.rim(tile, radius, 0.52);
        self.canvas.edge(tile, radius, 0x82ffffff)
    }
    pub(super) fn dock(&mut self, d: &V, icons: &HashMap<String, String>, dt: f32) {
        let p = &d["prefs"];
        let g = &d["geo"];
        let a = list(&d["items"]);
        let size = n(&g["size"]);
        let step = n(&g["step"]);
        let span = n(&g["span"]);
        let thick = n(&g["thick"]);
        let side = g["side"] == true;
        let left = p["position"] == "left";
        let axis = if side { self.point.1 } else { self.point.0 };
        let move_on = p["motion"] == true;
        let target = if d["hidden"] == true { 1. } else { 0. };
        let zoom = if !self.hover.is_empty() && target == 0. {
            1.
        } else {
            0.
        };
        for (v, end) in [(&mut self.slide, target), (&mut self.zoom, zoom)] {
            if !move_on || (*v - end).abs() < 0.006 {
                *v = end;
            } else {
                *v += (end - *v) * (1. - (-dt * 25.).exp());
            }
        }
        if self.slide != target || self.zoom != zoom {
            self.animate()
        }
        if self.slide == 1. {
            return;
        }
        let dir = if left { -1. } else { 1. };
        let edge = if side {
            if left {
                8.
            } else {
                self.w - 8. - thick
            }
        } else {
            self.h - 8. - thick
        } + dir * (thick + 12.) * self.slide;
        let length = if side { self.h } else { self.w };
        let start = (length - span) * 0.5;
        let xy = |x: f32, y: f32, w: f32, h: f32| if side { R(y, x, h, w) } else { R(x, y, w, h) };
        let plate = xy(start, edge, span, thick);
        let mut keys = Vec::new();
        if p["calendar"] == true {
            keys.push(("calendar", "日历"));
        }
        keys.extend([("settings", "Luma 设置"), ("trash", "回收站")]);
        let mut info = None;
        self.canvas.prune(icons);
        let mut weights = Vec::new();
        for i in 0..a.len() + keys.len() {
            let x = start + 13. + step * (0.5 + i as f32) + if i >= a.len() { 12. } else { 0. };
            let dist = (x - axis) / step.max(1.);
            weights.push((
                x,
                (n(&p["zoom"]) - 1.) * self.zoom * (-dist * dist * 0.6).exp() * size,
            ));
        }
        let sum = weights.iter().map(|(_, m)| m).sum::<f32>();
        let stretch = (sum * 0.5).min((start - 5.).max(0.));
        let glass = if side {
            R(plate.0, plate.1 - stretch, thick, span + stretch * 2.)
        } else {
            R(plate.0 - stretch, plate.1, span + stretch * 2., thick)
        };
        super::bar::glass(&mut self.canvas, glass, 25., p, false);
        let mut shift = -sum / 2.;
        let mut active = None;
        for (i, (base, grow)) in weights.into_iter().enumerate() {
            let mut x = base + shift + grow / 2.;
            shift += grow;
            let builtin = i >= a.len();
            let (id, name) = if builtin {
                let (id, name) = keys[i - a.len()];
                (id.to_string(), name.to_string())
            } else {
                (format!("app:{i}"), label(&a[i]["name"], "应用"))
            };
            if i == a.len() {
                self.canvas.fill(
                    xy(x - (step + grow) / 2. - 6., edge + 11., 1., thick - 22.),
                    0.,
                    0x8298aec9,
                );
            }
            let down = self.pressed.as_ref().is_some_and(|q| q.0.id == id);
            let mut z = size + grow;
            let mut lift = 0.;
            if down {
                z *= 0.93;
                x = axis;
            }
            let since = self.click_time.elapsed().as_secs_f32();
            if self.click == id && since < 0.42 && move_on && p["clickMotion"] == true {
                if p["bounce"] == true {
                    lift = 12.
                        * (since / 0.42 * std::f32::consts::TAU).sin().abs()
                        * (1. - since / 0.42);
                }
                z *= 1. - 0.09 * (since / 0.42 * std::f32::consts::PI).sin();
                self.animate();
            }
            let y = edge + thick / 2. - dir * ((z - size) * 0.5 + lift);
            x = x.clamp(z * 0.5, length.max(z) - z * 0.5);
            let tile = xy(x - z / 2., y - z / 2., z, z);
            let hit = xy(
                base - step / 2.,
                edge - (if !left { grow } else { 0. }),
                step,
                thick + grow,
            );
            if self.hover == id || self.tip == Some(i) {
                info = Some((i, x, name.clone(), z));
            }
            if builtin {
                self.builtin(tile, &id, s(&p["dockPack"]));
                self.hit(hit, &id, "system", json!(id));
            } else {
                if !list(&a[i]["wins"]).is_empty() {
                    self.canvas.fill(
                        xy(
                            x - 2.5,
                            edge + thick / 2. + dir * (thick / 2. - 6.) - 2.,
                            5.,
                            4.,
                        ),
                        2.,
                        0xe875baff,
                    );
                }
                if down {
                    active = Some((i, tile));
                } else {
                    self.tile(tile, &a[i], icons, s(&p["dockPack"]));
                }
                self.hit(hit, &id, "open", a[i]["path"].clone());
            }
        }
        if let Some((i, tile)) = active {
            self.tile(tile, &a[i], icons, s(&p["dockPack"]));
        }
        if let Some((i, x, name, z)) = info {
            if self.pressed.is_some() {
                return;
            }
            let window = a.get(i).and_then(|item| list(&item["wins"]).first());
            let show = window.is_some() && p["preview"] == true;
            let waited = self.hover_time.elapsed().as_millis() as u64;
            let preview = show && (self.tip == Some(i) || waited >= 300);
            if show && !preview {
                self.later(301 - waited);
            }
            let (w, h) = if preview {
                (190., 134.)
            } else {
                (
                    (name.chars().count() as f32 * 11. + 32.).clamp(68., 174.),
                    30.,
                )
            };
            let ofs = (z + 11.).max(thick) + 13.;
            let boxr = if side {
                R(if left { ofs } else { self.w - ofs - w }, x - h / 2., w, h)
            } else {
                R(x - w / 2., self.h - ofs - h, w, h)
            };
            let r = R(
                boxr.0.clamp(2., (self.w - w - 2.).max(2.)),
                boxr.1.clamp(2., (self.h - h - 2.).max(2.)),
                w,
                h,
            );
            self.canvas.fill(r, 13., 0xef101b2e);
            self.canvas.edge(r, 13., 0x56ffffff);
            self.canvas
                .text(R(r.0 + 6., r.1, w - 12., 29.), &name, 12., WHITE, 1, 1);
            if let Some(win) = window.filter(|_| preview) {
                self.hit(r, &format!("tip:{i}"), "toggle", win["hwnd"].clone());
                if self.tip != Some(i) {
                    self.tip = Some(i);
                    self.call(
                        "preview",
                        json!({"hwnd":win["hwnd"],"rect":[r.0+6.,r.1+29.,w-12.,h-35.]}),
                    );
                }
            }
        }
    }
}
