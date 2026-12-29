//! Portable visual settings and local workspace slots. Never execute imported files.
use super::*;
use crate::platform::shell::{Pick, Row};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{io::Read, path::Path};
use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::*};
const VISUAL:&str="theme dockPack devicePack dockOpacity barOpacity size zoom gap dockInset position balanceIcons bounce clickMotion motion islandTheme matchIsland verticalControls barIconSize barGap barLayout barDragSnap centerClock clockStatus dateFormat timeFormat showWeekday showSeconds";
const LAYOUT:&str="top showRunning preview minimize calendar hide hideMaximized alwaysShowTopBar islandMusic islandWeather batteryPercent brightnessPercent volumePercent";
const SLOTS: [&str; 6] = ["日常", "开发", "设计", "游戏", "音乐", "夜间"];
fn prefs(v: &Value, full: bool) -> Value {
    let mut map = json!({});
    for k in VISUAL
        .split_whitespace()
        .chain(LAYOUT.split_whitespace().filter(|_| full))
    {
        if let Some(value) = v.get(k) {
            map[k] = value.clone();
        }
    }
    map
}
fn read_limit(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err("需要普通文件".into());
    }
    let mut buf = Vec::new();
    file.take(limit + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > limit {
        return Err("文件过大".into());
    }
    Ok(buf)
}
fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("缺少目标目录")?)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path)?;
    Ok(())
}
fn pack(config: &model::Config, root: &Path, full: bool) -> Result<Value> {
    let mut v = json!({"format":"LumaDock-1","layout":full,"prefs":prefs(&config.prefs,full)});
    if full {
        v["pins"] = json!(config.pins);
        v["folders"] = json!(config.folder_paths);
        let mut images = json!({});
        let mut size = 0;
        for (i, p) in config.pins.iter().enumerate() {
            if let Some(name) = p
                .extra
                .get("icon")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                let path = root
                    .join("personal-icons")
                    .join(Path::new(name).file_name().ok_or("图标路径无效")?);
                let bytes = read_limit(&path, 4 * 1024 * 1024)?;
                size += bytes.len();
                if size > 32 * 1024 * 1024 {
                    return Err("图标总大小超过 32 MiB".into());
                }
                images[i.to_string()] = json!(STANDARD.encode(bytes));
            }
        }
        v["images"] = images;
    }
    Ok(v)
}
fn checked_prefs(v: &Value, config: &model::Config) -> Result<Value> {
    if v["format"] != "LumaDock-1" || !v["layout"].is_boolean() {
        return Err("不支持的布局包".into());
    }
    let patch = prefs(&v["prefs"], v["layout"] == true);
    if !config.clone().apply(&patch) {
        return Err("外观参数无效".into());
    }
    Ok(patch)
}
type Layout = (Vec<pins::Pin>, Vec<String>, Vec<(String, Vec<u8>)>);
fn validate_pins(items: &[pins::Pin]) -> Result<()> {
    for pin in items {
        if !Path::new(&pin.path).is_absolute()
            || pin.path.contains('\0')
            || pin
                .extra
                .get("target")
                .is_some_and(|v| !v.is_string() || string(v).contains('\0'))
            || pin.extra.get("args").is_some_and(|v| {
                !v.as_array().is_some_and(|args| {
                    args.iter()
                        .all(|a| a.is_string() && !string(a).contains('\0'))
                })
            })
        {
            return Err("固定项路径或启动参数无效".into());
        }
    }
    if items.len() > model::PIN_LIMIT {
        return Err("固定项过多".into());
    }
    Ok(())
}

