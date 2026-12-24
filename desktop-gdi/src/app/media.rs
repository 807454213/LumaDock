use super::*;
use crate::services::art;

#[derive(Default)]
pub(super) struct Player {
    enabled: bool,
    epoch: u64,
    watching: bool,
    reading: bool,
    trailing: bool,
    writing: bool,
    covers: HashMap<String, Vec<(Reply, bool)>>,
}
fn track(state: &Value, v: &Value, action: &str) -> Option<Value> {
    let source = state["source"]
        .as_str()
        .filter(|s| !s.is_empty() && v["source"] == *s)?;
    let mut command = json!({"source":source,"action":action});
    for key in ["title", "artist", "album"] {
        if string(&v[key]) != string(&state[key]) {
            return None;
        }
        command[key] = json!(string(&state[key]));
    }
    Some(command)
}
fn media_command(state: &Value, v: &Value, details: bool) -> Option<Value> {
    let action = string(&v["action"]);
    if !matches!(action, "previous" | "next" | "pause" | "play" | "seek")
        || state[action] != true
        || string(&state["source"]).is_empty()
        || state["source"] != v["source"]
    {
        return None;
    }
    if action != "seek" {
        return Some(json!({"action":action,"source":v["source"]}));
    }
    if !details {
        return None;
    }
    let mut data = track(state, v, action)?;
    let pos = v["seconds"].as_f64()?;
    let max = state["seekMax"].as_f64()?;
    if max <= 0. || pos < state["seekMin"].as_f64().unwrap_or(0.) || pos > max {
        return None;
    }
    if state["cloudProgress"] == true {
        if v["cloudProgress"] != true || v["percent"] != state["percent"] {
            return None;
        }
        data["fraction"] = json!((pos / max).to_string());
    } else if v["cloudProgress"] == true {
        return None;
    }
    data["seconds"] = json!(pos.to_string());
    Some(data)
}
impl App {
    pub(super) fn music_enabled(&self) -> bool {
        !self.closing && !self.desktop.tucked && self.store.island() && self.store.on("islandMusic")
    }
    fn media_timer(&mut self) {
        if self.media.enabled {
            self.schedule(
                Timer::Media,
                if self.media.watching && !self.ui.is(Mode::Media) {
                    30000
                } else {
                    2000
                },
            );
        }
    }
    fn media_changed(&mut self) {
        self.mark(Role::Finder);
        if self.ui.is(Mode::Media) || self.ui.is(Mode::Controls) {
            self.position_panel();
            self.mark(Role::Quick);
        }
    }
    pub(super) fn sync_media(&mut self) {
        if !self.music_enabled() {
            self.cancel(Timer::Media);
            if self.media.enabled {
                self.pipes.stop(Helper::Media);
                self.pipes.stop(Helper::Cloud);
                for (_, pending) in std::mem::take(&mut self.media.covers) {
                    for (req, _) in pending {
                        self.reply(req, Value::Null);
                    }
                }
                self.media = Player {
                    epoch: self.media.epoch + 1,
                    ..Default::default()
                };
                self.ui.media = json!({});
                self.media_changed();
            }
            if self.ui.is(Mode::Media) {
                self.close_panel();
            }
            return;
        }
        self.media.enabled = true;
        #[cfg(feature = "verification")]
        if self.paths.test && self.ui.media["source"] == "fixture.exe" {
            return;
        }
        self.media_refresh();
    }
    pub(super) fn media_event(&mut self, event: &str) {
        if !self.media.enabled {
            return;
        }
        if event == "media" {
            self.schedule(Timer::Media, 120);
        } else if matches!(event, "watching" | "unavailable") {
            self.media.watching = event == "watching";
            self.media_timer();
        }
    }
    pub(super) fn media_refresh(&mut self) {
        if !self.media.enabled {
            return;
        }
        self.media_timer();
        if self.media.writing {
            return;
        }
        if self.media.reading {
            self.media.trailing = true;
            return;
        }
        self.media.reading = true;
        self.media.trailing = false;
        let epoch = self.media.epoch;
        let details = self.ui.is(Mode::Media);
        // CloudMusic's accessible playback strip is intentionally inspected
        // only on its detail page, outside the desktop process.
        let cloud =
            details && string(&self.ui.media["source"]).eq_ignore_ascii_case("cloudmusic.exe");
        if !cloud {
            self.pipes.release(Helper::Cloud);
        }
        self.ask(
            if cloud { Helper::Cloud } else { Helper::Media },
            if details { "details" } else { "status" },
            8000,
            move |app, mut data| {
                if epoch != app.media.epoch {
                    return;
                }
                app.media.reading = false;
                if app.media.writing {
                    return;
                }
                if details != app.ui.is(Mode::Media) {
                    app.media_refresh();
                    return;
                }
                if !data.is_object() {
                    data = json!({"error":true});
                }
                data["busy"] = json!(false);
                if data != app.ui.media {
                    app.ui.media = data;
                    app.media_changed();
                }
                if app.media.trailing {
                    app.media_refresh();
                }
            },
        );
    }
    pub(super) fn cover(&mut self, req: Reply, arg: &Value, small: bool) {
        #[cfg(feature = "verification")]
        if self.paths.test && self.ui.media["source"] == "fixture.exe" {
            self.reply(req, Value::Null);
            return;
        }
        let Some(cmd) = track(&self.ui.media, arg, "cover").filter(|_| self.media.enabled) else {
            self.reply(req, Value::Null);
            return;
        };
        let key = cmd.to_string();
        let waiters = self.media.covers.entry(key.clone()).or_default();
        waiters.push((req, small));
        if waiters.len() > 1 {
            return;
        }
        let epoch = self.media.epoch;
        self.ask(
            Helper::Media,
            key.clone(),
            12000,
            move |app, mut response| {
                if epoch != app.media.epoch {
                    return;
                }
                let waiters = app.media.covers.remove(&key).unwrap_or_default();
                let cover = if track(&app.ui.media, &cmd, "cover").is_some() {
                    response["cover"].take()
                } else {
                    Value::Null
                };
                let tile = waiters
                    .iter()
                    .any(|(_, small)| *small)
                    .then(|| art::tile(string(&cover)))
                    .flatten()
                    .unwrap_or_default();
                for (req, small) in waiters {
                    app.reply(req, if small { tile.clone() } else { cover.clone() });
                }
            },
        );
    }
    pub(super) fn control_media(&mut self, req: Reply, arg: &Value) {
        let Some(cmd) = media_command(&self.ui.media, arg, self.ui.is(Mode::Media)) else {
            self.reply(req, false);
            return;
        };
        if !self.media.enabled || self.media.writing {
            self.reply(req, false);
            return;
        }
        if self.intercept(format!("media:{}", string(&cmd["action"]))) {
            self.reply(req, true);
            return;
        }
        let epoch = self.media.epoch;
        self.media.writing = true;
        self.ui.media["busy"] = json!(true);
        self.media_changed();
        let transport = if cmd.get("fraction").is_some() {
            Helper::Cloud
        } else {
            Helper::Media
        };
        self.ask(transport, cmd.to_string(), 8000, move |app, r| {
            app.reply(req, r["ok"] == true);
            if epoch == app.media.epoch {
                app.media.writing = false;
                app.ui.media["busy"] = json!(false);
                app.media_changed();
                app.media_refresh();
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seek_requires_current_track_and_correct_timeline() {
        let data = json!({"seek":true,"source":"music","title":"歌","seekMin":0,"seekMax":210,"percent":false,"cloudProgress":true});
        let mut req = json!({"action":"seek","source":"music","title":"歌","seconds":105,"cloudProgress":true,"percent":false});
        assert_eq!(media_command(&data, &req, true).unwrap()["fraction"], "0.5");
        assert!(media_command(&data, &req, false).is_none());
        req["title"] = json!("上一曲");
        assert!(media_command(&data, &req, true).is_none());
        req["title"] = json!("歌");
        req["seconds"] = json!(211);
        assert!(media_command(&data, &req, true).is_none());
    }
}
