use super::*;
use chrono::{Datelike, Days, Local, Months};
pub(super) fn name(k: &str) -> &'static str {
    match k {
        "controls" => "控制中心",
        "volume" => "声音",
        "brightness" => "显示器亮度",
        "wifi" => "Wi-Fi",
        "bluetooth" => "蓝牙",
        "media" => "正在播放",
        "calendar" => "日历与天气",
        "folders" => "常用文件夹",
        "shelf" => "文件暂存架",
        "trash" => "回收站",
        "power" => "快捷电源",
        "battery" => "电池与电源",
        "group" => "应用分组",
        "menu" => "电源菜单",
        "active" => "当前应用",
        "desktop" => "通知中心",
        "settings" => "偏好设置",
        _ => "Luma Dock",
    }
}
fn playback_time(m: &V) -> String {
    if m["percent"] == true {
        // Only format the caption. Keep the raw position and seek step intact.
        let percent = m["position"].as_f64().unwrap_or_default();
        format!("{}%", percent.clamp(0., 100.).round() as u8)
    } else {
        let dur = |v: &V| format!("{}:{:02}", n(v) as u32 / 60, n(v) as u32 % 60);
        format!("{}  /  {}", dur(&m["position"]), dur(&m["duration"]))
    }
}

#[test]
fn percentage_is_rounded_only_in_the_caption() {
    for (pos, text) in [(-1., "0%"), (42.4999, "42%"), (42.5, "43%"), (102., "100%")] {
        let m = json!({"position":pos, "percent":true});
        assert_eq!(playback_time(&m), text);
        assert_eq!(m["position"], pos);
    }
    assert_eq!(
        playback_time(&json!({"position":65.4, "duration":179.})),
        "1:05  /  2:59"
    );
}

