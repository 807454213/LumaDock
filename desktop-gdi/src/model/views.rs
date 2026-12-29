//! Snapshots are scoped to the visible surface. Decoded images belong to the painter.
use super::{
    geometry::{Dock, Mode, Panel},
    pins::leaves,
    Config,
};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Dock,
    Finder,
    Quick,
    Settings,
}
pub struct Ui {
    pub items: Vec<Value>,
    pub active: String,
    pub devices: Value,
    pub hardware: Value,
    pub hotspot: Value,
    pub media: Value,
    pub accessory: Value,
    pub message: Value,
    pub listener: &'static str,
    pub download: Option<(usize, u64)>,
    pub just_downloaded: bool,
    pub updates: Value,
    pub displays: Vec<Value>,
    pub shortcut: Option<String>,
    pub deadline: u64,
    pub reminder_alert: Vec<Value>,
    pub timer: super::countdown::Countdown,
    pub login_revision: u64,
    pub update_focus: u64,
    pub dock: Dock,
    pub hidden: bool,
    pub panel: Option<Panel>,
    pub bar_plate: bool,
    pub dock_plate: bool,
}
impl Ui {
    pub fn new(dock: Dock) -> Self {
        Self {
            items: Vec::new(),
            active: "桌面".into(),
            devices: json!({"awake":false}),
            hardware: json!({}),
            hotspot: json!({}),
            media: json!({}),
            accessory: Value::Null,
            message: Value::Null,
            listener: "",
            download: None,
            just_downloaded: false,
            updates: json!({"checking":false,"current":env!("CARGO_PKG_VERSION"),"runtime":"Rust","available":null,"progress":null}),
            displays: Vec::new(),
            shortcut: None,
            deadline: 0,
            reminder_alert: Vec::new(),
            timer: Default::default(),
            login_revision: 0,
            update_focus: 0,
            dock,
            hidden: false,
            panel: None,
            bar_plate: false,
            dock_plate: false,
        }
    }
    pub fn mode(&self) -> Option<Mode> {
        self.panel.as_ref().map(|p| p.mode)
    }
    pub fn is(&self, m: Mode) -> bool {
        self.mode() == Some(m)
    }
    pub fn item(&self, path: &str) -> Option<&Value> {
        self.items
            .iter()
            .chain(leaves(&self.items))
            .find(|v| v["path"] == path)
    }
    pub fn quick(&self, c: &Config) -> Value {
        use Mode::*;
        let Some(panel) = self.panel.as_ref() else {
            return json!({"quickOpen":false});
        };
        let mut v = json!({"prefs":c.prefs,"quickOpen":true,"quickMode":panel.mode,"quickFrame":panel.frame,"fromCenter":panel.from_center});
        if panel.island {
            v["island"] = json!(true);
            v["forecast"] = json!(panel.forecast);
        }
        if panel.mode.device() {
            v["devices"] = self.devices.clone();
        }
        match panel.mode {
            Brightness | Battery | Volume => {
                let key = panel.mode.key();
                if let Some(value) = self.hardware.get(key) {
                    v["hardware"] = json!({(key):value});
                }
                if panel.mode == Volume {
                    v["soundPage"] = json!(panel.sound);
                }
            }
            Media => {
                v["media"] = self.media.clone();
                v["expanded"] = json!(panel.expanded);
            }
            Controls => {
                v["hotspot"] = self.hotspot.clone();
                if c.island()
                    && c.on("islandMusic")
                    && self.media["title"].as_str().is_some_and(|t| !t.is_empty())
                {
                    v["media"] = self.media.clone();
                }
            }
            Folders => {
                v["activeFolderShortcut"] = json!(self.shortcut);
                v["folderPaths"] = json!(c.folder_paths);
                if panel.preview {
                    v["folderPreview"] = Value::Bool(true);
                    if panel.shelf_x.is_some() {
                        v["shelfPaths"] = json!(c.shelf_paths);
                    }
                }
            }
            Shelf => {
                v["shelfPaths"] = json!(c.shelf_paths);
                if panel.preview {
                    v["shelfPreview"] = Value::Bool(true);
                }
            }
            Calendar => {
                v["reminders"] = Value::Array(
                    c.calendar_reminders
                        .iter()
                        .map(super::reminders::Reminder::view)
                        .collect(),
                );
                if !self.reminder_alert.is_empty() {
                    v["alerts"] = json!(self.reminder_alert);
                }
            }
            Timer => v["timer"] = json!(self.timer),
            Power => v["deadline"] = json!(self.deadline),
            Group => v["group"] = json!(panel.group.as_deref().and_then(|s| self.item(s))),
            _ => (),
        }
        v
    }
    pub fn snapshot(&self, role: Role, c: &Config) -> Value {
        match role {
            Role::Dock => {
                json!({"prefs":c.prefs,"items":self.items,"geo":self.dock,"hidden":self.hidden,"nativePlate":self.dock_plate})
            }
            Role::Finder => {
                let mut data = json!({"prefs":c.prefs,"devices":self.devices,"active":self.active,"media":self.media,
                    "shelfCount":c.shelf_paths.len(),"deadline":self.deadline,"quickOpen":self.panel.is_some(),
                    "joined":self.panel.as_ref().is_some_and(|p|p.island),"quickMode":self.panel.as_ref().map(Panel::bar_mode),"nativePlate":self.bar_plate});
                if self.timer.active() {
                    data["timer"] = json!(self.timer);
                }
                if c.island() {
                    if c.on("islandAlerts") && self.message.is_object() {
                        data["message"] = self.message.clone();
                        if c.on("hoverDetails") {
                            data["message"]["hoverOnly"] = json!(true);
                        }
                    }
                    if let Some(alert) = self.reminder_alert.first() {
                        data["reminderAlert"] = json!({"title":alert["title"],"time":alert["time"],"count":self.reminder_alert.len()});
                    }
                    if !self.accessory.is_null() {
                        data["accessory"] = self.accessory.clone();
                    }
                    if self.just_downloaded && c.on("downloadLink") {
                        data["download"] = json!({"complete":true});
                    } else if let Some((count, bytes)) = self.download {
                        data["download"] = json!({"count":count,"bytes":bytes});
                    }
                }
                let p = &self.updates["progress"];
                if p["stats"].is_object() && p["percent"].is_number() {
                    data["updateProgress"] = json!({"label":p["label"],"percent":p["percent"]});
                }
                data
            }
            Role::Quick => self.quick(c),
            Role::Settings => {
                json!({"prefs":c.prefs,"devices":self.devices,"displays":self.displays,"updateInfo":self.updates,
                "listener":self.listener,"loginRevision":self.login_revision,"updateFocus":self.update_focus,"activeFolderShortcut":self.shortcut})
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::geometry::Rect;
    #[test]
    fn native_surfaces_only_receive_their_own_state() {
        let c = Config::default();
        let mut ui = Ui::new(Dock::new(&c, Rect::new(0., 39., 1920., 1000.), 6));
        ui.items = vec![json!({"path":"a","wins":[]})];
        let before = ui.snapshot(Role::Dock, &c);
        ui.active = "Other".into();
        assert_eq!(before, ui.snapshot(Role::Dock, &c));
        assert!(before.get("icons").is_none());
        assert!(ui.snapshot(Role::Finder, &c).get("items").is_none());
        ui.updates["progress"] = json!({"stats":{"speed":99},"label":"下载","percent":21});
        assert_eq!(
            ui.snapshot(Role::Finder, &c)["updateProgress"],
            json!({"label":"下载","percent":21})
        );
        assert_eq!(ui.quick(&c), json!({"quickOpen":false}));
        ui.panel = Some(Panel::new(Mode::Calendar, 300., 1));
        let calendar = ui.quick(&c);
        assert!(calendar.get("devices").is_none() && calendar.get("hardware").is_none());
    }
}
