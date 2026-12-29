pub mod bluetooth;
pub mod countdown;
pub mod geometry;
pub mod holidays;
pub mod pins;
pub mod reminders;
pub mod views;
pub(crate) mod visibility;
use pins::Pin;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
};

pub const PIN_LIMIT: usize = 24;
pub const SHELF_LIMIT: usize = 200;
pub static SHORTCUTS: LazyLock<Vec<String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../folder-shortcuts.json")).unwrap());
static BAR: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../bar-layout.json")).unwrap());
static THEMES: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../island-themes.json")).unwrap());
static DEFAULTS: LazyLock<Value> = LazyLock::new(|| {
    let mut prefs = json!({
        "folderShortcut":SHORTCUTS[0],"barLayout":*BAR,
        "devicePack":"original","dockPack":"original","size":52,"zoom":1.7,"gap":10,
        "position":"bottom","hide":false,"hideMaximized":false,"dockInset":8,"balanceIcons":true,"top":true,"alwaysShowTopBar":false,"bounce":true,"clickMotion":true,
        "preview":true,"volumeFeedback":true,"autoUpdates":true,"showRunning":true,
        "calendar":true,"autoStart":false,"display":"primary","theme":"moon","verticalControls":false,"matchIsland":true,
        "islandWeather":true,"islandAlerts":true,"islandPreview":false,
        "motion":true,"minimize":true,"barOpacity":28,"dockOpacity":48
    });
    let style: Value = serde_json::from_str(include_str!("../../../bar-style.json")).unwrap();
    prefs
        .as_object_mut()
        .unwrap()
        .extend(style.as_object().unwrap().clone());
    prefs
});

pub fn valid_layout(layout: &Value) -> bool {
    let Some(left) = layout["left"].as_array() else {
        return false;
    };
    let Some(right) = layout["right"].as_array() else {
        return false;
    };
    let Some(hidden) = layout["hidden"].as_array() else {
        return false;
    };
    let all: HashSet<&str> = ["left", "right"]
        .into_iter()
        .flat_map(|k| BAR[k].as_array().unwrap().iter())
        .filter_map(Value::as_str)
        .collect();
    if left.len() + right.len() != all.len()
        || left
            .iter()
            .chain(right)
            .filter_map(Value::as_str)
            .collect::<HashSet<_>>()
            != all
    {
        return false;
    }
    let mask = hidden
        .iter()
        .filter_map(Value::as_str)
        .collect::<HashSet<_>>();
    if mask.len() != hidden.len() || !mask.is_subset(&all) {
        return false;
    }
    layout.get("positions").is_none_or(|positions| {
        positions.as_object().is_some_and(|m| {
            m.iter().all(|(k, v)| {
                all.contains(k.as_str()) && v.as_f64().is_some_and(|x| (0.0..=1.0).contains(&x))
            })
        })
    })
}

fn migrate(layout: &mut Value) -> Option<bool> {
    let mut left = layout["left"].as_array()?.clone();
    let mut right = layout["right"].as_array()?.clone();
    let mut hidden = layout["hidden"].as_array()?.clone();
    let media =
        left.iter().chain(&right).any(|s| s == "media") && !hidden.iter().any(|s| s == "media");
    if !left.iter().chain(&right).any(|s| s == "folders") {
        left.push(json!("folders"));
    }
    if !left.iter().chain(&right).any(|s| s == "shelf") {
        let side = if left.iter().any(|v| v == "folders") {
            &mut left
        } else {
            &mut right
        };
        let pos = side.iter().position(|v| v == "folders")?;
        side.insert(pos + 1, json!("shelf"));
    }
    for list in [&mut left, &mut right, &mut hidden] {
        list.retain(|s| s != "media");
    }
    layout["left"] = json!(left);
    layout["right"] = json!(right);
    layout["hidden"] = json!(hidden);
    if let Some(pos) = layout["positions"].as_object_mut() {
        pos.remove("media");
    }
    Some(media)
}
fn valid_pref(key: &str, v: &Value) -> bool {
    let s = v.as_str().unwrap_or_default();
    let range = |min: u64, max: u64| v.as_u64().is_some_and(|x| (min..=max).contains(&x));
    match key {
        "downloadLink" | "hoverDetails" | "dragWake" | "islandFloat" | "quietAlerts"
        | "autoAudio" | "rememberLevel" | "lowBattery" | "screenFilter" | "followDock"
        | "multiDock" | "micKey" | "queryKey" | "quietHours" | "showStats" => v.is_boolean(),
        "barLayout" => valid_layout(v),
        "display" => !s.is_empty() && s.len() <= 512 && !s.contains('\0'),
        "folderShortcut" => s == "off" || SHORTCUTS.iter().any(|k| k == s),
        "islandTheme" => THEMES.get(s).is_some(),
        "devicePack" => matches!(s, "original" | "tabler" | "solid" | "duotone" | "fluent"),
        "dockPack" => matches!(s, "original" | "aurora" | "porcelain" | "night" | "mono"),
        "dateFormat" => matches!(s, "short" | "long" | "iso" | "slash" | "md" | "none"),
        "timeFormat" => matches!(s, "12" | "24"),
        "theme" => matches!(
            s,
            "ocean" | "pearl" | "ink" | "dawn" | "night" | "sea" | "matte" | "moon"
        ),
        "position" => matches!(s, "bottom" | "left" | "right"),
        "barIconSize" => range(12, 26),
        "barGap" => range(4, 32),
        "size" => range(36, 72),
        "gap" => range(6, 18),
        "dockInset" => range(0, 32),
        "zoom" => v.as_f64().is_some_and(|x| (1.0..=2.0).contains(&x)),
        "barOpacity" | "dockOpacity" => range(0, 100),
        _ => DEFAULTS[key].is_boolean() && v.is_boolean(),
    }
}