fn filename(t: &str) -> &str {
    t.rsplit(['\\', '/']).find(|q| !q.is_empty()).unwrap_or(t)
}
impl View {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn slider(
        &mut self,
        r: R,
        id: &str,
        value: f32,
        range: [f32; 3],
        cmd: &str,
        key: &str,
        arg: V,
    ) {
        let [lo, hi, step] = range;
        let mut f = ((value - lo) / (hi - lo).max(0.01)).clamp(0., 1.);
        if self.pressed.as_ref().is_some_and(|p| p.0.id == id) {
            f = r.slider_fraction(self.point.0);
        }
        let y = r.cy();
        let len = (r.2 - 28.).max(1.);
        let down = self.pressed.as_ref().is_some_and(|p| p.0.id == id);
        let x = r.0 + 14. + len * f;
        let track = R(r.0 + 2., y - 3.5, r.2 - 4., 7.);
        self.canvas
            .fill(track.pad(-1.).shift(0., 0.5), 5., 0x99ffffff);
        self.canvas.gradient(track, 4., 0xffc4cfde, 0xffd3dcea);
        self.canvas
            .gradient(R(track.0, track.1, x - track.0, 7.), 4., 0xff4398fc, BLUE);
        let approach = self.hover_amount(id, self.hot(r));
        let extra = if self.fx.enabled { approach } else { 0. };
        let knob = R(
            x - 14. - extra,
            y - 9. - extra * 0.4,
            28. + 2. * extra,
            18. + extra * 0.8,
        )
        .pad(if down {
            -1.8
        } else if self.hot(r) {
            -0.6
        } else {
            0.
        });
        self.canvas.shadow(knob, 11.);
        if !self.canvas.refract_track(knob, down) {
            self.canvas.gradient(
                knob,
                11.,
                if down { 0xd4faffff } else { WHITE },
                if down { 0x99e5f5ff } else { 0xffeff7ff },
            );
        }
        self.canvas.illuminate(
            knob,
            R(knob.0, knob.1 - 0.6, knob.2, 6.),
            11.,
            Ink::Gleam,
            0.87,
        );
        self.canvas.rim(knob, 11., 0.88);
        self.canvas.edge(knob, 11., 0xebffffff);
        self.hit(
            r,
            id,
            "slider",
            json!({"lo":lo,"hi":hi,"step":step,"cmd":cmd,"field":key,"param":arg}),
        );
    }
    pub(super) fn entry(&mut self, r: R, key: &str, placeholder: &str, value: &str) {
        let active = self.edit == key;
        self.canvas.gradient(r, 11., 0xeff4f8ff, 0xf8ffffff);
        self.canvas
            .edge(r, 11., if active { BLUE } else { 0x44396791 });
        let mut text = if active { self.field() } else { value.into() };
        if key == "password" {
            text = "•".repeat(text.chars().count());
        }
        if active {
            text.push('│');
        }
        let empty = text.is_empty();
        self.canvas.text(
            R(r.0 + 9., r.1, r.2 - 18., r.3),
            if empty { placeholder } else { &text },
            13.,
            if empty { MUTED } else { INK },
            0,
            0,
        );
        self.hit(
            r,
            key,
            "field",
            json!(if active {
                self.field()
            } else {
                value.to_string()
            }),
        );
    }
    pub(super) fn scroll_end(&mut self, end: f32, top: f32) {
        self.canvas.reset();
        let h = self.h - 15. - top;
        self.limit = (end + self.scroll - self.h + 16.).max(0.);
        if self.scroll > self.limit {
            self.scroll = self.limit;
            self.dirty = true;
        }
        if self.limit > 1. {
            let k = h / (self.limit + h);
            self.canvas.fill(
                R(self.w - 13., top + self.scroll * k, 3., h * k),
                2.,
                0x7092a4bb,
            );
        }
        self.hits.retain(|t| t.r.cy() < self.h - 9.);
    }
    pub(super) fn quick(&mut self, d: &V, icons: &HashMap<String, String>) {
        let k = s(&d["quickMode"]);
        let w = self.w;
        let bg = R(7., 5., w - 14., self.h - 12.);
        self.canvas.paper(bg, false);
        let back = d["fromCenter"] == true || d["soundPage"] == "mixer";
        let ir = R(20., 12., 32., 32.);
        if back {
            self.canvas.inset(ir, 16., self.hot(ir));
            self.icon(ir, "back", 14., INK);
            self.hit(ir, "back", "escape", V::Null);
        }
        let x = if back { 60. } else { 26. };
        self.canvas.text(
            R(
                x,
                11.,
                w - x - if k == "controls" { 155. } else { 58. },
                36.,
            ),
            name(k),
            if w > 300. { 17. } else { 15. },
            INK,
            1,
            0,
        );
        let close = R(w - 51., 14., 28., 28.);
        self.canvas.inset(close, 14., self.hot(close));
        self.icon(
            close,
            "close",
            11.5,
            if self.hot(close) { BLUE } else { INK },
        );
        self.hit(close, "close", "dismiss", V::Null);
        if k == "controls" {
            let (battery, ac) = super::bar::power();
            let a = R(w - 86., 14., 28., 28.);
            self.canvas.inset(a, 14., self.hot(a));
            self.icon(a, "settings", 15., INK);
            self.hit(a, "settings", "center-action", json!("settings"));
            let b = R(w - 168., 14., 75., 28.);
            self.canvas.inset(b, 14., self.hot(b));
            self.icon(
                R(b.0 + 4., b.1, 26., 28.),
                "battery",
                18.,
                if ac { 0xff06876a } else { INK },
            );
            let pct = if battery <= 100 {
                format!("{battery}%")
            } else {
                "电源".into()
            };
            self.canvas
                .text(R(b.0 + 28., b.1, 41., 28.), &pct, 12.5, INK, 3, 1);
            self.hit(b, "battery", "center-page", json!("battery"));
        }
        let header = self.hits.len();
        self.canvas.clip(R(12., 47., w - 24., self.h - 59.));
        let y = (if k == "controls" { 59. } else { 51. }) - self.scroll;
        let end = match k {
            "calendar" => self.calendar(d, y),
            "controls" | "volume" | "brightness" | "battery" | "wifi" | "bluetooth" => {
                self.devices(d, k, y)
            }
            "folders" => {
                let rows = list(&d["folderPaths"]);
                let preview = d["folderPreview"] == true;
                let cols = if rows.len() > 1 { 2 } else { 1 };
                let width = (w - 38.) / cols as f32;
                let row = if preview { 46. } else { 31. };
                for (i, v) in rows.iter().enumerate() {
                    let path = s(v);
                    let r = R(
                        18. + (i % cols) as f32 * width,
                        y + (i / cols) as f32 * row,
                        width - 2.,
                        row - 2.,
                    );
                    if r.1 < 0. || r.1 > self.h {
                        continue;
                    }
                    self.canvas.inset(r, 11., self.hot(r));
                    let fr = R(r.0 + 6., r.1 + if preview { 6. } else { 7. }, 17., 15.);
                    self.canvas.fill(R(fr.0, fr.1, 8., 6.), 2., 0xffe89626);
                    self.canvas
                        .gradient(R(fr.0, fr.1 + 2., 17., 12.), 2.4, 0xffffd35c, 0xffee9f1b);
                    self.canvas
                        .fill(R(fr.0 + 1., fr.1 + 4., 15., 1.), 0.5, 0xcffff5d0);
                    self.canvas.text(
                        R(
                            r.0 + 29.,
                            r.1,
                            r.2 - if preview { 34. } else { 53. },
                            if preview { 25. } else { r.3 },
                        ),
                        filename(path),
                        12.,
                        INK,
                        1,
                        0,
                    );
                    if preview {
                        self.canvas.text(
                            R(r.0 + 9., r.1 + 21., r.2 - 17., 20.),
                            path,
                            10.,
                            MUTED,
                            0,
                            0,
                        );
                    }
                    self.hit(
                        r,
                        &format!("folder:{i}"),
                        "folder-shortcut",
                        json!({"action":"open","path":path}),
                    );
                    if !preview {
                        let del = R(r.0 + r.2 - 24., r.1, 24., r.3);
                        self.icon(del, "close", 10., MUTED);
                        self.hit(
                            del,
                            &format!("remove:{i}"),
                            "folder-shortcut",
                            json!({"action":"remove","path":path}),
                        );
                    }
                }
                let y = y
                    + rows.len().div_ceil(cols) as f32 * row
                    + if preview || rows.is_empty() { 0. } else { 7. };
                if preview {
                    self.canvas
                        .text(R(17., y, w - 34., 28.), "松手收藏文件夹", 12., BLUE, 1, 1);
                } else {
                    self.button(
                        R(18., y, 92., 25.),
                        "add",
                        "＋ 添加目录",
                        "folder-shortcut",
                        json!({"action":"add"}),
                        false,
                    );
                    self.canvas.text(
                        R(114., y, w - 133., 25.),
                        s(&d["activeFolderShortcut"]),
                        11.,
                        MUTED,
                        0,
                        2,
                    );
                }
                y + 26.
            }
            "shelf" => {
                for (i, (title, action)) in [
                    ("＋ 文件", "add"),
                    ("＋ 文件夹", "folder"),
                    ("清空", "clear"),
                ]
                .iter()
                .enumerate()
                {
                    self.button(
                        R(20. + i as f32 * (w - 36.) / 3., y, (w - 49.) / 3., 31.),
                        action,
                        title,
                        "shelf",
                        json!({"action":action}),
                        false,
                    );
                }
                let mut yy = y + 42.;
                let rows = list(&d["shelfPaths"]);
                if rows.is_empty() {
                    self.icon(R(25., yy + 31., w - 50., 48.), "shelf", 33., BLUE);
                    self.canvas.text(
                        R(25., yy + 79., w - 50., 32.),
                        "拖入文件或文件夹",
                        14.,
                        MUTED,
                        1,
                        1,
                    );
                }
                for (i, path) in rows.iter().enumerate() {
                    let r = R(19., yy, w - 38., 51.);
                    yy += 55.;
                    if !(-10.0..self.h).contains(&r.1) {
                        continue;
                    }
                    let marked = self.selection.iter().any(|x| x == path);
                    self.canvas.inset(r, 14., self.hot(r) || marked);
                    if marked {
                        self.canvas.outline(r, 14., 1.5, BLUE);
                    }
                    let a = R(21., r.1, 33., 49.);
                    self.icon(a, if marked { "connect" } else { "file" }, 16., BLUE);
                    self.canvas.text(
                        R(55., r.1 + 3., w - 108., 23.),
                        filename(s(path)),
                        13.,
                        INK,
                        1,
                        0,
                    );
                    self.canvas
                        .text(R(55., r.1 + 24., w - 108., 21.), s(path), 11., MUTED, 0, 0);
                    self.hit(
                        r,
                        &format!("file:{i}"),
                        "shelf",
                        json!({"action":"locate","path":path}),
                    );
                    self.hit(a, &format!("multi:{i}"), "multi", path.clone());
                    let del = R(w - 52., r.1 + 9., 32., 32.);
                    self.icon(del, "close", 11., MUTED);
                    self.hit(
                        del,
                        &format!("remove:{i}"),
                        "shelf",
                        json!({"action":"remove","path":path}),
                    );
                }
                self.canvas.text(
                    R(
                        20.,
                        yy.max(if rows.is_empty() { y + 160. } else { y + 99. }),
                        w - 40.,
                        26.,
                    ),
                    "点图标多选 · 拖出文件 · 移除不删除原件",
                    11.,
                    MUTED,
                    0,
                    1,
                );
                yy + 28.
            }
            "power" => {
                for (i, (id, t)) in [
                    ("lock", "锁屏"),
                    ("sleep", "睡眠"),
                    ("restart", "重启"),
                    ("shutdown", "关机"),
                ]
                .iter()
                .enumerate()
                {
                    let r = R(21. + i as f32 * (w - 36.) / 4., y + 6., (w - 60.) / 4., 83.);
                    self.canvas.lens(r, 19., self.hot(r), false);
                    self.icon(
                        R(r.0, r.1 + 10., r.2, 36.),
                        if *id == "shutdown" { "power" } else { id },
                        22.,
                        if i == 3 { 0xffd4454e } else { BLUE },
                    );
                    self.canvas
                        .text(R(r.0, r.1 + 47., r.2, 27.), t, 13., INK, 1, 1);
                    self.hit(r, id, "power", json!({"action":id}));
                }
                let goal = d["deadline"].as_i64().unwrap_or(0);
                let left = (goal - Local::now().timestamp_millis() + 59999) / 60000;
                self.canvas.text(
                    R(21., y + 103., w - 42., 32.),
                    if left > 0 {
                        "已安排关机"
                    } else {
                        "定时关机"
                    },
                    14.,
                    INK,
                    1,
                    0,
                );
                if left > 0 {
                    self.button(
                        R(21., y + 142., w - 42., 38.),
                        "cancel",
                        &format!("还剩 {left} 分钟 · 取消关机"),
                        "power",
                        json!({"action":"cancel"}),
                        true,
                    );
                    self.later(30000);
                } else {
                    for (i, t) in [15, 30, 60, 120].iter().enumerate() {
                        self.button(
                            R(
                                21. + i as f32 * (w - 36.) / 4.,
                                y + 142.,
                                (w - 60.) / 4.,
                                32.,
                            ),
                            &t.to_string(),
                            &format!("{t} 分"),
                            "power",
                            json!({"action":"schedule","minutes":t}),
                            false,
                        );
                    }
                    self.entry(
                        R(21., y + 187., w - 157., 34.),
                        "minutes",
                        "自定义分钟数",
                        "",
                    );
                    self.button(
                        R(w - 128., y + 187., 107., 34.),
                        "schedule",
                        "开始计时",
                        "schedule",
                        V::Null,
                        true,
                    );
                }
                y + 226.
            }
            "trash" => {
                self.canvas.text(
                    R(22., y, w - 44., 36.),
                    "可拖入项目，移入前会要求确认",
                    12.,
                    MUTED,
                    0,
                    0,
                );
                for (i, (t, id)) in [("打开回收站", "open"), ("清空回收站…", "empty")]
                    .iter()
                    .enumerate()
                {
                    self.button(
                        R(22., y + 41. + i as f32 * 47., w - 44., 39.),
                        id,
                        t,
                        "trash",
                        json!(id),
                        i == 0,
                    );
                }
                y + 137.
            }
            "group" => {
                self.entry(
                    R(22., y, w - 129., 30.),
                    "name",
                    "分组名称",
                    s(&d["group"]["name"]),
                );
                self.button(
                    R(w - 100., y, 78., 30.),
                    "rename",
                    "重命名",
                    "rename",
                    V::Null,
                    false,
                );
                let mut yy = y + 36.;
                for (i, item) in list(&d["group"]["members"]).iter().enumerate() {
                    let area = R(21., yy, w - 42., 47.);
                    self.canvas.inset(area, 14., self.hot(area));
                    self.tile(
                        R(28., yy + 6., 35., 35.),
                        item,
                        icons,
                        s(&d["prefs"]["dockPack"]),
                        0.,
                    );
                    self.canvas
                        .text(R(69., yy, w - 165., 46.), s(&item["name"]), 13., INK, 1, 0);
                    self.hit(area, &format!("member:{i}"), "open", item["path"].clone());
                    self.button(
                        R(w - 91., yy + 8., 61., 30.),
                        &format!("extract:{i}"),
                        "移出",
                        "group",
                        json!({"action":"extract","source":item["path"]}),
                        false,
                    );
                    yy += 51.;
                }
                self.button(
                    R(21., yy, w - 42., 32.),
                    "dissolve",
                    "解散分组",
                    "group",
                    json!({"action":"dissolve"}),
                    false,
                );
                yy + 34.
            }
            "media" => {
                let m = &d["media"];
                if s(&m["source"]).is_empty() {
                    self.canvas
                        .text(R(22., y, w - 44., 47.), "暂无播放内容", 14., MUTED, 0, 1);
                    y + 55.
                } else {
                    let cover = R(27., y + 7., 87., 87.);
                    self.canvas.shadow(cover, 16.);
                    self.cover(m, cover, false);
                    self.canvas.text(
                        R(127., y + 4., w - 154., 30.),
                        s(&m["title"]),
                        16.,
                        INK,
                        1,
                        0,
                    );
                    self.canvas.text(
                        R(127., y + 34., w - 154., 22.),
                        s(&m["artist"]),
                        13.,
                        MUTED,
                        0,
                        0,
                    );
                    self.canvas.text(
                        R(127., y + 57., w - 154., 24.),
                        s(&m["album"]),
                        12.,
                        MUTED,
                        0,
                        0,
                    );
                    self.media_buttons(R(w / 2. - 100., y + 112., 200., 48.), m, INK);
                    if m["seek"] == true {
                        let mut a = m.clone();
                        a["action"] = json!("seek");
                        self.slider(
                            R(24., y + 168., w - 48., 30.),
                            "seek",
                            n(&m["position"]),
                            [n(&m["seekMin"]), n(&m["seekMax"]), 0.1],
                            "media",
                            "seconds",
                            a,
                        );
                        let note = playback_time(m);
                        self.canvas
                            .text(R(22., y + 198., w - 44., 22.), &note, 12., MUTED, 0, 1);
                    }
                    y + if m["seek"] == true { 222. } else { 169. }
                }
            }
            _ => y,
        };
        let mut index = 0;
        self.hits.retain(|item| {
            index += 1;
            index <= header || item.r.cy() >= 47.
        });
        self.scroll_end(end, 47.);
        if !self.over.is_empty() {
            self.canvas.edge(bg.pad(2.), 20., BLUE);
        }
    }
    fn calendar(&mut self, d: &V, y: f32) -> f32 {
        let today = Local::now().date_naive();
        let shift = self.extra["month"].as_i64().unwrap_or(0).clamp(-1200, 1200);
        let t = today.with_day(1).unwrap();
        let m = if shift >= 0 {
            t + Months::new(shift as u32)
        } else {
            t - Months::new((-shift) as u32)
        };
        let first = m - Days::new(m.weekday().num_days_from_monday() as u64);
        let w = self.w;
        self.canvas.text(
            R(23., y, 156., 32.),
            &m.format("%Y 年 %-m 月").to_string(),
            16.,
            INK,
            1,
            0,
        );
        for (i, (b, t)) in [("‹", shift - 1), ("今天", 0), ("›", shift + 1)]
            .iter()
            .enumerate()
        {
            self.button(
                R(w - 154. + 44. * i as f32, y, 41., 30.),
                &format!("month{i}"),
                b,
                "month",
                json!(t),
                false,
            );
        }
        let cw = (w - 40.) / 7.;
        let day = label(&self.extra["day"], &today.to_string());
        for (i, t) in ["一", "二", "三", "四", "五", "六", "日"]
            .iter()
            .enumerate()
        {
            self.canvas.text(
                R(20. + i as f32 * cw, y + 36., cw, 23.),
                t,
                11.,
                MUTED,
                1,
                1,
            );
        }
        for i in 0..42 {
            let a = first + Days::new(i);
            let r = R(
                20. + (i % 7) as f32 * cw,
                y + 60. + (i / 7) as f32 * 32.,
                cw,
                31.,
            );
            let selected = a.to_string() == day;
            if selected || self.hot(r) {
                let tile = R(r.cx() - 15., r.1, 30., 30.);
                if selected {
                    self.canvas.lens(tile, 11., self.hot(r), true)
                } else {
                    self.canvas.inset(tile, 11., true)
                }
            }
            self.canvas.text(
                r,
                &a.day().to_string(),
                14.,
                if selected {
                    WHITE
                } else if a == today {
                    BLUE
                } else if a.month() != m.month() {
                    0xffaabacc
                } else {
                    INK
                },
                if selected { 5 } else { 4 },
                1,
            );
            self.hit(r, &format!("date{i}"), "day", json!(a.to_string()));
        }
        let city = s(&d["prefs"]["weatherCity"]["name"]);
        let selected = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").unwrap_or(today);
        let weekday = ["一", "二", "三", "四", "五", "六", "日"]
            [selected.weekday().num_days_from_monday() as usize];
        let y = y + 262.;
        self.canvas.fill(R(25., y, w - 50., 1.), 0., 0x23496896);
        self.canvas.text(
            R(25., y + 1., w - 50., 34.),
            &format!("{}日  星期{weekday}", selected.format("%-m月%-d")),
            13.5,
            INK,
            1,
            0,
        );
        self.icon(R(w - 101., y + 1., 26., 34.), "sun", 15., 0xffce7904);
        self.canvas
            .text(R(w - 72., y + 1., 49., 34.), "天气", 12.5, MUTED, 0, 0);
        self.canvas.inset(
            R(
                20.,
                y + 36.,
                w - 40.,
                if city.is_empty() { 89. } else { 116. },
            ),
            18.,
            false,
        );
        let y = y + 45.;
        self.entry(
            R(29., y, w - 190., 32.),
            "query",
            if city.is_empty() {
                "搜索天气城市"
            } else {
                city
            },
            "",
        );
        self.button(
            R(w - 155., y, 56., 32.),
            "search",
            "查询",
            "search",
            V::Null,
            true,
        );
        self.button(
            R(w - 93., y, 64., 32.),
            "week",
            "七天",
            "weather-week",
            V::Null,
            false,
        );
        let mut yy = y + 41.;
        if self.extra["search"] == true {
            let found = self.extra["weather-search"].take();
            for (i, a) in list(&found).iter().enumerate() {
                self.button(
                    R(22., yy, w - 44., 32.),
                    &format!("city{i}"),
                    &format!("{}  {}", s(&a["name"]), s(&a["region"])),
                    "city",
                    a.clone(),
                    false,
                );
                yy += 35.;
            }
            if list(&found).is_empty() {
                self.canvas.text(
                    R(22., yy, w - 44., 26.),
                    if found.is_null() {
                        "正在查询…"
                    } else {
                        "未找到城市"
                    },
                    12.,
                    MUTED,
                    0,
                    1,
                );
            }
            self.extra["weather-search"] = found;
        } else if !city.is_empty() {
            if self.extra["weather-key"] != json!([city, day]) {
                self.extra["weather-key"] = json!([city, day]);
                self.extra["weather-day"] = V::Null;
                self.call("weather-day", json!(day));
            }
            let weather = |v: &V| {
                if v["max"].is_number() {
                    format!("{}° ~ {}°   降水 {} mm", v["min"], v["max"], n(&v["rain"]))
                } else {
                    label(&v["message"], "等待天气数据")
                }
            };
            let line = format!("{}   {}", day, weather(&self.extra["weather-day"]));
            self.canvas
                .text(R(21., yy, w - 42., 34.), &line, 13., INK, 1, 1);
            yy += 39.;
            for row in list(&self.extra["weather-week"]) {
                self.canvas.text(
                    R(24., yy, w - 48., 31.),
                    &format!("{}    {}", s(&row["date"]), weather(&row["weather"])),
                    12.,
                    MUTED,
                    0,
                    0,
                );
                yy += 31.;
            }
            self.button(
                R(23., yy, w - 46., 26.),
                "source",
                "天气数据  ·  Open-Meteo",
                "weather-source",
                V::Null,
                false,
            );
            yy += 28.;
        } else {
            self.canvas.text(
                R(22., yy, w - 44., 36.),
                "选择城市即可查看天气和未来七天预报",
                12.,
                MUTED,
                0,
                1,
            );
        }
        yy
    }
}
