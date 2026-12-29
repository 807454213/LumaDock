//! AV and radio share a process and nothing else. Each lane coalesces
//! writes by key, and verifies only its own reply. Slow WinRT permission
//! prompts cannot stall a slider, or reset the audio process on timeout.
use super::*;
use super::{hardware::Hardware, radios::Networks};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Write {
    key: &'static str,
    value: i32,
}
#[derive(Default)]
struct Lane {
    active: bool,
    pending: VecDeque<Write>,
    verifying: Option<Write>,
}
impl Lane {
    fn enqueue(&mut self, item: Write) {
        if let Some(old) = self.pending.iter_mut().find(|old| old.key == item.key) {
            *old = item;
        } else {
            self.pending.push_back(item);
        }
    }
}
#[derive(Default)]
pub(super) struct Devices {
    lanes: [Lane; 2],
    pub hardware: Hardware,
    pub networks: Networks,
    watching_audio: bool,
    hotspot_read: bool,
    hotspot_write: bool,
}
fn percent(v: &Value) -> Option<i32> {
    v.as_f64().map(|n| n.round().clamp(0., 100.) as i32)
}
fn valid_write(key: &str, v: &Value) -> Option<Write> {
    let key = match key {
        "muted" => "muted",
        "volume" => "volume",
        "wifi" => "wifi",
        "bluetooth" => "bluetooth",
        _ => return None,
    };
    let value = if key == "volume" {
        percent(v)?
    } else {
        v.as_bool()? as i32
    };
    Some(Write { key, value })
}
fn controls_accepted(v: &Value, w: Write) -> bool {
    let actual = &v[w.key];
    if w.key == "volume" {
        actual
            .as_i64()
            .is_some_and(|x| (x - w.value as i64).abs() <= 1)
    } else {
        actual.as_bool() == Some(w.value == 1)
    }
}
impl App {
    pub(super) fn start_devices(&mut self) {
        self.ui.devices = json!({"volume":null,"muted":null,"brightness":null,"brightnessWritable":false,"wifi":null,"bluetooth":null,"awake":false});
        self.ui.hotspot =
            json!({"enabled":null,"available":false,"busy":false,"clients":0,"error":null});
        self.refresh_devices();
        self.sync_brightness(true);
    }
    pub(super) fn devices_changed(&mut self) {
        self.mark(Role::Settings);
        self.mark(Role::Finder);
        if self.ui.mode().is_some_and(Mode::device) {
            self.mark(Role::Quick);
            if self.ui.is(Mode::Controls) {
                self.position_panel();
            }
        }
    }
    pub(super) fn refresh_devices(&mut self) {
        self.device_timer(Timer::Control);
        self.device_timer(Timer::Radio);
    }
    pub(super) fn device_page(&mut self, old: Option<Mode>, next: Option<Mode>) {
        self.cancel(Timer::Hotspot);
        self.cancel(Timer::Hardware);
        if old == Some(Mode::Volume) || next == Some(Mode::Volume) {
            self.audio_page();
        }
        if next.is_some_and(Mode::device) {
            self.refresh_devices();
        } else {
            self.schedule(Timer::Radio, 30000);
        }
        if next == Some(Mode::Controls) {
            self.ui.hotspot["busy"] = json!(true);
            self.ui.hotspot["error"] = Value::Null;
            self.device_timer(Timer::Hotspot);
        }
        if matches!(
            next,
            Some(Mode::Controls | Mode::Brightness | Mode::Battery)
        ) {
            self.hardware_poll();
        }
    }
    pub(super) fn device_timer(&mut self, t: Timer) {
        match t {
            Timer::Control => {
                self.lane(0, None);
                let live = matches!(self.ui.mode(), Some(Mode::Volume | Mode::Controls));
                self.schedule(
                    t,
                    if self.devices.watching_audio && !live {
                        30000
                    } else {
                        5000
                    },
                );
            }
            Timer::Radio => {
                // Reuse the radio cadence as a fallback for missed hotplug messages.
                if self
                    .island
                    .last_read
                    .is_some_and(|t| t.elapsed() >= Duration::from_secs(29))
                {
                    self.accessory_event();
                }
                self.lane(1, None);
                self.schedule(
                    t,
                    if matches!(
                        self.ui.mode(),
                        Some(Mode::Controls | Mode::Wifi | Mode::Bluetooth)
                    ) {
                        5000
                    } else {
                        30000
                    },
                );
            }
            Timer::RadioResult => {
                if let Some(w) = self.devices.lanes[1].verifying.take() {
                    self.ask(Helper::Controls, "radio radios", 10000, move |app, v| {
                        app.finish_lane(1, Some(w), v)
                    });
                }
            }
            Timer::Hardware => self.hardware_poll(),
            Timer::Brightness => self.sync_brightness(!matches!(
                self.ui.mode(),
                Some(Mode::Brightness | Mode::Controls)
            )),
            Timer::Hotspot if self.ui.is(Mode::Controls) => {
                if !self.devices.hotspot_read && !self.devices.hotspot_write {
                    self.devices.hotspot_read = true;
                    self.ask(Helper::Hotspot, "status", 7000, |app, v| {
                        app.devices.hotspot_read = false;
                        if !app.devices.hotspot_write {
                            app.hotspot_publish(v, None);
                        }
                    });
                }
                self.schedule(t, 5000);
            }
            Timer::Peak => self.input_sample(),
            _ => {}
        }
    }
    pub(super) fn set_device(&mut self, req: Reply, arg: &Value) {
        let key = string(&arg["key"]);
        let v = &arg["value"];
        if self.intercept(format!("device:{key}")) {
            self.reply(req, false);
            return;
        }
        if key == "brightness" {
            let mut action =
                json!({"mode":"brightness","action":"set","id":self.primary()["id"],"value":v});
            if let Some(delta) = arg.get("delta") {
                action = json!({"mode":"brightness","action":"adjust","delta":delta});
            }
            self.hardware_action(req, &action);
            return;
        }
        if key == "awake" && v.is_boolean() {
            let on = self.shell.set_awake(v == true);
            self.ui.devices["awake"] = json!(on);
            self.ui.devices["error"] = if v == on {
                Value::Null
            } else {
                json!("无法更改常亮设置。")
            };
            self.devices_changed();
            self.reply(req, v == on);
            return;
        }
        if let Some(w) = valid_write(key, v).filter(|w| !self.ui.devices[w.key].is_null()) {
            self.lane(matches!(key, "wifi" | "bluetooth") as usize, Some(w));
            self.reply(req, true);
        } else {
            self.reply(req, false);
        }
    }
    pub(super) fn scene_levels(&mut self, volume: &Value, brightness: &Value) {
        if let Some(w) = valid_write("volume", volume) {
            self.lane(0, Some(w));
        }
        if brightness.as_u64().is_some_and(|v| (1..=100).contains(&v))
            && self.primary()["id"].is_string()
        {
            self.scene_brightness(brightness.clone());
        }
    }
    fn lane(&mut self, lane: usize, write: Option<Write>) {
        let q = &mut self.devices.lanes[lane];
        if q.active {
            if let Some(w) = write {
                q.enqueue(w);
            }
            return;
        }
        q.active = true;
        let (cmd, ms) = match (lane, write) {
            (0, None) => ("av get".into(), 7000),
            (0, Some(w)) => (
                format!(
                    "av {} {}",
                    if w.key == "muted" { "mute" } else { w.key },
                    w.value
                ),
                20000,
            ),
            (_, None) => ("radio radios".into(), 10000),
            (_, Some(w)) => (format!("radio {} {}", w.key, w.value), 60000),
        };
        self.ask(Helper::Controls, cmd, ms, move |app, v| {
            if lane == 1
                && write.is_some()
                && v.is_object()
                && v["error"].as_str().is_none_or(str::is_empty)
            {
                app.devices.lanes[1].verifying = write;
                app.schedule(Timer::RadioResult, 650);
            } else {
                app.finish_lane(lane, write, v);
            }
        });
    }
    fn finish_lane(&mut self, lane: usize, write: Option<Write>, v: Value) {
        if lane == 0 {
            self.devices.watching_audio = v["watching"] == true;
        }
        let state = &mut self.ui.devices;
        let before = state["volume"].clone();
        let mut changed = false;
        for key in if lane == 0 {
            ["volume", "muted"]
        } else {
            ["wifi", "bluetooth"]
        } {
            if state[key] != v[key] {
                state[key] = v[key].clone();
                changed = true;
            }
        }
        if let Some(w) = write {
            let ok = controls_accepted(&v, w);
            state["error"] = if ok {
                Value::Null
            } else {
                json!(v["error"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("系统未应用更改，请检查设备权限。"))
            };
            if w.key == "volume"
                && ok
                && self.store.on("volumeFeedback")
                && v["muted"] == false
                && v["error"].is_null()
                && v["volume"] != before
                && v["volume"].as_i64().is_some_and(|x| x > 0)
            {
                self.shell
                    .send(Role::Finder, &json!({"type":"volume","data":v["volume"]}));
            }
        }
        if changed || write.is_some() {
            if lane == 0 && self.store.on("rememberLevel") {
                self.route_event();
            }
            self.devices_changed();
        }
        let q = &mut self.devices.lanes[lane];
        q.active = false;
        if let Some(w) = q.pending.pop_front() {
            self.lane(lane, Some(w));
        }
    }
    fn hotspot_publish(&mut self, v: Value, expected: Option<bool>) {
        let enabled = v["enabled"].as_bool();
        let busy = v["busy"] == true;
        let available = v["available"] == true && (busy || enabled.is_some());
        let mut error = v["error"].as_str().filter(|s| !s.is_empty());
        if error.is_none() && !available {
            error = Some("热点暂不可用");
        }
        if error.is_none() && !busy && expected.is_some() && expected != enabled {
            error = Some("Windows 未确认热点切换");
        }
        self.ui.hotspot = json!({"enabled":enabled,"available":available,"busy":busy,
            "clients":if enabled==Some(true){v["clients"].as_u64().unwrap_or(0)}else{0},"error":error});
        if self.ui.is(Mode::Controls) {
            self.mark(Role::Quick);
            self.position_panel();
        }
    }
    pub(super) fn hotspot_set(&mut self, req: Reply, on: bool) {
        if self.intercept(format!("hotspot:{on}"))
            || self.devices.hotspot_write
            || self.ui.hotspot["busy"] == true
            || self.ui.hotspot["available"] != true
            || self.ui.hotspot["enabled"] == on
        {
            self.reply(req, false);
            return;
        }
        self.devices.hotspot_write = true;
        self.ui.hotspot["busy"] = json!(true);
        self.ui.hotspot["error"] = Value::Null;
        self.mark(Role::Quick);
        self.ask(
            Helper::Hotspot,
            if on { "on" } else { "off" },
            30000,
            move |app, v| {
                app.devices.hotspot_write = false;
                app.hotspot_publish(v, Some(on));
                app.reply(
                    req,
                    app.ui.hotspot["enabled"] == on && app.ui.hotspot["error"].is_null(),
                );
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slider_writes_coalesce_but_never_drop_mute() {
        let mut lane = Lane::default();
        for (key, value) in [
            ("volume", json!(41)),
            ("muted", json!(true)),
            ("volume", json!(70.5)),
        ] {
            lane.enqueue(valid_write(key, &value).unwrap());
        }
        assert_eq!(lane.pending.len(), 2);
        assert!(controls_accepted(&json!({"volume":70}), lane.pending[0]));
        assert!(!controls_accepted(&json!({"volume":69}), lane.pending[0]));
        assert!(controls_accepted(&json!({"muted":true}), lane.pending[1]));
        assert!(valid_write("wifi", &json!("yes")).is_none());
    }
}
