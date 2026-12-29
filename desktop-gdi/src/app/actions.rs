//! Launch, activate and manage previously indexed applications. Native menus
//! refer to local action objects, never to executable strings supplied by JS.
use super::*;
use crate::platform::{
    shell::{self, Pick, Row},
    startup,
};
use pins::Pin;
use std::path::Path;
#[derive(Default)]
pub(super) struct Actions {
    pub dragging: bool,
    pub recycling: bool,
    pub events: Vec<String>,
}
enum Action {
    Tools,
    Scenes,
    Preferences,
    Latest,
    Check,
    Add,
    Hide,
    Bar,
    Quit,
    OpenGroup,
    Dissolve,
    Extract,
    Launch,
    Toggle(Value),
    Combine(String),
    Pin,
    Unpin,
}
impl App {
    pub(super) fn intercept(&mut self, name: impl Into<String>) -> bool {
        if !self.paths.test {
            return false;
        }
        self.actions.events.push(name.into());
        true
    }
    pub(super) fn info(&self, title: &str, detail: &str) {
        if !self.paths.test {
            self.shell.modal(true);
            shell::info(self.shell.hwnd(Role::Quick), title, detail);
            self.shell.modal(false);
        }
    }
    pub(super) fn confirm(&self, title: &str, detail: &str) -> bool {
        if self.paths.test {
            return true;
        }
        self.shell.modal(true);
        let ok = shell::confirm(self.shell.hwnd(Role::Quick), title, detail);
        self.shell.modal(false);
        ok
    }
    pub(super) fn pick(&self, title: &str, kind: Pick) -> Result<Vec<String>> {
        if self.paths.test {
            return Ok(vec![]);
        }
        let parent = if self.ui.panel.is_some() {
            Role::Quick
        } else if self.shell.windows.contains_key(&Role::Settings) {
            Role::Settings
        } else {
            Role::Dock
        };
        self.shell.modal(true);
        let result = shell::pick(self.shell.hwnd(parent), title, kind);
        self.shell.modal(false);
        result
    }
    pub(super) fn init_startup(&mut self) {
        if self.paths.packaged {
            startup::migrate(&self.paths.root.join("LumaDock.exe"));
            self.check_startup();
        }
    }
    pub(super) fn check_startup(&mut self) {
        if !self.paths.packaged || self.paths.test {
            return;
        }
        let on = startup::enabled(&self.paths.root.join("LumaDock.exe"));
        if on != self.store.on("autoStart") {
            self.ui.login_revision += 1;
            self.save(|c| c.prefs["autoStart"] = json!(on));
            self.mark(Role::Settings);
        }
    }
    pub(super) fn set_startup(&mut self, on: bool) -> bool {
        if self.paths.test {
            return on;
        }
        if self.paths.packaged && startup::set(&self.paths.root.join("LumaDock.exe"), on) {
            return on;
        }
        self.ui.login_revision += 1;
        self.info(
            "开机启动",
            "未能更改开机启动，请在便携版中重试并检查 Windows 启动应用权限。",
        );
        self.store.on("autoStart")
    }
    pub(super) fn tray(&mut self) {
        let tip = if let Some(ver) = self.ui.updates["available"]["version"].as_str() {
            format!("Luma Dock · Rust · 新版本 v{ver}")
        } else {
            format!("Luma Dock v{} · Rust", env!("CARGO_PKG_VERSION"))
        };
        if self.paths.test {
            return;
        }
        // Explorer may broadcast TaskbarCreated before the notification area
        // accepts icons. One timer, cancelled on success, no steady polling.
        self.cancel(Timer::RestoreTray);
        if self.shell.tray(&tip, None) {
            self.tray_attempts = 0;
        } else if self.tray_attempts < 6 {
            self.schedule(Timer::RestoreTray, 500 << self.tray_attempts);
            self.tray_attempts += 1;
        }
    }
    fn store_pins(&mut self, next: Vec<Pin>) -> bool {
        if self.save(|c| c.pins = next) {
            self.rebuild();
            return true;
        }
        false
    }
    pub(super) fn edit_pins(
        &mut self,
        action: &str,
        source: &str,
        target: &str,
        name: &str,
    ) -> bool {
        pins::edit(&self.store.pins, action, source, target, name)
            .is_some_and(|next| self.store_pins(next))
    }
    pub(super) fn pin(&mut self, files: Vec<String>) {
        self.pin_into(files, None);
    }
    pub(super) fn pin_into(&mut self, files: Vec<String>, join: Option<String>) {
        if files.is_empty() {
            return;
        }
        self.worker(
            move || {
                let _sta = platform::Apartment::worker().ok();
                let mut pins = vec![];
                for path in model::merge(&[], &files, 1024) {
                    let p = Path::new(&path);
                    let Ok(info) = p.metadata() else { continue };
                    if !info.is_file() && !info.is_dir() {
                        continue;
                    }
                    // The original shell item is the launch path. Links to
                    // packaged apps need not have a filesystem target.
                    let mut pin = Pin::new(path.clone());
                    if info.is_file()
                        && p.extension().is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
                    {
                        if let Some(target) = shell::target(&path).filter(|t| !t.is_empty()) {
                            pin.extra.insert("target".into(), json!(target));
                        }
                    }
                    pins.push(pin);
                }
                pins
            },
            move |app, items| {
                if items.is_empty() {
                    app.info(
                        "固定到 Dock",
                        "找不到可用的文件或快捷方式，请检查原始位置。",
                    );
                    return;
                }
                let Some((next, full)) = pins::dropped(&app.store.pins, items, join.as_deref())
                else {
                    app.info("固定到 Dock", "目标已变更，请重新拖放。");
                    return;
                };
                if next != app.store.pins {
                    app.store_pins(next);
                }
                if full {
                    app.info("固定入口", "已达到 24 个固定入口，请先移除不常用的应用。");
                }
            },
        );
    }
    pub(super) fn add_pin(&mut self) -> Result<()> {
        let files = self.pick("固定到 Luma Dock", Pick::Programs)?;
        if !files.is_empty() {
            self.pin(files);
        }
        Ok(())
    }
    fn action_screen(&self) -> &Monitor {
        self.screens
            .others
            .iter()
            .find(|m| self.screens.origin == Some(m.window.source))
            .map_or(&self.desktop.screen, |m| &m.monitor)
    }
    fn dock_x(&self) -> f64 {
        if self.screens.origin.is_some() {
            let m = self.action_screen();
            return (platform::cursor().0 - m.bounds.x) / m.scale;
        }
        if self.paths.test {
            self.bar().width / 2.
        } else {
            self.pointer().0 - self.bar().x
        }
    }
    pub(super) fn activate(&mut self, path: &str, group: bool) -> Result<()> {
        let Some(item) = self.ui.item(path) else {
            return Ok(());
        };
        if group
            && item["groupId"].as_str() != self.ui.panel.as_ref().and_then(|p| p.group.as_deref())
        {
            return Ok(());
        }
        if item["members"].is_array() {
            return self.open_panel(
                Mode::Group,
                self.dock_x(),
                panel::Origin::Dock(Some(path.into())),
            );
        }
        let mut wins = item["wins"].as_array().cloned().unwrap_or_default();
        if self.store.on("screenFilter") {
            let m = self.action_screen();
            wins.retain(|w| screens::local(w, m));
        }
        if group {
            if self.intercept("group:open") {
                return Ok(());
            }
            self.close_panel();
        }
        if wins.len() > 1 {
            return self.menu(Some(path));
        }
        let Some(win) = wins.first() else {
            self.launch_item(path);
            return Ok(());
        };
        if !self.store.on("minimize") {
            self.toggle(&win["hwnd"]);
            return Ok(());
        }
        let mut filtered;
        let items = if self.store.on("screenFilter") {
            filtered = json!({"items":self.ui.items});
            screens::filter(&mut filtered, self.action_screen());
            filtered["items"].as_array().unwrap()
        } else {
            &self.ui.items
        };
        let i = items
            .iter()
            .position(|it| {
                pins::leaves(std::slice::from_ref(it)).any(|entry| entry["path"] == path)
            })
            .unwrap_or_default();
        let scale = self.action_screen().scale;
        let (geo, owner) = self
            .screens
            .others
            .iter()
            .find(|m| self.screens.origin == Some(m.window.source))
            .map_or((self.ui.dock, self.shell.hwnd(Role::Dock) as usize), |m| {
                (m.geo, m.window.hwnd as usize)
            });
        let (x, y) = geo.slot(i, self.store.text("position") == "left");
        let id = string(&win["hwnd"]);
        if !self.intercept("animate") {
            self.win_cmd(
                format!(
                    "animate {id} {owner} {} {}",
                    (x * scale).round() as i32,
                    (y * scale).round() as i32
                ),
                |_, _| {},
            );
        }
        Ok(())
    }
    pub(super) fn toggle(&mut self, handle: &Value) {
        if self.desktop.windows.iter().any(|w| w["hwnd"] == *handle) && !self.intercept("toggle") {
            self.win_cmd(format!("toggle {}", string(handle)), |_, _| {});
        }
    }
    pub(super) fn preview(&mut self, reply: Reply, v: &Value) {
        let id = &v["hwnd"];
        let valid = |n: &Value| n.as_f64().is_some_and(|x| x.abs() <= 50000.);
        if !self.store.on("preview")
            || !self.desktop.windows.iter().any(|w| &w["hwnd"] == id)
            || !v["rect"]
                .as_array()
                .is_some_and(|a| a.len() == 4 && a.iter().all(valid))
        {
            self.reply(reply, false);
            return;
        }
        let (handle, scale) = self
            .screens
            .others
            .iter()
            .find(|m| m.window.source == reply.source)
            .map(|m| (m.window.hwnd as usize, m.monitor.scale))
            .unwrap_or((
                self.shell.hwnd(Role::Dock) as usize,
                self.desktop.screen.scale,
            ));
        let coords = v["rect"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| (n.as_f64().unwrap() * scale).round().to_string())
            .collect::<Vec<_>>()
            .join(" ");
        self.win_cmd(
            format!(
                "preview {} {handle} {coords}{}",
                string(id),
                if v["more"] == true { " more" } else { "" }
            ),
            move |app, res| {
                #[cfg(feature = "verification")]
                if app.paths.test {
                    app.actions.events.push(format!("preview:{}", res == true));
                }
                app.reply(reply, res == true);
            },
        );
    }
    pub(super) fn launch_item(&mut self, path: &str) {
        let Some(item) = self.ui.item(path).filter(|v| !v["members"].is_array()) else {
            return;
        };
        let target = string(&item["path"]).to_string();
        let args = self
            .store
            .pins
            .iter()
            .find(|p| p.path == path)
            .and_then(|p| p.extra.get("args"))
            .map(strings)
            .unwrap_or_default();
        if !self.intercept("launch") {
            self.worker(
                move || shell::launch(&target, &args),
                |app, ok| {
                    if !ok {
                        app.report("启动失败", "请检查应用路径与访问权限。")
                    }
                },
            );
        }
    }
    pub(super) fn external(&mut self, path: &str, delay: u64) {
        let target = path.to_owned();
        if self.intercept(format!("external:{path}")) {
            return;
        }
        self.worker(
            move || {
                if delay > 0 {
                    thread::sleep(Duration::from_millis(delay));
                }
                shell::launch(&target, &[])
            },
            |app, ok| {
                if !ok {
                    app.report("Luma Dock", "Windows 无法打开该项目。")
                }
            },
        );
    }
    pub(super) fn system(&mut self, key: &str) -> Result<()> {
        match key {
            "notifications" | "desktop" => {
                self.close_panel();
                let action = if key == "desktop" {
                    "minimize-all"
                } else if startup::win11() {
                    "notifications11"
                } else {
                    "notifications10"
                };
                if !self.intercept(action) {
                    self.win_cmd(action, |_, _| {});
                }
            }
            "trash" | "calendar" => self.open_panel(
                Mode::parse(key).unwrap(),
                self.dock_x(),
                panel::Origin::Dock(None),
            )?,
            "menu" => {
                self.close_panel();
                self.menu(None)?;
            }
            "settings" => {
                self.close_panel();
                self.preferences(None)?;
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn settings_link(&mut self, key: &str) -> Result<()> {
        let links: Value = serde_json::from_str(include_str!("../../../settings-links.json"))?;
        if let Some(entry) = links.get(key) {
            self.close_panel();
            if let Some(link) = entry[1].as_str() {
                self.external(link, 0);
            } else {
                self.preferences(None)?;
            }
        }
        Ok(())
    }
    pub(super) fn center_action(&mut self, key: &str) -> Result<()> {
        if !matches!(
            key,
            "calculator"
                | "screenshot"
                | "desktop"
                | "settings"
                | "windows-settings"
                | "hotspot-settings"
        ) {
            return Ok(());
        }
        self.close_panel();
        match key {
            "calculator" => self.external(&shell::system32("calc.exe").to_string_lossy(), 0),
            "screenshot" => self.external("ms-screenclip:", 160),
            "windows-settings" => self.external("ms-settings:", 0),
            "hotspot-settings" => self.external("ms-settings:network-mobilehotspot", 0),
            _ => self.system(key)?,
        }
        Ok(())
    }

    pub(super) fn menu(&mut self, key: Option<&str>) -> Result<()> {
        use Action::*;
        let auto_hide = self.store.on("hide") || self.store.on("hideMaximized");
        let mut commands = Vec::new();
        let mut add = |action| {
            commands.push(action);
            commands.len() as u32
        };
        let item = key.and_then(|k| self.ui.item(k));
        let mut rows = vec![];
        if let Some(it) = item {
            if it["members"].is_array() {
                rows.push(Row::item(add(OpenGroup), "打开分组"));
                rows.push(Row::item(add(Dissolve), "解散分组并保留应用"));
            } else {
                for w in it["wins"].as_array().into_iter().flatten().filter(|w| {
                    !self.store.on("screenFilter") || screens::local(w, self.action_screen())
                }) {
                    rows.push(Row::item(
                        add(Toggle(w["hwnd"].clone())),
                        string(&w["title"]).chars().take(65).collect::<String>(),
                    ));
                }
                if !rows.is_empty() {
                    rows.push(Row::Sep);
                }
                rows.push(Row::item(
                    add(Launch),
                    format!("打开 {}", string(&it["name"])),
                ));
                if it["groupId"].is_string() {
                    rows.push(Row::item(add(Extract), "移回 Dock"));
                } else if it["pinned"] == true {
                    let mut targets = vec![];
                    for t in self
                        .ui
                        .items
                        .iter()
                        .filter(|i| i["pinned"] == true && i["path"] != it["path"])
                    {
                        let name = string(&t["name"]);
                        let title = if t["members"].is_array() {
                            format!("加入「{name}」")
                        } else {
                            format!("与 {name} 成组")
                        };
                        targets.push(Row::item(add(Combine(string(&t["path"]).into())), title));
                    }
                    if !targets.is_empty() {
                        rows.push(Row::Sub("加入或创建分组".into(), targets));
                    }
                }
                rows.push(if it["pinned"] == true {
                    Row::item(add(Unpin), "从 Dock 移除")
                } else {
                    Row::item(add(Pin), "固定到 Dock")
                });
                rows.push(Row::Sep);
                rows.push(Row::item(add(Add), "添加应用…"));
                rows.push(Row::item(add(Preferences), "设置…"));
            }
        } else {
            rows.push(Row::item(add(Preferences), "Luma Dock 设置…"));
            rows.push(Row::item(add(Tools), "效率工具与搜索…"));
            rows.push(Row::item(add(Scenes), "切换工作场景…"));
            if let Some(v) = self.ui.updates["available"]["version"].as_str() {
                rows.push(Row::item(add(Latest), format!("更新至 v{v}…")));
            }
            let busy = self.ui.updates["checking"] == true;
            rows.push(Row::Entry(
                add(Check),
                if busy {
                    "正在检查更新…"
                } else {
                    "检查更新…"
                }
                .into(),
                false,
                !busy,
            ));
            rows.push(Row::item(add(Add), "添加应用或快捷方式…"));
            rows.push(Row::Entry(add(Hide), "自动隐藏".into(), auto_hide, true));
            rows.push(Row::Entry(
                add(Bar),
                "显示顶部栏".into(),
                self.store.on("top"),
                true,
            ));
            rows.push(Row::Sep);
            rows.push(Row::item(add(Quit), "退出 Luma Dock"));
        }
        let path = key.unwrap_or_default();
        let group = item
            .and_then(|v| v["groupId"].as_str())
            .unwrap_or_default()
            .to_owned();
        if self.intercept(format!("menu:{}", commands.len())) {
            return Ok(());
        }
        self.unpreview();
        self.shell.modal(true);
        // Only an open group owns its context menu.
        let owner = if self.ui.is(Mode::Group) && key.is_some() {
            self.shell.hwnd(Role::Quick)
        } else {
            self.shell.shell
        };
        let selected = shell::popup(owner, &rows);
        self.shell.modal(false);
        self.hover(false);
        self.request_frame();
        let idx = selected? as usize;
        if idx == 0 || idx > commands.len() {
            return Ok(());
        }
        match commands.swap_remove(idx - 1) {
            Preferences => self.preferences(None)?,
            Tools => self.preferences(Some("plus"))?,
            Scenes => self.scenes()?,
            Latest => self.review_update(false)?,
            Check => self.review_update(true)?,
            Add => self.add_pin()?,
            Hide => {
                self.change(&json!({"hide":!auto_hide,"hideMaximized":false}))?;
            }
            Bar => {
                self.change(&json!({"top":!self.store.on("top")}))?;
            }
            Quit => self.closing = true,
            OpenGroup => self.activate(path, false)?,
            Dissolve => {
                self.edit_pins("dissolve", "", path, "");
            }
            Extract => {
                self.edit_pins("extract", path, &group, "");
            }
            Combine(other) => {
                self.edit_pins("combine", path, &other, "");
            }
            Launch => self.launch_item(path),
            Toggle(w) => self.toggle(&w),
            Pin => self.pin(vec![path.into()]),
            Unpin => {
                self.store_pins(pins::normalize(
                    self.store
                        .pins
                        .iter()
                        .filter(|p| p.path != path)
                        .cloned()
                        .collect(),
                ));
            }
        }
        Ok(())
    }
}
