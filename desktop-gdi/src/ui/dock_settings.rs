//! Live Dock sample. Reuse the settings surface, the user's icon data and
//! the Dock's own lens. No second Dock, desktop capture, or launch targets.
use super::*;

impl View {
    pub(super) fn dock_settings(
        &mut self,
        p: &V,
        icons: &HashMap<String, String>,
        items: &[V],
        dt: f32,
        y: &mut f32,
    ) {
        let x = 181.;
        let width = self.w - 204.;
        let scene = R(x, *y, width, 130.);
        self.dock_sample(scene, p, icons, items, dt);
        *y += 142.;
        let hidden = if p["hide"] == true {
            2
        } else if p["hideMaximized"] == true {
            1
        } else {
            0
        };
        for (row, title, options) in [
            (0, "停靠位置", ["左侧", "底部", "右侧"]),
            (1, "自动隐藏", ["仅全屏", "最大化时", "始终"]),
        ] {
            let r = R(x, *y, width, 35.);
            self.canvas
                .text(R(x + 3., r.1, 78., 35.), title, 13., INK, 1, 0);
            let group = R(x + 84., r.1, width - 84., 35.);
            self.segments(group);
            let sw = group.2 / 3.;
            for (i, text) in options.iter().enumerate() {
                let pos = ["left", "bottom", "right"][i];
                let (id, value, selected) = if row == 0 {
                    (
                        format!("position-{pos}"),
                        json!({"position":pos}),
                        p["position"] == pos,
                    )
                } else {
                    (
                        ["full-only", "hideMaximized", "hide"][i].into(),
                        json!({"hide":i==2,"hideMaximized":i==1}),
                        hidden == i,
                    )
                };
                self.button(
                    R(group.0 + i as f32 * sw, r.1, sw, 35.),
                    &id,
                    text,
                    "pref",
                    value,
                    Button::Segment(selected),
                );
            }
            *y += 45.;
        }
        let half = width * 0.5;
        let sliders = [
            ("size", "图标大小", [36., 72., 1.]),
            ("gap", "图标间距", [6., 18., 1.]),
            ("zoom", "悬停放大", [1., 2., 0.05]),
            ("dockOpacity", "底板不透明度", [0., 100., 1.]),
            ("dockInset", "边缘留距", [0., 32., 1.]),
        ];
        let rows = R(x, *y, width, 3. * 61.);
        self.canvas.inset(rows, 16., false);
        for i in 1..3 {
            self.canvas.fill(
                R(x + 14., *y + i as f32 * 61., width - 28., 0.8),
                0.,
                self.canvas.tone(0x20375682, 0x22ffffff),
            );
        }
        for (i, (key, title, range)) in sliders.into_iter().enumerate() {
            let col = x + (i % 2) as f32 * half;
            let top = *y + (i / 2) as f32 * 61.;
            let value = match key {
                "zoom" => format!("{}×", p[key]),
                "dockOpacity" => format!("{}%", p[key]),
                _ => format!("{} px", p[key]),
            };
            self.canvas.text(
                R(col + 14., top + 5., half - 88., 23.),
                title,
                13.,
                INK,
                0,
                0,
            );
            self.canvas.text(
                R(col + half - 79., top + 5., 64., 23.),
                &value,
                12.5,
                BLUE,
                3,
                2,
            );
            self.slider(
                R(col + 5., top + 26., half - 10., 30.),
                key,
                n(&p[key]),
                range,
                "pref",
                key,
                json!({}),
            );
        }
        self.setting_toggle(
            p,
            "balanceIcons",
            "平衡图标大小",
            R(x + half, *y + 130., half, 44.),
        );
        *y += 195.;
        let options = [
            ("showRunning", "显示运行中的程序"),
            ("preview", "悬停预览窗口"),
            ("minimize", "再次点击最小化"),
            ("calendar", "显示日历"),
            ("bounce", "弹跳反馈"),
            ("clickMotion", "点击动画"),
        ];
        self.canvas.inset(R(x, *y, width, 132.), 16., false);
        for (i, (key, name)) in options.into_iter().enumerate() {
            let r = R(
                x + (i % 2) as f32 * half,
                *y + (i / 2) as f32 * 44.,
                half,
                44.,
            );
            if self.hot(r) {
                self.canvas.fill(r.pad(2.), 12., 0x101770ed);
            }
            self.setting_toggle(p, key, name, r);
        }
        *y += 145.;
        self.button(
            R(x, *y, width, 35.),
            "add",
            "＋ 添加应用",
            "add",
            V::Null,
            Button::Accent,
        );
        *y += 42.;
    }

