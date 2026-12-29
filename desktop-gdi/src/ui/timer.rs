use super::*;
use crate::model::countdown::{clock, now_ms, Countdown, Phase};

impl View {
    // Paint from the same monotonic deadline on both surfaces. A sleeping panel
    // needs no updates, and re-opening it cannot restart the interval.
    pub(super) fn timer_display(&mut self, d: &V) -> (Countdown, u64) {
        let timer: Countdown = serde_json::from_value(d["timer"].clone()).unwrap_or_default();
        let left = timer.left(now_ms());
        if matches!(timer.phase, Phase::Running(_)) && left > 0 {
            self.later((left - 1) % 1000 + 1);
        }
        (timer, left)
    }

    pub(super) fn timer_page(&mut self, d: &V, y: f32) -> f32 {
        let (timer, left) = self.timer_display(d);
        let cx = self.w * 0.5;
        let card = R(23., y, self.w - 46., 133.);
        let joined = d["island"] == true;
        if !joined || !timer.active() {
            self.canvas.inset(card, 18., false);
        }
        let accent = if joined {
            0xffffaf36
        } else {
            self.canvas.tone(0xff1264d9, 0xff8dcaff)
        };
        let (key, title) = if !timer.active() {
            for (x, unit, value, minus, plus) in [
                (cx - 74., "分钟", timer.seconds / 60, "min-", "min+"),
                (cx + 74., "秒", timer.seconds % 60, "sec-", "sec+"),
            ] {
                self.canvas
                    .text(R(x - 35., y + 8., 70., 20.), unit, 12., MUTED, 0, 1);
                self.canvas.text(
                    R(x - 36., y + 25., 72., 50.),
                    &format!("{value:02}"),
                    35.,
                    INK,
                    5,
                    1,
                );
                for (dx, id, symbol) in [(-48., minus, "−"), (48., plus, "+")] {
                    let r = R(x + dx - 18., y + 32., 36., 36.);
                    self.canvas.fill(
                        r.pad(4.),
                        14.,
                        if self.hot(r) { 0x30588ffa } else { 0x18608acc },
                    );
                    self.canvas.text(r, symbol, 19., accent, 1, 1);
                    self.hit(r, id, "countdown", json!(id));
                }
            }
            self.canvas
                .text(R(cx - 9., y + 25., 18., 48.), ":", 25., MUTED, 1, 1);
            let group = R(card.0 + 12., y + 87., card.2 - 24., 34.);
            self.segments(group);
            for (i, mins) in [1, 5, 15, 25].iter().enumerate() {
                let w = group.2 * 0.25;
                self.button(
                    R(group.0 + i as f32 * w, group.1, w, group.3),
                    &format!("preset-{mins}"),
                    &format!("{mins} 分"),
                    "countdown",
                    json!(mins.to_string()),
                    Button::Segment(timer.seconds == mins * 60),
                );
            }
            ("start", "开始计时")
        } else {
            let (key, title, status, icon) = match timer.phase {
                Phase::Finished => ("start", "再来一次", "时间到", "timer"),
                Phase::Paused(_) => ("resume", "继续", "已暂停", "pause"),
                _ => ("pause", "暂停", "剩余时间", "timer"),
            };
            let ring = R(cx - 117., y + 30., 72., 72.);
            self.canvas.arc(
                ring,
                -90.,
                360.,
                5.,
                if joined { 0x36f5ac34 } else { 0x29618cd1 },
            );
            let progress = left as f32 / (timer.seconds * 1000) as f32;
            self.canvas.arc(
                ring,
                -90.,
                if left == 0 { 360. } else { 360. * progress },
                5.,
                accent,
            );
            self.icon(ring, icon, 28., accent);
            self.canvas
                .text(R(cx - 17., y + 29., 155., 23.), status, 13., accent, 1, 0);
            self.canvas.text(
                R(cx - 19., y + 48., 160., 56.),
                &clock(left),
                40.,
                INK,
                5,
                0,
            );
            (key, title)
        };
        let finished = timer.phase == Phase::Finished;
        let extend = timer.can_extend(now_ms());
        if joined && timer.active() {
            let count = if extend { 3. } else { 2. };
            let w = (self.w - 54. - 8. * (count - 1.)) / count;
            for (index, (id, text)) in [
                (key, title),
                ("reset", if finished { "完成" } else { "取消" }),
                ("extend", "+1 分钟"),
            ]
            .iter()
            .take(count as usize)
            .enumerate()
            {
                let r = R(27. + index as f32 * (w + 8.), y + 140., w, 39.);
                let tap = self.tap_factor(id);
                let hot = self.hot(r);
                let bg = match (index == 0, hot) {
                    (true, true) => 0xff63410f,
                    (true, false) => 0xff382305,
                    (false, true) => 0xff303135,
                    _ => 0xff1b1c1f,
                };
                self.canvas.fill(r.zoom(tap), 19.5, bg);
                self.canvas.text(
                    r,
                    text,
                    14.,
                    if index == 0 { 0xffffc670 } else { WHITE },
                    1,
                    1,
                );
                self.hit(r, id, "countdown", json!(id));
            }
            return y + 185.;
        }
        let x = if extend {
            cx + 91.
        } else if timer.active() {
            cx + 48.
        } else {
            cx
        };
        if extend {
            self.button(
                R(cx - 55., y + 144., 86., 38.),
                "extend",
                "+1 分钟",
                "countdown",
                json!("extend"),
                Button::Neutral,
            );
        }
        if timer.active() {
            self.button(
                R(
                    if extend { cx - 139. } else { cx - 101. },
                    y + 144.,
                    if extend { 78. } else { 88. },
                    38.,
                ),
                "reset",
                if finished { "完成" } else { "取消" },
                "countdown",
                json!("reset"),
                Button::Neutral,
            );
        }
        let width = if extend { 100. } else { 110. };
        let r = R(x - width / 2., y + 145., width, 36.);
        let tap = self.tap_factor(key);
        self.canvas.fill(
            r.zoom(tap),
            18.,
            if joined {
                if self.hot(r) {
                    0xff684309
                } else {
                    0xff40290a
                }
            } else if self.hot(r) {
                0xff095bd5
            } else {
                0xff146bf1
            },
        );
        self.canvas
            .text(r, title, 14., if joined { 0xffffc567 } else { WHITE }, 1, 1);
        self.hit(r, key, "countdown", json!(key));
        y + 185.
    }
}
