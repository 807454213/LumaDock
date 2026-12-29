use super::*;
use crate::model::visibility::{BarReveal, EdgeDwell, Foreground};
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
    pub(super) foreground: Foreground,
    pending_frame: Option<(Foreground, usize)>,
    missing_screens: u8,
    dock_edge: EdgeDwell,
    pub(super) foreground_hwnd: usize,
    reveal: BarReveal,
    pub(super) tucked: bool,
    pub(super) hovered: bool,
    pub(super) last_inside: Instant,
    sliding: bool,
    #[cfg(feature = "verification")]
    test_pointer: Option<(f64, f64)>,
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
            foreground: Foreground::default(),
            pending_frame: None,
            missing_screens: 0,
            dock_edge: EdgeDwell::default(),
            foreground_hwnd: 0,
            reveal: BarReveal::default(),
            tucked: false,
            hovered: false,
            last_inside: Instant::now(),
            sliding: false,
            #[cfg(feature = "verification")]
            test_pointer: (crate::switch("--edge-check")
                || crate::switch("--dock-hide-check")
                || crate::switch("--macdock-check"))
            .then_some((-800., -800.)),
        }
    }
}
impl App {
    pub(super) fn bar(&self) -> Rect {
        if self.desktop.reveal.overlay {
            return self.overlay_bar();
        }
        self.desktop.screen.bar(self.desktop.reservation.rect)
    }
    fn overlay_bar(&self) -> Rect {
        let m = &self.desktop.screen;
        Rect::new(0., 0., m.bounds.width / m.scale, 39.)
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
            self.desktop.dock_edge = EdgeDwell::default();
            // A DPI refresh or fallback display ID can retain the same physical
            // bounds. Preserve overlay mode through layout() and reserve().
            if next.bounds != self.desktop.screen.bounds {
                self.cancel(Timer::SettleFrame);
                self.desktop.pending_frame = None;
                self.desktop.foreground = Foreground::default();
                self.desktop.foreground_hwnd = 0;
                self.desktop.reveal = BarReveal::default();
            } else {
                self.desktop.reveal.cancel_dwell();
            }
        }
        self.desktop.screen = next.clone();
        if let Some(settings) = self.shell.windows.get_mut(&Role::Settings) {
            settings.settings_metrics();
            if !screens.iter().any(|m| m.can_reach_title(settings.bounds)) {
                settings.position(next.settings_rect());
            }
        }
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
        self.configure_monitors()?;
        let dock = self.dock_geometry(&m);
        if dock != self.ui.dock {
            self.desktop.dock_edge = EdgeDwell::default();
        }
        self.ui.dock = dock;
        self.ensure(Role::Dock, m.px(self.ui.dock.rect()), None)?;
        self.region();
        self.mark(Role::Dock);
        if self.store.on("top") {
            self.ensure(Role::Finder, m.px(self.bar()), None)?;

            self.mark(Role::Finder);
        } else {
            self.destroy(Role::Finder);
            self.desktop.reveal = BarReveal::default();
            self.desktop.tucked = false;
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
        let r = self.desktop.screen.settings_rect();
        self.ensure(Role::Settings, r, section)?;
        self.shell
            .windows
            .get_mut(&Role::Settings)
            .unwrap()
            .ui
            .reveal(section, true);
        self.mark(Role::Settings);
        if section == Some("plus") {
            self.stats_tick();
        }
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
        let target =
            (self.store.on("top") && !self.desktop.reveal.overlay).then_some(&self.desktop.screen);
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
        if self.store.on("top") && !self.desktop.reveal.overlay && !self.paths.test {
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
            "flash" => self.flash_message(&v["hwnd"]),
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
            let next = self.dock_geometry(&self.desktop.screen);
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
        let screen = self.desktop.screen.bounds;
        self.win_cmd("front-frame", move |app, f| {
            app.desktop.frame_busy = false;
            let redo = std::mem::take(&mut app.desktop.frame_again);
            if screen != app.desktop.screen.bounds {
                app.request_frame();
                return;
            }
            app.update_frame(&f);
            app.tick_pointer();
            if app.desktop.foreground.fullscreen && !app.desktop.tucked && app.ui.panel.is_none() {
                if let Some(win) = app.shell.windows.get(&Role::Finder) {
                    win.keep_above(app.desktop.foreground_hwnd);
                }
            }
            if redo {
                app.request_frame();
            }
        });
    }
    pub(super) fn update_frame(&mut self, f: &Value) {
        if self.ui.panel.is_some() && (f.is_null() || f["pid"] == std::process::id()) {
            // A popup taking focus can produce a brief null frame first.
            if self
                .desktop
                .pending_frame
                .is_some_and(|(state, _)| state == Foreground::default())
            {
                self.desktop.pending_frame = None;
                self.cancel(Timer::SettleFrame);
            }
            return;
        }
        self.screen_frame(f);
        let next = Foreground::read(f, self.desktop.screen.bounds);
        let hwnd = if next.hides_bar(false) {
            f["hwnd"].as_u64().unwrap_or_default() as usize
        } else {
            0
        };
        // Fullscreen transitions often briefly report a windowed frame or no
        // foreground at all. Only a stable change may resize the work area.
        if next == self.desktop.foreground {
            self.desktop.pending_frame = None;
            self.cancel(Timer::SettleFrame);
            self.desktop.foreground_hwnd = hwnd;
            return;
        }
        let previous = self.desktop.pending_frame.replace((next, hwnd));
        if previous.is_none_or(|(state, _)| state != next) {
            self.schedule(Timer::SettleFrame, if f.is_null() { 160 } else { 65 });
        }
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
            g.input_region(left, self.ui.hidden)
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
            #[cfg(feature = "verification")]
            if let Some((x, y)) = self.desktop.test_pointer {
                self.pointer_at(x, y);
            }
            return;
        }
        if !self.screens.others.is_empty() {
            self.screens_pointer();
        }
        let (x, y) = self.pointer();
        self.pointer_at(x, y);
    }
    pub(super) fn sync_top_bar(&mut self) {
        let pointer = if self.paths.test {
            (-1., -1.)
        } else {
            self.pointer()
        };
        self.sync_top_bar_at(pointer);
    }
    fn sync_top_bar_at(&mut self, (x, y): (f64, f64)) {
        let overlay = self.store.on("top")
            && self
                .desktop
                .foreground
                .hides_bar(self.store.on("alwaysShowTopBar"));
        let changed = overlay != self.desktop.reveal.overlay;
        if !changed && !overlay && !self.desktop.tucked {
            return;
        }
        let m = &self.desktop.screen;
        let pointer = ((x * m.scale).round(), (y * m.scale).round());
        let area = Rect::new(
            0.,
            0.,
            m.bounds.width,
            (self.overlay_bar().height * m.scale).round(),
        );
        let engaged = !self.desktop.tucked
            && (self.ui.panel.as_ref().is_some_and(|p| !p.from_dock)
                || self.actions.dragging
                || self
                    .shell
                    .windows
                    .get(&Role::Finder)
                    .is_some_and(|w| w.has_capture()));
        let tucked = self
            .desktop
            .reveal
            .tucked_at(overlay, area, pointer, engaged, Instant::now());
        if changed {
            self.reserve(false);
            let bounds = self.desktop.screen.px(self.bar());
            if let Some(win) = self.shell.windows.get_mut(&Role::Finder) {
                win.position(bounds);
            }
            self.mark(Role::Finder);
        }
        if self.desktop.tucked != tucked {
            self.desktop.tucked = tucked;
            self.message_visibility();
            self.sync_media();
            if !tucked {
                self.accessory_event();
            } else if self.ui.message.is_object() && self.store.on("islandFloat") {
                // Repaint only the alert when a peek ends with a message visible.
                self.mark(Role::Finder);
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
        #[cfg(feature = "verification")]
        if self.desktop.test_pointer.is_some() {
            self.desktop.test_pointer = Some((x, y));
        }
        self.sync_top_bar_at((x, y));
        let g = self.ui.dock;
        let m = &self.desktop.screen;
        let left = self.store.text("position") == "left";
        let hit = g.hit(left, self.ui.hidden, self.desktop.hovered);
        let inside = g.pointer_hit(m, (x, y), hit, left, self.desktop.foreground.fullscreen);
        let (x, y) = (x - g.x, y - g.y);
        let near = x >= -64. && y >= -64. && x <= g.w + 64. && y <= g.h + 64.;
        let now = Instant::now();
        let engaged = self.ui.panel.as_ref().is_some_and(|p| p.from_dock)
            || (!self.ui.hidden
                && self
                    .shell
                    .windows
                    .get(&Role::Dock)
                    .is_some_and(|w| w.has_capture()));
        let wake = self.desktop.dock_edge.ready(
            (inside && self.ui.hidden).then_some(if g.side { y } else { x }),
            now,
        );
        if wake || engaged || (inside && !self.ui.hidden) {
            self.desktop.last_inside = now;
        }
        if !inside && self.desktop.hovered {
            self.hover(false);
        }
        let wants_hide = self.store.on("hide")
            || self.desktop.foreground.fullscreen
            || (self.store.on("hideMaximized") && self.desktop.foreground.maximized);
        let hide = wants_hide
            && if self.ui.hidden {
                !wake && !engaged
            } else {
                now.duration_since(self.desktop.last_inside) > Duration::from_millis(650)
            };
        if self.ui.hidden != hide {
            self.desktop.dock_edge = EdgeDwell::default();
            self.ui.hidden = hide;
            if hide {
                self.unpreview();
            }
            self.desktop.sliding = true;
            self.schedule(Timer::Region, 290);
            self.region();

            self.mark(Role::Dock);
        }
        let fast = self.screens.fast
            || near
            || self.ui.hidden
            || self.desktop.hovered
            || self.desktop.foreground.fullscreen
            || self.desktop.reveal.overlay
            || wants_hide;
        self.schedule(Timer::Pointer, if fast { 50 } else { 250 });
    }
    #[cfg(feature = "verification")]
    pub(super) fn test_fullscreen(&mut self, full: bool) {
        self.test_frame(full, false, false);
    }
    #[cfg(feature = "verification")]
    pub(super) fn test_frame(&mut self, full: bool, maximized: bool, other_screen: bool) {
        let screen = self.desktop.screen.bounds;
        let left = if other_screen {
            screen.right()
        } else {
            screen.x
        };
        self.update_frame(&json!({
            "pid":0,"left":left,"right":left+screen.width,"top":screen.y,"bottom":screen.bottom(),
            "fullscreen":full,"maximized":maximized
        }));
        self.pointer_at(-800., -800.);
    }
    pub(super) fn resume(&mut self) {
        self.deadline(true);
        self.countdown("tick");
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
            Timer::SettleFrame => {
                if let Some((state, hwnd)) = self.desktop.pending_frame.take() {
                    self.desktop.foreground = state;
                    self.message_visibility();
                    self.desktop.foreground_hwnd = hwnd;
                    #[cfg(feature = "verification")]
                    if self.paths.test && self.desktop.test_pointer.is_none() {
                        self.pointer_at(-800., -800.);
                        return Ok(());
                    }
                    self.tick_pointer();
                }
            }
            Timer::Layout => {
                let screens = platform::monitors();
                if screens.is_empty() {
                    // During display reconfiguration Windows can briefly report
                    // no monitors. Preserve the current geometry while it settles.
                    if self.desktop.missing_screens < 4 {
                        self.schedule(Timer::Layout, 200 << self.desktop.missing_screens);
                        self.desktop.missing_screens += 1;
                    }
                    return Ok(());
                }
                self.desktop.missing_screens = 0;
                self.select_screen(screens);
                for w in self.shell.windows.values_mut() {
                    w.ui.refresh_rate();
                }
                self.layout()?;
            }
            Timer::Reserve => self.reserve(true),
            Timer::Displays => self.sync_brightness(true),
            _ => {}
        }
        Ok(())
    }
}