pub fn key(path: &str) -> String {
    path.trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_lowercase()
}
fn normalize_path(s: &str) -> Option<String> {
    if s.contains('\0') || s.len() > 32767 {
        return None;
    }
    let path = Path::new(s);
    if !path.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            std::path::Component::CurDir => (),
            _ => normalized.push(c.as_os_str()),
        }
    }
    Some(normalized.to_string_lossy().into_owned())
}
pub fn merge(existing: &[String], paths: &[String], limit: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    existing
        .iter()
        .chain(paths)
        .filter_map(|s| normalize_path(s))
        .filter(|s| seen.insert(key(s)))
        .take(limit)
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub prefs: Value,
    pub pins: Vec<Pin>,
    pub folder_paths: Vec<String>,
    pub shelf_paths: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calendar_reminders: Vec<reminders::Reminder>,
    #[serde(flatten)]
    pub(crate) extra: BTreeMap<String, Value>,
}
impl Default for Config {
    fn default() -> Self {
        let win =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()));
        let pins = [
            ("文件资源管理器", "explorer.exe"),
            ("记事本", r"System32\notepad.exe"),
            ("计算器", r"System32\calc.exe"),
            ("画图", r"System32\mspaint.exe"),
            ("终端", r"System32\cmd.exe"),
            ("任务管理器", r"System32\Taskmgr.exe"),
        ]
        .into_iter()
        .map(|(name, file)| Pin {
            name: name.into(),
            path: win.join(file).to_string_lossy().into_owned(),
            ..Default::default()
        })
        .collect();
        Self {
            pins,
            prefs: DEFAULTS.clone(),
            folder_paths: vec![],
            shelf_paths: vec![],
            calendar_reminders: vec![],
            extra: BTreeMap::new(),
        }
    }
}
impl Config {
    pub fn parse(bytes: &[u8]) -> io::Result<Self> {
        let mut cfg: Self =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))?;
        cfg.pins = pins::normalize(cfg.pins);
        let prefs = &mut cfg.prefs;
        if !prefs.is_object() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "偏好设置格式无效",
            ));
        }
        if !valid_layout(&prefs["barLayout"]) {
            let media = migrate(&mut prefs["barLayout"]).unwrap_or(false);
            if !prefs["islandMusic"].is_boolean() {
                prefs["islandMusic"] = json!(media);
            }
        }
        for (k, v) in DEFAULTS.as_object().unwrap() {
            if !valid_pref(k, &prefs[k]) {
                prefs[k] = v.clone();
            }
        }
        cfg.shelf_paths = merge(&[], &cfg.shelf_paths, SHELF_LIMIT);
        cfg.folder_paths = merge(&[], &cfg.folder_paths, usize::MAX);
        Ok(cfg)
    }
    pub fn apply(&mut self, patch: &Value) -> bool {
        let Some(m) = patch.as_object() else {
            return false;
        };
        if m.is_empty() || m.iter().any(|(k, v)| !valid_pref(k, v)) {
            return false;
        }
        self.prefs.as_object_mut().unwrap().extend(m.clone());
        true
    }
    pub fn on(&self, k: &str) -> bool {
        self.prefs[k] == true
    }
    pub fn text(&self, k: &str) -> &str {
        self.prefs[k].as_str().unwrap_or_default()
    }
    pub fn num(&self, k: &str) -> f64 {
        self.prefs[k].as_f64().unwrap_or_default()
    }
    pub fn visible(&self, k: &str) -> bool {
        self.on("top")
            && !self.prefs["barLayout"]["hidden"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == k)
    }
    pub fn island(&self) -> bool {
        self.on("centerClock") && self.on("clockStatus") && self.visible("calendar")
    }
    pub fn brightness(&self) -> bool {
        self.island() || (self.visible("brightness") && self.on("brightnessPercent"))
    }
}

