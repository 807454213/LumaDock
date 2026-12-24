use super::*;
use crate::services::icons;

pub(super) struct Desktop {
    pub(super) screen: Monitor,
    pub(super) reservation: workspace::Reservation,
    pub(super) icons: HashMap<String, String>,
    icon_queue: HashSet<String>,
    pub(super) windows: Vec<Value>,
    watch: bool,
    listing: bool,
    trailing: bool,
    frame_busy: bool,
    frame_again: bool,
    full: bool,
    immersive: bool,
    pub(super) tucked: bool,
    pub(super) hovered: bool,
    pub(super) last_inside: Instant,
    sliding: bool,
}
impl Desktop {
    pub fn new(screen: Monitor) -> Self {
        Self {
            screen,
            reservation: Default::default(),
            icons: HashMap::new(),
            icon_queue: HashSet::new(),
            windows: Vec::new(),
            watch: false,
            listing: false,
            trailing: false,
            frame_busy: false,
            frame_again: false,
            full: false,
            immersive: false,
            tucked: false,
            hovered: false,
            last_inside: Instant::now(),
            sliding: false,
        }
    }
}
impl App {
    pub(super) fn bar(&self) -> Rect {
        self.desktop.screen.bar(self.desktop.reservation.rect)
    }
    pub(super) fn pointer(&self) -> (f64, f64) {
        let (x, y) = platform::cursor();
        let m = &self.desktop.screen;
        ((x - m.bounds.x) / m.scale, (y - m.bounds.y) / m.scale)
    }
    pub(super) fn select_screen(&mut self, screens: Vec<Monitor>) {
        let Some(primary) = screens.first() else {
            return;
        };
        let next = screens
            .iter()
            .find(|s| s.id == self.store.text("display"))
            .unwrap_or(primary);
        if next.id != self.desktop.screen.id
            || next.bounds != self.desktop.screen.bounds
            || next.scale != self.desktop.screen.scale
        {
            self.desktop.full = false;
            self.desktop.immersive = false;
        }
        self.desktop.screen = next.clone();
        self.ui.displays = screens
            .iter()
            .map(|s| json!({"id":s.id,"name":s.name}))
            .collect();
        self.mark(Role::Settings);
    }

