use super::*;
impl View {
    pub(super) fn radio_header(&mut self, k: &str, on: bool, title_x: f32) {
        let toggle = R(title_x + if k == "wifi" { 50. } else { 38. }, 11., 48., 36.);
        let track = R(toggle.cx() - 17., 19., 34., 20.).zoom(self.tap_factor("toggle"));
        self.compact_switch(track, on, self.hot(toggle), if on { 1. } else { 0. });
        self.hit(toggle, "toggle", "device", json!({"key":k,"value":!on}));

        self.refresh_button(
            "scan",
            "重新扫描",
            "connections",
            json!({"mode":k,"action":"scan"}),
        );
    }

    pub(super) fn refresh_button(&mut self, key: &str, text: &str, cmd: &'static str, arg: V) {
        let label_width = text.chars().count() as f32 * 12.;
        let scan = R(self.w - label_width - 105., 11., label_width + 46., 36.);
        let hover = self.hover_amount(key, self.hot(scan));
        let b = scan.pad(4.).zoom(self.tap_factor(key));
        if hover > 0. {
            self.canvas.fill(b, 14., motion::tint(0x9affffff, hover));
        }
        let ink = if self.hot(scan) { BLUE } else { 0xff235996 };
        self.icon(R(scan.0 + 12., b.1, 16., b.3), "rescan", 16., ink);
        self.canvas.text(
            R(scan.0 + 31., b.1, label_width + 6., b.3),
            text,
            12.,
            ink,
            0,
            1,
        );
        self.hit(scan, key, cmd, arg);
    }

