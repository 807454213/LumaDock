//! The island only owns small summaries. Device permissions and commands
//! still belong to the existing panels. No extra polling thread or process.
use super::*;
use crate::services::{connected_classic, transfers};

#[derive(Default)]
pub(super) struct Links {
    active: bool,
    generation: u64,
    watcher: Option<transfers::Watch>,
    pub(super) completed: Option<std::path::PathBuf>,
    retry_ms: u64,
    reading: bool,
    pub(super) last_read: Option<Instant>,
    devices: Connections,
}
#[derive(Default)]
struct Connections {
    classic: bool,
    le: bool,
    connected: Vec<String>,
    selected: String,
    serial: u64,
    low: Option<(String, u64)>,
}
impl Connections {
    // The cheap background snapshot only covers Classic devices. Never
    // interpret a missing LE row in that snapshot as a disconnection.
    fn apply(
        &mut self,
        rows: &[Value],
        full: bool,
        current: &Value,
        store: &model::Config,
    ) -> Value {
        let mut result = Value::Null;
        let mut rank = 0;
        let mut ids = Vec::new();
        if !full {
            ids.extend(
                self.connected
                    .iter()
                    .filter(|s| s.starts_with("ble:"))
                    .cloned(),
            );
            if self.selected.starts_with("ble:") {
                result = current.clone();
                rank = 4;
            }
        }
        let mut selected = self.selected.clone();
        for row in rows.iter().filter(|r| r["connected"] == true) {
            let id = string(&row["id"]);
            if id.is_empty() {
                continue;
            }
            ids.push(id.to_owned());
            let seen = if id.starts_with("ble:") {
                self.le
            } else {
                self.classic
            };
            let fresh = seen && !self.connected.iter().any(|k| k == id);
            let icon = store
                .bluetooth_icon(id)
                .unwrap_or_else(|| model::bluetooth::detect(row));
            let warning = self
                .low
                .as_ref()
                .filter(|(key, _)| key == id)
                .map(|(_, p)| *p);
            let priority = if warning.is_some() {
                16
            } else if fresh {
                8
            } else if self.selected == id {
                4
            } else {
                0
            } + if matches!(icon, "headphones" | "speaker") {
                2
            } else {
                1
            };
            if priority <= rank {
                continue;
            }
            rank = priority;
            selected = id.to_owned();
            let percent = row["battery"].as_u64().filter(|n| *n <= 100);
            let name = string(&row["name"]).chars().take(60).collect::<String>();
            result = json!({"name":name,"icon":icon,"battery":percent});
            if let Some(p) = warning {
                result["low"] = json!(true);
                result["battery"] = json!(p);
            }
        }
        self.low = None;
        self.connected = ids;
        self.classic = true;
        self.le |= full;
        if rank >= 8 {
            self.serial = self.serial.wrapping_add(1);
        }
        if !result.is_null() {
            result["serial"] = json!(self.serial);
        }
        self.selected = if rank == 0 { String::new() } else { selected };
        result
    }
}
impl App {
    pub(super) fn sync_island(&mut self) {
        let enabled = self.store.island();
        if enabled == self.island.active {
            return;
        }
        let generation = self.island.generation + 1;
        self.island = Links {
            active: enabled,
            generation,
            ..Default::default()
        };
        self.ui.download = None;
        self.ui.just_downloaded = false;
        self.ui.accessory = Value::Null;
        self.cancel(Timer::Accessory);
        self.cancel(Timer::RetryDownloads);
        self.mark(Role::Finder);
        if !enabled {
            self.accessory_event();
            return;
        }
        self.schedule(Timer::Accessory, 950);
        self.watch_downloads();
    }
    pub(super) fn watch_downloads(&mut self) {
        if !self.island.active || self.island.watcher.is_some() {
            return;
        }
        let generation = self.island.generation;
        // Benchmarks watch only their own temporary profile.
        let sandbox = self
            .paths
            .test
            .then(|| self.paths.profile.join("downloads"));
        self.worker(
            move || {
                if let Some(path) = &sandbox {
                    fs::create_dir_all(path).ok()?;
                }
                sandbox
                    .or_else(transfers::directory)
                    .and_then(transfers::Watch::open)
            },
            move |app, w| {
                if app.island.generation == generation {
                    app.accept_watch(w);
                }
            },
        );
    }
    fn accept_watch(&mut self, watch: Option<transfers::Watch>) {
        // No timer while healthy. Re-resolve the known folder on failure,
        // including after a redirected Downloads folder becomes available.
        if watch.is_none() {
            self.island.retry_ms = (self.island.retry_ms * 2).clamp(5000, 120000);
            self.schedule(Timer::RetryDownloads, self.island.retry_ms);
        } else {
            self.island.retry_ms = 0;
        }
        self.island.watcher = watch;
    }
    pub(super) fn accessory_event(&mut self) {
        if self.island.active || self.store.on("autoAudio") || self.store.on("lowBattery") {
            self.schedule(Timer::Accessory, 650);
        }
    }
    pub(super) fn read_accessories(&mut self) {
        if self.island.reading
            || ((!self.island.active || self.desktop.tucked)
                && !self.store.on("autoAudio")
                && !self.store.on("lowBattery"))
        {
            return;
        }
        self.island.reading = true;
        let generation = self.island.generation;
        let start = Instant::now();
        self.worker(connected_classic, move |app, rows| {
            if app.island.generation != generation {
                return;
            }
            app.island.reading = false;
            if app.island.last_read.is_some_and(|t| t > start) {
                return;
            }
            app.island.last_read = Some(start);
            if let Some(v) = rows {
                app.observe_accessories(&v, false);
            }
        });
    }
    pub(super) fn observe_accessories(&mut self, rows: &[Value], full: bool) {
        self.island.last_read = Some(Instant::now());
        self.island.devices.low = self.bt_audio(rows, full);
        if !self.island.active {
            return;
        }
        let next = self
            .island
            .devices
            .apply(rows, full, &self.ui.accessory, &self.store);
        if next != self.ui.accessory {
            self.ui.accessory = next;
            self.mark(Role::Finder);
        }
    }
    pub(super) fn check_downloads(&mut self, now: Instant) {
        if !self.island.watcher.as_mut().is_some_and(|w| w.due(now)) {
            return;
        }
        let generation = self.island.generation;
        let mut w = self.island.watcher.take().unwrap();
        w.link = self.store.on("downloadLink");
        self.worker(
            move || w.read(),
            move |app, (mut watcher, summary)| {
                if app.island.generation != generation {
                    return;
                }
                if let Some(p) = watcher
                    .as_mut()
                    .and_then(|w| w.done.take())
                    .filter(|_| app.store.on("downloadLink") && !app.desktop.tucked)
                {
                    app.island.completed = Some(p);
                    app.ui.just_downloaded = true;
                    app.mark(Role::Finder);
                    app.schedule(Timer::RecentDownload, 6500);
                }
                app.accept_watch(watcher);
                if app.ui.download != summary {
                    app.ui.download = summary;
                    app.mark(Role::Finder);
                }
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silent_baseline_deduplication_and_le_survival() {
        let mut c = Connections::default();
        let mut cfg = model::Config::default();
        let mut v = c.apply(&[], false, &Value::Null, &cfg);
        let le = json!({"id":"ble:mouse","name":"Mouse","connected":true,"battery":255});
        v = c.apply(std::slice::from_ref(&le), true, &v, &cfg);
        assert_eq!(v["serial"], 0);
        assert!(v["battery"].is_null());
        assert_eq!(c.apply(&[], false, &v, &cfg), v);
        let hp = json!({"id":"hp","name":"Buds","deviceIcon":"headphones","battery":52,"connected":true});
        v = c.apply(std::slice::from_ref(&hp), false, &v, &cfg);
        assert_eq!(v["serial"], 1);
        assert_eq!(v["battery"], 52);
        cfg.set_bluetooth_icon("hp", "speaker");
        v = c.apply(&[hp.clone(), le], true, &v, &cfg);
        assert_eq!(v["serial"], 1);
        assert_eq!(v["icon"], "speaker");
        assert!(c.apply(&[], true, &v, &cfg).is_null());
        assert_eq!(c.apply(&[hp], false, &Value::Null, &cfg)["serial"], 2);
    }
}
