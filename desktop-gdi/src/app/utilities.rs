use super::*;
use crate::platform::shell;
use std::path::Path;

impl App {
    pub(super) fn countdown(&mut self, action: &str) {
        use model::countdown::{now_ms, Phase};
        let now = now_ms();
        let changed = self.ui.timer.apply(action, now);
        if !changed && action != "tick" {
            return;
        }
        if action == "reset" || self.ui.timer.phase == Phase::Finished {
            self.plus.focus = false;
        }
        self.cancel(Timer::Countdown);
        if let Phase::Running(end) = self.ui.timer.phase {
            self.schedule(Timer::Countdown, end.saturating_sub(now));
        }
        if !changed {
            return;
        }
        if self.ui.is(Mode::Timer) && matches!(action, "start" | "resume") {
            self.close_panel();
        } else if self.ui.is(Mode::Timer) {
            self.mark(Role::Quick);
        }
        self.mark(Role::Finder);
        // Only a transition into Finished reaches here. Further ticks, repainting
        // the island and reopening the panel must never replay the alert.
        if self.ui.timer.phase == Phase::Finished {
            if !self.intercept("timer-chime") && !shell::timer_chime() {
                self.log("Timer chime playback unavailable");
            }
            if !self.store.island() && !self.ui.is(Mode::Timer) {
                self.info("计时器", "倒计时结束。");
            }
        }
    }
    fn set_deadline(&mut self, at: u64) {
        self.cancel(Timer::Power);
        self.ui.deadline = at;
        if at != 0 {
            self.schedule(Timer::Power, at.saturating_sub(epoch_ms()));
        }
        self.mark(Role::Finder);
        if self.ui.is(Mode::Power) {
            self.mark(Role::Quick);
        }
    }
    pub(super) fn deadline(&mut self, resumed: bool) {
        let at = self.ui.deadline;
        if at == 0 {
            return;
        }
        let now = epoch_ms();
        if at > now {
            self.schedule(Timer::Power, at - now);
            return;
        }
        self.set_deadline(0);
        if resumed || now - at > 60000 {
            self.info("定时关机", "电脑已错过计划时间，已取消本次关机。");
        } else {
            self.dispatch_power("shutdown", None);
        }
    }
    fn power_result(&mut self, req: Option<Reply>, ok: bool) {
        if let Some(r) = req {
            self.reply(r, ok);
            if ok && self.live(r) && !self.paths.test {
                self.close_panel();
            }
        }
        if !ok {
            self.report("快捷电源菜单", "Windows 未能执行本次电源操作。");
        }
    }
    fn dispatch_power(&mut self, action: &str, req: Option<Reply>) {
        if self.intercept(format!("power:{action}")) {
            self.power_result(req, true);
            return;
        }
        if action == "lock" {
            self.win_cmd("lock", move |app, v| app.power_result(req, v == true));
            return;
        }
        if action == "sleep" {
            self.worker(
                || unsafe {
                    windows_sys::Win32::System::Power::SetSuspendState(false, false, false)
                },
                move |app, ok| app.power_result(req, ok),
            );
            return;
        }
        let (exe, args) = match action {
            "shutdown" => (shell::system32("shutdown.exe"), vec!["/s", "/t", "0"]),
            "restart" => (shell::system32("shutdown.exe"), vec!["/r", "/t", "0"]),
            _ => {
                self.power_result(req, false);
                return;
            }
        };
        self.worker(
            move || shell::run(&exe, &args),
            move |app, ok| app.power_result(req, ok),
        );
    }
    pub(super) fn power(&mut self, req: Reply, v: &Value) {
        let key = string(&v["action"]);
        match key {
            "cancel" => self.set_deadline(0),
            "schedule" => {
                let Some(n) = v["minutes"].as_u64().filter(|n| (1..=1440).contains(n)) else {
                    self.reply(req, false);
                    return;
                };
                if !self.confirm("定时关机",&format!("确定在 {n} 分钟后关机吗？请提前保存文件，退出或更新 Luma Dock 会取消计时。")){
                    self.reply(req,false);return
                }
                self.set_deadline(epoch_ms() + n * 60000);
            }
            "shutdown" | "restart" | "lock" | "sleep" => {
                if matches!(key, "shutdown" | "restart") {
                    let label = if key == "shutdown" {
                        "关机"
                    } else {
                        "重启"
                    };
                    if !self.confirm(
                        "快捷电源菜单",
                        &format!("确定要{label}吗？请先保存正在编辑的文件。"),
                    ) {
                        self.reply(req, false);
                        return;
                    }
                }
                self.dispatch_power(key, Some(req));
                return;
            }
            _ => {
                self.reply(req, false);
                return;
            }
        }
        self.reply(req, true);
    }
    pub(super) fn trash(&mut self, req: Reply, key: &str, files: Vec<String>) {
        if key == "info" {
            self.win_cmd("trash-info", move |app, v| app.reply(req, v));
            return;
        }
        if key == "open" {
            self.external("shell:RecycleBinFolder", 0);
            self.reply(req, true);
            return;
        }
        if self.actions.recycling {
            self.reply(req, false);
            return;
        }
        let files = model::merge(&[], &files, 1024);
        let empty = key == "empty";
        let ok = if empty {
            self.confirm(
                "清空回收站？",
                "这将永久删除回收站里的所有项目，无法撤销。确定清空吗？",
            )
        } else if key == "drop"
            && !files.is_empty()
            && !files.iter().any(|s| Path::new(s).parent().is_none())
        {
            let text = files.iter().take(3).cloned().collect::<Vec<_>>().join("\n");
            self.confirm(
                "移入回收站",
                &format!(
                    "将 {} 个项目移入回收站？\n{text}{}",
                    files.len(),
                    if files.len() > 3 { "\n…" } else { "" }
                ),
            )
        } else {
            false
        };
        if !ok || self.intercept(format!("trash:{key}")) {
            self.reply(req, ok);
            return;
        }
        self.actions.recycling = true;
        self.worker(
            move || {
                if empty {
                    shell::empty_trash()
                } else {
                    shell::recycle(&files).is_ok()
                }
            },
            move |app, done| {
                app.actions.recycling = false;
                app.reply(req, done);
                if !done {
                    app.report("回收站", "未能完成回收站操作，请在系统回收站中检查。");
                }
            },
        );
    }
}
