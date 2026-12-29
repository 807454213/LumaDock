//! Weather scene. All geometry is drawn into the existing quick panel surface.
use super::{
    weather::{weather_condition, Sky},
    *,
};
use chrono::{Datelike, NaiveDate};
use windows_sys::Win32::Graphics::GdiPlus::*;
const SOFT: u32 = 0xffd9e7fb;
const SUN: u32 = 0xffffd27a;

fn circle(c: &Canvas, x: f32, y: f32, r: f32, ink: u32) {
    c.fill(R(x - r, y - r, r * 2., r * 2.), r, ink);
}
fn moon(c: &Canvas, x: f32, y: f32, r: f32) {
    unsafe {
        let p = c.path;
        GdipResetPath(p);
        GdipAddPathArc(p, x - r, y - r, r * 2., r * 2., 24., 234.);
        GdipAddPathBezier(
            p,
            x - r * 0.208,
            y - r * 0.978,
            x - r * 0.58,
            y - r * 0.26,
            x + r * 0.13,
            y + r * 0.65,
            x + r * 0.914,
            y + r * 0.407,
        );
        GdipClosePathFigure(p);
        fill_path(c, 0xfffff1c4);
    }
}
fn fill_path(c: &Canvas, color: u32) {
    unsafe {
        let mut brush = std::ptr::null_mut();
        if GdipCreateSolidFill(color, &mut brush) == 0 {
            GdipFillPath(c.g, brush.cast(), c.path);
            GdipDeleteBrush(brush.cast());
        }
    }
}
fn cloud(c: &Canvas, x: f32, y: f32, w: f32, col: u32) {
    let k = w / 40.;
    circle(c, x - 12. * k, y, 8. * k, col);
    circle(c, x, y - 5. * k, 13. * k, col);
    circle(c, x + 12. * k, y, 8. * k, col);
    c.fill(R(x - 12. * k, y, w * 0.6, 8. * k), 0., col);
}
fn showery(sky: Sky) -> bool {
    matches!(
        sky,
        Sky::Rain
            | Sky::HeavyRain
            | Sky::Drizzle
            | Sky::Shower
            | Sky::Hail
            | Sky::Freezing
            | Sky::Storm
    )
}
pub(super) fn icon(c: &Canvas, x: f32, y: f32, sky: Sky, day: bool) {
    use Sky::*;
    if sky == Unknown {
        c.line((x - 3., y), (x + 3., y), 1., SOFT);
        return;
    }
    let sunny = matches!(sky, Sun | MostlyClear);
    if sunny || sky == PartlyCloudy {
        let (a, b) = if sunny { (x, y) } else { (x - 4., y - 2.) };
        if day {
            circle(c, a, b, 4.4, SUN);
            for i in 0..8 {
                let (s, t) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                c.line(
                    (a + 6.4 * s, b + 6.4 * t),
                    (a + 8. * s, b + 8. * t),
                    1.36,
                    0xffffe4a6,
                );
            }
        } else {
            moon(c, a, b, 7.5)
        }
        if sunny {
            return;
        }
        cloud(c, x + 3.5, y + 3.5, 16., WHITE);
        return;
    }
    cloud(c, x, y - if sky == Overcast { 0. } else { 2. }, 19., WHITE);
    match sky {
        Fog => {
            c.line((x - 7., y + 4.), (x + 6., y + 4.), 1.35, SOFT);
            c.line((x - 4., y + 7.), (x + 7., y + 7.), 1.35, SOFT);
        }
        Storm | Hail => {
            for (a, b) in [
                ((1., 2.), (-2., 5.)),
                ((-2., 5.), (1., 5.)),
                ((1., 5.), (-1., 8.)),
            ] {
                c.line((x + a.0, y + a.1), (x + b.0, y + b.1), 1.8, SUN);
            }
        }
        Snow => {
            for i in [-5., 0., 5.] {
                circle(c, x + i, y + 5., 1.2, WHITE)
            }
        }
        _ if showery(sky) => {
            for i in [-4., 1., 6.] {
                c.line((x + i, y + 4.), (x + i - 1.55, y + 7.), 1.25, 0xff8be8ff);
            }
        }
        _ => (),
    }
}
fn scene(c: &Canvas, bg: R, day: bool, sky: Sky) {
    use Sky::*;
    let wet = showery(sky);
    let grey = matches!(sky, Fog | Overcast | Snow | Unknown);
    let [top, horizon, far, near, base, bottom] = if !day {
        [
            0xff131b46, 0xff8c85c9, 0xff504f8d, 0xff2f3062, 0xff101930, 0xff222855,
        ]
    } else if wet || grey {
        [
            0xff153049, 0xff86bdca, 0xff466980, 0xff29445d, 0xff0d1b30, 0xff23405a,
        ]
    } else {
        [
            0xff245593, 0xffffb884, 0xff6e678b, 0xff404573, 0xff0c1b35, 0xff393d6d,
        ]
    };
    c.shape(bg, 21.);
    unsafe {
        GdipSetClipPath(c.g, c.path, CombineModeReplace);
    }
    c.gradient(R(4., 4., 365., 168.), 0., top, horizon);
    if day && !wet && !grey {
        c.gradient(R(4., 4., 365., 168.), 0., 0x00ff9785, 0x7dffb67d);
    }
    unsafe {
        let mut brush = std::ptr::null_mut();
        if GdipCreateLineBrush(
            &PointF { X: 4., Y: 0. },
            &PointF { X: 366., Y: 0. },
            0x8e0a2347,
            0x000e2040,
            WrapModeTileFlipXY,
            &mut brush,
        ) == 0
        {
            GdipFillRectangle(c.g, brush.cast(), 4., 4., 365., 168.);
            GdipDeleteBrush(brush.cast());
        }
    }
    let mut seed = 198524u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let (x, y) = (278., 96.);
    if !day && !wet && !grey {
        for _ in 0..66 {
            let (a, b) = (12. + rnd() * 350., 6. + rnd() * 130.);
            circle(c, a, b, 0.35 + rnd() * 0.54, 0xaff5f7ff);
        }
        moon(c, x, y - 4., 24.);
    } else if day && !wet && !grey {
        for j in (0..20).rev() {
            circle(c, x, y, 26. + j as f32 * 3.22, 0x0dffce83);
        }
        circle(c, x, y, 28., 0xfffff1bd);
        for j in 0..10 {
            let w = rnd() * 90. + 36.;
            c.fill(
                R(
                    162. + rnd() * 170.,
                    106. + j as f32 * 3. + rnd() * 2.,
                    w,
                    rnd() * 2. + 1.,
                ),
                1.,
                0x35fff0cf,
            );
        }
    }
    if wet || sky == Snow {
        for _ in 0..95 {
            let (a, b) = (12. + rnd() * 360., rnd() * 160.);
            if sky == Snow {
                circle(c, a, b, 0.9 + rnd(), 0xa3ffffff);
            } else {
                let t = 4. + rnd() * 8.;
                c.line((a, b), (a - t * 0.32, b + t), 0.85, 0x65c0e9ff);
            }
        }
    }
    if grey || wet || sky == PartlyCloudy {
        cloud(c, x - 6., y + 2., 82., 0xffbcd4e3);
        cloud(c, x + 26., y + 15., 57., 0xffe7f2fb);
        if sky == Fog {
            for i in 0..4 {
                let t = 80. + 10. * i as f32;
                c.line((228., t), (324., t), 2., 0x80ffffff);
            }
        }
    }

    c.fill(R(5., 171., 365., 324.), 0., base);
    for (i, shade) in [far, near, base].into_iter().enumerate() {
        let layer = i as f32;
        let mut last = (3., 260.);
        let mut drift = 0.;
        unsafe {
            GdipResetPath(c.path);
            for j in 0..185 {
                let a = 3. + j as f32 * 2.;
                drift = 0.89 * drift + (rnd() - 0.5) * 4.;
                let b = 139.
                    + layer * 17.
                    + 14. * (a * 0.016 + layer * 1.45).sin()
                    + 6.2 * (a * 0.043 + layer).cos()
                    + drift;
                GdipAddPathLine(c.path, last.0, last.1, a, b);
                last = (a, b);
            }
            GdipAddPathLine(c.path, last.0, last.1, last.0, 260.);
            GdipClosePathFigure(c.path);
            fill_path(c, shade);
        }
    }
    c.gradient(R(4., 202., 365., 292.), 0., base & 0x00ffffff, bottom);
    c.reset();
    c.edge(bg, 21., 0x44ffffff);
}

