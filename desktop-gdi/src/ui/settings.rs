use super::panel::name;
use super::*;
impl View {
    pub(super) fn brand(&mut self, r: R) {
        use base64::Engine;
        static LOGO: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            base64::engine::general_purpose::STANDARD.encode(include_bytes!("../../../luma.png"))
        });
        self.canvas.image(r, "luma-brand", &LOGO);
    }
    fn tools_home(&mut self, p: &V, d: &V, mut y: f32) -> f32 {
        let width = self.w - 204.;
        let stride = (width + 10.) * 0.5;
        for (i, (key, icon, title, subtitle)) in [
            ("scene", "computer", "工作场景", "保存与切换工作区"),
            ("export", "backup", "备份布局", "含图标与常用目录"),
            ("theme", "share", "分享主题", "仅导出外观"),
            ("import", "folders", "导入预览", "先检查，再应用"),
        ]
        .iter()
        .enumerate()
        {
            let r = R(
                181. + (i % 2) as f32 * stride,
                y + (i / 2) as f32 * 76.,
                stride - 10.,
                66.,
            );
            let hot = self.hot(r);
            self.canvas.inset(r, 15., hot);
            let badge = R(r.0 + 12., r.cy() - 17., 34., 34.);
            let accent = if i == 0 || hot {
                BLUE
            } else {
                self.canvas.tone(0xff365780, 0xffcbdbf5)
            };
            self.canvas.fill(
                badge,
                11.,
                self.canvas.tone(
                    if i == 0 || hot {
                        0x202772ff
                    } else {
                        0x10396999
                    },
                    0x1cffffff,
                ),
            );
            self.icon(badge, icon, 18., accent);
            self.canvas.text(
                R(r.0 + 56., r.1 + 9., r.2 - 62., 25.),
                title,
                14.,
                INK,
                1,
                0,
            );
            self.canvas.text(
                R(r.0 + 56., r.1 + 33., r.2 - 60., 22.),
                subtitle,
                12.,
                MUTED,
                0,
                0,
            );
            if width > 406. {
                self.icon(
                    R(r.0 + r.2 - 26., r.1, 16., r.3),
                    "right",
                    13.,
                    if hot { BLUE } else { MUTED },
                );
            }
            self.hit(r, key, "plus", json!(key));
        }
        y += 166.;
        let active = self.extra["toolSection"].as_u64().unwrap_or(0).min(3) as usize;
        let tabs = R(181., y, width, 37.);
        self.canvas
            .fill(tabs, 13., self.canvas.tone(0x1534568b, 0x40040710));
        let cell = (width - 6.) * 0.25;
        for (i, title) in ["窗口与文件", "消息通知", "耳机与声音", "多屏显示"]
            .iter()
            .enumerate()
        {
            let r = R(184. + i as f32 * cell, y + 3., cell, 31.);
            let selected = active == i;
            if selected {
                self.canvas
                    .fill(r, 11., self.canvas.tone(0xf7ffffff, 0x32ffffff));
            } else if self.hot(r) {
                self.canvas.fill(r, 11., 0x1fffffff);
            }
            self.canvas.text(
                r,
                title,
                13.,
                if selected { BLUE } else { MUTED },
                u8::from(selected),
                1,
            );
            self.hit(r, &format!("tool-{i}"), "tool-section", json!(i));
        }
        y += 52.;
        type ToolPage<'a> = (&'a [(&'a str, &'a str)], &'a [(&'a str, &'a str, &'a str)]);
        let (options, actions): ToolPage<'_> = match active {
            1 => (
                &[
                    ("islandFloat", "窗口最大化时浮出消息，全屏时隐藏"),
                    ("hoverDetails", "悬停才显示已授权的消息摘要"),
                    ("quietAlerts", "暂停消息提醒"),
                    ("quietHours", "夜间免打扰     22:00 – 08:00"),
                ],
                &[
                    ("alerts", "controls", "通知来源"),
                    ("test", "timer", "测试提醒"),
                ],
            ),
            2 => (
                &[
                    ("autoAudio", "蓝牙耳机连接时切换输出，断开后恢复"),
                    ("rememberLevel", "记住每台设备的输出音量"),
                    ("lowBattery", "蓝牙低电量提醒     20%"),
                    ("micKey", "麦克风静音     Ctrl + Alt + M"),
                ],
                &[("mic", "input", "切换麦克风静音")],
            ),
            3 => (
                &[
                    ("multiDock", "每块屏幕都显示 Dock"),
                    ("screenFilter", "只显示本屏运行的窗口"),
                    ("followDock", "单个 Dock 跟随鼠标切换屏幕"),
                ],
                &[("screens", "screen", "单独设置各屏幕的图标大小与悬停放大")],
            ),
            _ => (
                &[
                    ("dragWake", "拖动文件时，悬停在应用图标上切换窗口"),
                    ("downloadLink", "下载完成后在灵动岛显示暂存入口"),
                    ("queryKey", "快速搜索     Ctrl + Alt + K"),
                    ("showStats", "在此页显示网速、CPU 和内存"),
                ],
                &[("downloads", "download", "最近下载")],
            ),
        };
        self.toggle_group(p, options, &mut y);
        let step = (width + 10.) / actions.len() as f32;
        for (i, (key, icon, label)) in actions.iter().enumerate() {
            let r = R(181. + i as f32 * step, y + 2., step - 10., 44.);
            self.canvas.inset(r, 14., self.hot(r));
            self.icon(R(r.0 + 12., r.1, 22., 44.), icon, 17., BLUE);
            self.canvas
                .text(R(r.0 + 43., r.1, r.2 - 72., 44.), label, 13.5, INK, 1, 0);
            self.icon(R(r.0 + r.2 - 28., r.1, 16., 44.), "right", 14., MUTED);
            self.hit(r, key, "plus", json!(key));
        }
        y += 56.;
        for (visible, text) in [
            (active == 1 && p["islandAlerts"] == true, s(&d["listener"])),
            (p["showStats"] == true, s(&d["stats"])),
        ] {
            if visible && !text.is_empty() {
                self.canvas
                    .text(R(185., y, width - 8., 30.), text, 12., MUTED, 1, 0);
                y += 31.;
            }
        }
        y
    }
    fn toggle_group(&mut self, p: &V, items: &[(&str, &str)], y: &mut f32) {
        let area = R(181., *y, self.w - 204., items.len() as f32 * 44.);
        self.canvas.inset(area, 16., false);
        for (i, &(key, title)) in items.iter().enumerate() {
            let r = R(area.0, *y, area.2, 44.);
            if i != 0 {
                self.canvas
                    .fill(R(r.0 + 15., r.1, r.2 - 30., 0.8), 0., 0x20335c87);
            }
            if self.hot(r) {
                self.canvas.fill(r.pad(2.), 12., 0x101770ed);
            }
            self.setting_toggle(p, key, title, r);
            if key == "alwaysShowTopBar" && r.2 >= 360. {
                self.canvas.text(
                    R(r.0 + 124., r.1, r.2 - 194., r.3),
                    "全屏或最大化时也显示",
                    11.5,
                    MUTED,
                    0,
                    0,
                );
            }
            *y += 44.;
        }
        *y += 10.;
    }
    pub(super) fn setting_toggle(&mut self, p: &V, key: &str, title: &str, r: R) {
        let on = p[key] == true;
        self.canvas
            .text(R(r.0 + 14., r.1, r.2 - 73., 44.), title, 13.5, INK, 0, 0);
        let b = R(r.0 + r.2 - 47., r.cy() - 10., 34., 20.);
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
            let cols = if key == "theme" {
                3.
            } else {
                options.len() as f32
            };
            let width = (self.w - 196.) / cols;
            let island = key == "islandTheme";
            let height = if island { 75. } else { 104. };
            for (i, (id, t)) in options.iter().enumerate() {
                if !island && i >= 3 {
                    let width = (self.w - 196.) / 5.;
                    self.button(
                        R(
                            181. + (i - 3) as f32 * width,
                            *y + height + 6.,
                            width - 8.,
                            34.,
                        ),
                        &format!("theme-{id}"),
                        t,
                        "pref",
                        json!({(key):id}),
                        Button::Segment(p[key] == *id),
                    );
                    continue;
                }
                let r = R(181. + width * i as f32, *y, width - 8., height);
                let chosen = p[key] == *id
                    && !(island && self.canvas.finish.split() && p["matchIsland"] != false);
                self.canvas.inset(r, 16., self.hot(r));
                if chosen {
                    self.canvas
                        .outline(r, 16., 1.45, self.canvas.finish.accent())
                }
                let a = R(r.0 + 7., r.1 + 7., r.2 - 14., r.3 - 36.);
                if island {
                    let (u, v, tone) = super::bar::island_colors(id);
                    let b = R(a.0 + 2., a.cy() - 11., a.2 - 4., 22.);
                    self.canvas.shadow(b, 12.);
                    self.canvas.gradient(b, 12., u, v);
                    self.canvas
                        .rim(b, 12., if *id == "obsidian" { 0.18 } else { 0.41 });
                    self.canvas.text(
                        b,
                        if width < 82. { "9:41" } else { "09:41" },
                        11.5,
                        if tone == INK { 0xff152538 } else { tone },
                        3,
                        1,
                    );
                } else {
                    self.canvas.scenery(r.pad(3.), 13., *id != "sea");
                    self.canvas.fill(r.pad(3.), 13., 0x45101832);
                    let style = match *id {
                        "sea" => Finish::Sea,
                        "matte" => Finish::Matte,
                        _ => Finish::Moon,
                    };
                    let unit = (r.2 - 22.) / 3.;
                    for (left, w) in [
                        (r.0 + 9., unit * 0.83),
                        (r.cx() - unit * 0.42, unit * 0.84),
                        (r.0 + r.2 - 9. - unit * 0.83, unit * 0.83),
                    ] {
                        self.canvas
                            .split_surface(R(left, r.1 + 11., w, 9.), 4.5, style, 35., true);
                    }
                    for (left, w) in [
                        (r.cx() - unit * 0.96, unit * 1.17),
                        (r.cx() + unit * 0.27, unit * 0.68),
                    ] {
                        self.canvas.split_surface(
                            R(left, r.1 + 53., w, 12.),
                            5.,
                            style,
                            45.,
                            false,
                        );
                    }
                }
                if chosen && !island {
                    let tick = R(r.0 + r.2 - 30., r.1 + height - 24., 15., 15.);
                    if self.canvas.finish.lime() {
                        self.canvas.fill(tick, 7.5, self.canvas.finish.accent());
                    } else {
                        self.canvas.lens(tick, 7.5, false, true);
                    }
                    self.icon(tick, "bt-check", 11., self.canvas.finish.over_accent());
                }
                self.canvas.text(
                    R(r.0, r.1 + height - 30., r.2, 26.),
                    t,
                    12.5,
                    if !island {
                        WHITE
                    } else if chosen {
                        BLUE
                    } else {
                        INK
                    },
                    if chosen { 1 } else { 0 },
                    1,
                );
                self.hit(
                    r,
                    &format!("{key}-{id}"),
                    "pref",
                    if island && self.canvas.finish.split() {
                        json!({(key):id,"matchIsland":false})
                    } else {
                        json!({(key):id})
                    },
                );
            }
            *y += if island { 0. } else { 42. };
            *y += height + 15.;
            return;
        }
        if key == "display" && options.len() == 1 {
            let (id, caption) = options[0];
            let row = R(181., *y, self.w - 204., 44.);
            self.canvas.inset(row, 14., self.hot(row));
            self.icon(R(191., *y, 29., 44.), "screen", 17., BLUE);
            self.canvas
                .text(R(226., *y, row.2 - 86., 44.), caption, 13., INK, 0, 0);
            self.icon(R(self.w - 59., *y, 26., 44.), "bt-check", 15., BLUE);
            self.hit(row, &format!("{key}-{id}"), "pref", json!({(key):id}));
            *y += 57.;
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
    pub(super) fn settings(
        &mut self,
        d: &V,
        icons: &HashMap<String, String>,
        items: &[V],
        dt: f32,
    ) {
        let p = &d["prefs"];
        let w = self.w;
        let h = self.h;
        let area = R(3., 3., w - 6., h - 6.);
        self.canvas.use_finish(p);
        self.canvas.paper(area, true);
        self.canvas.fill(
            R(162., 23., 0.8, h - 46.),
            0.,
            self.canvas.tone(0x20365686, 0x23dbe6ff),
        );
        self.brand(R(26., 28., 35., 35.));
        self.canvas
            .text(R(66., 27., 94., 35.), "Luma Dock", 15., INK, 5, 0);
        let page = self.page_enter();
        let mut title = "通用";
        for (i, (id, t, icon)) in [
            ("general", "外观与通用", "settings"),
            ("dock", "底部 Dock", "shelf"),
            ("bar", "顶部栏", "controls"),
            ("island", "灵动岛", "timer"),
            ("icons", "图标与排列", "pin"),
            ("update", "更新", "update"),
            ("plus", "效率工具", "tools"),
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
                self.canvas.fill(
                    b,
                    11.,
                    if on {
                        if self.canvas.finish.lime() {
                            0x34bffa8a
                        } else {
                            self.canvas.tone(0xffd7e8ff, 0xff224778)
                        }
                    } else {
                        0x151270f2
                    },
                );
            }
            let fg = if on { 0xff0a57bf } else { INK };
            let pulse = self.tap_factor(id);
            let mark = R(29., r.cy() - 10.5, 21., 21.);
            self.icon(mark, icon, 16. * pulse, fg);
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
            21.,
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
            "plus" => {
                let width = w - 204.;
                let boxr = R(181., y, width, 44.);
                self.canvas.inset(boxr, 14., self.hot(boxr));
                self.icon(R(192., y, 23., 44.), "find", 16., MUTED);
                let query = if self.edit == "quickFind" {
                    self.field()
                } else {
                    String::new()
                };
                let text = if query.is_empty() {
                    "搜索应用、窗口、常用目录或操作".to_string()
                } else {
                    format!("{query}  |")
                };
                self.canvas.text(
                    R(224., y, width - 54., 44.),
                    &text,
                    14.,
                    if query.is_empty() { MUTED } else { INK },
                    1,
                    0,
                );
                self.hit(boxr, "quickFind", "field", json!(query));
                y += 58.;
                if !query.trim().is_empty() {
                    let q = query.trim().to_lowercase();
                    let mut count = 0;
                    for item in list(&d["commands"])
                        .iter()
                        .filter(|item| s(&item[0]).to_lowercase().contains(&q))
                        .take(24)
                    {
                        let r = R(181., y, width, 38.);
                        if count == 0 || self.hot(r) {
                            self.canvas.fill(r, 11., 0x242780ff);
                        }
                        self.canvas
                            .text(R(194., y, width - 28., 38.), s(&item[0]), 13., INK, 1, 0);
                        self.hit(r, &format!("result-{count}"), "run-result", item[1].clone());
                        count += 1;
                        y += 41.;
                    }
                    if count == 0 {
                        self.canvas.text(
                            R(194., y, width - 28., 38.),
                            "没有匹配结果",
                            13.,
                            MUTED,
                            0,
                            0,
                        );
                        y += 46.;
                    }
                } else {
                    y = self.tools_home(p, d, y);
                }
            }
            "dock" => {
                // A drag renders a draft. Only button-up sends the actual
                // preference patch and writes the user's configuration.
                let mut draft;
                let p = if let Some((h, _, _)) = self
                    .pressed
                    .as_ref()
                    .filter(|(h, _, _)| h.cmd == "slider" && h.arg["cmd"] == "pref")
                {
                    draft = p.clone();
                    draft[&h.id] = self.slider_value(h);
                    &draft
                } else {
                    p
                };
                self.dock_settings(p, icons, items, dt, &mut y);
            }
            "bar" => {
                self.toggle_group(
                    p,
                    &[
                        ("top", "显示顶部栏"),
                        ("alwaysShowTopBar", "始终显示顶部栏"),
                        ("barDragSnap", "拖动图标时吸附"),
                    ],
                    &mut y,
                );
                self.setting_slider(p, "barIconSize", "图标大小", [12., 26., 1.], &mut y);
                self.setting_slider(p, "barGap", "图标间距", [4., 32., 1.], &mut y);
                self.toggle_group(
                    p,
                    &[
                        ("brightnessPercent", "亮度百分比"),
                        ("volumePercent", "音量百分比"),
                        ("batteryPercent", "电池百分比"),
                    ],
                    &mut y,
                );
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
                self.toggle_group(
                    p,
                    &[("showWeekday", "显示星期"), ("showSeconds", "显示秒钟")],
                    &mut y,
                );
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
                self.toggle_group(
                    p,
                    &[
                        ("centerClock", "时间居中"),
                        (
                            "clockStatus",
                            if p["centerClock"] == true {
                                "动态状态"
                            } else {
                                "动态状态 · 开启时间居中后生效"
                            },
                        ),
                        ("islandMusic", "在灵动岛显示音乐和播放控制"),
                        ("matchIsland", "分体主题下灵动岛跟随外观"),
                        ("islandWeather", "显示日历城市的实时天气"),
                        ("islandAlerts", "微信、QQ 和邮件提醒"),
                        ("islandPreview", "显示消息摘要（可能含敏感信息）"),
                    ],
                    &mut y,
                );
                self.canvas.text(
                    R(181., y, w - 208., 46.),
                    if p["islandAlerts"] != true {
                        "已关闭消息提醒"
                    } else if !s(&d["listener"]).is_empty() {
                        s(&d["listener"])
                    } else {
                        "时间居中并开启动态状态后生效"
                    },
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
                self.toggle_group(p, &[("autoUpdates", "自动检查更新")], &mut y);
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
                    &[
                        ("sea", "潮汐玻璃"),
                        ("matte", "夜航"),
                        ("moon", "夜航玻璃"),
                        ("dawn", "晨光"),
                        ("night", "夜色"),
                        ("ocean", "深海"),
                        ("pearl", "珍珠"),
                        ("ink", "墨黑"),
                    ],
                    &mut y,
                );
                self.canvas
                    .text(R(181., y, w - 204., 27.), "启动与反馈", 12., MUTED, 1, 0);
                y += 29.;
                self.toggle_group(
                    p,
                    &[
                        ("autoStart", "开机自动启动"),
                        ("motion", "界面动效"),
                        ("volumeFeedback", "调节音量时播放提示音"),
                        ("verticalControls", "控制中心使用竖向滑杆"),
                    ],
                    &mut y,
                );
                self.canvas
                    .inset(R(181., y, self.w - 204., 92.), 16., false);
                for (key, label) in [
                    ("barOpacity", "顶部栏不透明度"),
                    ("dockOpacity", "Dock 不透明度"),
                ] {
                    self.canvas
                        .text(R(194., y, 121., 46.), label, 13., INK, 0, 0);
                    self.slider(
                        R(316., y + 6., w - 410., 34.),
                        key,
                        n(&p[key]),
                        [0., 100., 1.],
                        "pref",
                        key,
                        json!({}),
                    );
                    self.canvas.text(
                        R(w - 91., y, 52., 46.),
                        &format!("{}%", p[key]),
                        13.,
                        INK,
                        3,
                        2,
                    );
                    y += 46.;
                }
                y += 13.;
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
                    "按住 Ctrl 将一个应用拖到另一个应用上，即可创建 Dock 分组。",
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
