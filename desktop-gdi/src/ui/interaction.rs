use super::*;
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
fn dock_center(r: R, (x, y): (f32, f32)) -> bool {
    (x - r.cx()).abs() <= r.2 * 0.32 && (y - r.cy()).abs() <= r.3 * 0.40
}
const JOIN_DELAY: Duration = Duration::from_millis(420);

impl View {
    fn track_folder(&mut self, external: bool) {
        let next = self
            .hits
            .iter()
            .rev()
            .find(|h| h.cmd == "open" && self.hot(h.r))
            .filter(|h| {
                let item =
                    h.id.strip_prefix("app:")
                        .and_then(|id| id.parse::<usize>().ok())
                        .and_then(|idx| list(&self.data["items"]).get(idx));
                item.is_some_and(|v| {
                    v["pinned"] == true
                        && v["path"] == h.arg
                        && (dock_center(h.r, self.point) || (external && v["members"].is_array()))
                })
            })
            .filter(|h| {
                external
                    || self.pressed.as_ref().is_some_and(|(from, _, _)| {
                        from.cmd == "open"
                            && from.arg != h.arg
                            && list(&self.data["items"]).iter().any(|v| {
                                v["path"] == from.arg
                                    && v["pinned"] == true
                                    && !v["members"].is_array()
                            })
                    })
            })
            .map(|h| s(&h.arg));
        if next == self.dock_join.as_ref().map(|(path, _)| path.as_str()) {
            return;
        }
        self.dock_join = next.map(|key| {
            let immediate = external && key.starts_with("group:");
            (
                key.to_owned(),
                Instant::now()
                    + if immediate {
                        Duration::ZERO
                    } else {
                        JOIN_DELAY
                    },
            )
        });
        self.dirty = true;
    }
    fn at(&self) -> Option<Hit> {
        self.hits.iter().rev().find(|h| self.hot(h.r)).cloned()
    }
    fn point(&mut self, x: i32, y: i32) {
        self.point = (x as f32 / self.scale, y as f32 / self.scale);
    }
    pub(super) fn forget_tip(&mut self) {
        if self.tip.take().is_some() || !self.previews.is_empty() {
            self.call("unpreview", V::Null);
        }
        self.previews.clear();
        self.preview_page = 0;
    }
    fn drag_over_dock(&mut self) {
        let h = self.at();
        let item = h
            .as_ref()
            .filter(|h| h.cmd == "open")
            .and_then(|h| h.id.strip_prefix("app:")?.parse::<usize>().ok())
            .and_then(|idx| list(&self.data["items"]).get(idx));
        let target = if self.data["prefs"]["dragWake"] == true {
            if let Some(t) = h.as_ref().filter(|t| t.cmd == "toggle") {
                Some((s(&t.arg).to_owned(), true))
            } else {
                item.filter(|v| !v["members"].is_array() && !list(&v["wins"]).is_empty())
                    .map(|v| (s(&v["path"]).to_owned(), false))
            }
        } else {
            None
        };
        if h.as_ref()
            .is_some_and(|h| h.cmd == "noop" && h.id.starts_with("tip:"))
        {
            return;
        }
        if self.drag_wake.as_ref().map(|t| &t.0) != target.as_ref().map(|t| &t.0) {
            if target.as_ref().is_none_or(|t| !t.1) {
                self.forget_tip();
            }
            self.drag_wake = target.map(|(k, card)| {
                (
                    k,
                    Instant::now() + Duration::from_millis(if card { 360 } else { 530 }),
                    false,
                )
            });
            self.dirty = true;
        }
        self.track_folder(true);
        if self.drag_wake.is_some() {
            self.dock_join = None;
        }
    }
    fn motion(&mut self) {
        // High-frequency WM_MOUSEMOVE needs only the hit id, not a clone of the
        // entire action payload (file paths, session metadata, etc.).
        let next = self
            .hits
            .iter()
            .rev()
            .find(|h| self.hot(h.r))
            .map_or("", |h| h.id.as_str());
        let change = next != self.hover;
        if change {
            let next = next.to_owned();
            self.hover_time = Instant::now();
            if self.source.role == Role::Dock {
                if self.hover.is_empty() != next.is_empty() {
                    self.call("hover", json!(!next.is_empty()));
                }
                if self.tip.is_some() && !next.starts_with("tip:") {
                    self.forget_tip();
                }
            }
            self.fx.previous = std::mem::replace(&mut self.hover, next);
        }
        if change
            || self.pressed.is_some()
            || self.source.role == Role::Dock
            || self.hover == "dock-preview"
        {
            self.request_pointer_frame()
        }
    }
    fn request_pointer_frame(&mut self) {
        let now = Instant::now();
        if let Some(t) = self.next_frame.filter(|t| *t > now) {
            self.wake(t)
        } else {
            self.dirty = true
        }
    }
    fn slider_number(&self, hit: &Hit) -> f32 {
        let a = &hit.arg;
        let f = if let Some(vertical) = a["vertical"].as_bool() {
            duo::level_at(hit.r, self.point, vertical)
        } else {
            hit.r.slider_fraction(self.point.0)
        };
        let step = n(&a["step"]).max(0.01);
        ((n(&a["lo"]) + f * (n(&a["hi"]) - n(&a["lo"]))) / step).round() * step
    }
    pub(super) fn slider_value(&self, hit: &Hit) -> V {
        let v = self.slider_number(hit);
        if n(&hit.arg["step"]) >= 1. {
            json!(v as i64)
        } else {
            json!((v * 100.).round() as f64 / 100.)
        }
    }
    fn slide_action(&mut self, hit: &Hit) {
        let mut a = hit.arg.clone();
        let key = s(&a["field"]).to_owned();
        let cmd = s(&a["cmd"]).to_owned();
        let mut value = if cmd == "media" {
            json!(self
                .slider_number(hit)
                .clamp(n(&a["param"]["seekMin"]), n(&a["param"]["seekMax"])))
        } else {
            self.slider_value(hit)
        };
        if a["param"]["action"] == "threshold" {
            value = json!(value.to_string());
        }
        a["param"][&key] = value;
        self.call(&cmd, a["param"].take());
    }
    fn reorder(&mut self, from: &Hit, to: &Hit) {
        match self.source.role {
            Role::Dock
                if from.id.starts_with("app:") && to.id.starts_with("app:") && from.id != to.id =>
            {
                let joined = self.dock_join.as_ref().is_some_and(|(path, due)| {
                    to.arg == path.as_str()
                        && dock_center(to.r, self.point)
                        && *due <= Instant::now()
                });
                let cmd = if joined || unsafe { GetKeyState(VK_CONTROL as i32) } < 0 {
                    "combine"
                } else {
                    "move"
                };
                // Use the original paths, even if the list changed mid-drag.
                self.call(cmd, json!([from.arg, to.arg]));
            }
            Role::Finder if !from.id.starts_with("island-") => {
                let mut a = self.data["prefs"]["barLayout"].clone();
                let key = from.id.as_str();
                let target = if to.id.starts_with("island") {
                    "calendar"
                } else {
                    &to.id
                };
                if !["left", "right"]
                    .iter()
                    .any(|k| list(&a[*k]).iter().any(|x| x == key))
                {
                    return;
                }
                let mut side = if self.point.0 < self.w / 2. {
                    "left"
                } else {
                    "right"
                };
                for k in ["left", "right"] {
                    if list(&a[k]).iter().any(|x| x == target) && key != target {
                        side = k;
                    }
                    if let Some(arr) = a[k].as_array_mut() {
                        arr.retain(|v| v != key);
                    }
                }
                if let Some(arr) = a[side].as_array_mut() {
                    let ix = arr
                        .iter()
                        .position(|x| x == target)
                        .map(|i| i + usize::from(self.point.0 > to.r.cx()))
                        .unwrap_or_else(|| if side == "right" { 0 } else { arr.len() });
                    arr.insert(ix, json!(key));
                }
                if self.data["prefs"]["barDragSnap"] == false {
                    a["positions"][key] = json!((self.point.0 / self.w).clamp(0., 1.))
                } else if let Some(m) = a.get_mut("positions").and_then(V::as_object_mut) {
                    m.remove(key);
                }
                let mut value = json!({"barLayout":a});
                if key == "calendar" {
                    value["centerClock"] = json!(false);
                }
                self.call("pref", value);
            }
            _ => (),
        }
    }
    pub(super) fn field(&self) -> String {
        String::from_utf16_lossy(&self.buffer)
    }
    fn dispatch(&mut self, hit: Hit) {
        let a = hit.arg;
        self.dirty = true;
        self.click = hit.id.clone();
        self.click_time = Instant::now();
        match hit.cmd {
            "reminder-open" => {
                let alerts = self.data["alerts"].clone();
                self.open_reminders(s(&a), &alerts);
            }
            "reminder-time" => {
                self.save_draft();
                self.extra["suggestion"] = a;
                self.extra["draftTime"] = json!("");
                self.extra["reminderError"] = V::Null;
                self.edit.clear();
                self.buffer.clear();
            }
            "reminder-save" => self.submit_reminder(),
            "bt-pick" => {
                let Some(device) = list(&self.extra["connections"]["items"])
                    .iter()
                    .find(|r| r["id"] == a)
                    .cloned()
                else {
                    return;
                };
                self.extra["btPick"] = device;
                self.extra["btScroll"] = json!(self.scroll);
                self.scroll = 0.;
            }
            "bt-back" => {
                self.back_to_devices();
            }
            "bluetooth-icon"
                if self
                    .requests
                    .values()
                    .any(|(cmd, _)| cmd == "bluetooth-icon") => {}
            "tool-section" => {
                self.extra["toolSection"] = a;
                self.scroll = 0.;
            }
            "tab" => {
                if self.tab != s(&a) {
                    self.fx.page = Some(Instant::now());
                }
                self.tab = s(&a).into();
                if self.tab == "plus" {
                    self.call("plus", json!("refresh"));
                    self.edit = "quickFind".into();
                    self.buffer.clear();
                } else if self.edit == "quickFind" {
                    self.edit.clear();
                    self.buffer.clear();
                }
                self.scroll = 0.;
                if self.tab != "plus" {
                    self.edit.clear();
                }
                self.extra = json!({});
            }
            "field" => {
                self.save_draft();
                self.edit = hit.id;
                self.buffer = s(&a).encode_utf16().collect();
            }
            "weather-retry" => {
                self.extra["weather-key"] = V::Null;
            }
            "weather-hour" => {
                if let Some(idx) = a.as_u64() {
                    self.select_hour(idx as usize);
                }
            }
            "weather-week" => {
                self.edit.clear();
                self.extra["search"] = json!(false);
                if s(&self.data["prefs"]["weatherCity"]["name"]).is_empty() {
                    self.notify("请先查询并选择城市");
                } else if !self.back_to_calendar() && !self.week_pending() {
                    self.extra["weather-week"] = V::Null;
                    self.call("weather-week", V::Null);
                }
            }
            "search" => {
                self.requests.retain(|_, (cmd, _)| cmd != "weather-week");
                self.extra["weather-week"] = V::Null;
                self.extra["weather-search"] = V::Null;
                self.call("weather-search", json!(self.field()));
                self.extra["search"] = json!(true);
            }
            "day" => {
                // An earlier forecast request must not navigate away after
                // the user has already chosen a different date.
                self.requests.retain(|_, (cmd, _)| cmd != "weather-week");
                if self.extra["weather-day"]["failed"] == true {
                    self.extra["weather-key"] = V::Null;
                }
                self.extra["day"] = a;
            }
            "city" => {
                // Ignore replies for the previous city, even if its name matches.
                self.requests
                    .retain(|_, (cmd, _)| !matches!(cmd.as_str(), "weather-week" | "weather-day"));
                self.extra["weather-week"] = V::Null;
                self.extra["weather-key"] = V::Null;
                self.extra["search"] = json!(false);
                self.edit.clear();
                self.call("weather-city", a);
            }
            "month" => {
                self.requests.retain(|_, (cmd, _)| cmd != "weather-week");
                if hit.id == "month1" {
                    self.extra["day"] = V::Null;
                }
                self.extra["month"] = a;
            }
            "edit-group" => {
                self.edit = "name".into();
                self.buffer = s(&a).encode_utf16().collect();
            }
            "rename" => {
                let label = self.field();
                if label.trim().is_empty() {
                    self.notify("请输入文件夹名称");
                } else {
                    self.call("group", json!({"action":"rename","name":label}));
                    self.extra["pendingRename"] = json!(self.seq);
                }
            }
            "schedule" => self.call(
                "power",
                json!({"action":"schedule","minutes":self.field().parse::<u64>().unwrap_or(0)}),
            ),
            "select-net" => {
                self.extra["network"] = a;
                self.edit = "password".into();
                self.buffer.clear();
            }
            "join" => {
                let mut req = self.extra["network"].take();
                if !self.buffer.is_empty() {
                    req["password"] = json!(self.field());
                }
                self.buffer.fill(0);
                self.buffer.clear();
                self.edit.clear();
                self.call("connections", req);
            }
            "run-result" => self.call("plus", a),
            "peek-dismiss" => {
                self.extra["peek"] = V::Null;
                self.canvas.release_artwork();
            }
            "shelf-tools" => self.call("shelf-tools", json!({"selected":self.selection})),
            "multi" => {
                let path = s(&a).to_string();
                if self.selection.contains(&path) {
                    self.selection.retain(|p| p != &path)
                } else {
                    self.selection.push(path);
                }
            }
            "slider" => self.slide_action(&Hit { arg: a, ..hit }),
            "close-settings" => platform::send(Event::Close(Role::Settings)),
            "noop" => (),
            _ => self.call(hit.cmd, a),
        }
    }
    fn offer(&mut self, next: &str) {
        if next == self.over {
            return;
        }
        self.over = next.into();
        self.drag_time = Instant::now();
        self.dirty = true;
        match self.source.role {
            Role::Finder => {
                let t = match next {
                    "folders" | "shelf" => json!({"mode":next,"x":self.point.0}),
                    "bar" if self.data["quickMode"] != "folders" => {
                        json!({"mode":"shelf","x":self.point.0})
                    }
                    _ => V::Null,
                };
                self.call("file-hover", t);
            }
            Role::Quick
                if self.data["folderPreview"] == true || self.data["shelfPreview"] == true =>
            {
                self.call("file-hover", json!(!next.is_empty()))
            }
            _ => (),
        }
    }
    pub fn input(&mut self, i: Input, hwnd: HWND) {
        match i {
            Input::Move(x, y) => {
                self.point(x, y);
                self.motion();
                if let Some((h, x0, y0)) = self.pressed.clone() {
                    let distance = (self.point.0 - x0).hypot(self.point.1 - y0);
                    if distance > 6. {
                        self.island.hold = None;
                    }
                    if distance > 7.
                        && self.source.role == Role::Finder
                        && h.id.starts_with("island-")
                    {
                        self.island.drag_from.get_or_insert(self.island.anchor);
                    }
                    if self.source.role == Role::Dock && h.cmd == "open" {
                        self.track_folder(false);
                    }
                    if h.cmd == "slider"
                        && h.arg["cmd"] != "pref"
                        && h.arg["cmd"] != "media"
                        && h.arg["param"]["action"] != "threshold"
                    {
                        self.slide_action(&h);
                    }
                    if h.id.starts_with("file:")
                        && (self.point.0 - x0).hypot(self.point.1 - y0) > 5.
                    {
                        self.pressed = None;
                        unsafe {
                            ReleaseCapture();
                        }
                        let path = s(&h.arg["path"]).to_string();
                        let paths = if self.selection.contains(&path) {
                            self.selection.clone()
                        } else {
                            vec![path]
                        };
                        self.call("shelf-drag", json!(paths));
                    }
                }
            }
            Input::CancelPress => {
                self.island.drag_from = None;
                if self.pressed.take().is_some() {
                    self.dock_join = None;
                    self.island.hold = None;
                    self.dirty = true;
                }
            }
            Input::Leave => {
                self.dock_join = None;
                self.island.hold = None;
                self.point = (-1000., -1000.);
                self.motion();
            }
            Input::Down(x, y) => {
                self.island.drag_from = None;
                self.dock_join = None;
                self.point(x, y);
                self.motion();
                self.dirty = true;
                let hit = self.at();
                // Blank space and non-panel actions still count as outside clicks.
                if self.source.role == Role::Finder
                    && self.data["quickOpen"] == true
                    && hit
                        .as_ref()
                        .is_none_or(|h| !matches!(h.cmd, "quick" | "island-countdown"))
                {
                    self.call("dismiss", V::Null);
                }
                if let Some(hit) = hit {
                    self.island.hold = matches!(
                        hit.id.as_str(),
                        "island-time" | "island-song" | "island-activity"
                    )
                    .then(|| Instant::now() + Duration::from_millis(440));
                    self.pressed = Some((hit, self.point.0, self.point.1));
                } else if self.source.role == Role::Settings && self.point.1 < 56. {
                    unsafe {
                        ReleaseCapture();
                        PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                    }
                }
            }
            Input::Up(x, y) => {
                let drag_from = self.island.drag_from.take();
                self.island.hold = None;
                self.point(x, y);
                self.dirty = true;
                if let Some((h, u, v)) = self.pressed.take() {
                    if h.cmd == "slider" {
                        self.slide_action(&h);
                    } else if self.source.role == Role::Finder
                        && h.id.starts_with("island-")
                        && (drag_from.is_some() || (self.point.0 - u).hypot(self.point.1 - v) > 7.)
                    {
                        self.finish_island_drag(
                            drag_from.unwrap_or(self.island.anchor),
                            self.point.0 - u,
                        );
                    } else if (self.point.0 - u).hypot(self.point.1 - v) > 7.
                        && matches!(self.source.role, Role::Dock | Role::Finder)
                    {
                        self.reorder(&h, &self.at().unwrap_or_else(|| h.clone()));
                    } else if self.at().is_some_and(|t| t.id == h.id)
                        || (h.id == "island-song"
                            && self.hits.iter().any(|t| t.id == h.id)
                            && (self.point.0 - u).hypot(self.point.1 - v) <= 7.)
                    {
                        // A transient can move the song to its badge mid-click.
                        self.dispatch(h);
                    }
                }
                self.dock_join = None;
            }
            Input::Middle(x, y) if self.source.role == Role::Dock => {
                self.point(x, y);
                if let Some(h) = self.at().filter(|h| h.cmd == "open") {
                    self.call("new-window", h.arg);
                }
            }
            Input::Right(x, y) => {
                self.island.hold = None;
                self.point(x, y);
                let ht = self.at();
                match self.source.role {
                    Role::Finder => {
                        if let Some(h) = ht {
                            if h.cmd == "downloads" {
                                self.call("recent", V::Null);
                                return;
                            }
                            self.call(
                                "settings-link",
                                json!(if h.id.starts_with("island") {
                                    "calendar"
                                } else {
                                    &h.id
                                }),
                            )
                        }
                    }
                    Role::Dock if ht.as_ref().is_some_and(|h| h.id == "trash") => {
                        self.call("trash", json!("open"))
                    }
                    Role::Dock => self.call(
                        "menu",
                        ht.filter(|h| h.cmd == "open").map_or(V::Null, |h| h.arg),
                    ),
                    Role::Quick if self.data["quickMode"] == "group" => {
                        if let Some(h) = ht.filter(|h| h.cmd == "open") {
                            self.call("menu", h.arg)
                        }
                    }
                    _ => (),
                }
            }
            Input::Wheel(x, y, delta) => {
                if self.source.role == Role::Dock && delta != 0 {
                    self.point(x, y);
                    let idx = self
                        .at()
                        .and_then(|h| h.id.strip_prefix("app:")?.parse::<usize>().ok())
                        .or(self.tip);
                    if let Some(i) = idx {
                        let wins = list(&self.data["items"][i]["wins"]);
                        if wins.len() > 1 {
                            self.preview_page = if delta < 0 {
                                (self.preview_page + 1) % wins.len()
                            } else {
                                (self.preview_page + wins.len() - 1) % wins.len()
                            };
                            let id = wins[self.preview_page]["hwnd"].clone();
                            self.call("raise", id);
                            self.dirty = true;
                            return;
                        }
                    }
                }
                if self.shift_hours(delta) {
                    return;
                }
                self.point(x, y);
                if self.source.role == Role::Finder
                    && self.at().is_some_and(|h| h.id.starts_with("island-"))
                {
                    self.cycle_activity(delta);
                    return;
                }
                if let Some(h) = self
                    .at()
                    .filter(|q| matches!(q.id.as_str(), "brightness" | "volume"))
                {
                    let v = n(&self.data["devices"][&h.id]);
                    let step = delta.signum() * 2;
                    self.call(
                        "device",
                        json!({"key":h.id,"value":(v+step as f32).clamp(0.,100.),"delta":step}),
                    );
                } else {
                    self.scroll = (self.scroll - delta as f32 * 0.42).clamp(0., self.limit);
                    self.request_pointer_frame();
                }
            }
            Input::Char(32) if self.data["quickMode"] == "shelf" => {
                if self.extra["peek"].is_object() {
                    self.extra["peek"] = V::Null;
                    self.canvas.release_artwork();
                    self.dirty = true;
                } else if let Some(path) = self
                    .at()
                    .filter(|h| h.id.starts_with("file:"))
                    .map(|h| s(&h.arg["path"]).to_owned())
                    .or_else(|| self.selection.first().cloned())
                {
                    self.call("shelf-tools", json!({"peek":path}));
                }
            }
            Input::Char(c) if !self.edit.is_empty() => {
                if c == 8 {
                    if self
                        .buffer
                        .pop()
                        .is_some_and(|u| (0xdc00..=0xdfff).contains(&u))
                    {
                        self.buffer.pop();
                    }
                } else if c == 9 && matches!(self.edit.as_str(), "draftTitle" | "draftTime") {
                    self.save_draft();
                    self.edit = if self.edit == "draftTitle" {
                        "draftTime"
                    } else {
                        "draftTitle"
                    }
                    .into();
                    self.buffer = s(&self.extra[&self.edit]).encode_utf16().collect();
                } else if c == 13 {
                    let id = match self.edit.as_str() {
                        "quickFind" => "run-result",
                        "password" => "join",
                        "query" => "search",
                        "draftTitle" | "draftTime" => "reminder-save",
                        "name" => "rename",
                        _ => "schedule",
                    };
                    if let Some(h) = self.hits.iter().find(|h| h.cmd == id).cloned() {
                        self.dispatch(h);
                    }
                } else if c >= 32 && self.buffer.len() < 128 {
                    self.buffer.push(c);
                }
                if self.edit == "quickFind" {
                    self.scroll = 0.;
                }
                self.dirty = true;
            }
            Input::Over(x, y) => {
                self.island.hold = None;
                self.point(x, y);
                let id = self.at().map_or(String::new(), |h| h.id);
                if self.source.role == Role::Dock {
                    self.drag_over_dock();
                }
                let key = match id.as_str() {
                    "folders" | "shelf" | "trash" => id.as_str(),
                    k if k.starts_with("island") => "island",
                    _ => "bar",
                };
                self.offer(key);
            }
            Input::Files(x, y, paths) => {
                self.point(x, y);
                let id = self.at().map_or_else(String::new, |h| h.id);
                if self.data["quickMode"] == "folders" {
                    if let Some(h) = self.at().filter(|h| h.id.starts_with("folder:")) {
                        self.call("copy-here", json!({"folder":h.arg["path"],"paths":paths}));
                        self.offer("");
                        return;
                    }
                }
                if self.source.role == Role::Dock
                    && (self.drag_wake.take().is_some_and(|v| v.2)
                        || self.tip.is_some() && id.starts_with("tip:"))
                {
                    self.forget_tip();
                    self.offer("");
                    self.dock_join = None;
                    self.call("hover", json!(false));
                    return;
                }
                let cmd = match self.source.role {
                    Role::Dock if id == "trash" => "recycle",
                    Role::Dock => "drop",
                    Role::Finder if id == "folders" => "folders-drop",
                    Role::Finder => "shelf-drop",
                    Role::Quick => match s(&self.data["quickMode"]) {
                        "folders" => "folders-drop",
                        "shelf" => "shelf-drop",
                        "trash" => "recycle",
                        "group" => "drop",
                        _ => "",
                    },
                    _ => "",
                };
                if !cmd.is_empty() && !paths.is_empty() {
                    if self.source.role == Role::Dock && cmd == "drop" {
                        self.track_folder(true);
                        let join = self
                            .dock_join
                            .as_ref()
                            .filter(|(_, at)| *at <= Instant::now())
                            .map(|(key, _)| key);
                        self.call(cmd, json!({"paths":paths,"join":join}));
                    } else {
                        self.call(cmd, json!(paths));
                    }
                }
                self.dock_join = None;
                self.offer("");
            }
            Input::Out => {
                if self.drag_wake.take().is_some() {
                    self.forget_tip();
                    self.call("hover", json!(false));
                }
                self.dock_join = None;
                self.offer("");
            }
            _ => (),
        }
    }
}
