use super::*;

#[derive(Default)]
struct Queue {
    active: bool,
    writes: VecDeque<Value>,
}
impl Queue {
    fn enqueue(&mut self, req: Value) {
        let key = string(&req["action"]);
        if let Some(index) = self.writes.iter().position(|w| {
            w["action"] == key
                && (key == "adjust"
                    || key == "list"
                    || w["id"] == req["id"]
                    || matches!(key, "scheme" | "threshold" | "mode"))
        }) {
            if key == "adjust" {
                let delta = (self.writes[index]["delta"].as_i64().unwrap()
                    + req["delta"].as_i64().unwrap())
                .clamp(-100, 100);
                if delta == 0 {
                    self.writes.remove(index);
                } else {
                    self.writes[index]["delta"] = json!(delta);
                }
            } else {
                self.writes[index] = req;
            }
        } else {
            self.writes.push_back(req);
        }
    }
}
#[derive(Default)]
struct Peak {
    target: String,
    until: Option<Instant>,
    value: Option<Value>,
    active: bool,
    generation: u64,
}
#[derive(Default)]
pub(super) struct Hardware {
    queues: HashMap<Helper, Queue>,
    peak: Peak,
}
fn helper(mode: Mode) -> Helper {
    match mode {
        Mode::Brightness => Helper::Displays,
        Mode::Volume => Helper::Audio,
        Mode::Battery => Helper::Power,
        _ => unreachable!(),
    }
}
fn item<'a>(state: &'a Value, field: &str, id: &str) -> Option<&'a Value> {
    state[field].as_array()?.iter().find(|i| i["id"] == id)
}
fn command(mode: Mode, page: Sound, arg: &Value, state: &Value) -> Option<Value> {
    let action = arg["action"].as_str().unwrap_or("list");
    let mut req = json!({"action":action});
    if action == "list" {
        return Some(req);
    }
    if mode == Mode::Brightness && action == "adjust" {
        let d = arg["delta"]
            .as_i64()
            .filter(|v| *v != 0 && (-100..=100).contains(v))?;
        req["delta"] = json!(d);
        return Some(req);
    }
    let id = arg["id"].as_str().filter(|s| !s.is_empty())?;
    req["id"] = json!(id);
    let percent = || {
        arg["value"]
            .as_f64()
            .map(|n| n.round().clamp(0., 100.) as u32)
    };
    match mode {
        Mode::Battery => {
            req["scheme"] = json!(state["schemeId"].as_str().filter(|s| !s.is_empty())?);
            match action {
                "mode"
                    if matches!(id, "efficiency" | "balanced" | "performance")
                        && state["saver"] != true
                        && state["profile"].as_str().is_some_and(|s| !s.is_empty()) => {}
                "scheme" if state["plans"].get(id).is_some() => {}
                "threshold"
                    if !state["threshold"].is_null()
                        && id
                            .parse::<u8>()
                            .is_ok_and(|n| n <= 100 && id == n.to_string()) => {}
                _ => return None,
            }
        }
        Mode::Volume => match (page, action) {
            (Sound::Input, "mute-input") if item(state, "inputs", id)?["active"] == true => {
                req["value"] = json!(arg["value"].as_bool()?)
            }
            (Sound::Input, "select-input") if item(state, "inputs", id).is_some() => {}
            (Sound::Output, "select") if item(state, "items", id).is_some() => {}
            (Sound::Mixer, "app-volume") if item(state, "sessions", id).is_some() => {
                req["value"] = json!(percent()?)
            }
            (Sound::Mixer, "app-mute") if item(state, "sessions", id).is_some() => {
                req["value"] = json!(arg["value"].as_bool()?)
            }
            _ => return None,
        },
        Mode::Brightness if action == "set" && item(state, "items", id)?["writable"] == true => {
            req["value"] = json!(percent()?)
        }
        _ => return None,
    }
    Some(req)
}

fn ensure_result(mode: Mode, req: &Value, mut v: Value) -> Value {
    if !v.is_object() || mode != Mode::Battery && !v["items"].is_array() {
        v = json!({"items":[],"error":"暂时无法读取设备，请刷新重试。"});
    }
    let action = string(&req["action"]);
    let id = string(&req["id"]);
    let missing = |v: &Value| v.as_str().is_none_or(str::is_empty);
    if mode == Mode::Brightness {
        if !missing(&v["error"]) {
            v["error"] = json!(match string(&v["error"]) {
                "not-found" => "显示器已断开，请刷新列表。",
                "not-writable" => "显示器未开放亮度控制。",
                "readback-failed" => "更改后无法读取亮度。",
                "write-failed" => "未能写入亮度，请检查显示器控制权限。",
                "display-query-failed" => "无法读取显示器信息。",
                _ => "未能确认目标亮度，已重新读取显示器。",
            });
        } else if action == "set"
            && item(&v, "items", id)
                .and_then(|i| i["value"].as_f64())
                .is_none_or(|n| (n - req["value"].as_f64().unwrap_or(-100.)).abs() > 2.)
        {
            v["error"] = json!("显示器没有应用目标亮度，已显示回读值。");
        }
    } else if mode == Mode::Volume {
        if !v["inputs"].is_array() {
            v["inputs"] = json!([]);
            if missing(&v["inputError"]) {
                v["inputError"] = json!("无法读取输入设备，请刷新重试。");
            }
        }
        let on = item(&v, "inputs", id).filter(|i| i["active"] == true);
        if missing(&v["inputError"]) {
            if action == "select-input" && on.is_none() {
                v["inputError"] = json!("默认输入没有切换，请确认设备仍然在线。");
            } else if action == "mute-input" && on.is_none_or(|i| i["muted"] != req["value"]) {
                v["inputError"] = json!("未能确认麦克风静音状态，请重试。");
            }
        }
        if action == "select"
            && missing(&v["error"])
            && item(&v, "items", id).is_none_or(|i| i["active"] != true)
        {
            v["error"] = json!("默认输出没有切换，请确认设备仍然在线。");
        }
    }
    v
}

