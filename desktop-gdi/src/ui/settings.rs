use super::panel::name;
use super::*;
impl View {
    fn brand(&mut self, r: R) {
        use base64::Engine;
        static LOGO: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            base64::engine::general_purpose::STANDARD.encode(include_bytes!("../../../luma.png"))
        });
        self.canvas.image(r, "luma-brand", &LOGO);
    }
    fn setting_toggle(&mut self, p: &V, key: &str, title: &str, y: &mut f32) {
        let r = R(181., *y, self.w - 204., 44.);
        *y += 48.;
        let on = p[key] == true;
        self.canvas.inset(r, 14., self.hot(r));
        self.canvas
            .text(R(r.0 + 14., r.1, r.2 - 73., 44.), title, 13.5, INK, 0, 0);
        let b = R(self.w - 70., r.cy() - 10., 34., 20.);
        let t = if self.click == key && p["motion"] == true {
            let v = (self.click_time.elapsed().as_secs_f32() / 0.22).min(1.);
            if v < 1. {
                self.animate()
            }
            1. - (1. - v).powi(3)
        } else {
            1.
        };
        let t = if on { t } else { 1. - t };
        self.compact_switch(b, on, self.hot(r), t);
        self.hit(r, key, "pref", json!({(key):!on}));
    }
    fn setting_choice(
        &mut self,
        p: &V,
        key: &str,
        title: &str,
        options: &[(&str, &str)],
        y: &mut f32,
    ) {
        self.canvas
            .text(R(181., *y, self.w - 205., 27.), title, 12., MUTED, 1, 0);
        *y += 29.;
        if key == "dockPack" {
            // Use the actual tool tile so the preview follows theme and DPI.
            let width = (self.w - 196.) / options.len() as f32;
            for (i, (id, title)) in options.iter().enumerate() {
                let cell = R(181. + i as f32 * width, *y, width - 8., 80.);
                let selected = p[key] == *id;
                self.canvas.inset(cell, 16., self.hot(cell));
                if selected {
                    self.canvas.outline(cell, 16., 1.8, 0xff3888ff);
                }
                let tile = R(cell.cx() - 19., cell.1 + 10., 38., 38.);
                self.builtin(tile, "settings", id);
                self.canvas.text(
                    R(cell.0, cell.1 + 51., cell.2, 23.),
                    title,
                    12.5,
                    if selected { BLUE } else { INK },
                    u8::from(selected),
                    1,
                );
                self.hit(cell, &format!("{key}-{id}"), "pref", json!({(key):id}));
            }
            *y += 93.;
            return;
        }
        if matches!(key, "theme" | "islandTheme") {
            let cols = options.len() as f32;
            let width = (self.w - 196.) / cols;
            let island = key == "islandTheme";
            let height = if island { 75. } else { 96. };
            for (i, (id, t)) in options.iter().enumerate() {
                let r = R(181. + width * i as f32, *y, width - 8., height);
                let chosen = p[key] == *id;
                self.canvas.inset(r, 16., self.hot(r));
                if chosen {
                    self.canvas.outline(r, 16., 1.8, 0xff3888ff)
                }
                let a = R(r.0 + 7., r.1 + 7., r.2 - 14., r.3 - 36.);
                let (u, v, tone) = if island {
                    super::bar::island_colors(id)
                } else {
                    match *id {
                        "ink" => (0xff404659, 0xff111423, WHITE),
                        "pearl" => (0xfff6fcff, 0xffb6caee, INK),
                        _ => (0xff548bb4, 0xff173357, WHITE),
                    }
                };
                if island {
                    let b = R(a.0 + 2., a.cy() - 11., a.2 - 4., 22.);
                    self.canvas.shadow(b, 12.);
                    self.canvas.gradient(b, 12., u, v);
                    self.canvas
                        .rim(b, 12., if *id == "obsidian" { 0.18 } else { 0.83 });
                    self.canvas.text(
                        b,
                        if width < 82. { "9:41" } else { "09:41" },
                        11.5,
                        tone,
                        3,
                        1,
                    );
                } else {
                    self.canvas.gradient(a, 10., u, v);
                    self.canvas.rim(a, 10., 0.5);
                    let bar = R(a.0 + 4., a.1 + 4., a.2 - 8., 9.);
                    self.canvas.fill(bar, 5., 0x42ffffff);
                    self.canvas
                        .fill(R(a.cx() - 12., a.1 + 5., 24., 7.), 4., 0xee07102a);
                    let b = R(a.cx() - 31., a.1 + a.3 - 25., 62., 20.);
                    self.canvas.fill(b, 8., 0x50ffffff);
                    self.canvas.rim(b, 8., 0.86);
                    for (j, c) in [0xff5ac1ff, 0xffff916c, 0xff6876df, 0xff38cda6]
                        .iter()
                        .enumerate()
                    {
                        let ic = R(b.0 + 4.5 + j as f32 * 14., b.1 + 4., 11., 11.);
                        self.canvas.fill(ic, 3.4, *c);
                        self.canvas.edge(ic, 3.4, 0x89ffffff)
                    }
                }
                self.canvas.text(
                    R(r.0, r.1 + height - 30., r.2, 26.),
                    t,
                    12.5,
                    if chosen { BLUE } else { INK },
                    if chosen { 1 } else { 0 },
                    1,
                );
                self.hit(r, &format!("{key}-{id}"), "pref", json!({(key):id}));
            }
            *y += height + 15.;
            return;
        }
        let count = if options.len() == 6 {
            3
        } else if options.len() == 5 && self.w > 610. {
            5
        } else {
            options.len().min(4)
        };
        if count == 0 {
            return;
        }
        let width = (self.w - 204.) / count as f32;
        for (i, (id, t)) in options.iter().enumerate() {
            if i % count == 0 {
                let cells = (options.len() - i).min(count);
                self.segments(R(
                    181.,
                    *y + (i / count) as f32 * 39.,
                    width * cells as f32,
                    34.,
                ));
            }
            let r = R(
                181. + (i % count) as f32 * width,
                *y + (i / count) as f32 * 39.,
                width,
                34.,
            );
            self.button(
                r,
                &format!("{key}-{id}"),
                t,
                "pref",
                json!({(key):id}),
                Button::Segment(p[key] == *id),
            );
        }
        *y += options.len().div_ceil(count) as f32 * 39. + 9.;
    }
    fn setting_slider(&mut self, p: &V, key: &str, t: &str, range: [f32; 3], y: &mut f32) {
        let r = R(181., *y, self.w - 204., 61.);
        self.canvas.inset(r, 14., self.hot(r));
        self.canvas
            .text(R(192., *y + 3., 180., 27.), t, 13., INK, 0, 0);
        self.canvas.text(
            R(self.w - 132., *y + 3., 94., 27.),
            &match key {
                "barOpacity" | "dockOpacity" => format!("{}%", p[key]),
                "zoom" => format!("{}×", p[key]),
                _ => format!("{} px", p[key]),
            },
            13.,
            BLUE,
            1,
            2,
        );
        self.slider(
            R(192., *y + 26., self.w - 227., 30.),
            key,
            n(&p[key]),
            range,
            "pref",
            key,
            json!({}),
        );
        *y += 67.;
    }
    pub(super) fn settings(&mut self, d: &V) {
        let p = &d["prefs"];
        let w = self.w;
        let h = self.h;
        let area = R(3., 3., w - 6., h - 6.);
        self.canvas.paper(area, true);
        let side = R(12., 12., 150., h - 24.);
        self.canvas.gradient(side, 20., 0xdfffffff, 0x80fbfdff);
        self.canvas.rim(side, 20., 0.41);
        self.canvas.edge(side, 20., 0xbeffffff);
        self.brand(R(26., 28., 35., 35.));
        self.canvas
            .text(R(66., 27., 94., 35.), "Luma Dock", 15., INK, 5, 0);
        let page = self.page_enter();
        let mut title = "通用";
        for (i, (id, t, icon)) in [
            ("general", "通用", "settings"),
            ("dock", "底部 Dock", "shelf"),
            ("bar", "顶部栏", "controls"),
            ("island", "灵动岛", "timer"),
            ("icons", "图标与排列", "pin"),
            ("update", "更新", "update"),
        ]
        .iter()
        .enumerate()
        {
            let r = R(21., 92. + i as f32 * 46., 131., 41.);
            let on = *id == self.tab;
            if on {
                title = t;
            }
            if on || self.hot(r) {
                let b =
                    R(r.0, r.1 + 3., r.2, r.3 - 6.).pad(if on { 2.5 * (1. - page) } else { 0. });
                self.canvas
                    .fill(b, 13., if on { 0xffdcecff } else { 0x111270f2 });
            }
            let fg = if on { 0xff0a57bf } else { INK };
            let pulse = self.tap_factor(id);
            self.icon(R(27., r.1, 30., r.3), icon, 15. * pulse, fg);
            self.canvas
                .text(R(60., r.1, 88., r.3), t, 13., fg, if on { 1 } else { 0 }, 0);
            self.hit(r, id, "tab", json!(id));
        }
        self.canvas.text(
            R(20., h - 61., 134., 28.),
            concat!("Luma Dock   ", env!("CARGO_PKG_VERSION")),
            11.,
            MUTED,
            0,
            1,
        );
        self.canvas.text(
            R(180. + (1. - page) * 10., 19., w - 262., 42.),
            title,
            23.,
            motion::tint(INK, 0.48 + 0.52 * page),
            1,
            0,
        );
        let close = R(w - 59., 23., 32., 32.);
        self.round_icon(close, "close", "close", 12.);
        self.hit(close, "close", "close-settings", V::Null);
        let offset = self.hits.len();
        let mut y = 74. - self.scroll;
        self.canvas.clip(R(168., 69., w - 176., h - 85.));
        match self.tab.as_str() {
            "dock" => {
                self.setting_choice(
                    p,
                    "position",
                    "停靠位置",
                    &[("left", "左侧"), ("bottom", "底部"), ("right", "右侧")],
                    &mut y,
                );
                for (k, t, range) in [
                    ("size", "图标大小", [36., 72., 1.]),
                    ("gap", "图标间距", [6., 18., 1.]),
                    ("zoom", "悬停放大", [1., 2., 0.05]),
                    ("dockOpacity", "底板不透明度", [0., 100., 1.]),
                ] {
                    self.setting_slider(p, k, t, range, &mut y);
                }
                for (k, t) in [
                    ("hide", "自动隐藏 Dock"),
                    ("showRunning", "显示运行中的程序"),
                    ("preview", "悬停预览窗口"),
                    ("minimize", "再次点击最小化"),
                    ("calendar", "显示日历"),
                    ("bounce", "弹跳反馈"),
                    ("clickMotion", "点击动画"),
                ] {
                    self.setting_toggle(p, k, t, &mut y);
                }
                self.button(
                    R(181., y, w - 204., 35.),
                    "add",
                    "＋ 添加应用",
                    "add",
                    V::Null,
                    Button::Accent,
                );
                y += 42.;
            }
            "bar" => {
                self.setting_toggle(p, "top", "显示顶部栏", &mut y);
                self.setting_toggle(p, "barDragSnap", "拖动图标时吸附", &mut y);
                self.setting_slider(p, "barIconSize", "图标大小", [12., 26., 1.], &mut y);
                self.setting_slider(p, "barGap", "图标间距", [4., 32., 1.], &mut y);
                for (k, t) in [
                    ("brightnessPercent", "亮度百分比"),
                    ("volumePercent", "音量百分比"),
                    ("batteryPercent", "电池百分比"),
                ] {
                    self.setting_toggle(p, k, t, &mut y);
                }
                self.setting_choice(
                    p,
                    "timeFormat",
                    "时间格式",
                    &[("12", "12 小时"), ("24", "24 小时")],
                    &mut y,
                );
                self.setting_choice(
                    p,
                    "dateFormat",
                    "日期格式",
                    &[
                        ("short", "月日"),
                        ("long", "年月日"),
                        ("iso", "年-月-日"),
                        ("slash", "年/月/日"),
                        ("md", "月.日"),
                        ("none", "不显示"),
                    ],
                    &mut y,
                );
                self.setting_toggle(p, "showWeekday", "显示星期", &mut y);
                self.setting_toggle(p, "showSeconds", "显示秒钟", &mut y);
                self.setting_slider(p, "barOpacity", "顶部栏不透明度", [0., 100., 1.], &mut y);
            }
            "island" => {
                self.setting_choice(
                    p,
                    "islandTheme",
                    "外观",
                    &[
                        ("obsidian", "黑曜石"),
                        ("glass", "液态玻璃"),
                        ("pearl", "月白"),
                        ("aurora", "极光"),
                        ("sunset", "晚霞"),
                    ],
                    &mut y,
                );
                self.setting_toggle(p, "centerClock", "时间居中", &mut y);
                self.setting_toggle(
                    p,
                    "clockStatus",
                    if p["centerClock"] == true {
                        "动态状态"
                    } else {
                        "动态状态 · 开启时间居中后生效"
                    },
                    &mut y,
                );
                self.setting_toggle(p, "islandMusic", "在灵动岛显示音乐和播放控制", &mut y);
                self.canvas.text(
                    R(181., y, w - 208., 46.),
                    "音乐播放时，悬停切歌。拖入文件即可暂存。",
                    12.,
                    MUTED,
                    0,
                    0,
                );
                y += 50.;
            }
            "icons" => {
                self.setting_choice(
                    p,
                    "dockPack",
                    "Dock 图标",
                    &[
                        ("original", "原始"),
                        ("porcelain", "白瓷"),
                        ("night", "夜色"),
                        ("aurora", "流光渐变"),
                        ("mono", "单色"),
                    ],
                    &mut y,
                );
                self.setting_choice(
                    p,
                    "devicePack",
                    "状态图标",
                    &[
                        ("original", "系统"),
                        ("solid", "加粗"),
                        ("duotone", "双色"),
                        ("fluent", "轻盈"),
                        ("tabler", "细线"),
                    ],
                    &mut y,
                );
                self.canvas.text(
                    R(181., y, w - 205., 34.),
                    "显示与隐藏 · 直接拖动顶部栏图标也可以排序",
                    12.,
                    MUTED,
                    1,
                    0,
                );
                y += 39.;
                let l = &p["barLayout"];
                for side in ["left", "right"] {
                    for (i, key) in list(&l[side]).iter().enumerate() {
                        let hidden = list(&l["hidden"]).contains(key);
                        let mut next = l.clone();
                        let id = s(key);
                        if let Some(arr) = next["hidden"].as_array_mut() {
                            if hidden {
                                arr.retain(|k| k != key);
                            } else {
                                arr.push(key.clone());
                            }
                        }
                        let area = R(181., y, w - 341., 34.);
                        self.canvas.inset(area, 12., self.hot(area));
                        self.icon(
                            R(187., y, 30., 34.),
                            id,
                            15.,
                            if hidden { MUTED } else { BLUE },
                        );
                        self.canvas.text(
                            R(223., y, area.2 - 131., 34.),
                            name(id),
                            12.5,
                            if hidden { MUTED } else { INK },
                            0,
                            0,
                        );
                        self.canvas.text(
                            R(w - 252., y, 81., 34.),
                            &format!(
                                "{}  ·  {}",
                                if side == "left" { "左" } else { "右" },
                                if hidden { "隐藏" } else { "显示" }
                            ),
                            11.5,
                            if hidden { MUTED } else { BLUE },
                            0,
                            2,
                        );
                        self.hit(
                            area,
                            &format!("hide-{id}"),
                            "pref",
                            json!({"barLayout":next}),
                        );
                        for (j, title) in ["↑", "↓", "⇄"].iter().enumerate() {
                            let mut a = l.clone();
                            if let Some(arr) = a[side].as_array_mut() {
                                if j == 2 {
                                    arr.remove(i);
                                    let other = if side == "left" { "right" } else { "left" };
                                    if let Some(v) = a[other].as_array_mut() {
                                        v.push(key.clone());
                                    }
                                } else {
                                    let to = if j == 0 {
                                        i.saturating_sub(1)
                                    } else {
                                        (i + 1).min(arr.len() - 1)
                                    };
                                    arr.swap(i, to);
                                }
                            }
                            if let Some(obj) = a["positions"].as_object_mut() {
                                obj.remove(id);
                            }
                            self.button(
                                R(w - 153. + j as f32 * 44., y, 40., 34.),
                                &format!("sort{id}{j}"),
                                title,
                                "pref",
                                json!({"barLayout":a}),
                                Button::Neutral,
                            );
                        }
                        y += 39.;
                    }
                }
            }
            "update" => {
                let u = &d["updateInfo"];
                let prog = &u["progress"];
                let inline = !prog.is_object() && w >= 620.;
                let heading = R(181., y, w - 206. - if inline { 120. } else { 0. }, 44.);
                self.canvas.text(
                    heading,
                    concat!(
                        "Luma Dock  ",
                        env!("CARGO_PKG_VERSION"),
                        "    ·    Windows x64"
                    ),
                    17.,
                    INK,
                    1,
                    0,
                );
                y += 55.;
                self.setting_toggle(p, "autoUpdates", "自动检查更新", &mut y);
                if prog.is_object() {
                    self.canvas.text(
                        R(182., y, w - 206., 32.),
                        &format!("{}   {}%", s(&prog["label"]), n(&prog["percent"])),
                        13.,
                        INK,
                        1,
                        0,
                    );
                    y += 38.;
                    let a = &prog["stats"];
                    let mb = |k: &str| n(&a[k]) / 1048576.;
                    self.canvas.text(
                        R(182., y, w - 206., 32.),
                        &format!(
                            "{:.1} / {:.1} MiB     {:.1} MiB/s    约 {:.0} 秒",
                            mb("receivedBytes"),
                            mb("totalBytes"),
                            mb("bytesPerSecond"),
                            n(&a["remainingSeconds"])
                        ),
                        13.,
                        MUTED,
                        0,
                        0,
                    );
                    y += 38.;
                    self.button(
                        R(181., y, w - 204., 38.),
                        "cancel-update",
                        "取消下载",
                        "cancel-update",
                        V::Null,
                        Button::Danger,
                    );
                } else {
                    self.button(
                        if inline {
                            R(w - 143., heading.cy() - 19., 120., 38.)
                        } else {
                            R(181., y, w - 204., 38.)
                        },
                        "review",
                        if u["available"].is_object() {
                            "查看可用更新"
                        } else {
                            "检查更新"
                        },
                        "review-update",
                        V::Null,
                        Button::Accent,
                    );
                }
                y += if inline { 5. } else { 45. };
                self.canvas.text(
                    R(181., y, w - 208., 34.),
                    "从 GitHub 检查 Windows x64 正式版更新。",
                    12.,
                    MUTED,
                    0,
                    0,
                );
            }
            _ => {
                self.setting_choice(
                    p,
                    "theme",
                    "外观",
                    &[("ocean", "深海"), ("pearl", "珍珠"), ("ink", "墨黑")],
                    &mut y,
                );
                for (k, t) in [
                    ("autoStart", "开机自动启动"),
                    ("motion", "界面动效"),
                    ("volumeFeedback", "调节音量时播放提示音"),
                ] {
                    self.setting_toggle(p, k, t, &mut y);
                }
                let screens: Vec<_> = list(&d["displays"])
                    .iter()
                    .map(|q| (s(&q["id"]), s(&q["name"])))
                    .collect();
                self.setting_choice(p, "display", "显示器", &screens, &mut y);
                let mut keys = vec![("off", "关闭")];
                keys.extend(
                    crate::model::SHORTCUTS
                        .iter()
                        .map(|q| (q.as_str(), q.as_str())),
                );
                self.setting_choice(p, "folderShortcut", "常用文件夹快捷键", &keys, &mut y);
                self.canvas.text(
                    R(181., y, w - 205., 36.),
                    "拖动图标排序，按住 Ctrl 拖到另一个应用上创建分组。",
                    12.,
                    MUTED,
                    0,
                    0,
                );
                y += 40.;
            }
        }
        let mut index = 0;
        self.hits.retain(|t| {
            index += 1;
            index <= offset || t.r.cy() >= 69.
        });
        self.scroll_end(y, 69.);
    }
}
