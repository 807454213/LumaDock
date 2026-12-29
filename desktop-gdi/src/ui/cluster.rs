//! Activity cells share the top bar surface. No separate overlay or render loop.
use super::*;
impl View {
    pub(super) fn sky_reading(
        &mut self,
        d: &V,
        active: bool,
    ) -> Option<(String, weather::Sky, bool)> {
        let p = &d["prefs"];
        if !active || p["islandWeather"] != true || s(&p["weatherCity"]["name"]).is_empty() {
            return None;
        }
        let now = Instant::now();
        if self
            .island
            .forecast_due
            .is_none_or(|deadline| now >= deadline)
        {
            self.island.forecast_due = Some(now + Duration::from_secs(901));
            self.call("weather-now", V::Null);
        }
        if let Some(deadline) = self.island.forecast_due {
            self.wake(deadline);
        }
        let sky = &self.extra["sky"];
        let t = sky["temperature_2m"].as_f64()?;
        if !(-100.0..=85.0).contains(&t) {
            return None;
        }
        Some((
            format!("{}°", t.round() as i32),
            weather::weather_condition(&sky["weather_code"]).1,
            sky["is_day"] != 0,
        ))
    }
    pub(super) fn wave(&mut self, x: f32, y: f32, m: &V, color: u32) {
        let on = m["playing"] == true && self.fx.enabled;
        for i in 0..6 {
            let strength = if on {
                0.5 + 0.5 * (self.epoch.elapsed().as_secs_f32() * 8. + i as f32 * 1.57).sin()
            } else {
                0.28
            };
            let height = 3. + strength * [6., 11., 14., 9., 12., 6.][i];
            self.canvas.fill(
                R(x + i as f32 * 3.25, y - height / 2., 2.25, height),
                1.15,
                color,
            );
        }
        if on {
            self.later(50)
        }
    }
    pub(super) fn message_cell(&mut self, r: R, alert: &V, fg: u32) {
        if r.2 < 30. {
            return;
        }
        let app = s(&alert["app"]);
        let show = alert["hoverOnly"] != true || self.hot(r);
        let title = if show { s(&alert["title"]) } else { "" };
        let body = if show { s(&alert["body"]) } else { "" };
        let count = alert["count"].as_u64().unwrap_or(1);
        let label = format!("{count} 条消息");
        let mail = !matches!(app, "微信" | "QQ");
        let green = app == "微信";
        let color = if green { 0xff22c66b } else { 0xff3389fb };
        let icon = R(r.0 + 7., r.cy() - 10., 20., 20.);
        let (x, y) = (icon.cx(), icon.cy());
        self.canvas.fill(icon, 6.2, color);
        if mail {
            self.canvas
                .outline(R(x - 6., y - 4., 12., 8.), 1.6, 1.25, WHITE);
            for dx in [-5.5, 5.5] {
                self.canvas.line((x + dx, y - 3.), (x, y + 0.6), 1.2, WHITE);
            }
        } else if green {
            for (a, b) in [(x - 2.1, y - 1.5), (x + 2.6, y + 1.6)] {
                let bubble = R(a - 4.95, b - 4., 9.9, 8.);
                self.canvas.fill(bubble.pad(-0.65), 4.65, color);
                self.canvas.fill(bubble, 4., WHITE);
                for dx in [-1.8, 1.8] {
                    self.canvas
                        .fill(R(a + dx - 0.7, b - 1.4, 1.4, 1.4), 0.7, color);
                }
            }
        } else {
            self.canvas.text(icon, "QQ", 9., WHITE, 1, 1);
        }
        let area = R(r.0 + 34., r.1, r.2 - 41., r.3);
        if title.is_empty() && body.is_empty() {
            let w = super::bar::estimate(app, 13.) + if app.is_ascii() { 12. } else { 7. };
            self.canvas
                .text(R(area.0, area.1, w, area.3), app, 13., fg, 1, 0);
            self.canvas.text(
                R(area.0 + w, area.1, area.2 - w, area.3),
                if count > 1 {
                    &label
                } else if alert["flash"] == true {
                    "有新提醒"
                } else {
                    "有新消息"
                },
                12.,
                motion::tint(fg, 0.76),
                0,
                0,
            );
        } else {
            let heading = if title.is_empty() {
                app.into()
            } else {
                format!("{app}  ·  {title}")
            };
            if body.is_empty() {
                self.canvas.text(area, &heading, 12.5, fg, 1, 0);
            } else {
                self.canvas.text(
                    R(area.0, r.cy() - 14., area.2, 14.),
                    &heading,
                    11.4,
                    fg,
                    1,
                    0,
                );
                self.canvas.text(
                    R(area.0, r.cy() - 0.5, area.2, 14.),
                    body,
                    11.2,
                    motion::tint(fg, 0.79),
                    0,
                    0,
                );
            }
        }
        self.hit(r, "island-message", "open-message", alert["id"].clone());
    }
}
