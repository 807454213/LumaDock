use super::*;
use crate::model::reminders::{quick_times, relative};
use chrono::{Local, NaiveDate};

impl View {
    pub(super) fn open_reminders(&mut self, day: &str, alerts: &V) {
        let now = Local::now();
        let selected = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap_or(now.date_naive());
        let default = quick_times(selected, now.naive_local())
            .into_iter()
            .next()
            .unwrap_or_default();
        self.extra["reminderScroll"] = json!(self.scroll);
        self.scroll = 0.;
        self.extra["reminderDay"] = json!(day);
        self.extra["reminderAlerts"] = alerts.clone();
        self.extra["draftTitle"] = json!("");
        self.extra["draftTime"] = json!("");
        self.extra["suggestion"] = V::String(default);
        self.extra["reminderError"] = V::Null;
        self.edit.clear();
        self.buffer.clear();
        self.dirty = true;
    }

    pub(super) fn save_draft(&mut self) {
        if matches!(self.edit.as_str(), "draftTitle" | "draftTime") {
            let value = self.field();
            self.extra[&self.edit] = json!(value);
        }
    }

    pub(super) fn submit_reminder(&mut self) {
        self.save_draft();
        let time = label(&self.extra["draftTime"], s(&self.extra["suggestion"]));
        self.call("calendar-reminder",json!({"action":"add","day":self.extra["reminderDay"],"title":self.extra["draftTitle"],"time":time}));
    }

    pub(super) fn reminder_result(&mut self, a: &V) {
        if !self.extra["reminderDay"].is_string() {
            return;
        }
        if a == true {
            self.edit.clear();
            self.buffer.clear();
            self.extra["draftTitle"] = json!("");
            self.extra["draftTime"] = json!("");
            self.extra["reminderError"] = V::Null;
            self.scroll = 0.;
        } else if a == "removed" {
            self.extra["reminderError"] = V::Null;
        } else {
            self.extra["reminderError"] = a.clone();
        }
        self.dirty = true;
    }