fn card(c: &Canvas, r: R) {
    c.fill(r, 16., 0x92142640);
    c.gradient(r, 16., 0x34ffffff, 0x0dffffff);
    c.edge(r, 16., 0x48eaf6ff);
}
fn degrees(v: &V) -> String {
    v.as_f64()
        .map(|n| format!("{}°", n.round() as i32))
        .unwrap_or_else(|| "–".to_string())
}
mod hourly;
fn hero(c: &mut Canvas, bg: R, city: &str, subtitle: &str, cur: &V, info: &str) -> (bool, Sky) {
    let day = cur["is_day"] != 0;
    let (description, sky) = weather_condition(&cur["weather_code"]);

    scene(c, bg, day, sky);

    c.arc(R(27., 21., 10., 10.), 125., 290., 1.45, WHITE);
    circle(c, 32., 26., 1.45, WHITE);
    c.line((28., 29.), (32., 35.), 1.4, WHITE);
    c.line((36., 29.), (32., 35.), 1.4, WHITE);
    c.text(R(43., 14., 214., 26.), city, 16.5, WHITE, 1, 0);
    c.text(R(24., 37., 225., 18.), subtitle, 10.8, SOFT, 0, 0);
    let temp = degrees(&cur["temperature_2m"]);
    let size = if temp.chars().count() > 3 { 46. } else { 57. };
    let offset = match temp.chars().count() {
        2 => 83.,
        3 => 114.,
        _ => 117.,
    };
    c.text(R(17., 48., 134., 75.), &temp, size, WHITE, 4, 0);
    c.text(
        R(offset, 65., 100., 25.),
        if sky == Sky::MostlyClear {
            "晴"
        } else {
            description
        },
        if description.chars().count() >= 5 {
            15.
        } else {
            17.
        },
        WHITE,
        1,
        0,
    );
    c.text(
        R(offset, 89., 94., 21.),
        &format!("体感 {}", degrees(&cur["apparent_temperature"])),
        12.,
        WHITE,
        0,
        0,
    );
    c.text(R(24., 114., 250., 24.), info, 12.5, WHITE, 1, 0);
    (day, sky)
}
impl View {
    pub(super) fn week_pending(&self) -> bool {
        self.requests.values().any(|(cmd, _)| cmd == "weather-week")
    }
    pub(super) fn has_weather_detail(&self) -> bool {
        self.w >= 365.
            && self.h >= 486.
            && self.extra["search"] != true
            && self.extra["weather-week"][0]["current"]["temperature_2m"].is_number()
    }
    pub(crate) fn back_to_calendar(&mut self) -> bool {
        if self.extra["reminderDay"].take().is_string() {
            self.edit.clear();
            self.buffer.clear();
            self.scroll = self.extra["reminderScroll"].as_f64().unwrap_or_default() as f32;
            self.dirty = true;
            return true;
        }
        if list(&self.extra["weather-week"]).is_empty() {
            return false;
        }
        if self.extra["weather-hour"].take().is_number() && self.has_weather_detail() {
            self.dirty = true;
            return true;
        }
        self.extra["weather-week"] = V::Null;
        self.extra["weather-reveal"] = V::Null;
        self.dirty = true;
        true
    }
    pub(super) fn weather_detail(&mut self, d: &V, bg: R) {
        self.scroll = 0.;
        self.limit = 0.;
        self.extra["weather-reveal"] = V::Null;
        if let Some(idx) = self.extra["weather-hour"].as_u64() {
            if self.hourly_detail(d, bg, idx as usize) {
                self.weather_buttons();
                return;
            }
            self.extra["weather-hour"] = V::Null;
        }
        let rows = list(&self.extra["weather-week"]);
        let a = &rows[0];
        let cur = &a["current"];
        let hours = list(&a["hours"]);
        let c = &mut self.canvas;
        let city = s(&d["prefs"]["weatherCity"]["name"]);
        let time = s(&cur["time"]).replace('T', "  ").replace('-', ".");
        let info = format!(
            "最高 {}    最低 {}",
            degrees(&a["weather"]["max"]),
            degrees(&a["weather"]["min"])
        );
        let (day, sky) = hero(c, bg, city, &format!("{time}   ·   当地时间"), cur, &info);
        let now = hourly::clock_hour(&cur["time"]).unwrap_or(12);
        let hourly_card = R(20., 144., 332., 91.);
        let detailed = hourly::available(a);
        if detailed {
            self.hits
                .push(hourly::target(R(20., 168., 332., 67.), "hourly-all", now));
            self.hits
                .push(hourly::target(R(21., 145., 330., 23.), "hourly", now));
        }
        card(c, hourly_card);
        if detailed {
            if hourly_card.has(self.point.0, self.point.1) {
                c.fill(hourly_card, 16., 0x15ffffff);
            }
            c.fill(R(89., 149., 53., 19.), 9.5, 0x23ffffff);
            c.text(R(93., 148., 35., 21.), "全天", 10.8, WHITE, 0, 1);
            c.line((129., 155.5), (132., 158.5), 1.25, WHITE);
            c.line((132., 158.5), (129., 161.5), 1.25, WHITE);
        }
        c.text(R(31., 148., 110., 21.), "逐时天气", 12., WHITE, 1, 0);
        c.text(
            R(175., 148., 165., 21.),
            if hours.is_empty() {
                ""
            } else if showery(sky) {
                "出门记得带伞"
            } else if !day {
                "夜间出行注意保暖"
            } else {
                "未来 6 小时"
            },
            11.,
            SOFT,
            0,
            2,
        );
        if hours.is_empty() {
            c.text(R(31., 173., 310., 42.), "暂无逐时预报", 12., SOFT, 0, 1);
        } else {
            let count = hours.len().min(5) + 1;
            for (i, v) in std::iter::once(cur)
                .chain(hours.iter())
                .take(count)
                .enumerate()
            {
                let x = 186. + (i as f32 / (count - 1) as f32 - 0.5) * 270.;
                let label = if i == 0 { "现在" } else { s(&v["time"]) };
                if i > 0 {
                    if let Some(idx) = hourly::forecast_index(rows, v) {
                        let r = R(x - 26., 168., 52., 63.);
                        if r.has(self.point.0, self.point.1) {
                            c.fill(r, 11., 0x18ffffff);
                        }
                        self.hits.push(hourly::target(r, format!("slot-{i}"), idx));
                    }
                }
                c.text(R(x - 26., 167., 52., 17.), label, 10.5, SOFT, 0, 1);

                icon(
                    c,
                    x,
                    196.,
                    weather_condition(&v["weather_code"]).1,
                    v["is_day"] != 0,
                );
                c.text(
                    R(x - 26., 207., 52., 22.),
                    &degrees(&v["temperature_2m"]),
                    13.5,
                    WHITE,
                    4,
                    1,
                );
            }
        }
        card(c, R(20., 244., 332., 214.));
        c.text(R(31., 249., 145., 25.), "七日预报", 14., WHITE, 1, 0);
        if detailed {
            c.text(R(96., 251., 122., 22.), "点日期查看全天", 10.5, SOFT, 0, 0);
        }
        c.text(R(222., 250., 118., 23.), "最低  /  最高", 10.8, SOFT, 0, 2);
        let lo = rows
            .iter()
            .filter_map(|r| r["weather"]["min"].as_f64())
            .fold(f64::INFINITY, f64::min);
        let hi = rows
            .iter()
            .filter_map(|r| r["weather"]["max"].as_f64())
            .fold(f64::NEG_INFINITY, f64::max);
        for (i, row) in rows.iter().take(7).enumerate() {
            let y = 285. + i as f32 * 25.7;
            let data = &row["weather"];
            let Some(date) = NaiveDate::parse_from_str(s(&row["date"]), "%Y-%m-%d").ok() else {
                continue;
            };
            if hourly::available(row) {
                let r = R(24., y - 12.5, 324., 25.);
                if r.has(self.point.0, self.point.1) {
                    c.fill(r, 10., 0x21ffffff);
                }
                self.hits.push(hourly::target(
                    r,
                    format!("forecast-{i}"),
                    if i == 0 { now } else { i * 24 + 12 },
                ));
            }
            let weekday = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"]
                [date.weekday().num_days_from_monday() as usize];
            c.text(
                R(31., y - 11., 37., 22.),
                if i == 0 { "今天" } else { weekday },
                12.,
                WHITE,
                if i == 0 { 1 } else { 0 },
                0,
            );
            c.text(
                R(66., y - 11., 44., 22.),
                &date.format("%m/%d").to_string(),
                11.3,
                SOFT,
                4,
                0,
            );
            let (caption, symbol) = weather_condition(&data["code"]);
            icon(c, 124., y, symbol, true);
            c.text(
                R(141., y - 11., 64., 22.),
                caption,
                if caption.chars().count() > 4 {
                    10.8
                } else {
                    11.6
                },
                WHITE,
                0,
                0,
            );
            c.text(
                R(202., y - 11., 35., 22.),
                &degrees(&data["min"]),
                12.,
                SOFT,
                4,
                1,
            );
            c.text(
                R(303., y - 11., 38., 22.),
                &degrees(&data["max"]),
                12.5,
                WHITE,
                4,
                2,
            );
            c.line((241., y), (301., y), 3.6, 0x35ffffff);
            if let (Some(l), Some(h)) = (data["min"].as_f64(), data["max"].as_f64()) {
                let bar = |t: f64| 241. + (60. * (t - lo) / (hi - lo).max(0.1)) as f32;
                let (l, h) = (bar(l), bar(h));
                c.gradient(
                    R(l - 1.9, y - 1.9, (h - l).max(0.) + 3.8, 3.8),
                    1.9,
                    0xff7adce9,
                    0xffffd08a,
                );
            }
            if i < 6 {
                c.fill(R(33., y + 12.5, 306., 0.8), 0., 0x23ffffff);
            }
        }

        self.weather_buttons();
    }
    fn weather_buttons(&mut self) {
        let footer = R(71., self.h - 34., 230., 24.);
        self.canvas.text(
            footer,
            "天气数据  ·  Open-Meteo",
            10.8,
            if self.hot(footer) { WHITE } else { SOFT },
            0,
            1,
        );
        self.hit(footer, "source", "weather-source", V::Null);
        for (x, id, icon, cmd) in [
            (297., "week", "back", "weather-week"),
            (332., "close", "close", "dismiss"),
        ] {
            let r = R(x - 16., 12., 32., 32.);
            circle(
                &self.canvas,
                x,
                28.,
                12.8,
                if r.has(self.point.0, self.point.1) {
                    0x54ffffff
                } else {
                    0x2cffffff
                },
            );
            self.icon(r, icon, 12.5, WHITE);
            self.hit(r, id, cmd, V::Null);
        }
    }
}