    pub(super) fn layout(&mut self) -> Result<()> {
        self.reserve(false);
        self.unpreview();
        let m = self.desktop.screen.clone();
        self.ui.dock = Dock::new(&self.store, m.work(), self.ui.items.len());
        self.ensure(Role::Dock, m.px(self.ui.dock.rect()), None)?;
        self.region();
        self.mark(Role::Dock);
        if self.store.on("top") {
            self.ensure(Role::Finder, m.px(self.bar()), None)?;

            self.mark(Role::Finder);
        } else {
            self.destroy(Role::Finder);
            self.desktop.tucked = false;
            self.desktop.immersive = false;
        }
        if self
            .ui
            .panel
            .as_ref()
            .is_some_and(|p| !self.store.on("top") && !p.from_dock && p.mode != Mode::Folders)
        {
            self.close_panel();
        }
        self.position_panel();
        self.request_frame();
        self.schedule(Timer::Pointer, 0);
        Ok(())
    }
    pub(super) fn ensure(&mut self, r: Role, rect: Rect, section: Option<&str>) -> Result<()> {
        let win = self.shell.open(r, rect, section)?;
        if r != Role::Settings {
            win.position(rect);
        }

        Ok(())
    }
    pub(super) fn preferences(&mut self, section: Option<&str>) -> Result<()> {
        let m = &self.desktop.screen;
        let a = m.work();
        let w = 664_f64.min(a.width);
        let h = 775_f64.min(a.height);
        let r = m.px(Rect::new(
            a.x + (a.width - w) / 2.,
            a.y + (a.height - h) / 2.,
            w,
            h,
        ));
        self.ensure(Role::Settings, r, section)?;
        self.shell
            .windows
            .get_mut(&Role::Settings)
            .unwrap()
            .ui
            .reveal(section, true);
        self.mark(Role::Settings);
        Ok(())
    }
    pub(super) fn destroy(&mut self, r: Role) {
        if self.shell.windows.remove(&r).is_some() && matches!(r, Role::Quick | Role::Settings) {
            // Reuse glass for fast panel switches, release it once after the last close.
            self.schedule(Timer::TrimPanels, 8000);
        }
    }
    fn reserve(&mut self, retry: bool) {
        if self.paths.test {
            return;
        }
        let target = self.store.on("top").then_some(&self.desktop.screen);
        let Some((token, line)) = self.desktop.reservation.sync(target, retry) else {
            return;
        };
        self.cancel(Timer::Reserve);
        self.win_cmd(line, move |app, val| {
            if val != true && app.desktop.reservation.current(token) {
                app.lost_bar();
            }
        });
    }
    fn lost_bar(&mut self) {
        if self.store.on("top") && !self.paths.test {
            self.desktop.reservation.rect = None;
            self.schedule(Timer::Reserve, 2500);
        }
    }
    pub(super) fn lost_watch(&mut self) {
        self.desktop.watch = false;
        self.lost_bar();
        self.schedule(Timer::Frame, 1600);
        self.schedule(Timer::Windows, 1600);
    }
    pub(super) fn window_event(&mut self, v: Value) {
        match string(&v["event"]) {
            "bar" => match self.desktop.reservation.notice(v) {
                workspace::Notice::Stale => {}
                workspace::Notice::Lost => self.lost_bar(),
                workspace::Notice::Unchanged => self.cancel(Timer::Reserve),
                workspace::Notice::Positioned => {
                    self.cancel(Timer::Reserve);
                    self.schedule(Timer::Layout, 0);
                }
            },
            "screen-on" => {
                self.refresh_devices();
                self.schedule(Timer::Displays, 350);
            }
            "watching" | "unavailable" => {
                self.desktop.watch = v["event"] == "watching";
                self.refresh_windows();
            }
            "windows" => self.refresh_windows(),
            "frame" => self.request_frame(),
            _ => {}
        }
    }
    pub(super) fn refresh_windows(&mut self) {
        self.request_frame();
        self.read_list();
    }
    fn read_list(&mut self) {
        self.schedule(
            Timer::Windows,
            if self.desktop.watch { 15000 } else { 1100 },
        );
        if self.desktop.listing {
            self.desktop.trailing = true;
            return;
        }
        self.desktop.listing = true;
        self.win_cmd("list", |app, list| {
            app.win_cmd("foreground", move |app, front| {
                let d = &mut app.desktop;
                d.listing = false;
                let redo = std::mem::take(&mut d.trailing);
                if !app.paths.test {
                    if let Value::Array(windows) = list {
                        let current = windows.iter().find(|w| w["hwnd"] == front);
                        let active = current
                            .and_then(|w| w["path"].as_str())
                            .map(|path| {
                                app.store
                                    .pins
                                    .iter()
                                    .find(|p| {
                                        p.path.eq_ignore_ascii_case(path)
                                            || p.target().eq_ignore_ascii_case(path)
                                    })
                                    .map(|p| p.name.clone())
                                    .unwrap_or_else(|| pins::stem(path))
                            })
                            .unwrap_or_else(|| "桌面".into());
                        let changed = d.windows != windows;
                        if changed {
                            d.windows = windows;
                        }
                        if app.ui.active != active {
                            app.ui.active = active;
                            app.mark(Role::Finder);
                        }
                        if changed {
                            app.rebuild();
                        }
                    }
                }
                if redo {
                    app.read_list();
                }
            });
        });
    }
    pub(super) fn rebuild(&mut self) {
        self.ui.items = pins::present(
            &self.store.pins,
            &self.desktop.windows,
            self.store.on("showRunning"),
        );
        let active: HashSet<_> = pins::leaves(&self.ui.items)
            .filter_map(|i| i["path"].as_str().map(String::from))
            .collect();
        self.desktop.icons.retain(|path, _| active.contains(path));
        let mut todo = vec![];
        for path in active {
            if self.desktop.icons.contains_key(&path)
                || !self.desktop.icon_queue.insert(path.clone())
            {
                continue;
            }
            let custom = self
                .store
                .pins
                .iter()
                .find(|p| p.path == path)
                .and_then(|p| p.extra.get("icon")?.as_str())
                .map(String::from);
            todo.push((path, custom));
        }
        if !todo.is_empty() {
            let base = self.paths.resources.clone();
            self.worker(
                move || icons::resolve(&base, todo),
                |app, images| {
                    for (path, image) in images {
                        app.desktop.icon_queue.remove(&path);
                        if app.ui.item(&path).is_some() {
                            app.desktop.icons.insert(path, image);
                        }
                    }
                    app.mark(Role::Dock);
                    if app.ui.is(Mode::Group) {
                        app.mark(Role::Quick);
                    }
                },
            );
        }
        if self
            .ui
            .panel
            .as_ref()
            .and_then(|p| p.group.as_ref())
            .is_some_and(|key| self.ui.item(key).is_none())
        {
            self.close_panel();
        }
        if self.ui.is(Mode::Group) {
            self.mark(Role::Quick);
            self.position_panel();
        }
        self.mark(Role::Dock);
        if self.shell.windows.contains_key(&Role::Dock) {
            let next = Dock::new(&self.store, self.desktop.screen.work(), self.ui.items.len());
            if self.ui.dock != next {
                self.schedule(Timer::Layout, 0);
            }
        }
    }
    pub(super) fn request_frame(&mut self) {
        if self.paths.test {
            return;
        }
        if !self.desktop.watch {
            self.schedule(Timer::Frame, 160);
        }
        if self.desktop.frame_busy {
            self.desktop.frame_again = true;
            return;
        }
        self.desktop.frame_busy = true;
        self.win_cmd("front-frame", |app, f| {
            app.desktop.frame_busy = false;
            let redo = std::mem::take(&mut app.desktop.frame_again);
            app.update_frame(&f);
            app.tick_pointer();
            if app.desktop.full && !app.desktop.tucked && app.ui.panel.is_none() {
                if let Some(win) = app.shell.windows.get(&Role::Finder) {
                    win.keep_above(f["hwnd"].as_u64().unwrap_or_default() as usize);
                }
            }
            if redo {
                app.request_frame();
            }
        });
    }
    fn update_frame(&mut self, f: &Value) {
        if f["pid"] == std::process::id() && self.ui.panel.is_some() {
            return;
        }
        let full = f["pid"] != std::process::id()
            && f["fullscreen"] == true
            && self.desktop.screen.px(self.bar()).intersects(f);
        self.desktop.full = full;
        self.desktop.immersive = full && f["immersive"] == true;
    }
    pub(super) fn unpreview(&mut self) {
        self.win_cmd("unpreview", |_, _| {});
    }

