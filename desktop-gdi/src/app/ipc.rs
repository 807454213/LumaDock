//! UI capabilities are checked here before routing to services. Neither a
//! user-supplied path nor an obsolete frame is authority to launch a program.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Reply {
    pub source: Source,
    pub seq: u64,
    pub frame: u64,
}
impl App {
    pub(super) fn reply(&self, req: Reply, data: impl Into<Value>) {
        if self.shell.current(req.source) {
            self.shell.send(
                req.source.role,
                &json!({"type":"reply","seq":req.seq,"data":data.into()}),
            );
        } else if self
            .screens
            .others
            .iter()
            .any(|m| m.window.source == req.source)
        {
            platform::send(Event::Notice(
                req.source,
                json!({"type":"reply","seq":req.seq,"data":data.into()}),
            ));
        }
    }
    pub(super) fn live(&self, req: Reply) -> bool {
        self.shell.current(req.source)
            && (req.source.role != Role::Quick
                || self.ui.panel.as_ref().is_some_and(|p| p.frame == req.frame))
    }
    pub(super) fn message(&mut self, source: Source, mut data: Value) -> Result<()> {
        use Role::*;
        let Some(seq) = data["seq"].as_u64() else {
            return Ok(());
        };
        let frame = data["frame"].as_u64().unwrap_or(0);
        let req = Reply { source, seq, frame };
        let arg = data["arg"].take();
        let cmd = string(&data["cmd"]);
        let role = source.role;
        #[cfg(feature = "verification")]
        if self.paths.test && !self.paths.bench {
            if let Some(c) = &self.checks {
                let _ = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(c.dir.join("messages.log"))
                    .and_then(|mut f| {
                        writeln!(
                            f,
                            "{} {:?} {cmd} {frame}",
                            c.started.elapsed().as_millis(),
                            role
                        )
                    });
            }
        }
        let r = |m| role == Quick && self.ui.is(m);
        let s = string(&arg);
        if role == Quick && !self.live(req) {
            return Ok(());
        }
        let mut result = Value::Bool(true);
        match cmd {
            "plus" if role == Settings => {
                self.tools(s)?;
            }
            "recent" if role == Finder => self.recent_downloads(),
            "escape" if role == Quick => self.escape()?,
            "dismiss" if matches!(role, Quick | Finder) => self.close_panel(),
            "open-message" if role == Finder => self.open_message(arg.as_u64())?,
            "downloads"
                if role == Finder && self.ui.just_downloaded && self.store.on("downloadLink") =>
            {
                if let Some(path) = self.island.completed.take() {
                    self.ui.just_downloaded = false;
                    result = self.shelf_add(vec![path.to_string_lossy().into_owned()]);
                    self.mark(Finder);
                    if let Some(err) = result.as_str() {
                        self.info("暂存架", err);
                    }
                }
            }
            "downloads"
                if role == Finder
                    && self.store.island()
                    && self.ui.download.is_some()
                    && !self.paths.test =>
            {
                self.worker(
                    || {
                        if let Some(path) =
                            crate::services::transfers::directory().filter(|p| p.is_dir())
                        {
                            platform::shell::launch(&path.to_string_lossy(), &[]);
                        }
                    },
                    |_, _| {},
                );
            }
            "quick" if role == Finder => {
                if let (Some(m), Some(x)) = (Mode::parse(string(&arg["mode"])), arg["x"].as_f64()) {
                    if !matches!(m, Mode::Group | Mode::Trash) {
                        let origin = if m == Mode::Media
                            && arg["expanded"] == true
                            && self.music_enabled()
                        {
                            panel::Origin::Expanded
                        } else if arg["island"] == true && self.store.island() {
                            if m == Mode::Calendar && arg["forecast"] == true {
                                panel::Origin::Forecast
                            } else {
                                panel::Origin::Island
                            }
                        } else {
                            panel::Origin::Bar
                        };
                        self.open_panel(m, x, origin)?;
                    }
                }
            }
            "center-page" if role == Quick => {
                if let Some(m) = Mode::parse(s) {
                    self.center_page(m)?
                }
            }
            "sound-page" if r(Mode::Volume) => match s {
                "mixer" => self.sound_page(Sound::Mixer),
                "input" => self.sound_page(Sound::Input),
                "output" => self.sound_page(Sound::Output),
                _ => result = json!(false),
            },
            "file-hover" if role == Finder || r(Mode::Folders) || r(Mode::Shelf) => {
                self.file_hover(role, &arg)
            }
            "folders-drop" if role == Finder || r(Mode::Folders) => {
                self.drop_folders(req, strings(&arg));
                return Ok(());
            }
            "folder-shortcut" if r(Mode::Folders) => {
                self.folders(req, &arg)?;
                return Ok(());
            }
            "shelf-drop" if role == Finder || r(Mode::Shelf) => {
                self.accept_shelf_preview();
                result = self.shelf_add(strings(&arg));
                if role == Finder && result.is_string() {
                    self.info("文件暂存架", string(&result));
                }
            }
            "shelf" if r(Mode::Shelf) => {
                self.shelf(req, &arg)?;
                return Ok(());
            }
            "copy-here" if r(Mode::Folders) => {
                self.copy_here(req, string(&arg["folder"]), strings(&arg["paths"]));
                return Ok(());
            }
            "shelf-tools" if r(Mode::Shelf) => {
                self.shelf_tools(req, &arg)?;
                return Ok(());
            }
            "shelf-drag" if r(Mode::Shelf) => {
                self.drag(req, strings(&arg));
                return Ok(());
            }
            "countdown" if r(Mode::Timer) => self.countdown(s),
            "island-countdown"
                if role == Finder && self.store.island() && matches!(s, "pause" | "resume") =>
            {
                self.countdown(s)
            }
            "calendar-reminder" if r(Mode::Calendar) => result = self.edit_reminder(&arg),
            "power" if r(Mode::Power) => {
                self.power(req, &arg);
                return Ok(());
            }
            "recycle" if role == Dock || r(Mode::Trash) => {
                self.trash(req, "drop", strings(&arg));
                return Ok(());
            }
            "trash" if r(Mode::Trash) || (role == Dock && s == "open") => {
                self.trash(req, s, vec![]);
                return Ok(());
            }
            "group" if r(Mode::Group) => {
                let key = self
                    .ui
                    .panel
                    .as_ref()
                    .and_then(|p| p.group.clone())
                    .unwrap_or_default();
                let op = string(&arg["action"]);
                result = json!(
                    matches!(op, "rename" | "dissolve" | "extract")
                        && self.edit_pins(op, string(&arg["source"]), &key, string(&arg["name"]))
                );
            }
            "combine" | "move" if role == Dock => {
                result = json!(self.edit_pins(cmd, string(&arg[0]), string(&arg[1]), ""))
            }
            "hover" if role == Dock => self.hover(arg == true),
            "menu" if role == Dock || r(Mode::Group) => self.menu(arg.as_str())?,
            "open" if role == Dock || r(Mode::Group) => self.activate(s, r(Mode::Group))?,
            "toggle" if role == Dock => self.toggle(&arg),
            "new-window" if role == Dock => self.launch_item(s),
            "raise" | "close-window" if role == Dock => {
                if let Some(win) = self
                    .desktop
                    .windows
                    .iter()
                    .find(|win| win["hwnd"] == arg && win["pid"].as_u64().is_some())
                    .cloned()
                {
                    if !self.intercept(format!("{cmd}:{s}")) {
                        let hwnd = s.parse::<usize>()? as windows_sys::Win32::Foundation::HWND;
                        let mut pid = 0;
                        unsafe {
                            use windows_sys::Win32::UI::WindowsAndMessaging::*;
                            if GetWindowThreadProcessId(hwnd, &mut pid) != 0
                                && win["pid"] == pid
                                && pid != std::process::id()
                            {
                                if cmd == "close-window" {
                                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                                } else if GetForegroundWindow() != hwnd {
                                    if IsIconic(hwnd) != 0 {
                                        ShowWindowAsync(hwnd, SW_RESTORE);
                                    }
                                    SetForegroundWindow(hwnd);
                                }
                            }
                        }
                    }
                }
            }
            "preview" if role == Dock => {
                self.preview(req, &arg);
                return Ok(());
            }
            "unpreview" if role == Dock => self.unpreview(),
            "add" if matches!(role, Dock | Settings) => self.add_pin()?,
            "drop" if role == Dock => {
                let join = arg["join"].as_str().map(str::to_owned);
                self.pin_into(strings(arg.get("paths").unwrap_or(&arg)), join);
            }
            "drop" if r(Mode::Group) => {
                if let Some(id) = self.ui.panel.as_ref().and_then(|p| p.group.clone()) {
                    self.pin_into(strings(&arg), Some(id));
                }
            }
            "settings-link" if role == Finder => self.settings_link(s)?,
            "center-action" if r(Mode::Controls) => self.center_action(s)?,
            "system"
                if role == Finder
                    && s == "settings"
                    && self
                        .shell
                        .windows
                        .get(&Settings)
                        .is_some_and(|w| w.active()) =>
            {
                self.destroy(Settings);
            }
            "system" if matches!(role, Finder | Dock) || r(Mode::Power) => self.system(s)?,
            "device"
                if role == Finder || role == Quick && self.ui.mode().is_some_and(Mode::device) =>
            {
                self.set_device(req, &arg);
                return Ok(());
            }
            "hardware"
                if role == Quick
                    && self
                        .ui
                        .mode()
                        .is_some_and(|m| m.device() && arg["mode"] == m.key()) =>
            {
                self.hardware_action(req, &arg);
                return Ok(());
            }
            "bluetooth-icon" if r(Mode::Bluetooth) => result = self.bluetooth_icon(&arg),
            "watch-input" if r(Mode::Volume) => result = json!(self.watch_input(&arg)),
            "connections"
                if role == Quick
                    && self.ui.mode().is_some_and(|m| {
                        matches!(m, Mode::Wifi | Mode::Bluetooth) && arg["mode"] == m.key()
                    }) =>
            {
                self.connections(req, &arg);
                return Ok(());
            }
            "hotspot" if r(Mode::Controls) && arg.is_boolean() => {
                self.hotspot_set(req, arg == true);
                return Ok(());
            }
            "refresh" if role == Quick || role == Finder => self.refresh_devices(),
            "island-cover" if (role == Finder || r(Mode::Controls)) && self.music_enabled() => {
                self.cover(req, &arg, true);
                return Ok(());
            }
            "media-cover" if r(Mode::Media) => {
                self.cover(req, &arg, false);
                return Ok(());
            }
            "media"
                if r(Mode::Media)
                    || ((role == Finder || r(Mode::Controls))
                        && self.music_enabled()
                        && arg["action"] != "seek") =>
            {
                self.control_media(req, &arg);
                return Ok(());
            }
            "weather-now"
                if role == Finder && self.store.island() && self.store.on("islandWeather") =>
            {
                self.weather(req, cmd, &Value::Null);
                return Ok(());
            }
            "weather-search" | "weather-day" | "weather-week" | "weather-city"
            | "weather-source"
                if r(Mode::Calendar) =>
            {
                self.weather(req, cmd, &arg);
                return Ok(());
            }
            "open-update" if role == Finder && self.ui.updates["progress"]["stats"].is_object() => {
                self.close_panel();
                self.ui.update_focus += 1;
                self.preferences(None)?;
            }
            "cancel-update" if role == Settings => self.cancel_transfer(),
            "review-update" if role == Settings => {
                self.review_update(self.ui.updates["available"].is_null())?
            }
            "appearance" if role == Finder => {
                let theme = match self.store.text("theme") {
                    "sea" => "moon",
                    "moon" | "matte" => "sea",
                    "night" => "dawn",
                    _ => "night",
                };
                result = json!(self.change(&json!({"theme":theme}))?);
            }
            "pref"
                if role == Settings
                    || role == Finder
                        && arg.as_object().is_some_and(|m| {
                            m.keys()
                                .all(|k| matches!(k.as_str(), "centerClock" | "barLayout"))
                        }) =>
            {
                result = json!(self.change(&arg)?);
            }
            _ => {
                result = json!(false);
            }
        }
        self.reply(req, result);
        Ok(())
    }
    pub(super) fn change(&mut self, v: &Value) -> Result<bool> {
        let warm = self.store.island();
        let watching = self.store.brightness();
        let mut next = (*self.store).clone();
        if !next.apply(v) {
            return Ok(false);
        }
        if v["multiDock"] == true {
            next.prefs["followDock"] = json!(false);
        }
        if v["followDock"] == true {
            next.prefs["multiDock"] = json!(false);
        }
        // A valid preference already in effect is a successful no-op. Keep
        // Store::set's "changed" contract for callers that need to redraw.
        if next.prefs == self.store.prefs {
            return Ok(true);
        }
        if let Some(on) = v["autoStart"].as_bool() {
            next.prefs["autoStart"] = json!(self.set_startup(on));
        }
        let changed = self.save(move |c| c.prefs = next.prefs);
        if !changed {
            self.mark(Role::Settings);
            return Ok(false);
        }
        if v.get("queryKey").is_some() || v.get("micKey").is_some() {
            self.plus_keys();
        }
        if v.get("showStats").is_some() {
            self.stats_tick();
        }
        if v.get("lowBattery").is_some() || v.get("autoAudio").is_some() {
            self.reset_connections();
            self.accessory_event();
        }
        if v.get("autoAudio").is_some() || v.get("rememberLevel").is_some() {
            self.schedule(Timer::AudioRoute, 200);
        }
        if v.get("alwaysShowTopBar").is_some() {
            self.sync_top_bar();
        }
        if v.get("barLayout").is_some() {
            self.close_panel();
        }

        if watching != self.store.brightness() {
            self.sync_brightness(!watching);
        }
        if warm != self.store.island() || v.get("islandMusic").is_some() || v.get("top").is_some() {
            self.sync_media();
            self.sync_island();
        }
        if warm != self.store.island()
            || v.get("islandAlerts").is_some()
            || v.get("islandFloat").is_some()
            || v.get("quietAlerts").is_some()
            || v.get("quietHours").is_some()
            || v.get("islandPreview").is_some()
            || v.get("top").is_some()
        {
            self.sync_messages();
        }
        if v.get("folderShortcut").is_some() {
            self.register_shortcut();
        }
        if v.get("autoUpdates").is_some() {
            self.start_updates();
        }
        if v.get("showRunning").is_some()
            || v.get("screenFilter").is_some()
            || v.get("multiDock").is_some()
            || v.get("followDock").is_some()
        {
            self.rebuild();
        }
        if [
            "display",
            "screenFilter",
            "multiDock",
            "followDock",
            "size",
            "gap",
            "zoom",
            "position",
            "calendar",
            "top",
            "hide",
            "hideMaximized",
            "dockInset",
            "dockOpacity",
            "barOpacity",
            "theme",
        ]
        .iter()
        .any(|&k| v.get(k).is_some())
        {
            self.select_screen(platform::monitors());
            self.layout()?;
        }
        self.mark_all();
        Ok(true)
    }
}