    // Keep a full-sized mouse target even though the visible button is small.
    pub(super) fn connection_action(
        &mut self,
        cy: f32,
        id: &str,
        title: &str,
        cmd: &'static str,
        arg: V,
    ) {
        let target = R(self.w - 95., cy - 18., 72., 36.);
        let style = if arg["action"] == "disconnect" {
            Button::Neutral
        } else {
            Button::Accent
        };
        self.button(target, id, title, cmd, arg, style);
    }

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
                        y + (i / 2) as f32 * 66.,
                        (w - 56.) * 0.5,
                        58.,
                    );
                    let on = if i == 2 {
                        d["hotspot"]["enabled"] == true
                    } else {
                        dev[*id] == true
                    };
                    let hot = self.hot(r);
                    if on {
                        if !self.canvas.light(r, 16., Ink::Selected) {
                            self.canvas.fill(r, 16., 0xffdaebff);
                        }
                        self.canvas
                            .fill(r, 16., if hot { 0x35ffffff } else { 0x68ffffff });
                        self.canvas.edge(r, 16., 0x85ffffff);
                    } else {
                        self.canvas
                            .fill(r, 16., if hot { 0xe8ffffff } else { 0x98ffffff });
                    }
                    let factor = self.tap_factor(&format!("toggle-{id}"));
                    let b = R(r.0 + 12., r.cy() - 16., 32., 32.).zoom(factor);
                    self.canvas
                        .fill(b, 16., if on { 0xffd0e5ff } else { 0x166384a8 });
                    self.icon(
                        b,
                        if i == 3 { "screen" } else { id },
                        18. * factor,
                        if on { 0xff0a5dcf } else { MUTED },
                    );
                    self.canvas.text(
                        R(r.0 + 55., r.1 + 6., r.2 - 75., 24.),
                        ["Wi-Fi", "蓝牙", "移动热点", "保持常亮"][i],
                        13.,
                        INK,
                        1,
                        0,
                    );
                    self.canvas.text(
                        R(r.0 + 55., r.1 + 29., r.2 - 71., 22.),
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
                y += 132.;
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
                    let r = R(23. + i as f32 * (width + 10.), y, width, 62.);
                    self.shortcut(r, key, icon, title, false);
                    self.hit(r, key, "center-action", json!(key))
                }
                y += 65.;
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
                if !on {
                    self.extra["read"] = V::Null;
                    self.bluetooth_due = None;
                    self.icon(R(20., y + 129., w - 40., 52.), k, 34., MUTED);
                    self.canvas.text(
                        R(20., y + 184., w - 40., 26.),
                        if wifi {
                            "Wi-Fi 已关闭"
                        } else {
                            "蓝牙已关闭"
                        },
                        14.,
                        INK,
                        1,
                        1,
                    );
                    return y;
                }
                if self.extra["read"] != true {
                    self.extra["read"] = json!(true);
                    self.extra["connections"] = V::Null;
                    self.call("connections", json!({"mode":k,"action":"list"}));
                }
                if !wifi {
                    self.refresh_bluetooth();
                }
                if self.extra["network"].is_object() {
                    self.entry(R(22., y, w - 120., 34.), "password", "Wi-Fi 密码", "");
                    self.connection_action(y + 17., "join", "连接", "join", V::Null);
                    y += 46.;
                }
                // Draw directly from the current list; do not duplicate it on
                // every pointer frame or device update.
                let reply = self.extra["connections"].take();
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
                if !wifi {
                    let end = self.bluetooth_list(rows, y);
                    self.extra["connections"] = reply;
                    return end;
                }
                for (i, t) in rows.iter().enumerate() {
                    let connected = t["connected"] == true;
                    let action = if connected { "disconnect" } else { "connect" };
                    let row = R(20., y, w - 40., 52.);
                    self.canvas.inset(
                        row,
                        15.,
                        (self.point.1 >= panel::BODY_TOP && self.hot(row)) || connected,
                    );
                    if connected {
                        self.canvas.edge(row, 15., 0x615497f1);
                    }
                    self.icon(R(24., y, 33., 52.), k, 16., BLUE);
                    self.canvas
                        .text(R(60., y + 3., w - 164., 25.), s(&t["name"]), 13., INK, 1, 0);
                    let sub = if connected {
                        "已连接".into()
                    } else {
                        format!(
                            "{}%  {}",
                            n(&t["signal"]),
                            if t["saved"] == true { "已保存" } else { "" }
                        )
                    };
                    self.canvas
                        .text(R(60., y + 25., w - 163., 22.), &sub, 11., MUTED, 0, 0);
                    let need = !connected
                        && t["saved"] != true
                        && (t["secure"] == true || t["needsPassword"] == true);
                    self.connection_action(
                        y + 26.,
                        &format!("connect{i}"),
                        if connected { "断开" } else { "连接" },
                        if need { "select-net" } else { "connections" },
                        json!({"mode":k,"action":action,"id":t["id"]}),
                    );
                    y += 58.;
                }
                self.extra["connections"] = reply;
            }
            "volume" => {
                let input = page == "input";
                let mixer = page == "mixer";
                if !mixer {
                    let width = (w - 42.) * 0.5;
                    self.segments(R(21., y, w - 42., 33.));
                    let progress = self.page_enter();
                    let position = if input { progress } else { 1. - progress };
                    self.canvas.fill(
                        R(21. + width * position, y, width, 33.).pad(2.5),
                        14.,
                        0xffd6e8ff,
                    );
                    for (i, id) in ["output", "input"].iter().enumerate() {
                        let a = if input && i == 1 {
                            list(&data["inputs"]).iter().find(|m| m["active"] == true)
                        } else {
                            None
                        };
                        let param = a.map_or(json!(id),|m|json!({"mode":k,"action":"mute-input","id":m["id"],"value":m["muted"]!=true}));
                        self.button(
                            R(21. + i as f32 * width, y, width, 33.),
                            id,
                            if i == 1 {
                                "麦克风输入"
                            } else {
                                "声音输出"
                            },
                            if a.is_some() {
                                "hardware"
                            } else {
                                "sound-page"
                            },
                            param,
                            Button::Tab(page == *id),
                        );
                    }
                    y += 40.;
                    if !input {
                        self.master("volume", dev, y, false);
                        y += 71.;
                        self.button(
                            R(21., y, w - 42., 30.),
                            "mixer",
                            "独立应用音量",
                            "sound-page",
                            json!("mixer"),
                            Button::Row(false),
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
                self.segments(R(21., y, w - 42., 34.));
                let width = (w - 42.) / 3.;
                for (i, (id, t)) in [
                    ("efficiency", "最佳能效"),
                    ("balanced", "平衡"),
                    ("performance", "最佳性能"),
                ]
                .into_iter()
                .enumerate()
                {
                    self.button(
                        R(21. + i as f32 * width, y, width, 34.),
                        id,
                        t,
                        "hardware",
                        json!({"mode":"battery","action":"mode","id":id}),
                        Button::Segment(data["profile"] == id),
                    );
                }
                y += 44.;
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
                            Button::Row(data["schemeId"] == *id),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn render(v: &mut View, name: &str) {
        v.hits.clear();
        v.canvas
            .begin((v.w * v.scale) as i32, (v.h * v.scale) as i32, v.scale)
            .unwrap();
        v.quick(&v.data.clone(), &HashMap::new());
        #[cfg(feature = "verification")]
        if let Some(dir) = std::env::var_os("LUMA_RADIO_SHOTS") {
            let path = std::path::PathBuf::from(dir).join(format!("{name}-{}.png", v.scale));
            v.canvas.capture(&path).unwrap();
        }
        #[cfg(not(feature = "verification"))]
        let _ = name;
    }

    // Only read the UI's local event queue. No real connections or radio changes.
    fn click(v: &mut View, id: &str) -> V {
        let r = v.hits.iter().find(|h| h.id == id).unwrap().r;
        let (x, y) = ((r.cx() * v.scale) as i32, (r.cy() * v.scale) as i32);
        v.input(Input::Down(x, y), std::ptr::null_mut());
        if id == "connect2" {
            render(v, "pressed");
        }
        v.input(Input::Up(x, y), std::ptr::null_mut());
        assert_eq!(v.click, id);
        match platform::poll() {
            Some(Event::Message(_, msg)) => msg["arg"].clone(),
            None => V::Null,
            _ => panic!("unexpected input event"),
        }
    }

    #[test]
    fn compact_radios_keep_actions_separate_from_rows_and_header() {
        let _runtime = Runtime::start().unwrap();
        for dpi in [1., 1.25, 1.5, 2.] {
            let mut v = View::new(
                Source {
                    role: Role::Quick,
                    generation: 1,
                },
                None,
            );
            (v.w, v.h, v.scale) = (372., 524., dpi);
            v.fx.clicks = true;
            v.data = json!({"quickMode":"bluetooth","devices":{"bluetooth":true,"wifi":true}});
            v.extra = json!({"read":true,"connections":{"items":[
                {"name":"Studio Keyboard","id":"kbd","autoIcon":"keyboard","connected":true,"battery":78,"canDisconnect":true},
                {"name":"Wireless Mouse","id":"mouse","autoIcon":"mouse","paired":true},
                {"name":"Studio Headphones","id":"audio","autoIcon":"headphones","paired":true,"canConnect":true},
                {"name":"Mini Speaker","id":"speaker","autoIcon":"speaker","canPair":true},
                {"name":"Studio Monitor","id":"screen","autoIcon":"computer","canPair":true},
                {"name":"Game Controller","id":"game","autoIcon":"gamepad","canPair":true},
                {"name":"Phone","id":"phone","autoIcon":"phone","canPair":true},
                {"name":"Watch","id":"watch","autoIcon":"watch","canPair":true}
            ]}});
            render(&mut v, "devices");
            let r = v.hits.iter().find(|h| h.id == "connect2").unwrap().r;
            assert!(r.2 >= 67. && r.3 >= 32.);
            assert!(!v
                .hits
                .iter()
                .find(|h| h.id == "bt-device2")
                .unwrap()
                .r
                .has(r.0, r.cy()));
            v.point = (r.cx(), r.cy());
            render(&mut v, "hover");
            assert_eq!(
                click(&mut v, "connect2"),
                json!({"mode":"bluetooth","action":"connect","id":"audio"})
            );
            assert_eq!(click(&mut v, "connect0")["action"], "disconnect");
            assert_eq!(click(&mut v, "connect3")["action"], "pair");
            assert_eq!(
                click(&mut v, "toggle"),
                json!({"key":"bluetooth","value":false})
            );
            v.scroll = 54.;
            render(&mut v, "scrolled");
            assert_eq!(v.scroll, 54.);
            assert!(v
                .hits
                .iter()
                .filter(|h| h.id.starts_with("bt-device") || h.id.starts_with("connect"))
                .all(|h| h.r.1 >= panel::BODY_TOP));
            assert_eq!(
                click(&mut v, "scan"),
                json!({"mode":"bluetooth","action":"scan"})
            );
            v.data["devices"]["bluetooth"] = json!(false);
            v.scroll = 0.;
            render(&mut v, "off");
            assert_eq!(click(&mut v, "toggle")["value"], true);
            v.data["quickMode"] = json!("wifi");
            v.data["fromCenter"] = json!(true);
            v.extra = json!({"read":true,"connections":{"items":[
                {"name":"Home","connected":true,"id":"home"},
                {"name":"Office 5G","signal":88,"secure":true,"id":"office"}
            ]}});
            render(&mut v, "wifi");
            assert_eq!(click(&mut v, "connect1"), V::Null);
            render(&mut v, "password");
            assert_eq!(
                click(&mut v, "join"),
                json!({"action":"connect","id":"office","mode":"wifi"})
            );
        }
    }
}