impl App {
    fn sound(&self) -> Sound {
        self.ui
            .panel
            .as_ref()
            .filter(|p| p.mode == Mode::Volume)
            .map_or(Sound::Output, |p| p.sound)
    }
    pub(super) fn primary(&self) -> &Value {
        self.ui.hardware["brightness"]["items"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|i| i["primary"] == true)
                    .or_else(|| a.first())
            })
            .unwrap_or(&Value::Null)
    }
    pub(super) fn sync_brightness(&mut self, immediate: bool) {
        self.cancel(Timer::Brightness);
        let watch = self.store.brightness() && !self.desktop.tucked;
        if immediate {
            self.queue(Mode::Brightness, json!({"action":"list"}));
        }
        if watch {
            self.schedule(Timer::Brightness, 90000);
        }
    }
    pub(super) fn audio_page(&mut self) {
        let page = self.sound();
        if page != Sound::Mixer {
            if let Some(data) = self.ui.hardware["volume"].as_object_mut() {
                data.remove("sessions");
                data.remove("mixerError");
            }
        }
        if page != Sound::Input {
            self.stop_peak(true);
        }
        if self.ui.is(Mode::Volume) {
            self.hardware_poll();
        }
    }
    pub(super) fn hardware_poll(&mut self) {
        let mode = match self.ui.mode() {
            Some(Mode::Controls | Mode::Brightness) => Mode::Brightness,
            Some(m @ (Mode::Volume | Mode::Battery)) => m,
            _ => return,
        };
        self.queue(mode, json!({"action":"list"}));
        self.schedule(
            Timer::Hardware,
            if mode == Mode::Volume { 1600 } else { 4800 },
        );
    }
    pub(super) fn hardware_action(&mut self, reply: Reply, arg: &Value) {
        let Some(m @ (Mode::Volume | Mode::Brightness | Mode::Battery)) =
            Mode::parse(string(&arg["mode"]))
        else {
            self.reply(reply, false);
            return;
        };
        let Some(req) = command(m, self.sound(), arg, &self.ui.hardware[m.key()]) else {
            self.reply(reply, false);
            return;
        };
        if req["action"] != "list"
            && self.intercept(format!("{}:{}", m.key(), string(&req["action"])))
        {
            self.reply(reply, false);
            return;
        }
        if req["action"] == "mute-input" && req["value"] == true {
            self.stop_peak(true);
        }
        if req["action"] == "set" && req["id"] == self.primary()["id"] {
            if let Some(q) = self.devices.hardware.queues.get_mut(&Helper::Displays) {
                q.writes.retain(|w| w["action"] != "adjust");
            }
        }
        self.queue(m, req);
        self.reply(reply, true);
    }
    pub(super) fn scene_brightness(&mut self, v: Value) {
        self.queue(
            Mode::Brightness,
            json!({"action":"set","id":self.primary()["id"],"value":v}),
        );
    }
    fn queue(&mut self, m: Mode, req: Value) {
        let q = self.devices.hardware.queues.entry(helper(m)).or_default();
        if q.active && req["action"] == "list" && m != Mode::Volume {
            return;
        }
        q.enqueue(req);
        self.drain(m);
    }
    fn drain(&mut self, m: Mode) {
        let h = helper(m);
        let q = self.devices.hardware.queues.get_mut(&h).unwrap();
        if q.active {
            return;
        }
        let Some(mut req) = q.writes.pop_front() else {
            return;
        };
        q.active = true;
        if m == Mode::Volume {
            if string(&req["action"]).starts_with("app-")
                || req["action"] == "list" && self.sound() == Sound::Mixer
            {
                req["page"] = json!("mixer");
            } else if self.sound() == Sound::Input {
                req["page"] = json!("input");
            }
        }
        self.ask(
            h,
            req.to_string(),
            if h == Helper::Displays { 15000 } else { 8000 },
            move |app, v| {
                let q = app.devices.hardware.queues.get_mut(&h).unwrap();
                q.active = false;
                if m == Mode::Brightness
                    && req["action"] == "list"
                    && q.writes.is_empty()
                    && !matches!(app.ui.mode(), Some(Mode::Controls | Mode::Brightness))
                {
                    app.pipes.release(h);
                }
                app.receive_hardware(m, &req, v);
                app.drain(m);
            },
        );
    }
    fn receive_hardware(&mut self, m: Mode, req: &Value, mut v: Value) {
        if req["page"] == "mixer" {
            if self.sound() != Sound::Mixer {
                return;
            }
            if !v["sessions"].is_array() {
                v = json!({"sessions":[],"mixerError":"无法读取应用音量，请刷新重试。"})
            }
            let target = &mut self.ui.hardware["volume"];
            target["sessions"] = v["sessions"].take();
            target["mixerError"] = v["mixerError"].take();
        } else {
            let result = ensure_result(m, req, v);
            if m == Mode::Volume {
                let peak = &self.devices.hardware.peak;
                if peak.until.is_some()
                    && item(&result, "inputs", &peak.target)
                        .is_none_or(|i| i["muted"] == true || i["active"] != true)
                {
                    self.stop_peak(result["inputError"].is_string());
                }
                if req["action"] == "select" {
                    self.refresh_devices();
                }
            }
            if self.ui.hardware[m.key()] == result && req["action"] == "list" {
                return;
            }
            self.ui.hardware[m.key()] = result;
            if m == Mode::Brightness {
                let writable = self.primary()["writable"] == true;
                self.ui.devices["brightness"] = self.primary()["value"].clone();
                self.ui.devices["brightnessWritable"] = json!(writable);
                self.devices_changed();
            }
        }
        if self.ui.is(m) {
            self.position_panel();
            self.mark(Role::Quick);
        }
    }
    fn stop_peak(&mut self, release: bool) {
        let peak = &mut self.devices.hardware.peak;
        if peak.until.take().is_none() {
            return;
        }
        peak.generation += 1;
        peak.target.clear();
        peak.value = None;
        self.cancel(Timer::Peak);
        if release {
            self.ask(Helper::Audio, "stop-peak", 1500, |_, _| {});
        }
    }
    pub(super) fn watch_input(&mut self, id: &Value) -> bool {
        if self.sound() != Sound::Input
            || !self
                .shell
                .windows
                .get(&Role::Quick)
                .is_some_and(|w| w.visible)
        {
            return false;
        }
        let Some(i) = item(&self.ui.hardware["volume"], "inputs", string(id)) else {
            return false;
        };
        if i["active"] != true || i["muted"] == true {
            return false;
        }
        if self.devices.hardware.peak.target != string(id) {
            self.stop_peak(true);
        }
        let peak = &mut self.devices.hardware.peak;
        peak.target = string(id).into();
        if peak.until.replace(delayed(2200)).is_none() {
            self.input_sample();
        }
        true
    }
    pub(super) fn input_sample(&mut self) {
        let peak = &self.devices.hardware.peak;
        if peak.until.is_none_or(|end| end <= Instant::now()) || self.sound() != Sound::Input {
            self.stop_peak(true);
            return;
        }
        self.schedule(Timer::Peak, 50);
        let peak = &mut self.devices.hardware.peak;
        if peak.active
            || self
                .devices
                .hardware
                .queues
                .get(&Helper::Audio)
                .is_some_and(|q| q.active)
        {
            return;
        }
        let token = peak.generation;
        peak.active = true;
        self.ask(Helper::Audio, "peak", 1500, move |app, v| {
            let peak = &mut app.devices.hardware.peak;
            peak.active = false;
            if token != peak.generation || peak.until.is_none() {
                return;
            }
            let last = peak.value.as_ref().and_then(Value::as_f64).unwrap_or(0.);
            let next = json!(v
                .as_u64()
                .filter(|n| *n <= 100)
                .map(|n| n.max((last * 0.72) as u64)));
            if peak.value.as_ref() != Some(&next) {
                app.shell.send(
                    Role::Quick,
                    &json!({"type":"meter","data":{"id":peak.target,"level":next}}),
                );
                peak.value = Some(next);
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalesces_and_checks_target() {
        let mut q = Queue::default();
        for n in [3, 9, -4] {
            q.enqueue(json!({"action":"adjust","delta":n}));
        }
        assert_eq!(q.writes[0]["delta"], 8);
        let v = json!({"inputs":[{"id":"a","active":true}],"sessions":[{"id":"other"}]});
        let req = json!({"action":"mute-input","id":"a","value":false});
        assert!(command(Mode::Volume, Sound::Input, &req, &v).is_some());
        assert!(command(Mode::Volume, Sound::Mixer, &req, &v).is_none());
        assert!(command(
            Mode::Volume,
            Sound::Mixer,
            &json!({"action":"app-volume","id":"a","value":80}),
            &v
        )
        .is_none());
        let response = ensure_result(
            Mode::Brightness,
            &json!({"action":"set","value":30,"id":"a"}),
            json!({"items":[{"id":"a","value":77}]}),
        );
        assert!(response["error"].is_string());
    }
}