    pub(super) fn reminder_page(&mut self, d: &V, mut y: f32) -> f32 {
        let w = self.w;
        let now = Local::now();
        self.later(60_002 - now.timestamp_millis().rem_euclid(60000) as u64);
        let today = now.date_naive();
        let day = s(&self.extra["reminderDay"]).to_owned();
        let date = NaiveDate::parse_from_str(&day, "%Y-%m-%d").unwrap_or(today);
        let accent = self.canvas.tone(0xff1161d6, 0xff8dcaff);
        let alerts = self.extra["reminderAlerts"].take();
        if !list(&alerts).is_empty() {
            y = self.reminder_list(y, "到点提醒", list(&alerts).iter(), false);
        }
        self.extra["reminderAlerts"] = alerts;
        let presets = quick_times(date, now.naive_local());
        let card = R(21., y, w - 42., if presets.is_empty() { 86. } else { 210. });
        self.canvas.inset(card, 18., false);
        self.icon(R(33., y + 11., 25., 25.), "desktop", 18., accent);
        self.canvas.text(
            R(62., y + 10., w - 178., 27.),
            &date.format("%Y 年 %-m 月 %-d 日").to_string(),
            15.,
            INK,
            1,
            0,
        );
        self.canvas.text(
            R(w - 120., y + 10., 82., 27.),
            &relative(date, today),
            12.,
            accent,
            1,
            2,
        );
        if presets.is_empty() {
            self.canvas.text(
                R(39., y + 42., w - 78., 26.),
                if date < today {
                    "日期已过，请返回选择今天或未来的日期"
                } else {
                    "今天已没有可选时间，请返回选择明天"
                },
                12.,
                MUTED,
                0,
                0,
            );
        } else {
            let title = s(&self.extra["draftTitle"]).to_owned();
            let placeholder = s(&self.extra["suggestion"]).to_owned();
            let time = s(&self.extra["draftTime"]).to_owned();
            self.entry(
                R(36., y + 48., w - 72., 36.),
                "draftTitle",
                "提醒我做什么？",
                &title,
            );
            self.entry(R(36., y + 96., 80., 34.), "draftTime", &placeholder, &time);
            let bw = (w - 157.) / presets.len() as f32 - 6.;
            for (i, preset) in presets.iter().enumerate() {
                self.button(
                    R(127. + i as f32 * (bw + 6.), y + 96., bw, 34.),
                    &format!("time-{i}"),
                    preset,
                    "reminder-time",
                    json!(preset),
                    Button::Neutral,
                );
            }
            let err = s(&self.extra["reminderError"]);
            self.canvas.text(
                R(37., y + 132., w - 74., 24.),
                if err.is_empty() {
                    "本地时间 · 24 小时制"
                } else {
                    err
                },
                11.5,
                if err.is_empty() {
                    MUTED
                } else {
                    self.canvas.tone(0xffb8233d, 0xffffacb2)
                },
                0,
                0,
            );
            let r = R(36., y + 161., w - 72., 34.);
            self.canvas
                .fill(r, 13., if self.hot(r) { 0xff085cd3 } else { 0xff146bf1 });
            self.canvas.text(r, "添加提醒", 13., WHITE, 1, 1);
            self.hit(r, "reminder-save", "reminder-save", V::Null);
        }
        y += card.3 + 10.;
        let rows = list(&d["reminders"]);
        if rows.is_empty() {
            self.icon(R(w * 0.5 - 19., y + 30., 38., 38.), "calendar", 28., MUTED);
            self.canvas.text(
                R(24., y + 74., w - 48., 24.),
                "暂无待办提醒",
                13.,
                MUTED,
                0,
                1,
            );
            return y + 105.;
        }
        y = self.reminder_list(y, "当天提醒", rows.iter().filter(|r| r["day"] == day), true);
        self.reminder_list(y, "其他日期", rows.iter().filter(|r| r["day"] != day), true)
    }

    fn reminder_list<'a>(
        &mut self,
        mut y: f32,
        caption: &str,
        rows: impl Iterator<Item = &'a V>,
        pending: bool,
    ) -> f32 {
        let mut rows = rows.peekable();
        if rows.peek().is_none() {
            return y;
        }
        let w = self.w;
        self.canvas
            .text(R(28., y, w - 56., 27.), caption, 12., MUTED, 1, 0);
        y += 29.;
        for (i, row) in rows.enumerate() {
            let title = s(&row["title"]);
            let cap = ((w - 167.) / 14.).max(8.) as usize;
            let lines = title.chars().count().div_ceil(cap).max(1);
            let h = 58. + (lines - 1) as f32 * 19.;
            if y + h >= 46. && y < self.h {
                self.canvas.inset(R(21., y, w - 42., h), 14., false);
                self.canvas
                    .text(R(35., y, 56., h), s(&row["time"]), 16., BLUE, 5, 0);
                let mut chars = title.chars();
                for line in 0..lines {
                    self.canvas.text(
                        R(97., y + 7. + line as f32 * 19., w - 162., 21.),
                        &chars.by_ref().take(cap).collect::<String>(),
                        13.,
                        INK,
                        1,
                        0,
                    );
                }
                self.canvas.text(
                    R(97., y + h - 28., w - 162., 20.),
                    s(&row["day"]),
                    11.5,
                    MUTED,
                    0,
                    0,
                );
                if pending {
                    let r = R(w - 62., y + h * 0.5 - 16., 32., 32.);
                    let id = format!("remove-{caption}-{i}");
                    self.round_icon(r, &id, "close", 12.);
                    self.hit(
                        r,
                        &id,
                        "calendar-reminder",
                        json!({"action":"remove","at":row["at"],"title":title}),
                    );
                }
            }
            y += h + 7.;
        }
        y
    }
}