/// Save to an exclusive temporary file in the same directory. Mutations only
/// become visible after replace succeeds, including group and shortcut edits.
pub struct Store {
    path: PathBuf,
    cfg: Config,
    original: Option<Vec<u8>>,
    pub checkpoint_pending: bool,
    pub recovered: bool,
}
impl Store {
    pub fn load(root: &Path, bundled: &Path) -> io::Result<Self> {
        let path = root.join("dock.json");
        let mut recovered = false;
        let (cfg, original) = match fs::read(&path) {
            Ok(bytes) => match Config::parse(&bytes) {
                Ok(cfg) => (cfg, Some(bytes)),
                Err(error) => {
                    // Never turn a read/permission error into a settings reset. Only
                    // replace malformed JSON if a separately validated copy exists.
                    let Some((cfg, good)) = fs::read(root.join("dock.last-good.json"))
                        .ok()
                        .and_then(|data| Config::parse(&data).ok().map(|cfg| (cfg, data)))
                    else {
                        return Err(error);
                    };
                    let mut bad = tempfile::Builder::new()
                        .prefix("dock.damaged-")
                        .suffix(".json")
                        .tempfile_in(root)?;
                    bad.write_all(&bytes)?;
                    bad.as_file().sync_all()?;
                    bad.keep()?;
                    Self::write_copy(&path, &good)?;
                    recovered = true;
                    (cfg, Some(good))
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let mut config = Config::default();
                if let Ok(data) = fs::read(bundled.join("personal.json")) {
                    config.pins = pins::normalize(serde_json::from_slice(&data)?);
                }
                (config, None)
            }
            Err(e) => return Err(e),
        };
        Ok(Self {
            cfg,
            path,
            checkpoint_pending: original.is_some(),
            recovered,
            original,
        })
    }
    fn write_copy(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn checkpoint(&self) -> io::Result<()> {
        let data = fs::read(&self.path)?;
        // A different program may have edited the file since we last saved.
        // Never promote unreadable data to the recovery copy.
        if Config::parse(&data)? != self.cfg {
            return Err(io::Error::other("配置已由其他程序修改"));
        }
        let dest = self.path.with_file_name("dock.last-good.json");
        if fs::read(&dest).is_ok_and(|previous| previous == data) {
            return Ok(());
        }
        Self::write_copy(&dest, &data)
    }
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) -> io::Result<bool> {
        let mut next = self.cfg.clone();
        f(&mut next);
        if self.cfg == next {
            return Ok(false);
        }
        let root = self.path.parent().unwrap();
        if let Some(bytes) = self.original.as_ref() {
            let backup = root.join("dock.pre-rust.json");
            if !backup.exists() {
                let mut tmp = tempfile::NamedTempFile::new_in(root)?;
                tmp.write_all(bytes)?;
                tmp.as_file().sync_all()?;
                tmp.persist_noclobber(&backup)?;
            }
        }
        let mut tmp = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer_pretty(&mut tmp, &next)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&self.path)?;
        self.cfg = next;
        self.original = None;
        self.checkpoint_pending = true;
        Ok(true)
    }
}
impl std::ops::Deref for Store {
    type Target = Config;
    fn deref(&self) -> &Self::Target {
        &self.cfg
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_settings_require_a_valid_checkpoint_and_keep_the_original_bytes() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        let path = dir.join("dock.json");
        let good = dir.join("dock.last-good.json");
        let broken = br#"{"prefs":"#;
        fs::write(&path, broken).unwrap();
        assert!(Store::load(dir, dir).is_err());
        fs::write(&good, b"null").unwrap();
        assert!(Store::load(dir, dir).is_err());
        assert_eq!(fs::read(&path).unwrap(), broken);
        fs::write(&path, br#"{"pins":[],"future":7}"#).unwrap();
        let mut store = Store::load(dir, dir).unwrap();
        store.set(|s| s.prefs["top"] = json!(false)).unwrap();
        store.checkpoint().unwrap();
        fs::write(&path, broken).unwrap();
        assert!(store.checkpoint().is_err());
        let restored = Store::load(dir, dir).unwrap();
        assert!(restored.recovered);
        assert_eq!(restored.extra["future"], 7);
        assert!(!restored.on("top"));
        assert_eq!(fs::read(path).unwrap(), fs::read(good).unwrap());
        assert!(fs::read_dir(dir).unwrap().flatten().any(|entry| entry
            .file_name()
            .to_string_lossy()
            .starts_with("dock.damaged-")
            && fs::read(entry.path()).unwrap() == broken));
    }
    #[test]
    fn v0175_round_trip_keeps_all_fields() {
        // Optional read-only compatibility check. Only the selected file is
        // read. No launch, save, log, or user paths in assertion diagnostics.
        let input=match std::env::var_os("LUMA_CHECK_CONFIG"){
            Some(f)=>fs::read(f).expect("cannot read selected 0.17.5 profile"),
            None=>serde_json::to_vec(&json!({
                "prefs":{"barLayout":*BAR,"dockOpacity":0,"barOpacity":0,"centerClock":true,
                         "islandMusic":true,"weatherCity":{"name":"示例城市","timezone":"Asia/Shanghai"}},
                "pins":[{"name":"例子","path":r"C:\Example\a.exe","icon":"custom.png","args":["/test","A B"]}],
                "folderPaths":[r"C:\Example"],"shelfPaths":[r"C:\Example\文档.txt"],"extension":21
            })).unwrap()
        };
        let original: Value =
            serde_json::from_slice(input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&input)).unwrap();
        let config = Config::parse(&input).unwrap();
        let saved = serde_json::to_value(&config).unwrap();
        for (k, v) in original.as_object().unwrap() {
            if k == "prefs" {
                for (name, value) in v.as_object().unwrap() {
                    assert!(saved[k][name] == *value, "preference changed: {name}");
                }
            } else {
                assert!(saved[k] == *v, "persisted field changed: {k}");
            }
        }
        assert!(Config::parse(&serde_json::to_vec(&config).unwrap()).unwrap() == config);
    }
    #[test]
    fn migrates_media_and_keeps_custom_layout() {
        let mut old = BAR.clone();
        old["left"].as_array_mut().unwrap().retain(|v| v != "shelf");
        old["right"].as_array_mut().unwrap().push(json!("media"));
        old["positions"] = json!({"media":0.7,"volume":0.3});
        let mut cfg = Config::parse(
            &serde_json::to_vec(
                &json!({"prefs":{"barLayout":old,"unknown":8,"centerClock":false}}),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(cfg.prefs["unknown"], 8);
        assert_eq!(cfg.prefs["barLayout"]["positions"], json!({"volume":0.3}));
        assert!(cfg.on("islandMusic"));
        assert!(!cfg.island());
        assert!(!cfg.apply(&json!({"top":false,"barGap":99})));
        assert!(cfg.on("top"));
        assert!(cfg.apply(&json!({"brightnessPercent":false})));
        assert!(!cfg.brightness());
    }
    #[test]
    fn save_is_atomic_and_backs_up_once() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("dock.json");
        let bytes = br#"{"pins":[],"prefs":{"size":54},"future":17}"#;
        fs::write(&f, bytes).unwrap();
        let mut store = Store::load(t.path(), t.path()).unwrap();
        assert!(!store.set(|_| {}).unwrap());
        assert!(store.set(|c| c.prefs["top"] = json!(false)).unwrap());
        assert!(store.set(|c| c.prefs["top"] = json!(true)).unwrap());
        assert_eq!(
            fs::read(t.path().join("dock.pre-rust.json")).unwrap(),
            bytes
        );
        let read = Store::load(t.path(), t.path()).unwrap();
        assert_eq!(read.extra["future"], 17);
        assert!(read.pins.is_empty());
        store.path = t.path().join("missing").join("dock.json");
        assert!(store.set(|c| c.pins.push(Pin::new("bad".into()))).is_err());
        assert!(store.pins.is_empty());
    }
    #[test]
    fn preserves_order_and_caps_shelf() {
        let mut paths = vec![
            "D:/Temp/a/".into(),
            r"d:\temp\A".into(),
            "relative".into(),
            r"D:\Temp\b\..\c".into(),
        ];
        assert_eq!(merge(&[], &paths, 100), [r"D:\Temp\a", r"D:\Temp\c"]);
        paths.extend((0..300).map(|i| format!("D:/Temp/{i}")));
        assert_eq!(merge(&[], &paths, SHELF_LIMIT).len(), 200);
    }
}
