use super::*;
impl View {
    fn master(&mut self, k: &str, d: &V, y: f32, center: bool) {
        let v = &d[k];
        let w = self.w;
        let r = R(21., y, w - 42., 64.);
        if !center {
            self.canvas.inset(r, 16., self.hot(r))
        }
        let title = if center {
            if k == "brightness" {
                "显示器亮度"
            } else {
                "声音与麦克风"
            }
        } else {
            "输出音量"
        };
        self.icon(R(27., y, 34., 32.), k, 16., BLUE);
        self.canvas
            .text(R(62., y, 138., 32.), title, 13., INK, 1, 0);
        let chevron = if title == "声音与麦克风" {
            149.
        } else if title == "显示器亮度" {
            134.
        } else {
            122.
        };
        self.icon(R(chevron, y, 16., 32.), "right", 10., MUTED);
        self.canvas.text(
            R(w - 112., y, 77., 32.),
            &if v.is_number() {
                format!("{v}%")
            } else {
                "—".into()
            },
            13.,
            BLUE,
            3,
            2,
        );
        self.hit(
            R(21., y, w - 42., 31.),
            k,
            if center { "center-page" } else { "sound-page" },
            if center { json!(k) } else { json!("mixer") },
        );
        self.slider(
            R(34., y + 28., w - 68., 30.),
            &format!("slide-{k}"),
            n(v),
            [0., 100., 1.],
            "device",
            "value",
            json!({"key":k}),
        );
    }
    pub(super) fn devices(&mut self, d: &V, k: &str, mut y: f32) -> f32 {
        let w = self.w;
        let dev = &d["devices"];
        let data = &d["hardware"][k];
        let page = s(&d["soundPage"]);
        match k {
            "controls" => {
                for (i, id) in ["wifi", "bluetooth", "hotspot", "awake"].iter().enumerate() {
                    let r = R(
                        23. + (i % 2) as f32 * (w - 36.) * 0.5,
                        y + (i / 2) as f32 * 77.,
                        (w - 56.) * 0.5,
                        67.,
                    );
                    let on = if i == 2 {
                        d["hotspot"]["enabled"] == true
                    } else {
                        dev[*id] == true
                    };
                    let bubble = R(r.0 + 11., r.1 + 14., 39., 39.);
                    let hot = self.hot(r);
                    if on {
                        if hot || !self.canvas.light(r, 20., Ink::Selected) {
                            self.canvas.gradient(
                                r,
                                20.,
                                if hot { 0xf3e8f6ff } else { 0xefe1f1ff },
                                0xf4cee4ff,
                            );
                        }
                        self.canvas.edge(r, 20., 0xd4ffffff);
                        self.canvas.rim(r, 20., 0.25);
                    } else {
                        self.canvas.inset(r, 20., hot)
                    }
                    let factor = self.tap_factor(&format!("toggle-{id}"));
                    let hover = self.hover_amount(id, hot);
                    let b = bubble.zoom(
                        factor
                            * (1.
                                + if hot && self.fx.enabled {
                                    0.045 * hover
                                } else {
                                    0.
                                }),
                    );
                    if on {
                        self.canvas.lens(b, 22., self.hot(b), true)
                    } else {
                        self.canvas.gradient(b, 22., 0xffedf3fb, 0xffdde7f4);
                        self.canvas.rim(b, 22., 0.34)
                    }
                    self.icon(
                        b,
                        if i == 3 { "screen" } else { id },
                        20. * factor,
                        if on { WHITE } else { 0xff4a6485 },
                    );
                    self.canvas.text(
                        R(r.0 + 58., r.1 + 10., r.2 - 75., 26.),
                        ["Wi-Fi", "蓝牙", "移动热点", "保持常亮"][i],
                        14.,
                        INK,
                        1,
                        0,
                    );
                    self.canvas.text(
                        R(r.0 + 58., r.1 + 34., r.2 - 71., 22.),
                        if on { "已开启" } else { "已关闭" },
                        12.,
                        if on { 0xff125fc3 } else { MUTED },
                        0,
                        0,
                    );
                    if i != 3 {
                        self.icon(R(r.0 + r.2 - 27., r.1, 21., r.3), "right", 11.5, MUTED);
                        if i < 2 {
                            self.hit(r, id, "center-page", json!(id))
                        } else {
                            self.hit(r, id, "center-action", json!("hotspot-settings"))
                        }
                    }
                    let area = if i == 3 { r } else { R(r.0, r.1, 55., r.3) };
                    if i == 2 {
                        self.hit(area, "toggle-hotspot", "hotspot", json!(!on))
                    } else {
                        self.hit(
                            area,
                            &format!("toggle-{id}"),
                            "device",
                            json!({"key":id,"value":!on}),
                        )
                    }
                }
                y += 155.;
                self.canvas.inset(R(23., y, w - 46., 137.), 20., false);
                self.canvas
                    .fill(R(38., y + 68., w - 76., 0.8), 0., 0x178298af);
                self.master("brightness", dev, y + 4., true);
                self.master("volume", dev, y + 72., true);
                y += 149.;
                let width = (w - 76.) * 0.25;
                for (i, (key, title, icon)) in [
                    ("screenshot", "截屏", "screenshot"),
                    ("calculator", "计算器", "calculator"),
                    ("desktop", "显示桌面", "screen"),
                    ("windows-settings", "电脑设置", "settings"),
                ]
                .iter()
                .enumerate()
                {
                    let r = R(23. + i as f32 * (width + 10.), y, width, 68.);
                    let factor = self.tap_factor(key);
                    let hot = self.hover_amount(key, self.hot(r));
                    let b = r
                        .pad((1. - factor) * 8.)
                        .shift(0., if self.fx.enabled { -1.3 * hot } else { 0. });
                    self.canvas.lens(b, 19., self.hot(r), false);
                    self.icon(
                        R(b.0, b.1 + 7., b.2, 30.),
                        icon,
                        20. * factor,
                        if self.hot(r) { BLUE } else { 0xff254669 },
                    );
                    self.canvas
                        .text(R(r.0, r.1 + 36., r.2, 23.), title, 12., INK, 0, 1);
                    self.hit(r, key, "center-action", json!(key))
                }
                y += 76.;
                for msg in [&dev["error"], &d["hotspot"]["error"]] {
                    if !s(msg).is_empty() {
                        self.canvas
                            .text(R(20., y, w - 40., 24.), s(msg), 11., MUTED, 0, 1);
                        y += 25.;
                    }
                }
            }
            "bluetooth" | "wifi" => {
                let on = dev[k] == true;
                let wifi = k == "wifi";
                self.button(
                    R(22., y, w - 146., 36.),
                    "toggle",
                    if on {
                        "已开启 · 点击关闭"
                    } else {
                        "已关闭 · 点击开启"
                    },
                    "device",
                    json!({"key":k,"value":!on}),
                    on,
                );
                self.button(
                    R(w - 116., y, 94., 36.),
                    "scan",
                    "重新扫描",
                    "connections",
                    json!({"mode":k,"action":"scan"}),
                    false,
                );
                y += 47.;
                if !on {
                    self.extra["read"] = V::Null;
                    return y;
                }
                if self.extra["read"] != true {
                    self.extra["read"] = json!(true);
                    self.extra["connections"] = V::Null;
                    self.call("connections", json!({"mode":k,"action":"list"}));
                }
                if self.extra["network"].is_object() {
                    self.entry(R(22., y, w - 132., 34.), "password", "Wi-Fi 密码", "");
                    self.button(
                        R(w - 103., y, 81., 34.),
                        "join",
                        "连接",
                        "join",
                        V::Null,
                        true,
                    );
                    y += 46.;
                }
                let reply = self.extra["connections"].clone();
                let rows = list(&reply["items"]);
                if wifi
                    && reply.is_object()
                    && rows.iter().all(|t| t["connected"] == true)
                    && self.extra["scanned"] != true
                    && s(&reply["error"]).is_empty()
                {
                    self.extra["scanned"] = json!(true);
                    self.call("connections", json!({"mode":"wifi","action":"scan"}));
                }
                if !s(&reply["error"]).is_empty() || rows.is_empty() {
                    self.canvas.text(
                        R(22., y, w - 44., 32.),
                        &label(
                            &reply["error"],
                            if reply.is_null() {
                                "正在查找设备…"
                            } else {
                                "暂未发现设备，请重新扫描"
                            },
                        ),
                        12.,
                        MUTED,
                        0,
                        0,
                    );
                    y += 36.;
                }
                for (i, t) in rows.iter().enumerate() {
                    let connected = t["connected"] == true;
                    let paired = t["paired"] == true;
                    let action = if connected {
                        "disconnect"
                    } else if !wifi && !paired && t["canPair"] == true {
                        "pair"
                    } else {
                        "connect"
                    };
                    let row = R(20., y, w - 40., 52.);
                    self.canvas.inset(row, 15., self.hot(row) || connected);
                    if connected {
                        self.canvas.edge(row, 15., 0x615497f1);
                    }
                    self.icon(R(24., y, 33., 52.), k, 16., BLUE);
                    self.canvas
                        .text(R(60., y + 3., w - 164., 25.), s(&t["name"]), 13., INK, 1, 0);
                    let sub = if connected {
                        "已连接".into()
                    } else if wifi {
                        format!(
                            "{}%  {}",
                            n(&t["signal"]),
                            if t["saved"] == true { "已保存" } else { "" }
                        )
                    } else if paired {
                        "已配对".into()
                    } else {
                        "附近设备".into()
                    };
                    self.canvas
                        .text(R(60., y + 25., w - 163., 22.), &sub, 11., MUTED, 0, 0);
                    let need = wifi
                        && !connected
                        && t["saved"] != true
                        && (t["secure"] == true || t["needsPassword"] == true);
                    self.button(
                        R(w - 97., y + 10., 69., 32.),
                        &format!("connect{i}"),
                        if connected {
                            "断开"
                        } else if action == "pair" {
                            "配对"
                        } else {
                            "连接"
                        },
                        if need { "select-net" } else { "connections" },
                        json!({"mode":k,"action":action,"id":t["id"]}),
                        !connected,
                    );
                    y += 58.;
                }
            }
            "volume" => {
                let input = page == "input";
                let mixer = page == "mixer";
                if !mixer {
                    for (i, id) in ["output", "input"].iter().enumerate() {
                        let a = if input && i == 1 {
                            list(&data["inputs"]).iter().find(|m| m["active"] == true)
                        } else {
                            None
                        };
                        self.button(R(21.+i as f32*(w-36.)/2.,y,(w-48.)/2.,31.),id,if i==1{"麦克风输入"}else{"声音输出"},if a.is_some(){"hardware"}else{"sound-page"},a.map_or(json!(id),|m|json!({"mode":k,"action":"mute-input","id":m["id"],"value":m["muted"]!=true})),page==*id);
                    }
                    let progress = self.page_enter();
                    if progress < 1. {
                        let w_tab = (w - 36.) * 0.5;
                        let u = if input { progress } else { 1. - progress };
                        self.canvas.fill(
                            R(21. + (0.5 + u) * w_tab - 24., y + 32., 42., 2.5),
                            1.3,
                            motion::tint(BLUE, 1. - progress),
                        );
                    }
                    y += 40.;
                    if !input {
                        self.master("volume", dev, y, false);
                        y += 71.;
                        self.button(
                            R(21., y, w - 42., 30.),
                            "mixer",
                            "独立应用音量  ›",
                            "sound-page",
                            json!("mixer"),
                            false,
                        );
                        y += 37.;
                    }
                }
                let rows = list(
                    &data[if input {
                        "inputs"
                    } else if mixer {
                        "sessions"
                    } else {
                        "items"
                    }],
                );
                if rows.is_empty() {
                    self.canvas.text(
                        R(21., y, w - 42., 45.),
                        &label(
                            &data["mixerError"],
                            if mixer {
                                "暂无播放中的应用"
                            } else {
                                "正在读取设备…"
                            },
                        ),
                        12.,
                        MUTED,
                        0,
                        1,
                    );
                    y += 45.;
                }
                for (i, t) in rows.iter().enumerate() {
                    let active = t["active"] == true;
                    let muted = t["muted"] == true;
                    let row = R(20., y, w - 40., if mixer { 66. } else { 47. });
                    self.canvas.inset(row, 15., self.hot(row) || active);
                    if active {
                        self.canvas.edge(row, 15., 0x615497f1);
                    }
                    let ir = R(23., y, 35., if mixer { 32. } else { 44. });
                    self.icon(
                        ir,
                        if muted {
                            "mute"
                        } else if input {
                            "input"
                        } else {
                            "volume"
                        },
                        15.,
                        if muted { 0xffdd595c } else { BLUE },
                    );
                    self.canvas
                        .text(R(59., y, w - 134., ir.3), s(&t["name"]), 12., INK, 1, 0);
                    let req = |op: &str| json!({"mode":k,"action":op,"id":t["id"],"value":!muted});
                    if mixer {
                        self.hit(ir, &format!("mute{i}"), "hardware", req("app-mute"));
                        self.canvas.text(
                            R(w - 82., y, 48., 32.),
                            &format!("{}%", n(&t["value"])),
                            12.,
                            MUTED,
                            0,
                            2,
                        );
                        self.slider(
                            R(32., y + 30., w - 64., 29.),
                            &format!("app{i}"),
                            n(&t["value"]),
                            [0., 100., 1.],
                            "hardware",
                            "value",
                            req("app-volume"),
                        );
                    } else {
                        self.hit(
                            row,
                            &format!("device{i}"),
                            "hardware",
                            req(if input && active {
                                "mute-input"
                            } else if input {
                                "select-input"
                            } else {
                                "select"
                            }),
                        );
                        if active {
                            self.icon(R(w - 61., y, 36., 42.), "connect", 14., BLUE);
                        }
                        if input && active && !muted {
                            let ms = self.epoch.elapsed().as_millis() as u64;
                            if self.extra["peakAt"].as_u64().is_none_or(|t| t <= ms) {
                                self.extra["peakAt"] = json!(ms + 1200);
                                self.call("watch-input", t["id"].clone());
                            }
                            self.later(1200);
                            let peak = &self.extra["meter"]["data"];
                            let level = if peak["id"] == t["id"] {
                                n(&peak["level"])
                            } else {
                                0.
                            };
                            self.canvas
                                .fill(R(60., y + 36., w - 138., 4.), 2., 0xffc3d5ef);
                            self.canvas.fill(
                                R(60., y + 36., (w - 138.) * level / 100., 4.),
                                2.,
                                0xff08b989,
                            );
                        }
                    }
                    y += row.3 + 6.;
                }
            }
            "brightness" => {
                for (i, t) in list(&data["items"]).iter().enumerate() {
                    self.canvas.inset(R(21., y, w - 42., 95.), 16., false);
                    self.canvas
                        .text(R(32., y + 5., w - 124., 37.), s(&t["name"]), 13., INK, 1, 0);
                    self.canvas.text(
                        R(w - 89., y + 5., 54., 37.),
                        &format!("{}%", n(&t["value"])),
                        13.,
                        MUTED,
                        0,
                        2,
                    );
                    if t["writable"] == true {
                        self.slider(
                            R(32., y + 43., w - 64., 37.),
                            &format!("screen{i}"),
                            n(&t["value"]),
                            [0., 100., 1.],
                            "hardware",
                            "value",
                            json!({"mode":k,"id":t["id"],"action":"set"}),
                        );
                    } else {
                        self.canvas.text(
                            R(32., y + 40., w - 64., 38.),
                            "不可调节，请检查显示器 DDC/CI",
                            12.,
                            MUTED,
                            0,
                            0,
                        );
                    }
                    y += 103.;
                }
                self.button(
                    R(21., y, w - 42., 32.),
                    "refresh",
                    "刷新显示器",
                    "hardware",
                    json!({"mode":k,"action":"list"}),
                    false,
                );
                y += 40.;
            }
            "battery" => {
                let (v, ac) = super::bar::power();
                let text = if v > 100 {
                    "外接电源".into()
                } else {
                    format!(
                        "{v}%   {}",
                        if ac {
                            "已接通电源"
                        } else {
                            "电池供电"
                        }
                    )
                };
                self.icon(
                    R(22., y, 39., 46.),
                    "battery",
                    31.,
                    if ac { 0xff009674 } else { BLUE },
                );
                self.canvas
                    .text(R(69., y, w - 92., 48.), &text, 18., INK, 1, 0);
                y += 54.;
                for (id, t) in [
                    ("efficiency", "最佳能效"),
                    ("balanced", "平衡"),
                    ("performance", "最佳性能"),
                ] {
                    self.button(
                        R(21., y, w - 42., 34.),
                        id,
                        t,
                        "hardware",
                        json!({"mode":"battery","action":"mode","id":id}),
                        data["profile"] == id,
                    );
                    y += 39.;
                }
                self.canvas
                    .text(R(22., y, w - 44., 31.), "电源计划", 12., MUTED, 1, 0);
                y += 32.;
                if let Some(plans) = data["plans"].as_object() {
                    for (id, t) in plans {
                        self.button(
                            R(21., y, w - 42., 32.),
                            id,
                            s(t),
                            "hardware",
                            json!({"mode":k,"action":"scheme","id":id}),
                            data["schemeId"] == *id,
                        );
                        y += 37.;
                    }
                }
                if !data["threshold"].is_null() {
                    self.canvas.text(
                        R(21., y, w - 42., 34.),
                        &format!("节电模式阈值  {}%", data["threshold"]),
                        12.,
                        INK,
                        0,
                        0,
                    );
                    y += 32.;
                    self.slider(
                        R(21., y, w - 42., 30.),
                        "threshold",
                        n(&data["threshold"]),
                        [0., 100., 1.],
                        "hardware",
                        "id",
                        json!({"mode":k,"action":"threshold"}),
                    );
                    y += 35.;
                }
            }
            _ => (),
        }
        if !s(&data["error"]).is_empty() {
            self.canvas.text(
                R(20., y, w - 40., 32.),
                s(&data["error"]),
                12.,
                0xffc04b39,
                0,
                0,
            );
            y += 34.;
        }
        y
    }
}