    fn region(&mut self) {
        let g = self.ui.dock;
        let left = self.store.text("position") == "left";
        let hit = if self.desktop.hovered || self.desktop.sliding {
            Rect::new(0., 0., g.w, g.h)
        } else {
            g.hit(left, self.ui.hidden, false)
        };
        if let Some(w) = self.shell.windows.get_mut(&Role::Dock) {
            w.hit_region(hit, self.desktop.screen.scale);
        }
    }
    pub(super) fn hover(&mut self, inside: bool) {
        // A sliding icon can cross the cursor after auto-hide has started.
        let inside = inside && !self.ui.hidden;
        if self.desktop.hovered == inside {
            return;
        }
        self.desktop.hovered = inside;
        if !inside {
            self.unpreview();
            self.desktop.sliding = true;
            self.schedule(Timer::Region, 290);
        }
        self.region();
        self.schedule(Timer::Pointer, 0);
    }
    pub(super) fn tick_pointer(&mut self) {
        if self.paths.test {
            return;
        }
        let (x, y) = self.pointer();
        self.pointer_at(x, y);
    }
    pub(super) fn sync_top_bar(&mut self) {
        let d = &mut self.desktop;
        let tucked = self.store.on("top")
            && self.ui.panel.is_none()
            && !self.actions.dragging
            && !self.store.on("alwaysShowTopBar")
            && d.immersive;
        if d.tucked != tucked {
            d.tucked = tucked;
            self.sync_media();
            if !tucked {
                self.accessory_event();
            }

            if let Some(win) = self.shell.windows.get_mut(&Role::Finder) {
                if tucked {
                    win.hide();
                } else {
                    self.mark(Role::Finder);
                }
            }
            self.sync_brightness(false);
        }
    }
    pub(super) fn pointer_at(&mut self, x: f64, y: f64) {
        self.sync_top_bar();
        let g = self.ui.dock;
        let (x, y) = (x - g.x, y - g.y);
        let near = x >= -64. && y >= -64. && x <= g.w + 64. && y <= g.h + 64.;
        let inside = g
            .hit(
                self.store.text("position") == "left",
                self.ui.hidden,
                self.desktop.hovered,
            )
            .contains(x, y);
        if inside || self.ui.panel.as_ref().is_some_and(|p| p.from_dock) {
            self.desktop.last_inside = Instant::now();
        }
        if !inside && self.desktop.hovered {
            self.hover(false);
        }
        let hide = (self.store.on("hide") || self.desktop.full)
            && self.desktop.last_inside.elapsed() > Duration::from_millis(650);
        if self.ui.hidden != hide {
            self.ui.hidden = hide;
            if hide {
                self.unpreview();
            }
            self.desktop.sliding = true;
            self.schedule(Timer::Region, 290);
            self.region();

            self.mark(Role::Dock);
        }
        let fast = near
            || self.ui.hidden
            || self.desktop.hovered
            || self.desktop.full
            || self.store.on("hide");
        self.schedule(Timer::Pointer, if fast { 50 } else { 250 });
    }
    #[cfg(feature = "verification")]
    pub(super) fn test_fullscreen(&mut self, full: bool) {
        self.test_frame("cs2.exe", full, false);
    }
    #[cfg(feature = "verification")]
    pub(super) fn test_frame(&mut self, exe: &str, full: bool, other_screen: bool) {
        let bar = self.desktop.screen.px(self.bar());
        self.update_frame(&json!({
            "pid":0,"left":if other_screen {bar.right()} else {bar.x},
            "right":bar.right()+bar.width,"top":bar.y,"bottom":bar.bottom(),
            "fullscreen":full,"immersive":crate::model::visibility::game_or_player(exe,"")
        }));
        self.pointer_at(-800., -800.);
    }
    pub(super) fn resume(&mut self) {
        self.deadline(true);
        self.schedule(Timer::Layout, 100);
        self.schedule(Timer::Reserve, 800);
        self.refresh_windows();
        self.refresh_devices();
        self.sync_brightness(true);
        self.sync_media();
    }
    pub(super) fn desktop_timer(&mut self, t: Timer) -> Result<()> {
        match t {
            Timer::Region => {
                self.desktop.sliding = false;
                self.region();
            }
            Timer::Pointer => self.tick_pointer(),
            Timer::Windows => self.refresh_windows(),
            Timer::Frame => self.request_frame(),
            Timer::Layout => {
                self.select_screen(platform::monitors());
                self.layout()?;
            }
            Timer::Reserve => self.reserve(true),
            Timer::Displays => self.sync_brightness(true),
            _ => {}
        }
        Ok(())
    }
}
