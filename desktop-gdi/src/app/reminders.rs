use super::*;
use model::reminders::Reminder;

impl App {
    pub(super) fn edit_reminder(&mut self, arg: &Value) -> Value {
        let now = epoch_ms() as i64;
        let mut list = self.store.calendar_reminders.clone();
        match string(&arg["action"]) {
            "add" => {
                if list.len() >= 128 {
                    return json!("最多保存 128 条提醒");
                }
                let r = match Reminder::new(
                    string(&arg["day"]),
                    string(&arg["time"]),
                    string(&arg["title"]),
                    now,
                ) {
                    Ok(r) => r,
                    Err(e) => return json!(e),
                };
                if list.contains(&r) {
                    return json!("这条提醒已添加");
                }
                list.push(r);
                list.sort_by_key(|r| r.at);
            }
            "remove" => {
                let Some(i) = list
                    .iter()
                    .position(|r| arg["at"].as_i64() == Some(r.at) && arg["title"] == r.title)
                else {
                    return json!("提醒已不存在");
                };
                list.remove(i);
            }
            _ => return json!("操作无效"),
        }
        if self.store.set(|c| c.calendar_reminders = list).is_err() {
            return json!("保存失败，请重试");
        }
        self.mark(Role::Quick);
        self.check_reminders(now);
        if arg["action"] == "remove" {
            json!("removed")
        } else {
            json!(true)
        }
    }

    // Arm one deadline for the next appointment. No polling and no separate worker.
    pub(super) fn check_reminders(&mut self, now: i64) {
        self.cancel(Timer::Reminders);
        let due: Vec<_> = self
            .store
            .calendar_reminders
            .iter()
            .filter(|r| r.at <= now)
            .map(Reminder::view)
            .collect();
        if !due.is_empty() {
            // Commit removal first so repeated resume/clock-change messages don't ring again.
            if let Err(e) = self
                .store
                .set(|c| c.calendar_reminders.retain(|r| r.at > now))
            {
                self.log(e);
                self.schedule(Timer::Reminders, 60000);
                return;
            }
            if !self.intercept("reminder-chime") {
                if !platform::shell::timer_chime() {
                    self.log("Calendar chime playback unavailable");
                }
                if !self.store.island()
                    || self.desktop.tucked
                    || !self.shell.windows.contains_key(&Role::Finder)
                {
                    let body = due
                        .iter()
                        .take(3)
                        .map(|r| format!("{}  {}", string(&r["time"]), string(&r["title"])))
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.shell.tray("Luma Dock", Some(("日历提醒", &body)));
                }
            }
            self.ui.reminder_alert = due;
            self.schedule(Timer::ClearAlert, 15000);
            self.mark(Role::Finder);
            if self.ui.is(Mode::Calendar) {
                self.mark(Role::Quick);
            }
        }
        if let Some(at) = self.store.calendar_reminders.iter().map(|r| r.at).min() {
            self.schedule(
                Timer::Reminders,
                at.saturating_sub(now).clamp(1, 86_400_000) as u64,
            );
        }
    }
}