// Keep the preview entirely lexical. Even a metadata query can contact a network share.
fn preview_pages(layout: &Layout) -> Result<Vec<String>> {
    let mut pages = vec![String::new()];
    let mut append = |line: String| -> Result<()> {
        let line = line.replace(
            [
                '\u{2028}', '\u{2029}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}',
                '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
            ],
            "�",
        );
        if line.chars().count() > 520 {
            return Err("单项过长，无法完整预览。请先检查布局包。".into());
        }
        let last = pages.last_mut().unwrap();
        if last.lines().count() + line.lines().count() > 12
            || last.chars().count() + line.chars().count() > 540
        {
            pages.push(line);
        } else {
            last.push_str(&line);
        }
        Ok(())
    };
    for (i, p) in layout.0.iter().enumerate() {
        let mut row = format!("{}. {:?}\n路径  {:?}\n", i + 1, p.name, p.path);
        if p.target() != p.path {
            row.push_str(&format!("目标  {:?}\n", p.target()));
        }
        if let Some(args) = p.extra.get("args") {
            row.push_str(&format!("启动参数  {args}\n"));
        }
        append(row)?;
    }
    for folder in &layout.1 {
        append(format!("目录  {folder:?}\n"))?;
    }
    Ok(pages)
}
fn extract(v: &Value) -> Result<Layout> {
    let mut pins: Vec<pins::Pin> = serde_json::from_value(v["pins"].clone())?;
    let folders: Vec<String> = serde_json::from_value(v["folders"].clone())?;
    validate_pins(&pins)?;
    if model::merge(&[], &folders, usize::MAX) != folders {
        return Err("固定项或目录路径无效".into());
    }
    let mut images = vec![];
    for (i, p) in pins.iter_mut().enumerate() {
        p.extra.remove("icon");
        if let Some(raw) = v["images"][i.to_string()].as_str() {
            let bytes = STANDARD.decode(raw)?;
            let kind = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                "png"
            } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
                "jpg"
            } else if bytes.starts_with(&[0, 0, 1, 0]) {
                "ico"
            } else {
                return Err("不支持的图标文件".into());
            };
            if bytes.len() > 4 * 1024 * 1024 {
                return Err("单个图标超过 4 MiB".into());
            }
            let name = format!("import-{}-{i}.{kind}", epoch_ms());
            p.extra.insert("icon".into(), json!(name));
            images.push((name, bytes));
        }
    }
    Ok((pins::normalize(pins), folders, images))
}
fn positions(wins: &[Value]) -> Vec<Value> {
    let mut result = vec![];
    for win in wins {
        let Some(h) = string(&win["hwnd"]).parse::<usize>().ok() else {
            continue;
        };
        let mut r = RECT::default();
        let h = h as windows_sys::Win32::Foundation::HWND;
        unsafe {
            if IsIconic(h) != 0 || IsZoomed(h) != 0 || GetWindowRect(h, &mut r) == 0 {
                continue;
            }
        }
        if win["fullscreen"] != true && !string(&win["path"]).is_empty() {
            result
                .push(json!({"app":win["path"],"xy":[r.left,r.top,r.right-r.left,r.bottom-r.top]}));
        }
    }
    result
}
fn restore(wins: &[Value], coords: &Value) {
    let Some(items) = coords.as_array() else {
        return;
    };
    let mut used = HashSet::new();
    let monitors = platform::monitors();
    for saved in items {
        let Some(w) = wins
            .iter()
            .find(|w| w["path"] == saved["app"] && !used.contains(string(&w["hwnd"])))
        else {
            continue;
        };
        let Some(h) = string(&w["hwnd"]).parse::<usize>().ok() else {
            continue;
        };
        let Ok([x, y, width, height]) = serde_json::from_value::<[i32; 4]>(saved["xy"].clone())
        else {
            continue;
        };
        if !monitors
            .iter()
            .any(|m| m.can_reach_title(Rect::new(x as f64, y as f64, width as f64, height as f64)))
        {
            continue;
        }
        used.insert(string(&w["hwnd"]));
        let h = h as windows_sys::Win32::Foundation::HWND;
        let mut pid = 0;
        unsafe {
            if GetWindowThreadProcessId(h, &mut pid) != 0
                && w["pid"] == pid
                && pid != std::process::id()
                && IsZoomed(h) == 0
                && IsIconic(h) == 0
                && w["fullscreen"] != true
            {
                SetWindowPos(
                    h,
                    std::ptr::null_mut(),
                    x,
                    y,
                    width,
                    height,
                    SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }
}
impl App {
    fn reload_layout(&mut self) -> Result<()> {
        self.close_panel();
        self.desktop.icons.clear();
        self.sync_media();
        self.sync_island();
        self.sync_messages();
        self.sync_brightness(true);
        self.rebuild();
        self.select_screen(platform::monitors());
        self.layout()?;
        self.mark_all();
        Ok(())
    }
    pub(super) fn pack_action(&mut self, key: &str) -> Result<()> {
        if self.paths.test {
            return Ok(());
        }
        let full = key != "theme";
        if key != "import" {
            let Some(dir) = self.pick("选择导出目录", Pick::Folders)?.first().cloned() else {
                return Ok(());
            };
            let config = (*self.store).clone();
            let root = self.paths.resources.clone();
            self.worker(
                move || -> std::result::Result<String, String> {
                    let path = Path::new(&dir).join(format!(
                        "Luma-{}-{}.lumapack",
                        if full { "Layout" } else { "Theme" },
                        epoch_ms()
                    ));
                    let data = pack(&config, &root, full).map_err(|e| e.to_string())?;
                    write_new(
                        &path,
                        &serde_json::to_vec(&data).map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| e.to_string())?;
                    Ok(path.to_string_lossy().into_owned())
                },
                move |app, result| match result {
                    Ok(path) => app.info(
                        "已导出",
                        &format!(
                            "{}\n{path}",
                            if full {
                                "个人布局含本机路径和启动参数，请妥善保管。"
                            } else {
                                "主题不含个人图标、应用路径和提醒。"
                            }
                        ),
                    ),
                    Err(e) => app.info("导出失败", &e),
                },
            );
            return Ok(());
        }
        let Some(path) = self
            .pick("选择可信的 .lumapack 布局包", Pick::Files)?
            .first()
            .cloned()
        else {
            return Ok(());
        };
        let config = (*self.store).clone();
        self.worker(
            move || -> std::result::Result<_, String> {
                let bytes =
                    read_limit(Path::new(&path), 48 * 1024 * 1024).map_err(|e| e.to_string())?;
                let v: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                let patch = checked_prefs(&v, &config).map_err(|e| e.to_string())?;
                let layout = (v["layout"] == true)
                    .then(|| extract(&v))
                    .transpose()
                    .map_err(|e| e.to_string())?;
                Ok((patch, layout))
            },
            |a, result| match result {
                Ok((patch, layout)) => {
                    if let Err(e) = a.preview_pack(patch, layout) {
                        a.info("未能导入", &e.to_string())
                    }
                }
                Err(msg) => a.info("未能导入", &msg),
            },
        );
        Ok(())
    }
    fn preview_pack(&mut self, patch: Value, layout: Option<Layout>) -> Result<()> {
        let theme = format!(
            "主题 {}   图标 {} px   缩放 {}×",
            string(&patch["theme"]),
            patch["size"],
            patch["zoom"]
        );
        let Some(layout) = layout else {
            if self.confirm(
                "导入主题",
                &format!("{theme}\n只应用主题与外观，保留个人固定项。导入前自动备份。继续？"),
            ) {
                self.apply_pack(&patch, None)?;
            }
            return Ok(());
        };
        let pages = preview_pages(&layout)?;
        for (i, page) in pages.iter().enumerate() {
            let next = if i + 1 == pages.len() {
                "允许检查以上所有路径？网络路径可能访问远程主机。"
            } else {
                "继续查看下一页？"
            };
            if !self.confirm(&format!("导入预览   {}/{}",i+1,pages.len()),
                &format!("{theme}\n将替换布局，共 {} 个固定项、{} 个目录、{} 个图标。\n仅导入可信来源，请核对路径和启动参数。\n\n{page}\n{next}",layout.0.len(),layout.1.len(),layout.2.len())){
                return Ok(());
            }
        }
        self.worker(
            move || {
                let missing = layout
                    .0
                    .iter()
                    .map(|p| &p.path)
                    .chain(&layout.1)
                    .filter(|p| !Path::new(p).exists())
                    .count();
                (missing, layout)
            },
            move |a, (missing, layout)| {
                if a.confirm(
                    "应用布局",
                    &format!("{missing} 个路径不可用。将备份并替换当前布局和常用目录，是否继续？"),
                ) {
                    if let Err(e) = a.apply_pack(&patch, Some(layout)) {
                        a.info("未能导入", &e.to_string());
                    }
                }
            },
        );
        Ok(())
    }
    fn apply_pack(&mut self, patch: &Value, layout: Option<Layout>) -> Result<()> {
        let mut next = (*self.store).clone();
        if !next.apply(patch) {
            return Err("外观参数无效".into());
        }
        let backup = self
            .paths
            .profile
            .join(format!("before-import-{}.json", epoch_ms()));
        write_new(&backup, &serde_json::to_vec(&*self.store)?)?;
        if let Some((pins, folders, pics)) = layout {
            let dir = self.paths.resources.join("personal-icons");
            fs::create_dir_all(&dir)?;
            for (name, data) in pics {
                write_new(&dir.join(name), &data)?;
            }
            next.pins = pins;
            next.folder_paths = folders;
        }
        self.store.set(|c| *c = next)?;
        self.reload_layout()
    }
    pub(super) fn scenes(&mut self) -> Result<()> {
        if self.paths.test {
            return Ok(());
        }
        let dir = self.paths.profile.join("scenes");
        let mut menu = vec![
            Row::item(81, "专注 25 分钟"),
            Row::item(82, "游戏 · 收起两栏并暂停提醒"),
            Row::item(83, "夜间 · 夜航玻璃并降低亮度和音量"),
            Row::item(85, "听歌 · 选择音频输出并展开播放器"),
            Row::Entry(
                84,
                "恢复切换前的布局与音量".into(),
                false,
                dir.join("previous.json").is_file(),
            ),
            Row::Sep,
        ];
        for (i, label) in SLOTS.iter().enumerate() {
            let id = i as u32 * 4 + 1;
            let saved = dir.join(format!("{i}.json")).is_file();
            menu.push(Row::Sub(
                (*label).into(),
                vec![
                    Row::Entry(id, "切换场景".into(), false, saved),
                    Row::item(id + 1, "保存当前布局、音频输出、音量和窗口位置"),
                    Row::Entry(id + 2, "选择启动应用…".into(), false, saved),
                    Row::Entry(id + 3, "选择启动目录…".into(), false, saved),
                ],
            ));
        }
        let choice = self.plus_popup(&menu)?;
        if choice == 0 {
            return Ok(());
        }
        if choice == 81 || (choice < 81 && (choice - 1) % 4 >= 2) {
            return self.apply_scene(choice, &Value::Null);
        }
        self.ask(
            Helper::Audio,
            json!({"action":"routes"}).to_string(),
            4000,
            move |app, routes| {
                if let Err(e) = app.apply_scene(choice, &routes) {
                    app.info("工作场景", &e.to_string())
                }
            },
        );
        Ok(())
    }
    pub(super) fn apply_scene(&mut self, choice: u32, routes: &Value) -> Result<()> {
        let dir = self.paths.profile.join("scenes");
        fs::create_dir_all(&dir)?;
        let slot = (choice - 1) / 4;
        let action = (choice - 1) % 4;
        let path = dir.join(format!("{slot}.json"));
        let rollback = dir.join("previous.json");
        let mut current = json!({"prefs":prefs(&self.store.prefs,true),"pins":self.store.pins,"coords":positions(&self.desktop.windows),"output":routes["id"],"volume":self.ui.devices["volume"],"brightness":self.ui.devices["brightness"],"quiet":self.store.on("quietAlerts")});
        let write = |p: &Path, data: &Value| -> Result<()> {
            let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
            serde_json::to_writer(&mut tmp, data)?;
            tmp.as_file().sync_all()?;
            tmp.persist(p)?;
            Ok(())
        };
        let read = |p: &Path| -> Result<Value> {
            Ok(serde_json::from_slice(&read_limit(p, 4 * 1024 * 1024)?)?)
        };
        if choice < 81 && action > 0 {
            if path.exists() {
                let mut last = read(&path)?;
                if action == 1 {
                    if !self.confirm("保存场景", "覆盖该场景的布局、设备音量和窗口位置？")
                    {
                        return Ok(());
                    }
                    current["apps"] = last["apps"].take();
                    current["dirs"] = last["dirs"].take();
                } else {
                    let files = self.pick(
                        "选择此场景启动时打开的项目",
                        if action == 2 {
                            Pick::Programs
                        } else {
                            Pick::Folders
                        },
                    )?;
                    if files.is_empty() {
                        return Ok(());
                    }
                    last[if action == 2 { "apps" } else { "dirs" }] = json!(files);
                    current = last;
                }
            }
            write(&path, &current)?;
            self.info("工作场景", "已保存到本机。");
            return Ok(());
        }
        if choice == 85 {
            let Some(rows) = routes["rows"].as_array().filter(|a| !a.is_empty()) else {
                self.info("听歌", "未找到已连接的音频输出。");
                return Ok(());
            };
            let list = rows
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    Row::Entry(
                        i as u32 + 1,
                        string(&w["name"]).into(),
                        w["id"] == routes["id"],
                        true,
                    )
                })
                .collect::<Vec<_>>();
            let id = self.plus_popup(&list)?;
            if id == 0 {
                return Ok(());
            }
            write(&rollback, &current)?;
            let to = &rows[id as usize - 1]["id"];
            self.scene_output(routes, to, &Value::Null);
            self.change(&json!({"islandMusic":true}))?;
            self.open_panel(Mode::Media, self.bar().width / 2., panel::Origin::Expanded)?;
            return Ok(());
        }
        if matches!(choice, 82 | 83) {
            write(&rollback, &current)?;
        }
        if choice == 81 {
            if self.ui.timer.active() {
                self.info("专注", "已有计时任务，请先结束该任务。");
                return Ok(());
            }
            self.countdown("reset");
            self.plus.focus = true;
            self.clear_message();
            self.countdown("25");
            self.countdown("start");
            return Ok(());
        }
        if choice == 82 {
            self.change(&json!({"top":false,"hide":true,"quietAlerts":true}))?;
            return Ok(());
        }
        if choice == 83 {
            self.change(&json!({"theme":"moon"}))?;
            self.scene_levels(
                &json!(self.ui.devices["volume"].as_u64().unwrap_or(20).min(20)),
                &json!(self.ui.devices["brightness"].as_u64().unwrap_or(35).min(35)),
            );
            return Ok(());
        }
        let saved = read(if choice == 84 { &rollback } else { &path })?;
        let mut patch = prefs(&saved["prefs"], true);
        if patch.as_object().is_none_or(|m| m.is_empty())
            || !(saved["quiet"].is_boolean() || saved["quiet"].is_null())
        {
            return Err("场景设置不完整".into());
        }
        patch["quietAlerts"] = json!(saved["quiet"] == true);
        let pins = serde_json::from_value::<Vec<pins::Pin>>(saved["pins"].clone())?;
        let mut next = (*self.store).clone();
        if !next.apply(&patch) {
            return Err("场景设置已失效".into());
        }
        validate_pins(&pins)?;
        next.pins = pins::normalize(pins);
        if choice != 84 {
            write(&rollback, &current)?;
        }
        self.store.set(|c| *c = next)?;
        self.reload_layout()?;
        let output = &saved["output"];
        if output.is_string() && output != &routes["id"] {
            self.scene_levels(&Value::Null, &saved["brightness"]);
            self.scene_output(routes, output, &saved["volume"]);
        } else if !self.paths.test {
            self.scene_levels(&saved["volume"], &saved["brightness"]);
        }
        restore(&self.desktop.windows, &saved["coords"]);
        for p in strings(&saved["apps"])
            .into_iter()
            .chain(strings(&saved["dirs"]))
        {
            if Path::new(&p).is_absolute()
                && !self
                    .desktop
                    .windows
                    .iter()
                    .any(|w| string(&w["path"]).eq_ignore_ascii_case(&p))
            {
                self.external(&p, 0);
            }
        }
        Ok(())
    }
    fn scene_output(&mut self, routes: &Value, to: &Value, volume: &Value) {
        if self.paths.test || routes["id"] == *to {
            return;
        }
        if !routes["rows"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|r| r["id"] == *to))
        {
            self.info(
                "工作场景",
                "指定的音频输出不可用，已保持当前播放设备和音量。",
            );
            return;
        }
        let target = to.clone();
        self.ask(
            Helper::Audio,
            json!({"action":"route-set","from":routes["id"],"to":to,"level":volume}).to_string(),
            4000,
            move |app, v| {
                if v["id"] != target {
                    app.info("工作场景", "未能切换到指定的音频输出。");
                }
                app.refresh_devices();
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_visual_fields_are_shared() {
        let mut c = model::Config::default();
        c.shelf_paths.push("private".into());
        c.prefs["weatherCity"] = json!("private");
        c.prefs["autoStart"] = json!(true);
        let v = pack(&c, Path::new("."), false).unwrap();
        assert!(!v.to_string().contains("private"));
        assert!(v["prefs"]["autoStart"].is_null());
        assert!(v["pins"].is_null());
        assert!(checked_prefs(&v, &c).is_ok());
    }
    #[test]
    fn import_preview_lists_launch_details_without_resolving_paths() {
        let mut c = model::Config::default();
        let mut pin = pins::Pin::new(r"\\server\share\demo.lnk".into());
        pin.extra.insert("args".into(), json!(["--open", "A B"]));
        pin.extra.insert("target".into(), json!(r"C:\example.exe"));
        c.pins = vec![pin; 9];
        c.folder_paths = vec![r"C:\Documents".into()];
        let mut v = pack(&c, Path::new("."), true).unwrap();
        let pages = preview_pages(&extract(&v).unwrap()).unwrap();
        assert!(pages.len() > 1);
        let all = pages.join("");
        for item in ["demo.lnk", "--open", "A B", "example.exe", "启动参数"] {
            assert_eq!(all.matches(item).count(), 9);
        }
        assert!(all.contains("Documents"));
        v["pins"][0]["args"] = json!(["valid", 1]);
        assert!(extract(&v).is_err());
    }
    #[test]
    fn stable_package_round_trip() {
        let t = tempfile::tempdir().unwrap();
        let mut cfg = model::Config::default();
        let root = t.path().join("personal-icons");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("a.png"), include_bytes!("../../../luma.png")).unwrap();
        cfg.pins[0].extra.insert("icon".into(), json!("a.png"));
        let v = pack(&cfg, t.path(), true).unwrap();
        let (pins, _, images) = extract(&v).unwrap();
        assert_eq!(pins.len(), cfg.pins.len());
        assert_eq!(images[0].1, include_bytes!("../../../luma.png"));
    }
}
