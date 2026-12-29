//! Inline device icons share the panel's existing drawing and wakeup paths.
use super::*;
use crate::model::bluetooth::CHOICES;

fn chosen(row: &V) -> &str {
    row["override"]
        .as_str()
        .unwrap_or_else(|| s(&row["autoIcon"]))
}

fn percent(row: &V) -> Option<u8> {
    if row["connected"] != true {
        return None;
    }
    row["battery"]
        .as_u64()
        .filter(|&v| v <= 100)
        .map(|v| v as u8)
}

impl View {
    #[cfg(feature = "verification")]
    pub(crate) fn has_device_override(&self, expected: Option<&str>) -> bool {
        self.hits.iter().any(|hit| {
            hit.id == "bt-device0"
                && list(&self.extra["connections"]["items"])
                    .iter()
                    .any(|row| row["id"] == hit.arg && row["override"].as_str() == expected)
        })
    }

    // Only the visible list wakes, never the picker, another page or a closed panel.
    // Use "list" (cached/paired devices), not radio discovery.
    pub(super) fn refresh_bluetooth(&mut self) {
        let Some(due) = self.bluetooth_due else {
            return;
        };
        if due > Instant::now() {
            self.wake(due);
            return;
        }
        if self.pressed.is_some()
            || self
                .requests
                .values()
                .any(|(cmd, _)| matches!(cmd.as_str(), "connections" | "bluetooth-icon"))
        {
            self.later(500);
            return;
        }
        self.bluetooth_due = None;
        self.call("connections", json!({"mode":"bluetooth","action":"list"}));
    }

    pub(crate) fn back_to_devices(&mut self) -> bool {
        if !self.extra["btPick"].is_object() {
            return false;
        }
        self.extra["btPick"] = V::Null;
        self.scroll = n(&self.extra["btScroll"]);
        self.hover.clear();
        self.dirty = true;
        true
    }
    pub(super) fn icon_saved(&mut self, result: &V) {
        if let Some(error) = result["error"].as_str() {
            self.notify(error);
            return;
        }
        let Some(id) = result["id"].as_str() else {
            return;
        };
        if let Some(row) = self.extra["connections"]["items"]
            .as_array_mut()
            .and_then(|items| items.iter_mut().find(|row| row["id"] == id))
        {
            row["override"] = result["override"].clone();
        }
        if self.extra["btPick"]["id"] == id {
            self.back_to_devices();
        }
        self.dirty = true;
    }

    fn device_badge(&mut self, r: R, key: &str, on: bool, hot: bool) {
        if on {
            self.canvas.gradient(r, r.2 / 2., 0xff50adff, 0xff1261ea);
            self.canvas.edge(r, r.2 / 2., 0x88ffffff);
        } else {
            self.canvas.fill(
                r,
                r.2 / 2.,
                self.canvas
                    .tone(if hot { 0xffd5e8ff } else { 0xffe6edf6 }, 0x29a3bce6),
            );
        }
        self.icon(
            r,
            key,
            r.2 * 0.60,
            if on {
                WHITE
            } else if hot {
                BLUE
            } else {
                0xff617794
            },
        );
    }

    fn battery_level(&mut self, x: f32, y: f32, v: u8) {
        let color = match v {
            0..=10 => 0xffbc323b,
            11..=20 => 0xffa15a0b,
            _ => 0xff087957,
        };
        self.canvas.outline(R(x, y - 4., 16., 8.), 2.5, 1., color);
        self.canvas.fill(R(x + 17., y - 1.6, 1.5, 3.2), 0.75, color);
        if v > 0 {
            self.canvas.fill(
                R(x + 1.5, y - 2.5, (v as f32 * 0.13).max(1.), 5.),
                1.,
                color,
            );
        }
        self.canvas.text(
            R(x + 22., y - 10., 46., 20.),
            &format!("{v}%"),
            11.5,
            color,
            1,
            0,
        );
    }
    pub(super) fn bluetooth_list(&mut self, rows: &[V], mut y: f32) -> f32 {
        let w = self.w;
        if rows.is_empty() {
            return y;
        }
        let mut group = None;
        for (i, t) in rows.iter().enumerate() {
            let connected = t["connected"] == true;
            let saved = t["paired"] == true || connected;
            if group != Some(saved) {
                self.canvas.text(
                    R(25., y, w - 50., 22.),
                    if saved {
                        "我的设备"
                    } else {
                        "附近设备"
                    },
                    11.5,
                    MUTED,
                    1,
                    0,
                );
                if group.is_none() {
                    self.canvas.text(
                        R(112., y, w - 138., 22.),
                        "点按图标或名称更换",
                        11.,
                        MUTED,
                        0,
                        2,
                    );
                }
                group = Some(saved);
                y += 25.;
                let count = rows[i..]
                    .iter()
                    .take_while(|r| (r["connected"] == true || r["paired"] == true) == saved)
                    .count();
                self.canvas
                    .inset(R(20., y - 1., w - 40., count as f32 * 59. - 2.), 16., false);
            }
            let row = R(20., y, w - 40., 53.);
            let left = R(20., y, w - 119., 53.);
            let hot = self.point.1 >= panel::BODY_TOP && self.hot(left);
            if hot {
                self.canvas.fill(row.pad(2.), 12., 0x2097b4e3);
            }
            self.device_badge(R(29., y + 9.5, 34., 34.), chosen(t), connected, hot);
            self.canvas.text(
                R(72., y + 4., w - 174., 24.),
                s(&t["name"]),
                13.,
                if hot { BLUE } else { INK },
                1,
                0,
            );
            let state = if connected {
                "已连接"
            } else if saved {
                "已配对"
            } else {
                "未配对"
            };
            self.canvas.text(
                R(72., y + 26., 45., 21.),
                state,
                11.5,
                if connected { 0xff1161be } else { MUTED },
                0,
                0,
            );
            if connected && t["levels"].is_object() {
                let summary = [("left", "左"), ("right", "右"), ("case", "盒")]
                    .iter()
                    .filter_map(|(k, label)| {
                        t["levels"][k]
                            .as_u64()
                            .filter(|v| *v <= 100)
                            .map(|v| format!("{label}{v}%"))
                    })
                    .collect::<Vec<_>>()
                    .join("  ");
                self.canvas
                    .text(R(119., y + 26., w - 213., 21.), &summary, 10.5, MUTED, 0, 0);
            } else if let Some(level) = percent(t) {
                self.battery_level(121., y + 36.5, level);
            } else if rows
                .iter()
                .any(|other| other["name"] == t["name"] && other["id"] != t["id"])
            {
                self.canvas.text(
                    R(119., y + 26., w - 220., 21.),
                    if s(&t["id"]).starts_with("ble:") {
                        "低功耗"
                    } else {
                        "经典蓝牙"
                    },
                    11.,
                    MUTED,
                    0,
                    0,
                );
            }
            let control = if connected && t["canDisconnect"] == true {
                Some(("disconnect", "断开"))
            } else if !connected && t["canPair"] == true {
                Some(("pair", "配对"))
            } else if !connected && t["canConnect"] == true {
                Some(("connect", "连接"))
            } else {
                None
            };
            let target = if control.is_some() { left } else { row };
            self.hit(target, &format!("bt-device{i}"), "bt-pick", t["id"].clone());
            if let Some((action, title)) = control {
                self.connection_action(
                    row.cy(),
                    &format!("connect{i}"),
                    title,
                    "connections",
                    json!({"mode":"bluetooth","action":action,"id":t["id"]}),
                );
            } else {
                self.icon(
                    R(w - 58., y, 30., 53.),
                    if connected { "connect" } else { "right" },
                    14.,
                    if hot || connected { BLUE } else { MUTED },
                );
            }
            y += 59.;
        }
        y
    }

