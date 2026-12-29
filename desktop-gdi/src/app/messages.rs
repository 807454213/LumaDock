//! Read-only Windows toast bridge. Neither notification data nor application
//! identifiers are persisted. A shell flash never implies we have message text.
use super::*;
use crate::services::live::{wait, Apartment};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{
            UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
        },
        NotificationKinds, UserNotification,
    },
};

#[derive(Default)]
pub(super) struct Stream {
    stop: Option<mpsc::SyncSender<()>>,
    generation: u64,
    locked: bool,
    visible_since: Arc<AtomicU64>,
    serial: u64,
    recent: Option<(&'static str, Instant, bool)>,
}

const APPS: [&str; 13] = [
    "微信",
    "QQ",
    "Outlook",
    "Foxmail",
    "Thunderbird",
    "邮件",
    "网易邮箱大师",
    "QQ邮箱",
    "飞书",
    "钉钉",
    "企业微信",
    "Teams",
    "Telegram",
];
fn muted(c: &model::Config, app: &str) -> bool {
    c.prefs["alertRules"][app]
        .as_str()
        .map_or_else(|| APPS[8..].contains(&app), |v| v == "off")
}
fn source(raw: &str) -> Option<&'static str> {
    let id = raw.trim().to_ascii_lowercase();
    let file = id.rsplit(['\\', '/']).next()?.trim_end_matches(".exe");
    Some(match file {
        "wechat" | "weixin" | "微信" | "tencent.wechat" | "com.tencent.wechat" => "微信",
        "qq" | "qqnt" | "腾讯qq" | "tencent.qq" => "QQ",
        "outlook" | "olk" | "microsoft outlook" | "microsoft.office.outlook" => "Outlook",
        "feishu" | "飞书" | "lark" | "bytedance.lark" => "飞书",
        "dingtalk" | "钉钉" => "钉钉",
        "wxwork" | "wecom" | "企业微信" => "企业微信",
        "teams" | "ms-teams" | "microsoft teams" => "Teams",
        "telegram" | "telegram desktop" => "Telegram",
        _ if id.starts_with("msteams_") => "Teams",
        "foxmail" => "Foxmail",
        "thunderbird" | "mozilla thunderbird" => "Thunderbird",
        "mail" | "邮件" | "hxoutlook" | "windows 邮件" => "邮件",
        "网易邮箱大师" | "mailmaster" => "网易邮箱大师",
        "qq邮箱" | "qqmail" => "QQ邮箱",
        _ if id.starts_with("microsoft.outlookforwindows_")
            || id.starts_with("microsoft.office.outlook.") =>
        {
            "Outlook"
        }
        _ if id.starts_with("microsoft.windowscommunicationsapps_")
            && id.ends_with("!microsoft.windowslive.mail") =>
        {
            "邮件"
        }
        _ if id.starts_with("tencent.wechat_") || id.starts_with("tencent.weixin_") => "微信",
        _ if id.starts_with("tencent.qq_") => "QQ",
        _ => return None,
    })
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(64)
        .collect::<String>()
        .trim()
        .to_owned()
}
fn lines(toast: &UserNotification) -> Option<(String, String)> {
    let binding = toast
        .Notification()
        .ok()?
        .Visual()
        .ok()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?)
        .ok()?;
    let text = binding.GetTextElements().ok()?;
    let row = |i| {
        text.GetAt(i)
            .and_then(|t| t.Text())
            .map(|s| clean(&s.to_string()))
            .unwrap_or_default()
    };
    Some((row(0), row(1)))
}
fn since_unix(ticks: i64) -> u64 {
    (ticks / 10000).saturating_sub(11644473600000).max(0) as u64
}
fn fresh(created: u64, started: u64, now: u64) -> bool {
    created > started && now.abs_diff(created) < 9000
}