    fn dock_sample(&mut self, r: R, p: &V, icons: &HashMap<String, String>, items: &[V], dt: f32) {
        if r.1 + r.3 < 69. {
            return;
        }
        self.canvas.scenery(r, 16., self.canvas.night);
        self.canvas
            .fill(r, 16., self.canvas.tone(0x160b284e, 0x15030614));
        self.canvas.edge(r, 16., 0x62ffffff);
        self.hit(r, "dock-preview", "noop", V::Null);
        let left = p["position"] == "left";
        let side = left || p["position"] == "right";
        let pack = s(&p["dockPack"]);
        let tools = &["calendar", "settings", "trash"][usize::from(p["calendar"] != true)..];
        let count = items.len().min(if side { 2 } else { 4 });
        let number = count + tools.len();
        // Keep the same scale throughout the slider range. Reserve enough room
        // for one large icon and its neighbours at maximum magnification.
        let factor = if side { 0.26 } else { 0.60 };
        let len = if side { r.3 } else { r.2 };
        let gap = n(&p["gap"]) * factor;
        let size = (n(&p["size"]) * factor)
            .min((len - 12. - 20. * factor) / number as f32 - gap)
            .max(9.);
        let step = size + gap;
        let span = number as f32 * step + 20. * factor;
        let thickness = size + 18. * factor;
        let inset = (n(&p["dockInset"]) + 5.) * factor;
        let center = if side { r.cy() } else { r.cx() };
        let depth = if left {
            r.0 + inset + thickness * 0.5
        } else if side {
            r.0 + r.2 - inset - thickness * 0.5
        } else {
            r.1 + r.3 - inset - thickness * 0.5
        };
        let axis = if side { self.point.1 } else { self.point.0 };
        let changing_zoom = self
            .pressed
            .as_ref()
            .is_some_and(|(h, _, _)| h.id == "zoom");
        let over = self.hot(r) && self.point.1 >= 69.;
        let target = if changing_zoom {
            center
        } else {
            axis.clamp(center - span * 0.5, center + span * 0.5)
        };
        let focus = if over || changing_zoom {
            target
        } else {
            self.fx.dock_axis.unwrap_or(center)
        };
        let mut slots = std::mem::take(&mut self.dock_weights);
        slots.resize(number, wave::Slot::default());
        let start = center - span * 0.5;
        for (i, slot) in slots.iter_mut().enumerate() {
            slot.base = start
                + 6. * factor
                + step * (i as f32 + 0.5)
                + if i >= count { 8. * factor } else { 0. };
        }
        let sweep = wave::Sweep {
            from: self.fx.dock_axis.unwrap_or(focus),
            to: focus,
            pitch: step,
            peak: if over || changing_zoom {
                size * (n(&p["zoom"]) - 1.)
            } else {
                0.
            },
            dt,
            animated: self.fx.enabled,
        };
        let (total, moving) = sweep.layout(&mut slots, len - span - 10.);
        if moving {
            self.animate();
        }
        self.fx.dock_axis = (over || changing_zoom).then_some(focus);
        let rect =
            |a: f32, b: f32, w: f32, h: f32| if side { R(b, a, h, w) } else { R(a, b, w, h) };
        let glass = rect(
            start - total * 0.5,
            depth - thickness * 0.5,
            span + total,
            thickness,
        );
        let mid = start + 10. * factor + count as f32 * step - total * 0.5
            + slots[..count].iter().map(|s| s.grow).sum::<f32>();
        let finish = self.canvas.finish;
        let parts = if count > 0 && finish.split() {
            duo::split_plates(glass, side, mid)
        } else {
            None
        };
        for part in parts
            .as_ref()
            .map_or(std::slice::from_ref(&glass), |p| p.as_slice())
        {
            let radius = thickness * 0.32;
            if finish.split() {
                self.canvas
                    .split_surface(*part, radius, finish, n(&p["dockOpacity"]), false);
            } else {
                bar::glass(&mut self.canvas, *part, radius, p, false);
            }
        }
        let mut shift = -total * 0.5;
        for (i, slot) in slots.iter().enumerate() {
            let z = size + slot.grow;
            let a = slot.base + shift + slot.grow * 0.5;
            shift += slot.grow;
            let b = depth
                + if left {
                    slot.grow * 0.5
                } else {
                    -slot.grow * 0.5
                };
            let tile = rect(a - z * 0.5, b - z * 0.5, z, z);
            if i < count {
                self.tile(
                    tile,
                    &items[i],
                    icons,
                    pack,
                    if over && (axis - slot.base).abs() < step * 0.5 {
                        1.
                    } else {
                        0.
                    },
                );
            } else {
                self.builtin(tile, tools[i - count], pack);
            }
        }
        self.dock_weights = slots;
    }
}
