//! Share one application model and icon cache. Allocate extra surfaces only on demand.
use super::*;
use crate::{
    model::visibility::{EdgeDwell, Foreground},
    platform::shell::Row,
};
#[derive(Default)]
pub(super) struct Group {
    pub others: Vec<Secondary>,
    pub away: bool,
    pub fast: bool,
    pub origin: Option<Source>,
}
pub(super) struct Secondary {
    pub window: platform::Surface,
    pub monitor: Monitor,
    pub geo: Dock,
    pub hidden: bool,
    shown: bool,
    hover: bool,
    active: Instant,
    edge: EdgeDwell,
    front: Foreground,
    refresh: bool,
}
pub(super) fn chooses_origin(req: &Value) -> bool {
    matches!(string(&req["cmd"]), "open" | "system" | "menu")
}
pub(super) fn local(win: &Value, m: &Monitor) -> bool {
    use windows_sys::Win32::Graphics::Gdi::*;
    let Some(h) = string(&win["hwnd"]).parse::<usize>().ok() else {
        return false;
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetMonitorInfoW(
            MonitorFromWindow(h as _, MONITOR_DEFAULTTONEAREST),
            &mut info,
        ) != 0
            && m.bounds.x == info.rcMonitor.left as f64
            && m.bounds.y == info.rcMonitor.top as f64
    }
}
pub(super) fn filter(data: &mut Value, m: &Monitor) {
    fn restrict(item: &mut Value, m: &Monitor) {
        if let Some(w) = item.get_mut("wins").and_then(Value::as_array_mut) {
            w.retain(|v| local(v, m));
        }
        if let Some(items) = item.get_mut("members").and_then(Value::as_array_mut) {
            for item in items {
                restrict(item, m);
            }
        }
    }
    if let Some(items) = data["items"].as_array_mut() {
        for item in items.iter_mut() {
            restrict(item, m);
        }
        items.retain(|i| {
            i["pinned"] == true
                || i["members"].is_array()
                || i["wins"].as_array().is_some_and(|v| !v.is_empty())
        });
    }
}
fn custom(c: &model::Config, key: &str, m: &Monitor) -> Option<u64> {
    let n = c.extra.get(key)?[&m.id].as_u64()?;
    match key {
        "monitorSizes" if (36..=72).contains(&n) => Some(n),
        "monitorZoom" if (100..=200).contains(&n) => Some(n),
        _ => None,
    }
}
pub(super) fn appearance(prefs: &mut Value, c: &model::Config, m: &Monitor) {
    if let Some(n) = custom(c, "monitorSizes", m) {
        prefs["size"] = json!(n);
    }
    if let Some(n) = custom(c, "monitorZoom", m) {
        prefs["zoom"] = json!(n as f64 / 100.);
    }
}
impl App {
    pub(super) fn dock_geometry(&self, m: &Monitor) -> Dock {
        let count = if self.store.on("screenFilter") {
            let mut d = json!({"items":self.ui.items});
            filter(&mut d, m);
            d["items"].as_array().unwrap().len()
        } else {
            self.ui.items.len()
        };
        if custom(&self.store, "monitorSizes", m).is_some()
            || custom(&self.store, "monitorZoom", m).is_some()
        {
            let mut cfg = (*self.store).clone();
            appearance(&mut cfg.prefs, &self.store, m);
            Dock::new(&cfg, m.work(), count)
        } else {
            Dock::new(&self.store, m.work(), count)
        }
    }
    pub(super) fn screen_sizes(&mut self) -> Result<()> {
        let displays = platform::monitors();
        let mut rows = vec![];
        let mut choices = vec![];
        for m in &displays {
            let mut options = vec![];
            for (key, title, values) in [
                ("monitorSizes", "图标尺寸", [0, 36, 44, 52, 60, 68, 72]),
                ("monitorZoom", "悬停放大", [0, 100, 120, 140, 160, 170, 200]),
            ] {
                let selected = custom(&self.store, key, m).unwrap_or(0);
                let mut group = vec![];
                for n in values {
                    choices.push((key, &m.id, n));
                    let text = if n == 0 {
                        "跟随全局".into()
                    } else if key == "monitorSizes" {
                        format!("{n} px")
                    } else {
                        format!("{:.1}×", n as f64 / 100.)
                    };
                    group.push(Row::Entry(choices.len() as u32, text, selected == n, true));
                }
                options.push(Row::Sub(title.into(), group));
            }
            rows.push(Row::Sub(m.name.clone(), options));
        }
        if let id @ 1.. = self.plus_popup(&rows)? {
            let (key, display, n) = choices[(id - 1) as usize];
            self.store.set(|c| {
                let obj = c.extra.entry(key.into()).or_insert_with(|| json!({}));
                if !obj.is_object() {
                    *obj = json!({})
                }
                obj[display] = json!(n);
            })?;
            self.layout()?;
        }
        Ok(())
    }
    pub(super) fn configure_monitors(&mut self) -> Result<()> {
        if self.paths.test || !(self.store.on("multiDock") || self.store.on("followDock")) {
            self.screens = Group::default();
            return Ok(());
        }
        self.place_monitors(platform::monitors())
    }
    pub(super) fn place_monitors(&mut self, displays: Vec<Monitor>) -> Result<()> {
        let mut old = std::mem::take(&mut self.screens.others);
        self.screens.away = false;
        self.screens.fast = false;
        for m in displays {
            if m.id == self.desktop.screen.id {
                continue;
            }
            let geo = self.dock_geometry(&m);
            let mut dock = if let Some(i) = old.iter().position(|o| o.monitor.id == m.id) {
                old.swap_remove(i)
            } else {
                Secondary {
                    window: self.shell.satellite(m.px(geo.rect()))?,
                    monitor: m.clone(),
                    geo,
                    hidden: false,
                    shown: false,
                    hover: false,
                    active: Instant::now(),
                    edge: Default::default(),
                    front: Default::default(),
                    refresh: true,
                }
            };
            dock.window.position(m.px(geo.rect()));
            dock.window.ui.refresh_rate();
            dock.monitor = m;
            dock.geo = geo;
            dock.refresh = true;
            // Preserve the last presentation until screens_pointer compares it
            // with the new policy. A reused secondary may still be visible.
            self.screens.others.push(dock);
        }
        self.screens_pointer();
        Ok(())
    }
    pub(super) fn screen_frame(&mut self, frame: &Value) {
        for m in &mut self.screens.others {
            m.front = Foreground::read(frame, m.monitor.bounds);
        }
    }
    pub(super) fn screens_pointer(&mut self) {
        let (px, py) = platform::cursor();
        let mut away = false;
        let mut fast = false;
        let left = self.store.text("position") == "left";
        let multi = self.store.on("multiDock");
        for s in &mut self.screens.others {
            let m = &s.monitor;
            let g = s.geo;
            let x = (px - m.bounds.x) / m.scale;
            let y = (py - m.bounds.y) / m.scale;
            let on = m.bounds.contains(px, py);
            let show = multi || on;
            if !multi && on {
                away = true;
            }
            if s.shown != show {
                s.shown = show;
                s.refresh = true;
                if !show {
                    s.window.hide();
                }
            }
            if !show {
                continue;
            }
            let inside = g.pointer_hit(
                m,
                (x, y),
                g.hit(left, s.hidden, s.hover),
                left,
                s.front.fullscreen,
            );
            let now = Instant::now();
            let wake = s.edge.ready(
                (s.hidden && inside).then_some(if g.side { y } else { x }),
                now,
            );
            if wake || (!s.hidden && inside) || s.window.has_capture() {
                s.active = now;
            }
            let hide = (self.store.on("hide")
                || s.front.fullscreen
                || self.store.on("hideMaximized") && s.front.maximized)
                && s.active.elapsed() > Duration::from_millis(650);
            if s.hidden != hide {
                s.hidden = hide;
                s.refresh = true;
                s.hover = false;
            }
            fast |= on && (inside || s.hidden);
        }
        if away != self.screens.away {
            self.screens.away = away;
            self.unpreview();
            self.mark(Role::Dock);
        }
        self.screens.fast = fast;
    }
    pub(super) fn secondary_message(&mut self, src: Source, req: Value) -> Result<()> {
        let Some(m) = self
            .screens
            .others
            .iter_mut()
            .find(|m| m.window.source == src)
        else {
            return Ok(());
        };
        if req["cmd"] == "hover" {
            m.hover = req["arg"] == true;
            m.refresh = true;
            if !m.hover {
                self.unpreview();
            }
            return Ok(());
        }
        if chooses_origin(&req) {
            self.screens.origin = Some(src);
        }
        self.message(src, req)
    }
    pub(super) fn paint_extra(&mut self, update: bool) -> Result<()> {
        let left = self.store.text("position") == "left";
        for s in &mut self.screens.others {
            if !s.shown {
                continue;
            }
            let w = &mut s.window;
            if update || s.refresh {
                let mut data = self.ui.snapshot(Role::Dock, &self.store);
                if self.store.on("screenFilter") {
                    filter(&mut data, &s.monitor);
                }
                let count = data["items"].as_array().unwrap().len();
                let mut cfg = (*self.store).clone();
                appearance(&mut cfg.prefs, &self.store, &s.monitor);
                appearance(&mut data["prefs"], &self.store, &s.monitor);
                let g = Dock::new(&cfg, s.monitor.work(), count);
                if g != s.geo {
                    s.geo = g;
                    w.position(s.monitor.px(g.rect()));
                }
                data["geo"] = json!(g);
                data["hidden"] = json!(s.hidden);
                w.hit_region(
                    if s.hover {
                        Rect::new(0., 0., g.w, g.h)
                    } else {
                        g.input_region(left, s.hidden)
                    },
                    s.monitor.scale,
                );
                w.ui.update(data);
                s.refresh = false;
            }
            if w.ui.due() || !w.visible && !w.ui.retrying() {
                if w.ui
                    .draw(
                        w.hwnd,
                        w.bounds,
                        s.monitor.scale as f32,
                        &self.desktop.icons,
                        &self.ui.items,
                    )
                    .is_err()
                {
                    w.ui.defer_failed_frame();
                    continue;
                }
                if !w.visible {
                    w.show(false)?;
                }
            }
        }
        Ok(())
    }
}
