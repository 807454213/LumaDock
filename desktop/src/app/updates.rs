use super::*;
use crate::{
    platform::shell,
    services::{
        download::{self, Job},
        install,
        releases::{self, Package},
    },
};
use std::{io, sync::Arc};

#[derive(Default)]
pub(super) struct Updates {
    job: Option<Arc<Job>>,
    manual: bool,
    configured: bool,
    committing: bool,
    startup_confirmed: bool,
}
impl App {
    pub(super) fn start_updates(&mut self) {
        self.cancel(Timer::Update);
        if !self.paths.test && self.store.on("autoUpdates") {
            self.schedule(
                Timer::Update,
                if self.updates.configured { 1000 } else { 15000 },
            );
        }
        self.updates.configured = true;
    }
    pub(super) fn confirm_startup(&mut self) {
        let confirm = !self.paths.test;
        #[cfg(feature = "verification")]
        let confirm = confirm || std::env::var_os("LUMA_SWITCH_TEST").is_some();
        // A recreated Dock sends dock-started again. The updater should
        // see exactly one successful handshake per launching process.
        if self.paths.packaged && confirm && !self.updates.startup_confirmed {
            match install::started(&self.paths.root) {
                Ok(()) => self.updates.startup_confirmed = true,
                Err(err) => self.log(err),
            }
        }
    }
    pub(super) fn check_update(&mut self, manual: bool) {
        if self.paths.test
            || self.updates.job.is_some()
            || (!manual && !self.store.on("autoUpdates"))
        {
            return;
        }
        self.updates.manual |= manual;
        if self.ui.updates["checking"] == true {
            return;
        }
        self.cancel(Timer::Update);
        self.ui.updates["checking"] = json!(true);
        self.mark(Role::Settings);
        let root = self.paths.root.clone();
        let packaged = self.paths.packaged;
        self.worker(
            move || {
                releases::latest().map(|mut v| {
                    if let Some(p) = Package::parse(&v).filter(|_| packaged) {
                        v["savedBytes"] = json!(download::saved(&root, &p).unwrap_or(0));
                    }
                    v
                })
            },
            |app, outcome| {
                app.ui.updates["checking"] = json!(false);
                app.mark(Role::Settings);
                let manual = std::mem::take(&mut app.updates.manual);
                if !manual && !app.store.on("autoUpdates") {
                    return;
                }
                app.ui.updates["failed"] = json!(outcome.is_err());
                let current = match outcome {
                    Ok(v) => {
                        let ver = string(&v["version"]).to_owned();
                        app.ui.updates["available"] = if releases::newer(&ver) {
                            v
                        } else {
                            Value::Null
                        };
                        app.tray();
                        let marker = app.paths.profile.join("notified-version.txt");
                        if app.ui.updates["available"].is_object()
                            && fs::read_to_string(&marker).unwrap_or_default().trim() != ver
                        {
                            if !manual {
                                app.shell.tray(
                                    &format!("Luma Dock · 新版本 v{ver}"),
                                    Some((
                                        &format!("Luma Dock v{ver} 已发布"),
                                        "点击查看更新内容和 Windows 免安装版下载选项。",
                                    )),
                                );
                            }
                            if let Err(e) = fs::write(marker, &ver) {
                                app.log(e);
                            }
                        }
                        Some(ver)
                    }
                    Err(e) => {
                        app.log(format!("检查更新失败 {e}"));
                        None
                    }
                };
                if app.store.on("autoUpdates") {
                    app.schedule(
                        Timer::Update,
                        if current.is_none() { 1800000 } else { 21600000 },
                    );
                }
                if manual {
                    if let Err(e) = app.prompt_update(current.as_deref()) {
                        app.report("软件更新", e);
                    }
                }
            },
        );
    }
    pub(super) fn review_update(&mut self, check: bool) -> Result<()> {
        if self.intercept("review-update") {
            return Ok(());
        }
        if self.updates.job.is_some() {
            return self.preferences(None);
        }
        if check || self.ui.updates["available"].is_null() {
            self.check_update(true);
            return Ok(());
        }
        let v = string(&self.ui.updates["available"]["version"]).to_owned();
        self.prompt_update(Some(&v))
    }
    fn prompt_update(&mut self, latest: Option<&str>) -> Result<()> {
        let v = &self.ui.updates["available"];
        let available = latest.is_some() && v.is_object();
        let ver = string(&v["version"]);
        let pkg = Package::parse(v)
            .filter(|p| available && releases::newer(&p.version) && self.paths.packaged);
        let saved = v["savedBytes"].as_u64().unwrap_or(0);
        let (title, detail) = if available {
            let detail = if let Some(p) = &pkg {
                let prefix = if saved > 0 {
                    format!("已下载 {}%，共 ", saved * 100 / p.size)
                } else {
                    "下载 ".into()
                };
                format!(
                    "{prefix}{} MB，校验并解压后自动重启 Luma Dock。你的设置会保留。",
                    p.size.div_ceil(1048576)
                )
            } else {
                "请前往发布页查看免安装版。".into()
            };
            (format!("发现新版本 v{ver}"), detail)
        } else if let Some(ver) = latest {
            ("暂无更新".into(), format!("GitHub 最新正式版为 v{ver}"))
        } else {
            (
                "暂时无法检查更新".into(),
                "请检查网络连接，或稍后重试。".into(),
            )
        };
        let body = format!("当前版本 v{}\n{detail}", releases::VERSION);
        let link = if available {
            format!("{}/tag/v{ver}", releases::PAGE)
        } else {
            releases::PAGE.into()
        };
        let button = pkg.as_ref().map(|_| {
            if saved == 0 {
                "下载并更新"
            } else {
                "继续下载并更新"
            }
        });
        self.shell.modal(true);
        let answer = shell::update_prompt(
            self.shell.hwnd(Role::Settings),
            &title,
            &body,
            button,
            if available {
                "查看更新内容"
            } else {
                "打开发布页"
            },
        );
        self.shell.modal(false);
        if answer == 101 {
            self.external(&link, 0);
        }
        if let Some(p) = pkg.filter(|_| answer == 100) {
            self.preferences(None)?;
            self.begin_transfer(p);
        }
        Ok(())
    }
    fn begin_transfer(&mut self, p: Package) {
        if self.paths.test || !self.paths.packaged || self.updates.job.is_some() {
            return;
        }
        self.cancel(Timer::Update);
        let root = self.paths.root.clone();
        let bytes = self.ui.updates["available"]["savedBytes"]
            .as_u64()
            .unwrap_or(0);
        let job = Arc::new(Job::new(p.size, bytes));
        self.updates.job = Some(job.clone());
        self.transfer_progress();
        self.worker(
            move || {
                let result = install::prepare(&root, &p, &job);
                (result, download::saved(&root, &p).unwrap_or(0))
            },
            |app, (result, saved)| {
                app.ui.updates["available"]["savedBytes"] = json!(saved);
                match result {
                    Ok(work) if app.updates.job.as_ref().is_some_and(|job| !job.cancelled()) => {
                        app.updates.committing = true;
                        app.updates.job.as_ref().unwrap().stage("正在重启", true);
                        app.transfer_progress();
                        app.worker(
                            move || install::waiting(work),
                            |app, result| match result.and_then(install::commit) {
                                Ok(()) => app.closing = true,
                                Err(e) => app.end_transfer(Some(e)),
                            },
                        );
                    }
                    other => app.end_transfer(other.err()),
                }
            },
        );
    }
    pub(super) fn transfer_progress(&mut self) {
        let Some(job) = &self.updates.job else { return };
        let mut p = job.progress();
        if job.cancelled() {
            p["label"] = json!("正在暂停");
        }
        let before = &self.ui.updates["progress"];
        if before["percent"] != p["percent"] && self.shell.windows.contains_key(&Role::Settings) {
            shell::progress(self.shell.hwnd(Role::Settings), p["percent"].as_u64());
        }
        if before != &p {
            self.ui.updates["progress"] = p;
            self.mark(Role::Finder);
            self.mark(Role::Settings);
        }
        self.schedule(Timer::Transfer, 350);
    }
    fn end_transfer(&mut self, err: Option<io::Error>) {
        self.cancel(Timer::Transfer);
        self.updates.committing = false;
        let cancelled = self.updates.job.take().is_some_and(|job| job.cancelled());
        self.ui.updates["progress"] = Value::Null;
        self.mark(Role::Finder);
        self.mark(Role::Settings);
        if self.shell.windows.contains_key(&Role::Settings) {
            shell::progress(self.shell.hwnd(Role::Settings), None);
        }
        if self.store.on("autoUpdates") {
            self.schedule(Timer::Update, 21600000);
        }
        if let Some(e) = err.filter(|_| !cancelled) {
            let reason = match e.kind() {
                io::ErrorKind::PermissionDenied => "请检查软件目录的写入权限。".to_owned(),
                io::ErrorKind::StorageFull => "磁盘空间不足。".to_owned(),
                _ => e.to_string(),
            };
            let hint = if self.ui.updates["available"]["savedBytes"]
                .as_u64()
                .unwrap_or(0)
                > 0
            {
                "已保留下载进度，可在设置中继续下载。"
            } else {
                "当前版本仍可正常使用。"
            };
            self.report("更新未完成", format!("{reason}\n{hint}"));
        }
    }
    pub(super) fn cancel_transfer(&self) {
        if !self.updates.committing {
            if let Some(job) = &self.updates.job {
                job.cancel();
            }
        }
    }
}
