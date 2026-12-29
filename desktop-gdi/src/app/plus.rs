//! Optional shortcuts, event-driven audio routing, and a search limited to the
//! desktop model. No filesystem index or extra resident process.
use super::*;
use windows_sys::Win32::{
    Foundation::FILETIME,
    NetworkManagement::IpHelper::*,
    System::{SystemInformation::*, Threading::GetSystemTimes},
};
#[derive(Default)]
pub(super) struct Extras {
    pub focus: bool,
    pub stats: String,
    sample: Option<(Instant, u64, u64, u64, u64)>,
    pending: bool,
    known: Option<HashSet<String>>,
    low: HashSet<String>,
    want: Option<(String, String, Instant)>,
    route: Option<(String, String)>,
    current: String,
    route_serial: u64,
}
pub(super) fn commands(items: &[Value], folders: &[String]) -> Value {
    let mut rows = vec![];
    for item in pins::leaves(items) {
        rows.push(json!([
            format!("应用    {}", string(&item["name"])),
            format!("app:{}", string(&item["path"]))
        ]));
        if let Some(wins) = item["wins"].as_array() {
            for w in wins {
                rows.push(json!([
                    format!("窗口    {}", string(&w["title"])),
                    format!("win:{}", string(&w["hwnd"]))
                ]));
            }
        }
    }
    for path in folders {
        rows.push(json!([format!("目录    {path}"), format!("dir:{path}")]))
    }
    for (name, key) in [
        ("工作场景", "scene"),
        ("麦克风静音", "mic"),
        ("文件暂存架", "shelf"),
        ("最近下载", "downloads"),
        ("通知来源", "alerts"),
        ("测试提醒", "test"),
        ("计时器", "timer"),
        ("日历", "calendar"),
        ("音量", "volume"),
        ("亮度", "brightness"),
        ("蓝牙", "bluetooth"),
        ("控制中心", "controls"),
    ] {
        rows.push(json!([format!("操作    {name}"), key]));
    }
    Value::Array(rows)
}
// Load the OS network counters only while the user is looking at statistics.
// Resolve both entry points before allocating a table, and release it before
// dropping the library. The data itself is copied, never cached by pointer.
fn network_counters() -> Option<(u64, u64)> {
    use windows_sys::Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::*,
    };
    struct Module(HMODULE);
    impl Drop for Module {
        fn drop(&mut self) {
            unsafe {
                FreeLibrary(self.0);
            }
        }
    }
    type GetTable = unsafe extern "system" fn(*mut *mut MIB_IF_TABLE2) -> u32;
    type ReleaseTable = unsafe extern "system" fn(*const std::ffi::c_void);
    unsafe {
        let h = LoadLibraryExW(
            windows_sys::core::w!("iphlpapi.dll"),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if h.is_null() {
            return None;
        }
        let lib = Module(h);
        let read: GetTable =
            std::mem::transmute(GetProcAddress(lib.0, c"GetIfTable2".as_ptr().cast())?);
        let free: ReleaseTable =
            std::mem::transmute(GetProcAddress(lib.0, c"FreeMibTable".as_ptr().cast())?);
        let mut table = std::ptr::null_mut();
        if read(&mut table) != 0 || table.is_null() {
            return None;
        }
        let (mut rx, mut tx) = (0u64, 0u64);
        for row in std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
        {
            if row.OperStatus == 1 && row.Type != 24 {
                rx = rx.saturating_add(row.InOctets);
                tx = tx.saturating_add(row.OutOctets);
            }
        }
        free(table.cast());
        Some((rx, tx))
    }
}
fn sample() -> (Instant, u64, u64, u64, u64, u32) {
    let (mut idle, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let ticks = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) + v.dwLowDateTime as u64;
    unsafe {
        GetSystemTimes(&mut idle, &mut k, &mut u);
        GlobalMemoryStatusEx(&mut mem);
    }
    let (rx, tx) = network_counters().unwrap_or_default();
    (
        Instant::now(),
        ticks(idle),
        ticks(k) + ticks(u),
        rx,
        tx,
        mem.dwMemoryLoad,
    )
}
fn endpoint(rows: &[Value], name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    if name.chars().count() < 3 {
        return None;
    }
    let mut matches = rows.iter().filter(|r| {
        let label = string(&r["name"]).to_lowercase();
        label.contains(&name) && !label.contains("hands-free") && !label.contains("免提")
    });
    let best = matches.next()?;
    matches
        .next()
        .is_none()
        .then(|| string(&best["id"]).to_owned())
}
impl App {
    pub(super) fn tools(&mut self, key: &str) -> Result<()> {
        match key {
            "refresh" => self.stats_tick(),
            "alerts" => self.alert_rules()?,
            "scene" => self.scenes()?,
            "screens" => self.screen_sizes()?,
            "mic" => self.toggle_mic(),
            "downloads" => self.recent_downloads(),
            "test" => {
                if !self.store.island()
                    || !self.store.on("islandAlerts")
                    || self.desktop.foreground.fullscreen
                    || (self.desktop.tucked && !self.store.on("islandFloat"))
                {
                    self.info(
                        "测试提醒",
                        "请先开启居中时间、动态状态与消息提醒，并让顶部栏可见。",
                    );
                } else {
                    self.ui.message = json!({"id":0,"app":"微信","title":"预览","body":"这是本地测试提醒","count":3,"demo":true});
                    if !self.store.on("islandPreview") {
                        self.ui.message["body"] = Value::Null;
                        self.ui.message["title"] = Value::Null;
                    }
                    self.schedule(Timer::ClearMessage, 5200);
                    self.mark(Role::Finder);
                }
            }
            "export" | "theme" | "import" => self.pack_action(key)?,
            "shelf" | "timer" | "volume" | "calendar" | "bluetooth" | "controls" | "brightness" => {
                if let Some(mode) = Mode::parse(key) {
                    self.open_panel(mode, self.bar().width / 2., panel::Origin::Shortcut)?;
                }
            }
            _ => {
                if let Some(path) = key
                    .strip_prefix("app:")
                    .filter(|p| self.ui.item(p).is_some())
                {
                    self.activate(path, false)?
                } else if let Some(path) = key
                    .strip_prefix("dir:")
                    .filter(|p| self.store.folder_paths.iter().any(|f| f == p))
                {
                    self.external(path, 0)
                } else if let Some(id) = key.strip_prefix("win:") {
                    self.toggle(&json!(id));
                }
            }
        }
        Ok(())
    }
    pub(super) fn stats_tick(&mut self) {
        self.mark(Role::Settings);
        if self.paths.test
            || !self.store.on("showStats")
            || !self.shell.windows.get(&Role::Settings).is_some_and(|win| {
                win.ui.tools_open()
                    && unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(win.hwnd) == 0
                    }
            })
        {
            self.plus.sample = None;
            self.plus.stats.clear();
            return;
        }
        if self.plus.pending {
            return;
        }
        self.plus.pending = true;
        self.worker(sample, |app, (at, idle, total, rx, tx, mem)| {
            app.plus.pending = false;
            let prev = app.plus.sample.replace((at, idle, total, rx, tx));
            app.plus.stats = if let Some((t, i, n, r, s)) = prev {
                let sec = at.duration_since(t).as_secs_f64().max(0.1);
                let cpu = 100.
                    * (1. - idle.saturating_sub(i) as f64 / total.saturating_sub(n).max(1) as f64)
                        .clamp(0., 1.);
                format!(
                    "CPU  {cpu:.0}%      内存  {mem}%      ↓ {:.0} KiB/s      ↑ {:.0} KiB/s",
                    rx.saturating_sub(r) as f64 / sec / 1024.,
                    tx.saturating_sub(s) as f64 / sec / 1024.
                )
            } else {
                "正在读取系统状态…".into()
            };
            app.mark(Role::Settings);
            app.schedule(Timer::Stats, 1500);
        });
    }
    pub(super) fn plus_keys(&mut self) {
        if self.paths.test {
            return;
        }
        for (key, id, c) in [("micKey", 2, b'M'), ("queryKey", 3, b'K')] {
            if !self.shell.toolkey(id, c, self.store.on(key)) {
                self.save(|cfg| cfg.prefs[key] = json!(false));
                self.info(
                    "快捷键不可用",
                    &format!("Ctrl + Alt + {} 已被占用，未启用。", c as char),
                );
            }
        }
    }
    pub(super) fn toggle_mic(&mut self) {
        if self.intercept("quick-mic") {
            return;
        }
        self.ask(
            Helper::Audio,
            json!({"action":"quick-mic"}).to_string(),
            4500,
            |a, res| {
                let msg = match res["mic"].as_bool() {
                    Some(true) => "麦克风已静音",
                    Some(false) => "麦克风已开启",
                    None => "无法更改默认麦克风",
                };
                a.shell.tray("Luma Dock", Some(("麦克风", msg)));
                if a.ui.is(Mode::Volume) {
                    a.hardware_poll();
                }
            },
        );
    }
    pub(super) fn reset_connections(&mut self) {
        self.plus.known = None;
        if !self.store.on("autoAudio") {
            self.plus.route_serial += 1;
            self.plus.route = None;
            self.plus.want = None;
        }
        if !self.store.on("lowBattery") {
            self.plus.low.clear();
        }
    }
    pub(super) fn bt_audio(&mut self, rows: &[Value], full: bool) -> Option<(String, u64)> {
        if !self.store.on("autoAudio") && !self.store.on("lowBattery") {
            return None;
        }
        let mut warning = None;
        let mut seen = HashSet::new();
        for row in rows.iter().filter(|r| r["connected"] == true) {
            let id = string(&row["id"]).to_owned();
            let name = string(&row["name"]);
            if id.is_empty() {
                continue;
            }
            if self.store.on("lowBattery") {
                match [
                    row["battery"].as_u64(),
                    row["levels"]["left"].as_u64(),
                    row["levels"]["right"].as_u64(),
                    row["levels"]["case"].as_u64(),
                ]
                .into_iter()
                .flatten()
                .min()
                {
                    Some(p @ 0..=20) if self.plus.low.insert(id.clone()) => {
                        if self.store.island()
                            && !self.desktop.tucked
                            && self.ui.message.is_null()
                            && !self.ui.just_downloaded
                        {
                            warning = Some((id.clone(), p));
                        } else if !self.paths.test {
                            self.shell.tray(
                                "Luma Dock",
                                Some(("蓝牙设备电量低", &format!("{name}  ·  {p}%"))),
                            );
                        }
                    }
                    Some(25..=100) => {
                        self.plus.low.remove(&id);
                    }
                    _ => {}
                }
            }
            if self.store.on("autoAudio")
                && self
                    .plus
                    .known
                    .as_ref()
                    .is_some_and(|set| !set.contains(&id))
                && self
                    .store
                    .bluetooth_icon(&id)
                    .unwrap_or_else(|| model::bluetooth::detect(row))
                    == "headphones"
            {
                self.plus.want = Some((id.clone(), name.to_owned(), Instant::now()));
            }
            seen.insert(id);
        }
        if !full {
            if let Some(old) = &self.plus.known {
                seen.extend(old.iter().filter(|s| s.starts_with("ble:")).cloned());
            }
        }
        if self
            .plus
            .want
            .as_ref()
            .is_some_and(|(device, _, _)| !seen.contains(device))
        {
            self.plus.want = None;
        }
        self.plus.low.retain(|id| seen.contains(id));
        if self.plus.known.as_ref() != Some(&seen) {
            self.plus.known = Some(seen);
            self.route_event();
        }
        warning
    }
    pub(super) fn route_event(&mut self) {
        if self.store.on("autoAudio") || self.store.on("rememberLevel") {
            self.schedule(Timer::AudioRoute, 800);
        }
    }
    pub(super) fn audio_route(&mut self) {
        if self.paths.test || (!self.store.on("autoAudio") && !self.store.on("rememberLevel")) {
            return;
        }
        self.plus.route_serial += 1;
        let serial = self.plus.route_serial;
        self.ask(
            Helper::Audio,
            json!({"action":"routes"}).to_string(),
            4000,
            move |a, v| {
                if serial != a.plus.route_serial {
                    return;
                }
                let Some(id) = v["id"].as_str() else { return };
                let Some(rows) = v["rows"].as_array() else {
                    return;
                };
                let mut to = id.to_owned();
                let available = |key: &str| rows.iter().any(|r| r["id"] == key);
                if a.store.on("autoAudio") {
                    if let Some((headset, prev)) = a.plus.route.clone() {
                        if !available(&headset) && available(&prev) {
                            to = prev;
                            a.plus.route = None;
                        } else if id != headset {
                            a.plus.route = None;
                        }
                    }
                    if let Some((device, want, start)) = a.plus.want.take() {
                        // Bluetooth can announce a connection before the stereo endpoint appears.
                        if start.elapsed() < Duration::from_secs(6) {
                            if let Some(key) = endpoint(rows, &want) {
                                if key != id {
                                    a.plus.route = Some((key.clone(), id.into()));
                                    to = key;
                                }
                            } else {
                                a.plus.want = Some((device, want, start));
                                a.schedule(Timer::AudioRoute, 1100);
                            }
                        }
                    }
                }
                let switching = to != id || (!a.plus.current.is_empty() && a.plus.current != id);
                a.plus.current = id.to_string();
                let level = a
                    .store
                    .extra
                    .get("deviceLevels")
                    .and_then(|d| d[&to].as_u64())
                    .filter(|_| a.store.on("rememberLevel"));
                if switching && (to != id || level.is_some()) {
                    a.ask(
                        Helper::Audio,
                        json!({"action":"route-set","from":id,"to":to,"level":level}).to_string(),
                        4000,
                        |a, r| {
                            if let Some(id) = r["id"].as_str() {
                                a.plus.current = id.into();
                                a.refresh_devices();
                            }
                        },
                    );
                } else if a.store.on("rememberLevel")
                    && v["level"].as_u64().is_some()
                    && level != v["level"].as_u64()
                {
                    a.save(|c| {
                        let map = c
                            .extra
                            .entry("deviceLevels".to_string())
                            .or_insert_with(|| json!({}));
                        if map.is_object() {
                            map[id] = v["level"].clone();
                        }
                    });
                }
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn network_reader_can_be_opened_and_closed_repeatedly() {
        for _ in 0..3 {
            assert!(network_counters().is_some());
        }
    }
    #[test]
    fn choose_only_unique_stereo_endpoint() {
        let mut rows = vec![
            json!({"id":"a","name":"耳机 (Buds Pro)"}),
            json!({"id":"b","name":"Buds Pro Hands-free"}),
        ];
        assert_eq!(endpoint(&rows, "Buds Pro").as_deref(), Some("a"));
        rows.push(rows[0].clone());
        assert_eq!(endpoint(&rows, "Buds Pro"), None);
    }
}