    pub(super) fn icon_picker(&mut self, mut y: f32) -> f32 {
        let w = self.w;
        let device = self.extra["btPick"].clone();
        let selected = device["override"].as_str().unwrap_or("auto");
        let detected = s(&device["autoIcon"]);
        let name = CHOICES
            .iter()
            .find(|(key, _)| *key == detected)
            .map_or("通用", |(_, name)| *name);
        self.canvas
            .text(R(25., y, w - 50., 30.), s(&device["name"]), 14., INK, 1, 0);
        y += 36.;
        let auto = R(21., y, w - 42., 55.);
        self.canvas
            .inset(auto, 15., selected == "auto" || self.hot(auto));
        self.device_badge(
            R(32., y + 10.5, 34., 34.),
            detected,
            selected == "auto",
            self.hot(auto),
        );
        self.canvas
            .text(R(78., y + 5., w - 143., 24.), "自动识别", 13., INK, 1, 0);
        self.canvas.text(
            R(78., y + 26., w - 143., 21.),
            &format!("当前识别为{name}"),
            11.5,
            MUTED,
            0,
            0,
        );
        if selected == "auto" {
            self.canvas.edge(auto, 15., 0x903388ff);
            self.icon(R(w - 60., y, 30., 55.), "bt-check", 19., BLUE);
        }
        self.hit(
            auto,
            "bt-auto",
            "bluetooth-icon",
            json!({"id":device["id"],"icon":"auto"}),
        );
        y += 68.;
        self.canvas
            .text(R(25., y, w - 50., 23.), "指定图标", 12., MUTED, 1, 0);
        y += 28.;
        let step = (w - 34.) / 3.;
        for (i, (key, title)) in CHOICES.iter().copied().enumerate() {
            let cell = R(
                21. + step * (i % 3) as f32,
                y + 86. * (i / 3) as f32,
                step - 8.,
                78.,
            );
            let on = key == selected;
            let hot = self.hot(cell);
            self.canvas.inset(cell, 15., on || hot);
            if on {
                self.canvas.edge(cell, 15., 0xc63388ff);
                self.icon(
                    R(cell.0 + cell.2 - 23., cell.1 + 5., 18., 18.),
                    "bt-check",
                    13.,
                    BLUE,
                );
            }
            let color = if on || hot { 0xff1567d8 } else { 0xff284568 };
            self.icon(R(cell.0, cell.1 + 9., cell.2, 35.), key, 26., color);
            self.canvas.text(
                R(cell.0, cell.1 + 45., cell.2, 23.),
                title,
                12.5,
                color,
                if on { 1 } else { 0 },
                1,
            );
            self.hit(
                cell,
                &format!("bt-{key}"),
                "bluetooth-icon",
                json!({"id":device["id"],"icon":key}),
            );
        }
        y += 258.;
        self.canvas.text(
            R(20., y, w - 40., 25.),
            "仅更改这台设备在 Luma Dock 中的图标",
            11.,
            MUTED,
            0,
            1,
        );
        y + 25.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battery_never_invents_a_value_or_reuses_disconnected_data() {
        for value in [0, 1, 10, 80, 100] {
            assert_eq!(
                percent(&json!({"connected":true,"battery":value})),
                Some(value)
            );
        }
        for value in [json!(-1), json!(101), json!(255), V::Null, json!("82")] {
            assert_eq!(percent(&json!({"connected":true,"battery":value})), None);
        }
        assert_eq!(percent(&json!({"connected":false,"battery":71})), None);
    }
}
