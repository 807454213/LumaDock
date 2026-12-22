//! Hourly detail lives inside the calendar window. Only the selected city-local
//! day and hour (day * 24 + hour) are stored in addition to the weekly forecast.
use super::*;

pub(super) fn target(r: R, id: impl Into<String>, idx: usize) -> Hit {
    Hit {
        r,
        id: id.into(),
        cmd: "weather-hour",
        arg: json!(idx),
    }
}
pub(super) fn available(day: &V) -> bool {
    list(&day["timeline"])
        .iter()
        .any(|v| v["temperature_2m"].is_number())
}
pub(super) fn clock_hour(time: &V) -> Option<usize> {
    s(time)
        .rsplit('T')
        .next()?
        .split_once(':')?
        .0
        .parse()
        .ok()
        .filter(|&h| h < 24)
}
pub(super) fn forecast_index(days: &[V], hour: &V) -> Option<usize> {
    let day = days.iter().position(|d| d["date"] == hour["date"])?;
    let h = clock_hour(&hour["time"])?;
    days[day]["timeline"][h]["temperature_2m"]
        .is_number()
        .then_some(day * 24 + h)
}
fn nearest(series: &[V], hour: usize) -> Option<usize> {
    series
        .iter()
        .take(24)
        .enumerate()
        .filter(|(_, v)| v["temperature_2m"].is_number())
        .min_by_key(|(i, _)| i.abs_diff(hour))
        .map(|(i, _)| i)
}
fn percent(value: &V) -> String {
    value
        .as_f64()
        .map(|v| format!("{v:.0}%"))
        .unwrap_or_else(|| "–".into())
}
fn decimal(value: &V) -> String {
    value
        .as_f64()
        .map(|v| format!("{v:.1}"))
        .unwrap_or_else(|| "–".into())
}
impl View {
    pub(in crate::ui) fn select_hour(&mut self, idx: usize) {
        if !self.has_weather_detail() {
            return;
        }
        let series = list(&self.extra["weather-week"][idx / 24]["timeline"]);
        if let Some(hour) = nearest(series, idx % 24) {
            self.extra["weather-hour"] = json!(idx / 24 * 24 + hour);
            self.dirty = true;
        }
    }
    pub(in crate::ui) fn shift_hours(&mut self, delta: i32) -> bool {
        let Some(idx) = self.extra["weather-hour"].as_u64().map(|n| n as usize) else {
            return false;
        };
        if !self.has_weather_detail() {
            return false;
        }
        let series = list(&self.extra["weather-week"][idx / 24]["timeline"]);
        let mut block = (idx % 24 / 6) as i32;
        if delta == 0 {
            return true;
        }
        for _ in 1..4 {
            block -= delta.signum();
            if !(0..4).contains(&block) {
                break;
            }
            let first = block as usize * 6;
            if let Some(offset) = series
                .get(first..first + 6)
                .and_then(|a| nearest(a, idx % 6))
            {
                self.select_hour(idx / 24 * 24 + first + offset);
                break;
            }
        }
        true
    }
    pub(super) fn hourly_detail(&mut self, d: &V, bg: R, idx: usize) -> bool {
        let day = &self.extra["weather-week"][idx / 24];
        let series = list(&day["timeline"]);
        let hour = idx % 24;
        if series.len() != 24 || !series[hour]["temperature_2m"].is_number() {
            return false;
        }
        let value = &series[hour];
        let city = s(&d["prefs"]["weatherCity"]["name"]);
        let date = s(&day["date"]).replace('-', ".");
        let subtitle = format!("{date}  {hour:02}:00   ·   当地时间");
        let info = format!(
            "降水量 {} mm    风速 {} m/s",
            decimal(&value["mm"]),
            decimal(&value["wind"])
        );
        let c = &mut self.canvas;
        hero(
            c,
            bg,
            &format!("{city}  ·  逐时天气"),
            &subtitle,
            value,
            &info,
        );
        let mut plot = ForecastPlot {
            c,
            hits: &mut self.hits,
            point: self.point,
            series,
            idx,
        };
        plot.chart(&day["weather"]);
        plot.table();
        true
    }
}
struct ForecastPlot<'a> {
    c: &'a mut Canvas,
    hits: &'a mut Vec<Hit>,
    point: (f32, f32),
    series: &'a [V],
    idx: usize,
}
impl ForecastPlot<'_> {
    fn chart(&mut self, daily: &V) {
        let c = &mut *self.c;
        card(c, R(20., 144., 332., 105.));
        c.text(R(31., 148., 135., 22.), "全天气温", 12.5, WHITE, 1, 0);
        let extremes = format!(
            "最低 {}    最高 {}",
            degrees(&daily["min"]),
            degrees(&daily["max"])
        );
        c.text(R(173., 148., 167., 22.), &extremes, 11., SOFT, 0, 2);
        let vals = self
            .series
            .iter()
            .filter_map(|v| v["temperature_2m"].as_f64());
        let min = vals.clone().fold(f64::INFINITY, f64::min);
        let max = vals.fold(f64::NEG_INFINITY, f64::max);
        let step = 11.65;
        let x = |h: usize| 60. + step * h as f32;
        let selected = self.idx % 24;
        // Align the plot with the day's temperature range. A constant series
        // stays centered, with one label rather than three identical ticks.
        let bottom = min.floor();
        let top = max.ceil();
        let flat = min == max;
        for (y, t) in [(178., top), (199., (top + bottom) * 0.5), (220., bottom)] {
            c.line((x(0), y), (x(23), y), 0.8, 0x25ffffff);
            if (flat && y == 199.) || (!flat && (y != 199. || top - bottom >= 3.)) {
                let label = if flat { min } else { t };
                c.text(
                    R(25., y - 8., 29., 16.),
                    &format!("{}°", label.round() as i32),
                    10.3,
                    SOFT,
                    4,
                    2,
                );
            }
        }
        for hour in [0, 6, 12, 18, 23] {
            c.text(
                R(x(hour) - 18., 223., 36., 20.),
                &format!("{hour:02}时"),
                10.3,
                SOFT,
                0,
                1,
            );
        }
        let mut prev = None;
        let mut dot = None;
        for (h, v) in self.series.iter().enumerate() {
            let Some(temp) = v["temperature_2m"].as_f64() else {
                prev = None;
                continue;
            };
            let pct = if !flat {
                ((temp - bottom) / (top - bottom)) as f32
            } else {
                0.5
            };
            let pt = (x(h), 220. - 42. * pct);
            let r = R(pt.0 - step / 2., 171., step, 70.);
            self.hits
                .push(target(r, format!("chart-{h}"), self.idx / 24 * 24 + h));
            if h == selected || r.has(self.point.0, self.point.1) {
                c.fill(R(pt.0 - 5.5, 173., 11., 51.), 5.5, 0x1affffff);
                c.line((pt.0, 176.), (pt.0, 222.), 1., 0x75ffffff);
            }
            let color = 0xff000000
                | ((127 + (128. * pct) as u32) << 16)
                | ((222 - (11. * pct) as u32) << 8)
                | (247 - (119. * pct) as u32);
            if let Some(last) = prev {
                c.line(last, pt, 2.5, color);
            }
            circle(c, pt.0, pt.1, 1.45, color);
            if h == selected {
                dot = Some(pt);
            }
            prev = Some(pt);
        }
        if let Some((a, b)) = dot {
            circle(c, a, b, 7., 0x42ffffff);
            circle(c, a, b, 4.6, WHITE);
            circle(c, a, b, 2.5, 0xff28435c);
        }
    }
    fn table(&mut self) {
        let c = &mut *self.c;
        card(c, R(20., 257., 332., 201.));
        c.fill(R(29., 265., 314., 26.), 13., 0x35b9d9fa);
        let block = self.idx % 24 / 6;
        for (i, title) in ["凌晨", "上午", "下午", "晚上"].iter().enumerate() {
            let first = i * 6;
            let r = R(31. + 77.5 * i as f32, 267., 77.5, 22.);
            let offset = nearest(&self.series[first..first + 6], 0);
            let ink = if i == block {
                c.fill(r, 11., 0xfff4f8ff);
                0xff172b46
            } else if offset.is_some() {
                if r.has(self.point.0, self.point.1) {
                    c.fill(r, 11., 0x25ffffff);
                }
                WHITE
            } else {
                0x87ffffff
            };
            c.text(r, title, 11.8, ink, if i == block { 1 } else { 0 }, 1);
            if let Some(offset) = offset {
                self.hits.push(target(
                    r,
                    format!("period-{i}"),
                    self.idx / 24 * 24 + first + offset,
                ));
            }
        }
        let xs = [53., 94., 131., 172., 221., 269., 318.];
        for (x, label) in xs.into_iter().zip([
            "时间",
            "天气",
            "气温",
            "体感",
            "降水概率",
            "湿度",
            "风速 m/s",
        ]) {
            c.text(R(x - 26., 293., 52., 19.), label, 10.4, SOFT, 0, 1);
        }
        for i in 0..6 {
            let h = block * 6 + i;
            let v = &self.series[h];
            let y = 323. + 24. * i as f32;
            let r = R(27., y - 11.8, 318., 23.6);
            let selected = h == self.idx % 24;
            if v["temperature_2m"].is_number() {
                self.hits
                    .push(target(r, format!("hour-row-{h}"), self.idx / 24 * 24 + h));
                if selected || r.has(self.point.0, self.point.1) {
                    c.fill(r, 9., if selected { 0x37b4e1ff } else { 0x19ffffff });
                }
            }
            icon(
                c,
                xs[1],
                y,
                weather_condition(&v["weather_code"]).1,
                v["is_day"] != 0,
            );
            for (col, label) in [
                (0, format!("{h:02}:00")),
                (2, degrees(&v["temperature_2m"])),
                (3, degrees(&v["apparent_temperature"])),
                (4, percent(&v["rain"])),
                (5, percent(&v["humidity"])),
                (6, decimal(&v["wind"])),
            ] {
                let color = if col == 4 && v["rain"].as_f64().is_some_and(|p| p >= 50.) {
                    0xff91eaff
                } else if selected || col <= 2 {
                    WHITE
                } else {
                    SOFT
                };
                c.text(
                    R(xs[col] - 24., y - 10., 48., 20.),
                    &label,
                    12.1,
                    color,
                    if selected { 5 } else { 4 },
                    1,
                );
            }
        }
    }
}