// Use a coalescing signal, never synchronously read toast contents in a COM callback.
// Some unpackaged Windows builds permit snapshots but reject NotificationChanged.
fn listen(
    box_: Mailbox,
    generation: u64,
    rules: Vec<(&'static str, bool)>,
    visible_since: Arc<AtomicU64>,
    rx: mpsc::Receiver<()>,
) -> Result<()> {
    let _apt = Apartment::start()?;
    let listener = Listener::Current()?;
    if listener.GetAccessStatus()? != Access::Allowed {
        return Ok(());
    }
    let (tx, changed) = mpsc::sync_channel(1);
    let token = listener
        .NotificationChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tx.try_send(());
            Ok(())
        }))
        .ok();
    let status = if token.is_some() {
        "已连接 Windows 通知"
    } else {
        "Windows 通知约每 3 秒检查一次"
    };
    box_.post(move |app| app.message_status(generation, status));
    let mut last = (0, 0);
    let mut run = || -> Result<()> {
        loop {
            if token.is_some() {
                loop {
                    if !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                        return Ok(());
                    }
                    match changed.recv_timeout(Duration::from_secs(3)) {
                        Ok(()) => break,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                        _ => (),
                    }
                }
            } else if !matches!(
                rx.recv_timeout(Duration::from_secs(3)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                return Ok(());
            }
            let started = visible_since.load(Ordering::Acquire);
            if started == 0 {
                continue;
            }
            if listener.GetAccessStatus()? != Access::Allowed {
                return Ok(());
            }
            let batch = wait(listener.GetNotificationsAsync(NotificationKinds::Toast)?, 5)?;
            let now = epoch_ms();
            let mut newest = None;
            let mut totals = HashMap::<&str, u32>::new();
            let high = last;
            for toast in batch {
                let (Ok(time), Ok(id)) = (toast.CreationTime(), toast.Id()) else {
                    continue;
                };
                let ms = since_unix(time.UniversalTime);
                if !fresh(ms, started, now) || (ms, id) <= high {
                    continue;
                }
                last = last.max((ms, id));
                let Ok(info) = toast.AppInfo() else { continue };
                let app = info
                    .AppUserModelId()
                    .ok()
                    .and_then(|s| source(&s.to_string()))
                    .or_else(|| {
                        info.DisplayInfo()
                            .and_then(|i| i.DisplayName())
                            .ok()
                            .and_then(|s| source(&s.to_string()))
                    });
                if let Some(app) = app.filter(|app| rules.iter().any(|(key, _)| key == app)) {
                    *totals.entry(app).or_default() += 1;
                    if newest.as_ref().is_none_or(|(at, _, _)| ms >= *at) {
                        newest = Some((ms, app, toast));
                    }
                }
            }
            if let Some((ms, app, toast)) = newest {
                let text = if rules.contains(&(app, true)) {
                    lines(&toast)
                } else {
                    None
                };
                let total = totals[app];
                box_.post(move |a| {
                    if generation == a.messages.generation
                        && started == a.messages.visible_since.load(Ordering::Acquire)
                        && fresh(ms, started, epoch_ms())
                    {
                        a.show_batch(app, text, false, total);
                    }
                });
            }
        }
    };
    let result = run();
    if let Some(t) = token {
        let _ = listener.RemoveNotificationChanged(t);
    }
    result
}
impl App {
    fn message_status(&mut self, generation: u64, label: &'static str) {
        if generation == self.messages.generation {
            self.ui.listener = label;
            self.mark(Role::Settings);
        }
    }
    pub(super) fn message_visibility(&mut self) {
        let since = &self.messages.visible_since;
        if self.messages.locked
            || (self.desktop.tucked && !self.store.on("islandFloat"))
            || self.desktop.foreground.fullscreen
        {
            since.store(0, Ordering::Release);
            self.messages.recent = None;
            self.clear_message();
        } else if since.load(Ordering::Acquire) == 0 {
            since.store(epoch_ms(), Ordering::Release);
        }
    }
    pub(super) fn session_locked(&mut self, locked: bool) {
        self.messages.locked = locked;
        self.message_visibility();
    }
    pub(super) fn sync_messages(&mut self) {
        self.messages.generation += 1;
        self.messages.stop.take();
        self.messages.recent = None;
        self.clear_message();
        self.ui.listener = "";
        if self.paths.test || !self.store.island() || !self.store.on("islandAlerts") {
            return;
        }
        let generation = self.messages.generation;
        self.messages.visible_since = Arc::new(AtomicU64::new(0));
        self.message_visibility();
        let visible_since = self.messages.visible_since.clone();
        let rules = APPS
            .into_iter()
            .filter(|app| !muted(&self.store, app))
            .map(|app| {
                (
                    app,
                    self.store.on("islandPreview") && self.store.prefs["alertRules"][app] != "name",
                )
            })
            .collect();
        let mailbox = self.mailbox.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.messages.stop = Some(tx);
        self.worker(
            move || {
                let _ = listen(mailbox, generation, rules, visible_since, rx);
            },
            move |a, _| a.message_status(generation, "系统通知不可用，仅显示应用闪烁提醒"),
        );
    }
    pub(super) fn clear_message(&mut self) {
        self.cancel(Timer::ClearMessage);
        if self.ui.message.take().is_object() {
            self.mark(Role::Finder);
        }
    }
    pub(super) fn flash_message(&mut self, hwnd: &Value) {
        if self.paths.test || !self.store.on("islandAlerts") {
            return;
        }
        if let Some(app) = self
            .desktop
            .windows
            .iter()
            .find(|w| w["hwnd"] == *hwnd)
            .and_then(|w| source(string(&w["path"])))
        {
            self.show_message(app, None, true);
        }
    }
    pub(super) fn show_message(
        &mut self,
        app: &'static str,
        text: Option<(String, String)>,
        flash: bool,
    ) {
        self.show_batch(app, text, flash, 1);
    }
    fn show_batch(
        &mut self,
        app: &'static str,
        text: Option<(String, String)>,
        flash: bool,
        total: u32,
    ) {
        use chrono::Timelike;
        if !self.store.island()
            || self.plus.focus
            || self.store.on("quietAlerts")
            || muted(&self.store, app)
            || (self.store.on("quietHours") && !(8..22).contains(&chrono::Local::now().hour()))
            || !self.store.on("islandAlerts")
            || self.messages.locked
            || (self.desktop.tucked && !self.store.on("islandFloat"))
            || self.desktop.foreground.fullscreen
            || self.closing
        {
            return;
        }
        if let Some((prev, time, was_flash)) = self.messages.recent {
            if app == prev && time.elapsed() < Duration::from_secs(6) && flash {
                return;
            }
            if app == prev
                && was_flash
                && self.ui.message.is_null()
                && time.elapsed() < Duration::from_secs(5)
            {
                return;
            }
        }
        let count = if self.ui.message["app"] == app && self.ui.message["flash"] != true {
            self.ui.message["count"].as_u64().unwrap_or(1) + total as u64
        } else {
            total as u64
        };
        self.messages.recent = Some((app, Instant::now(), flash));
        self.messages.serial += 1;
        let (title, body) = text
            .filter(|_| self.store.on("islandPreview"))
            .unwrap_or_default();
        self.ui.message = json!({"id":self.messages.serial,"app":app,"title":title,"body":body,"flash":flash,"count":count});
        self.mark(Role::Finder);
        self.schedule(Timer::ClearMessage, 5200);
    }
    pub(super) fn alert_rules(&mut self) -> Result<()> {
        use crate::platform::shell::Row;
        let rows = APPS
            .iter()
            .enumerate()
            .map(|(i, &app)| {
                let rule = if muted(&self.store, app) {
                    0
                } else if self.store.prefs["alertRules"][app] == "name" {
                    1
                } else {
                    2
                };
                Row::Sub(
                    app.into(),
                    ["关闭", "仅应用名", "跟随摘要开关"]
                        .iter()
                        .enumerate()
                        .map(|(j, t)| {
                            Row::Entry((i * 3 + j + 1) as u32, (*t).into(), j == rule, true)
                        })
                        .collect(),
                )
            })
            .collect::<Vec<_>>();
        if let i @ 1..=39 = self.plus_popup(&rows)? {
            let at = (i - 1) as usize;
            self.store.set(|c| {
                if !c.prefs["alertRules"].is_object() {
                    c.prefs["alertRules"] = json!({});
                }
                c.prefs["alertRules"][APPS[at / 3]] = json!(["off", "name", "auto"][at % 3]);
            })?;
            self.sync_messages();
        }
        Ok(())
    }
    pub(super) fn open_message(&mut self, id: Option<u64>) -> Result<()> {
        if id.is_none() || self.ui.message["id"].as_u64() != id {
            return Ok(());
        }
        if self.ui.message["demo"] == true {
            self.clear_message();
            return Ok(());
        }
        let app = string(&self.ui.message["app"]);
        let hwnd = self
            .desktop
            .windows
            .iter()
            .find(|w| source(string(&w["path"])) == Some(app))
            .map(|w| w["hwnd"].clone());
        self.clear_message();
        if let Some(hwnd) = hwnd {
            self.close_panel();
            if string(&hwnd).parse::<usize>().ok()
                != Some(unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow()
                } as usize)
            {
                self.toggle(&hwnd);
            }
            Ok(())
        } else {
            self.system("notifications")
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_sources_and_redaction() {
        for (key, app) in [
            ("C:\\Apps\\Weixin.exe", "微信"),
            ("QQ.exe", "QQ"),
            ("Microsoft.OutlookForWindows_x!app", "Outlook"),
            ("邮件", "邮件"),
        ] {
            assert_eq!(source(key), Some(app));
        }
        for other in [
            "QQ Game",
            "C:\\WeChat\\other.exe",
            "chrome.exe",
            "notmail",
            "TIMMusic",
        ] {
            assert_eq!(source(other), None);
        }
        assert_eq!(clean(" a\r\nb\u{202e}c "), "abc");
        assert_eq!(clean(&"语".repeat(100)).chars().count(), 64);
    }
    #[test]
    fn skip_history_and_resume_backlog() {
        assert_eq!(since_unix(116444736123450000), 12345);
        assert!(!fresh(2000, 2000, 2005));
        assert!(!fresh(2100, 2000, 30000));
        assert!(fresh(2100, 2000, 5100));
    }
}
