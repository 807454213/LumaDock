use super::*;
use chrono::{Datelike, Local};
// The gradient palette follows src/icons/DockIcon.jsx. Original and
// user-provided images continue to come from the bounded shell icon cache.
fn palette(key: &str) -> (u32, u32) {
    match key {
        "finder" => (0xffffcf5c, 0xffe97812),
        "edge" => (0xff37e9bd, 0xff0758d7),
        "dingtalk" | "telegram" => (0xff52c5ff, 0xff1550ee),
        "qq" => (0xff627696, 0xff0e162d),
        "bilibili" => (0xffff9bbd, 0xffee3477),
        "douyin" | "steam" => (0xff32324e, 0xff09091b),
        "wechat" | "spotify" => (0xff68e87f, 0xff00a458),
        "netease" | "youtube" => (0xffff9374, 0xffd72141),
        "github" | "discord" | "terminal" => (0xff766fbc, 0xff28204f),
        "chatgpt" => (0xff68e4c9, 0xff016c6c),
        "calendar" => (0xffff826b, 0xffdc264d),
        "trash" => (0xff9bbcd5, 0xff385677),
        _ => (0xff69b8ff, 0xff395ae1),
    }
}
impl View {
    fn jewel(&self, r: R, key: &str) {
        let (a, b) = palette(key);
        if !self.canvas.light(r.zoom(1. / 0.9), 0., Ink::Jewel(a, b)) {
            let radius = r.2 * 0.246;
            self.canvas.shadow(r, radius);
            self.canvas.gradient(r, radius, a, b);
            self.canvas.rim(r, radius, 0.54);
        }
    }
    fn tool_halo(&self, r: R, key: &str, light: f32) {
        if light > 0.002 {
            self.canvas
                .illuminate(r, r.zoom(1.66), 0., Ink::Halo(palette(key).0), light * 0.65);
        }
    }
    pub(super) fn tile(
        &mut self,
        r: R,
        item: &V,
        icons: &HashMap<String, String>,
        pack: &str,
        light: f32,
    ) {
        let path = s(&item["path"]);
        let all = list(&item["members"]);
        let radius = r.2 * 0.244;
        if !all.is_empty() {
            self.tool_halo(r, "", light);
            let (top, bottom) = if self.canvas.night {
                (0xdc7187ad, 0xd82a3853)
            } else {
                (0xe5f2f8ff, 0xb78cb8ee)
            };
            self.canvas.gradient(r, radius, top, bottom);
            self.canvas.rim(r, radius, 0.56);
            self.canvas.edge(r, radius, 0xb0ffffff);
            let step = r.2 * 0.43;
            for (i, t) in all.iter().take(4).enumerate() {
                self.tile(
                    R(
                        r.0 + r.2 * 0.10 + (i % 2) as f32 * step,
                        r.1 + r.2 * 0.10 + (i / 2) as f32 * step,
                        r.2 * 0.37,
                        r.2 * 0.37,
                    ),
                    t,
                    icons,
                    "original",
                    0.,
                );
            }
            return;
        }
        let name = item["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("L");
        let custom = item["customIcon"] == true;
        let balance = matches!(self.source.role, Role::Dock | Role::Settings) && self.balance_icons;
        let url = icons.get(path).map_or("", String::as_str);
        if pack == "aurora" {
            // The original (including personal art) owns the entire tile.
            // Only synthesize a brand tile when there is no usable bitmap.
            if self.canvas.app_image(r, path, url, Some(light), balance) {
                return;
            }
            let mark = if self.source.role != Role::Dock || path.is_empty() {
                studio::brand(name, path)
            } else if let Some(&cached) = self.dock_brands.get(path) {
                cached
            } else {
                let found = studio::brand(name, path);
                self.dock_brands.insert(path.to_owned(), found);
                found
            };
            let key = mark.map_or("", |(_, key)| key);
            let tile = r.zoom(0.96);
            self.tool_halo(tile, key, light);
            self.jewel(tile, key);
            if !custom {
                if let Some((i, _)) = mark {
                    if self.canvas.mark(tile.zoom(0.66), i, WHITE) {
                        return;
                    }
                }
            }
            self.canvas.text(
                tile,
                &name.chars().next().unwrap_or('L').to_string(),
                r.2 * 0.48,
                WHITE,
                1,
                1,
            );
            return;
        }
        let (top, bot) = match pack {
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
        if (pack != "mono" || custom)
            && self.canvas.app_image(
                if styled { r.pad(r.2 * 0.105) } else { r },
                path,
                url,
                None,
                balance,
            )
        {
            return;
        }
        if !styled {
            self.canvas.gradient(r, radius, 0xff79a8fe, 0xff285bce);
        }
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
        let tile = if pack == "aurora" {
            tile.zoom(0.96)
        } else {
            tile
        };
        let z = tile.2;
        let radius = z * 0.25;
        let dark = matches!(pack, "night" | "mono");
        let (top, bottom) = match (id, pack) {
            (_, "mono") => (0xff536479, 0xff202d40),
            (_, "night") => (0xff34445a, 0xff101928),
            ("calendar", _) => (WHITE, 0xfff5f9ff),
            (_, "porcelain") => (WHITE, 0xffcfdef0),
            ("settings", _) => (0xff56c3ff, 0xff274fce),
            _ => (0xffebf8ff, 0xffa5c2da),
        };
        if pack == "aurora" {
            self.jewel(tile, id)
        } else {
            self.canvas.shadow(tile, radius);
            self.canvas.gradient(tile, radius, top, bottom);
        }
        let fg = if dark || pack == "aurora" || id == "settings" && pack != "porcelain" {
            WHITE
        } else {
            0xff395575
        };
        if id == "calendar" {
            let now = Local::now();
            let cap = R(tile.0, tile.1, z, z * 0.335);
            if pack != "aurora" {
                self.canvas.clip(cap);
                self.canvas.gradient(
                    tile,
                    radius,
                    if dark { 0xff953845 } else { 0xffff675e },
                    0xffcf1335,
                );
                self.canvas.reset();
            }
            self.canvas.text(
                if pack == "aurora" {
                    cap.shift(0., z * 0.025)
                } else {
                    cap
                },
                [
                    "星期一",
                    "星期二",
                    "星期三",
                    "星期四",
                    "星期五",
                    "星期六",
                    "星期日",
                ][now.weekday().num_days_from_monday() as usize],
                (z * if pack == "aurora" { 0.175 } else { 0.194 }).max(7.),
                WHITE,
                1,
                1,
            );
            self.canvas.text(
                R(tile.0, tile.1 + z * 0.27, z, z * 0.70),
                &now.day().to_string(),
                z * 0.53,
                if dark || pack == "aurora" {
                    WHITE
                } else {
                    0xff192132
                },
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
        if pack == "aurora" {
            return;
        }
        self.canvas.rim(tile, radius, 0.35);
        self.canvas.edge(tile, radius, 0x82ffffff)
    }
    fn preview_strip(&mut self, i: usize, wins: &[V], axis: f32, side: bool, left: bool, pad: f32) {
        let space = if side { self.h } else { self.w };
        let count = wins.len().min(4).min(
            ((space - 6.) / if side { 92. } else { 135. })
                .floor()
                .max(1.) as usize,
        );
        let stride = ((space - 6.) / count as f32).min(if side { 134. } else { 194. });
        let start = (axis - stride * count as f32 / 2.)
            .clamp(2., (space - stride * count as f32 - 2.).max(2.));
        let first = (self.preview_page % wins.len() / count) * count;
        let mut cards = Vec::with_capacity(count);
        let (w, h) = if side {
            (184., stride - 5.)
        } else {
            (stride - 5., 127.)
        };
        let region = if side {
            R(
                if left { pad - 48. } else { self.w - pad - w },
                start,
                w + 48.,
                stride * count as f32,
            )
        } else {
            R(start, self.h - pad - h, stride * count as f32, h + 52.)
        };
        self.canvas.fill(region, 0., 0x01000000);
        self.hit(region, &format!("tip:{i}:bridge"), "noop", V::Null);
        for (j, win) in wins.iter().enumerate().skip(first).take(count) {
            let off = start + (j - first) as f32 * stride;
            let r = if side {
                R(if left { pad } else { self.w - pad - w }, off, w, h)
            } else {
                R(off, self.h - pad - h, w, h)
            };
            self.canvas.shadow(r, 13.);
            self.canvas.gradient(r, 13., 0xf1263b55, 0xf010192c);
            self.canvas.outline(
                r,
                13.,
                1.,
                if self.hot(r) || self.preview_page == j {
                    0xcf90cbff
                } else {
                    0x46ffffff
                },
            );
            let title = s(&win["title"]);
            let cap = format!("{}/{}  {}", j + 1, wins.len(), title);
            self.canvas
                .text(R(r.0 + 8., r.1 + 1., w - 35., 26.), &cap, 11., WHITE, 1, 0);
            self.hit(r, &format!("tip:{i}:{j}"), "toggle", win["hwnd"].clone());
            self.canvas.text(
                R(r.0 + 8., r.1 + 33., r.2 - 16., r.3 - 42.),
                &format!("窗口 {}", j + 1),
                12.,
                0x99ffffff,
                0,
                1,
            );
            if self.drag_wake.is_none() {
                let close = R(r.0 + w - 25., r.1 + 2., 23., 23.);
                if self.hot(close) {
                    self.canvas.fill(close, 11., 0xeecc4747);
                }
                self.icon(close, "close", 10., WHITE);
                self.hit(
                    close,
                    &format!("tip:{i}:{j}:close"),
                    "close-window",
                    win["hwnd"].clone(),
                );
            }
            cards.push((
                s(&win["hwnd"]).to_owned(),
                [
                    (r.0 + 5.).round() as i32,
                    (r.1 + 28.).round() as i32,
                    (w - 10.) as i32,
                    (h - 34.) as i32,
                ],
            ));
        }
        if self.previews != cards || self.tip != Some(i) {
            for (idx, (hwnd, rect)) in cards.iter().enumerate() {
                self.call("preview", json!({"hwnd":hwnd,"rect":rect,"more":idx>0}));
            }
            self.previews = cards;
        }
        self.tip = Some(i);
    }
    pub(super) fn dock(&mut self, d: &V, icons: &HashMap<String, String>, dt: f32) {
        let p = &d["prefs"];
        self.canvas.use_finish(p);
        let finish = self.canvas.finish;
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
        if target > 0.
            || self
                .tip
                .is_some_and(|i| i >= a.len() || list(&a[i]["wins"]).is_empty())
        {
            self.forget_tip();
        }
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
        // Keep the focus where the pointer left as the last magnified
        // icons settle. No stale position on re-entry, no input filtering.
        let previous_focus = self.fx.dock_axis;
        if zoom > 0. {
            self.fx.dock_axis = Some(axis);
        } else if self.zoom == 0. {
            self.fx.dock_axis = None;
        }
        let focus = self.fx.dock_axis.unwrap_or(axis);
        if self.slide == 1. {
            self.dock_weights.clear();
            return;
        }
        let dir = if left { -1. } else { 1. };
        let inset = n(&g["inset"]);
        let edge = if side {
            if left {
                inset
            } else {
                self.w - inset - thick
            }
        } else {
            self.h - inset - thick
        } + dir * (thick + inset + 4.) * self.slide;
        let length = if side { self.h } else { self.w };
        let start = (length - span) * 0.5;
        let xy = |x: f32, y: f32, w: f32, h: f32| if side { R(y, x, h, w) } else { R(x, y, w, h) };
        let plate = xy(start, edge, span, thick);
        const TOOLS: [(&str, &str); 3] = [
            ("calendar", "日历"),
            ("settings", "Luma 设置"),
            ("trash", "回收站"),
        ];
        let keys = &TOOLS[usize::from(p["calendar"] != true)..];
        let mut info = None;
        self.canvas.prune(icons);
        // Reuse the same geometry buffer on every magnification frame.
        let mut weights = std::mem::take(&mut self.dock_weights);
        weights.resize(a.len() + keys.len(), wave::Slot::default());
        for (i, slot) in weights.iter_mut().enumerate() {
            slot.base = start + 13. + step * (0.5 + i as f32) + if i >= a.len() { 12. } else { 0. };
        }
        let sweep = wave::Sweep {
            from: previous_focus.unwrap_or(focus),
            to: focus,
            pitch: step.max(1.),
            peak: (n(&p["zoom"]) - 1.) * self.zoom * size,
            dt,
            animated: move_on && self.pressed.is_none(),
        };
        let (sum, moving) = sweep.layout(&mut weights, (start - 4.) * 2.);
        if moving {
            self.animate();
        }
        let stretch = sum * 0.5;
        let glass = if side {
            R(plate.0, plate.1 - stretch, thick, span + stretch * 2.)
        } else {
            R(plate.0 - stretch, plate.1, span + stretch * 2., thick)
        };
        let middle = start + 13. + a.len() as f32 * step + 6. - sum * 0.5
            + weights[..a.len()].iter().map(|w| w.grow).sum::<f32>();
        let plates = if finish.split() && !a.is_empty() {
            duo::split_plates(glass, side, middle)
        } else {
            None
        };
        let radius = if finish == Finish::Matte { 19. } else { 25. };
        for segment in plates
            .as_ref()
            .map_or(std::slice::from_ref(&glass), |v| v.as_slice())
        {
            if !self.canvas.base_sheet(*segment, radius, p, false) {
                super::bar::glass(&mut self.canvas, *segment, radius, p, false);
            }
        }
        if self.zoom > 0. && move_on && n(&p["dockOpacity"]) > 0. {
            let width = size * 3.4;
            let beam = xy(focus - width / 2., edge - thick * 0.21, width, thick * 1.2);
            let amount = self.zoom * (n(&p["dockOpacity"]) / 48.).min(1.);
            let glass = plates.map_or(glass, |parts| parts[usize::from(focus >= middle)]);
            self.canvas
                .illuminate(glass, beam, radius, Ink::Focus, amount * 0.42);
            self.canvas.illuminate(
                glass,
                xy(focus - width / 2., edge - 1., width, 4.2),
                25.,
                Ink::Edge,
                amount,
            );
        }
        let mut shift = -sum / 2.;
        let mut active = None;
        let mut joining = false;
        let mut hint = None;
        let pack = s(&p["dockPack"]);
        for (i, weight) in weights.iter_mut().enumerate() {
            let (base, grow) = (weight.base, weight.grow);
            let mut x = base + shift + grow / 2.;
            shift += grow;
            let builtin = i >= a.len();
            let id = if builtin {
                keys[i - a.len()].0.to_owned()
            } else {
                format!("app:{i}")
            };
            if i == a.len() && !finish.split() {
                self.canvas.fill(
                    xy(x - (step + grow) / 2. - 6., edge + 11., 1., thick - 22.),
                    0.,
                    if matches!(s(&p["theme"]), "night" | "dawn") {
                        0x82ffffff
                    } else {
                        0x6e91abc6
                    },
                );
            }
            let down = self.pressed.as_ref().is_some_and(|q| q.0.id == id);
            let mut z = size + grow;
            let mut lift = 0.;
            if down {
                z *= 0.93;
                x = axis;
            }
            let mut ring = None;
            if self.click == id && move_on && !down {
                let since = self.click_time.elapsed().as_secs_f32();
                if p["bounce"] == true && since < 0.48 {
                    lift = z * motion::jump(since / 0.48);
                    self.animate();
                }
                if self.fx.clicks && since < 0.29 {
                    ring = Some(since / 0.29);
                    z *= motion::tap(since / 0.245, true);
                    self.animate();
                }
            }
            let y = edge + thick / 2. - dir * ((z - size) * 0.5 + lift);
            x = x.clamp(z * 0.5, length.max(z) - z * 0.5);
            let tile = xy(x - z / 2., y - z / 2., z, z);
            if let Some(t) = ring {
                let u = motion::ease(t);
                let halo = tile.zoom(0.78 + 0.38 * u);
                self.canvas
                    .fill(halo, halo.2 * 0.31, motion::tint(0x616bcbff, 1. - t));
                self.canvas
                    .outline(halo, halo.2 * 0.31, 1.8, motion::tint(0xf5d7f7ff, 1. - t));
            }
            let hit = xy(
                base - step / 2.,
                edge - (if !left { grow } else { 0. }),
                step,
                thick + grow,
            );
            if !builtin
                && self
                    .dock_join
                    .as_ref()
                    .is_some_and(|(key, _)| a[i]["path"] == key.as_str())
            {
                let due = self.dock_join.as_ref().unwrap().1;
                let folder = a[i]["members"].is_array();
                if Instant::now() >= due {
                    joining = true;
                    self.canvas.fill(tile.pad(-5.), z * 0.29, 0x794190f9);
                    self.canvas.outline(tile.pad(-4.), z * 0.29, 2., 0xffe9f6ff);
                    hint = Some((
                        i,
                        x,
                        if folder {
                            "松开加入文件夹"
                        } else {
                            "松开创建文件夹"
                        },
                        z,
                    ));
                } else {
                    self.wake(due);
                    self.canvas
                        .outline(tile.pad(-3.), z * 0.27, 1.6, 0xaaffffff);
                }
            }
            if !builtin
                && self.drag_wake.as_ref().is_some_and(|(k, _, _)| {
                    a[i]["path"] == *k || list(&a[i]["wins"]).iter().any(|win| win["hwnd"] == *k)
                })
            {
                let (key, due, fired) = self.drag_wake.clone().unwrap();
                let wins = list(&a[i]["wins"]);
                self.canvas
                    .outline(tile.pad(-3.), z * 0.27, 1.8, 0xcaffffff);
                if !fired && due <= Instant::now() {
                    if wins.len() > 1 && a[i]["path"] == key {
                        self.tip = Some(i);
                        self.call("hover", json!(true));
                    } else if let Some(win) = wins
                        .iter()
                        .find(|win| win["hwnd"] == key || wins.len() == 1)
                    {
                        self.call("raise", win["hwnd"].clone());
                    }
                    if let Some(t) = &mut self.drag_wake {
                        t.2 = true;
                    }
                } else if !fired {
                    self.wake(due);
                }
            }
            if self.hover == id || self.tip == Some(i) {
                let name = if builtin {
                    keys[i - a.len()].1.to_owned()
                } else {
                    label(&a[i]["name"], "应用")
                };
                info = Some((i, x, name, size + grow, z + lift));
            }
            // A quick sweep can reverse a fade before it reaches full strength.
            // Continue from each icon's last frame to avoid a flash on exit.
            let aurora = pack == "aurora";
            let lit = aurora && self.hover == id && target == 0.;
            weight.glow = if aurora && move_on {
                aurora::fade(weight.glow, lit, dt)
            } else if lit {
                1.
            } else {
                0.
            };
            let t = weight.glow;
            if t > 0. && t < 1. {
                self.animate();
            }
            let light = t * t * (3. - 2. * t);
            if builtin {
                self.tool_halo(tile, &id, light);
                self.builtin(tile, &id, pack);
                self.hit(hit, &id, "system", json!(id));
            } else {
                let count = list(&a[i]["wins"]).len();
                if count > 1 {
                    let dots = count.min(3);
                    for j in 0..dots {
                        self.canvas.fill(
                            xy(
                                x + (j as f32 - (dots - 1) as f32 * 0.5) * 6. - 1.8,
                                edge + thick / 2. + dir * (thick / 2. - 6.) - 1.8,
                                3.6,
                                3.6,
                            ),
                            1.8,
                            if finish.lime() {
                                finish.accent()
                            } else {
                                0xf2ffffff
                            },
                        );
                    }
                } else if count == 1 {
                    self.canvas.fill(
                        xy(
                            x - if finish.split() { 6. } else { 2.25 },
                            edge + thick / 2. + dir * (thick / 2. - 6.)
                                - if finish.split() { 1.5 } else { 2.25 },
                            if finish.split() { 12. } else { 4.5 },
                            if finish.split() { 3. } else { 4.5 },
                        ),
                        2.,
                        if finish.lime() {
                            finish.accent()
                        } else if p["theme"] == "pearl" && n(&p["dockOpacity"]) > 45. {
                            0xee2561b7
                        } else {
                            0xfaffffff
                        },
                    );
                }
                if down {
                    active = Some((i, tile, light));
                } else {
                    self.tile(tile, &a[i], icons, pack, light);
                }
                self.hit(hit, &id, "open", a[i]["path"].clone());
            }
        }
        self.dock_weights = weights;
        if let Some((i, tile, light)) = active {
            let tile = if joining {
                tile.zoom(0.57).shift(tile.2 * 0.30, tile.3 * 0.24)
            } else {
                tile
            };
            self.tile(tile, &a[i], icons, pack, light);
        }
        if let Some((i, x, label, z)) = hint {
            info = Some((i, x, label.into(), z, z));
        } else if !self.over.is_empty() && self.tip.is_none() {
            let label = if let Some((_, _, done)) = &self.drag_wake {
                if *done {
                    "继续拖入目标窗口"
                } else {
                    "停留切换窗口"
                }
            } else if self.over == "trash" {
                "移到回收站"
            } else {
                "松开固定到 Dock"
            };
            info = Some((a.len(), axis, label.into(), size, size));
        }
        if let Some((i, x, name, base_size, extent)) = info {
            if self.pressed.is_some() && !joining {
                return;
            }
            let window = a.get(i).and_then(|item| list(&item["wins"]).first());
            let show = !joining
                && window.is_some()
                && ((self.over.is_empty() && p["preview"] == true)
                    || self.drag_wake.is_some() && self.tip == Some(i));
            let waited = self.hover_time.elapsed().as_millis() as u64;
            let preview = show && (self.tip == Some(i) || waited >= 300);
            if show && !preview {
                self.later(301 - waited);
            }
            if preview && list(&a[i]["wins"]).len() > 1 {
                self.preview_strip(i, list(&a[i]["wins"]), x, side, left, thick + inset + 12.);
                return;
            }
            let (w, h) = if preview {
                (190., 134.)
            } else {
                (
                    (name.chars().count() as f32 * 11. + 32.).clamp(68., 174.),
                    30.,
                )
            };
            // DWM owns the thumbnail coordinates; keep that target stable.
            // A plain label can travel with the icon, including the click halo.
            let z = if preview {
                base_size
            } else {
                base_size.max(extent)
            };
            let ofs = (z + 11.).max(thick) + inset + 10.;
            let boxr = if side {
                R(if left { ofs } else { self.w - ofs - w }, x - h / 2., w, h)
            } else {
                R(x - w / 2., self.h - ofs - h, w, h)
            };
            let reveal = if self.fx.enabled && waited < 145 && !preview {
                self.animate();
                motion::ease(waited as f32 / 145.)
            } else {
                1.
            };
            let r = R(
                boxr.0.clamp(2., (self.w - w - 2.).max(2.)),
                boxr.1.clamp(2., (self.h - h - 2.).max(2.)),
                w,
                h,
            );
            let r = if !preview {
                let dist = dir * 4. * (1. - reveal);
                if side {
                    r.shift(dist, 0.)
                } else {
                    r.shift(0., dist)
                }
            } else {
                r
            };
            self.canvas.shadow(r, 13.);
            self.canvas.gradient(r, 13., 0xed263b55, 0xe910192c);
            self.canvas.rim(r, 13., 0.42);
            self.canvas.edge(r, 13., 0x50ffffff);
            self.canvas
                .text(R(r.0 + 6., r.1, w - 12., 29.), &name, 12., WHITE, 1, 1);
            if let Some(win) = window.filter(|_| preview) {
                self.hit(r, &format!("tip:{i}"), "toggle", win["hwnd"].clone());
                if self.tip != Some(i) || !self.previews.is_empty() {
                    self.previews.clear();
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
