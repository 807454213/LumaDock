//! Single writer for desktop state. Blocking work and helper pipes post
//! completions back to this STA. No drawing or COM object crosses a thread.
mod actions;
mod files;
mod packs;
mod plus;
mod screens;
mod shelf;
mod utilities;
mod weather;
use ipc::Reply;
#[cfg(feature = "verification")]
mod checks;
mod desktop;
mod devices;
mod hardware;
mod ipc;
mod island;
mod media;
mod messages;
mod panel;
mod radios;
mod reminders;
mod updates;
mod workspace;

use crate::{
    model::{
        self,
        geometry::{Dock, Mode, Monitor, Panel, Rect, Sound},
        pins,
        views::{Role, Ui},
        Store,
    },
    platform::{self, Event, Source, Windows},
    services::pipes::{Helper, Hub, Outcome},
    Paths, Result,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    io::Write,
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

type Handler = Box<dyn FnOnce(&mut App, Value)>;
type Task = Box<dyn FnOnce(&mut App) + Send>;
#[derive(Clone)]
pub(crate) struct Mailbox {
    tx: mpsc::Sender<Task>,
    hwnd: isize,
}
impl Mailbox {
    pub fn post(&self, f: impl FnOnce(&mut App) + Send + 'static) {
        if self.tx.send(Box::new(f)).is_ok() {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    self.hwnd as _,
                    platform::WAKE,
                    0,
                    0,
                );
            }
        }
    }
}
fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn delayed(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}
fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Timer {
    Pointer,
    Frame,
    SettleFrame,
    Windows,
    Displays,
    Reserve,
    Hover,
    Power,
    Countdown,
    Reminders,
    ClearAlert,
    ExpireShelf,
    RecentDownload,
    Stats,
    AudioRoute,
    ClearMessage,
    Control,
    Radio,
    RadioResult,
    Hardware,
    Brightness,
    Hotspot,
    Peak,
    Media,
    Update,
    Transfer,
    Region,
    Layout,
    TrimPanels,
    Accessory,
    RetryDownloads,
    Checkpoint,
    RestoreTray,
}

pub struct App {
    paths: Paths,
    store: Store,
    ui: Ui,
    desktop: desktop::Desktop,
    panel: panel::Popup,
    devices: devices::Devices,
    media: media::Player,
    messages: messages::Stream,
    island: island::Links,
    weather: weather::Weather,
    updates: updates::Updates,
    actions: actions::Actions,
    shelf: shelf::Session,
    plus: plus::Extras,
    screens: screens::Group,

    pipes: Hub<Handler>,
    mailbox: Mailbox,
    inbox: mpsc::Receiver<Task>,
    timers: HashMap<Timer, Instant>,
    dirty: HashSet<Role>,
    shell: Windows,
    closing: bool,
    tray_attempts: u8,
    #[cfg(feature = "verification")]
    checks: Option<crate::verify::Check>,
}

impl App {
    pub fn create(paths: Paths) -> Result<Self> {
        let mut store = Store::load(&paths.profile, &paths.resources)?;
        if paths.test {
            let transparent = std::env::var("LUMA_FLAT").ok().as_deref() == Some("1");
            store.set(|c| {
                c.prefs["showRunning"] = json!(false);
                c.prefs["islandMusic"] =
                    json!(paths.bench && std::env::var("LUMA_MUSIC").as_deref() == Ok("1"));
                if transparent {
                    c.prefs["dockOpacity"] = json!(0);
                    c.prefs["barOpacity"] = json!(0);
                }
            })?;
        }
        let screens = platform::monitors();
        let screen = screens.first().ok_or("找不到显示器")?.clone();
        let ui = Ui::new(Dock::new(&store, screen.work(), store.pins.len()));
        let shell = Windows::new()?;
        let (tx, inbox) = mpsc::channel();
        #[cfg(feature = "verification")]
        let checks = paths.test.then(|| crate::verify::Check::new(&paths));
        let mut app = Self {
            desktop: desktop::Desktop::new(screen),
            panel: Default::default(),
            devices: Default::default(),
            media: Default::default(),
            messages: Default::default(),
            island: Default::default(),
            weather: Default::default(),
            updates: Default::default(),
            actions: Default::default(),
            shelf: Default::default(),
            plus: Default::default(),
            screens: Default::default(),

            pipes: Hub::new(paths.native(), shell.shell),
            timers: HashMap::new(),
            mailbox: Mailbox {
                tx,
                hwnd: shell.shell as isize,
            },
            inbox,
            dirty: HashSet::new(),
            store,
            ui,
            paths,
            shell,
            closing: false,
            tray_attempts: 0,
            #[cfg(feature = "verification")]
            checks,
        };
        app.select_screen(screens);
        app.rebuild();
        app.layout()?;
        app.register_shortcut();
        app.plus_keys();
        if !app.paths.test {
            app.tray();
            if app.store.recovered {
                app.log("已从上次有效配置恢复，损坏的配置已另存");
            }
            if crate::switch("--luma-rollback") {
                app.shell.tray(
                    &format!("Luma Dock v{}", env!("CARGO_PKG_VERSION")),
                    Some(("更新未完成", "已恢复原版本。请稍后重试。")),
                );
            }
            app.init_startup();
            app.start_updates();
            if crate::switch("--icons") {
                app.preferences(Some("icons"))?;
            }
            if crate::switch("--bar") {
                app.preferences(Some("bar"))?;
            }
        }
        app.schedule(Timer::Reminders, 1200);
        app.expire_shelf();
        app.start_devices();
        app.sync_media();
        app.sync_island();
        if app.store.on("autoAudio") || app.store.on("lowBattery") {
            app.accessory_event();
        }
        app.route_event();
        app.sync_messages();
        app.refresh_windows();
        app.tick_pointer();
        Ok(app)
    }

    pub fn run(mut self) -> Result<()> {
        while !self.closing {
            while let Some(event) = platform::poll() {
                if let Err(e) = self.event(event) {
                    if self.paths.test {
                        return Err(e);
                    }
                    self.report("界面操作失败", e);
                }
                if self.closing {
                    break;
                }
            }
            if self.closing {
                break;
            }
            for _ in 0..128 {
                let Ok(task) = self.inbox.try_recv() else {
                    break;
                };
                task(&mut self);
            }
            for ev in self.pipes.poll() {
                match ev {
                    Outcome::Reply(done, result) => done(&mut self, result.unwrap_or(Value::Null)),
                    Outcome::Notification(key, v) => self.notification(key, v),
                    Outcome::Lost(key) => self.disconnected(key),
                }
            }
            let now = Instant::now();
            self.check_downloads(now);
            let due: Vec<_> = self
                .timers
                .iter()
                .filter_map(|(&k, &deadline)| (deadline <= now).then_some(k))
                .collect();
            for timer in due {
                // Earlier callbacks may have replaced another due timer.
                if self.timers.get(&timer).is_some_and(|&t| t <= now) {
                    self.timers.remove(&timer);
                    self.tick(timer)?;
                }
            }
            self.flush()?;
            if std::mem::take(&mut self.store.checkpoint_pending) {
                self.schedule(Timer::Checkpoint, 1500);
            }
            #[cfg(feature = "verification")]
            if let Some(mut check) = self.checks.take() {
                self.verify(&mut check)?;
                self.checks = Some(check);
            }
            if self.closing {
                break;
            }
            let timeout = self
                .timers
                .values()
                .min()
                .map(|t| t.saturating_duration_since(Instant::now()))
                .unwrap_or(Duration::from_millis(250));
            #[cfg(feature = "verification")]
            let timeout = if let Some(c) = self.checks.as_ref() {
                timeout.min(c.next.saturating_duration_since(Instant::now()))
            } else {
                timeout
            };
            let timeout = self
                .shell
                .windows
                .values()
                .filter(|w| {
                    w.visible
                        || (w.ui.retrying()
                            && !(w.source.role == Role::Finder && self.desktop.tucked))
                })
                .filter_map(|w| w.ui.wait())
                .chain(
                    self.screens
                        .others
                        .iter()
                        .filter(|m| m.window.visible)
                        .filter_map(|m| m.window.ui.wait()),
                )
                .fold(timeout, Duration::min);
            self.shell
                .pump(timeout.min(Duration::from_millis(if self.paths.test { 8 } else { 250 })));
        }
        if self.store.checkpoint_pending || self.timers.contains_key(&Timer::Checkpoint) {
            self.checkpoint();
        }
        self.cancel_transfer();
        if let Some((_, off)) = self.desktop.reservation.sync(None, false) {
            self.win_cmd(off, |_, _| {});
        }
        Ok(())
    }

    fn notification(&mut self, h: Helper, v: Value) {
        match h {
            Helper::Windows => self.window_event(v),
            Helper::Media => self.media_event(string(&v["event"])),
            Helper::Controls if v["event"] == "audio" => self.schedule(Timer::Control, 65),
            Helper::Controls if v["event"] == "routes" => {
                self.accessory_event();
                self.route_event();
            }
            Helper::Controls if v["event"] == "radios" => {
                self.schedule(Timer::Radio, 150);
                self.accessory_event();
            }
            _ => {}
        }
    }
    fn disconnected(&mut self, h: Helper) {
        self.log(format!("{} 连接中断", h.program()));
        match h {
            Helper::Windows => self.lost_watch(),
            Helper::Media => self.media_event("unavailable"),
            _ => {}
        }
    }
    fn tick(&mut self, t: Timer) -> Result<()> {
        match t {
            Timer::Stats => self.stats_tick(),
            Timer::AudioRoute => self.audio_route(),
            Timer::RecentDownload => {
                self.ui.just_downloaded = false;
                self.island.completed = None;
                self.mark(Role::Finder);
            }
            Timer::ExpireShelf => self.expire_shelf(),
            Timer::Checkpoint => self.checkpoint(),
            Timer::RestoreTray => self.tray(),
            Timer::Pointer
            | Timer::Region
            | Timer::Frame
            | Timer::SettleFrame
            | Timer::Windows
            | Timer::Displays
            | Timer::Reserve
            | Timer::Layout => self.desktop_timer(t)?,
            Timer::TrimPanels => {
                let windows = &self.shell.windows;
                if !windows.contains_key(&Role::Quick) && !windows.contains_key(&Role::Settings) {
                    if let Some(w) = windows.get(&Role::Dock) {
                        w.ui.release_panel_buffers();
                    }
                }
            }
            Timer::Hover => self.panel_timer(t)?,
            Timer::Power => self.deadline(false),
            Timer::Countdown => self.countdown("tick"),
            Timer::Reminders => self.check_reminders(epoch_ms() as i64),
            Timer::ClearMessage => self.clear_message(),
            Timer::ClearAlert => {
                self.ui.reminder_alert.clear();
                self.mark(Role::Finder);
            }

            Timer::Control
            | Timer::Radio
            | Timer::RadioResult
            | Timer::Hardware
            | Timer::Brightness
            | Timer::Hotspot
            | Timer::Peak => self.device_timer(t),
            Timer::Accessory => self.read_accessories(),
            Timer::RetryDownloads => self.watch_downloads(),
            Timer::Media => self.media_refresh(),
            Timer::Update => self.check_update(false),
            Timer::Transfer => self.transfer_progress(),
        }
        Ok(())
    }
    fn event(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Quit => self.closing = true,
            Event::Close(Role::Settings) => self.destroy(Role::Settings),
            Event::Close(Role::Quick) => self.escape()?,
            Event::Close(_) => self.closing = true,
            Event::Preferences => self.preferences(None)?,
            Event::FocusSettings => {
                self.check_startup();
                if self.store.on("showStats") {
                    self.stats_tick();
                }
            }
            Event::Hotkey(2) => self.toggle_mic(),
            Event::Hotkey(3) => self.preferences(Some("plus"))?,
            Event::Hotkey(_) => self.open_panel(
                Mode::Folders,
                self.bar().width / 2.,
                panel::Origin::Shortcut,
            )?,
            Event::Update => self.review_update(false)?,
            Event::Menu => self.menu(None)?,
            Event::TrayRestart => {
                if !self.paths.test {
                    self.tray_attempts = 0;
                    self.tray();
                    self.schedule(Timer::Reserve, 250);
                }
            }
            Event::Blur(frame) => {
                if !self.paths.test
                    && !self.actions.dragging
                    && self
                        .ui
                        .panel
                        .as_ref()
                        .is_some_and(|p| p.frame == frame && !p.preview)
                {
                    self.close_panel();
                }
            }

            Event::PowerChanged => {
                if let Some(w) = self.shell.windows.get_mut(&Role::Finder) {
                    w.ui.power_changed();
                }
            }
            Event::ClockChanged => {
                self.check_reminders(epoch_ms() as i64);
                self.mark(Role::Finder);
                if self.ui.is(Mode::Calendar) {
                    self.mark(Role::Quick);
                }
            }
            Event::SessionLocked(locked) => self.session_locked(locked),
            Event::Resume => {
                self.expire_on_resume();
                self.tray_attempts = 0;
                self.tray();
                self.resume();
                self.check_reminders(epoch_ms() as i64);
                self.accessory_event();
            }
            Event::Display(changed) => {
                self.schedule(Timer::Layout, 75);
                if changed {
                    self.accessory_event();
                    self.schedule(Timer::Displays, 350);
                }
            }
            Event::Notice(src, val) => {
                if self.shell.current(src) {
                    self.shell
                        .windows
                        .get_mut(&src.role)
                        .unwrap()
                        .ui
                        .notice(val);
                } else if let Some(dock) = self
                    .screens
                    .others
                    .iter_mut()
                    .find(|s| s.window.source == src)
                {
                    dock.window.ui.notice(val);
                }
            }
            Event::Input(r, h, i) => {
                if r == Role::Dock && self.shell.hwnd(r) != h {
                    if let Some(m) = self
                        .screens
                        .others
                        .iter_mut()
                        .find(|m| m.window.hwnd == h && m.window.visible)
                    {
                        if !m.hidden || !matches!(i, crate::ui::Input::Move(..)) {
                            m.window.ui.input(i, h);
                        }
                    }
                    return Ok(());
                }
                if let Some(w) = self
                    .shell
                    .windows
                    .get_mut(&r)
                    .filter(|w| w.hwnd == h && w.visible)
                {
                    if let (Role::Dock, crate::ui::Input::Move(x, y)) = (r, &i) {
                        // SetWindowRgn can generate a move at a stationary cursor when
                        // the slide animation exposes the transparent preview area.
                        // Only a sustained physical edge hit can wake the hidden Dock.
                        if self.ui.hidden {
                            return Ok(());
                        }
                        let scale = self.desktop.screen.scale;
                        let active =
                            self.ui
                                .dock
                                .hit(self.store.text("position") == "left", false, false);
                        if active.contains(*x as f64 / scale, *y as f64 / scale) {
                            self.desktop.last_inside = Instant::now();
                        }
                    }
                    let shelf_click = r == Role::Quick && matches!(i, crate::ui::Input::Down(..));
                    w.ui.input(i, h);
                    if shelf_click {
                        self.accept_shelf_preview();
                    }
                }
            }
            Event::Message(source, request) => {
                if source.role == Role::Dock && !self.shell.current(source) {
                    self.secondary_message(source, request)?;
                } else if self.shell.current(source) {
                    if source.role == Role::Dock && screens::chooses_origin(&request) {
                        self.screens.origin = None;
                    }
                    self.message(source, request)?;
                }
            }
        }
        Ok(())
    }

    fn ask(
        &mut self,
        key: Helper,
        line: impl Into<String>,
        ms: u64,
        done: impl FnOnce(&mut App, Value) + 'static,
    ) {
        self.pipes.ask(key, line.into(), ms, Box::new(done));
    }
    fn win_cmd(&mut self, line: impl Into<String>, done: impl FnOnce(&mut App, Value) + 'static) {
        self.ask(Helper::Windows, line, 3000, done);
    }
    fn worker<R: Send + 'static>(
        &self,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&mut App, R) + Send + 'static,
    ) {
        let mailbox = self.mailbox.clone();
        thread::spawn(move || {
            let result = work();
            mailbox.post(move |app| done(app, result));
        });
    }
    fn schedule(&mut self, key: Timer, ms: u64) {
        self.timers.insert(key, delayed(ms));
    }
    fn cancel(&mut self, key: Timer) {
        self.timers.remove(&key);
    }
    fn mark(&mut self, r: Role) {
        self.dirty.insert(r);
    }
    fn mark_all(&mut self) {
        self.dirty.extend(self.shell.windows.keys().copied());
    }
    fn flush(&mut self) -> Result<()> {
        let update_docks = self.dirty.contains(&Role::Dock);
        if !self.screens.others.is_empty() {
            self.paint_extra(update_docks)?;
        }
        let mut started = false;
        let mut report = None;
        let floating = self.desktop.tucked
            && self.store.on("islandFloat")
            && self.ui.message.is_object()
            && !self.desktop.foreground.fullscreen;
        for (&role, w) in &mut self.shell.windows {
            let update = self.dirty.remove(&role);
            if role == Role::Dock && self.screens.away {
                w.hide();
                continue;
            }
            if update {
                let mut data = self.ui.snapshot(role, &self.store);
                if role == Role::Dock {
                    screens::appearance(&mut data["prefs"], &self.store, &self.desktop.screen);
                }
                if role == Role::Dock && self.store.on("screenFilter") {
                    screens::filter(&mut data, &self.desktop.screen);
                }
                if role == Role::Settings && w.ui.tools_open() {
                    data["stats"] = json!(self.plus.stats);
                    data["commands"] = plus::commands(&self.ui.items, &self.store.folder_paths);
                }
                if role == Role::Finder && floating {
                    data["floating"] = json!(true);
                }
                w.ui.update(data);
            }
            if role == Role::Finder && self.desktop.tucked && !floating {
                if w.visible {
                    w.hide();
                }
                continue;
            }
            if (!w.visible && !w.ui.retrying()) || w.ui.due() {
                let scale = if role == Role::Settings {
                    w.settings_metrics()
                } else if role == Role::Quick && self.ui.panel.as_ref().is_some_and(|p| p.from_dock)
                {
                    self.screens
                        .others
                        .iter()
                        .find(|m| Some(m.window.source) == self.screens.origin)
                        .map_or(self.desktop.screen.scale, |m| m.monitor.scale)
                        as f32
                } else {
                    self.desktop.screen.scale as f32
                };
                if let Err(err) =
                    w.ui.draw(w.hwnd, w.bounds, scale, &self.desktop.icons, &self.ui.items)
                {
                    // Don't block healthy windows or spin on overdue animation frames.
                    if w.ui.defer_failed_frame() {
                        report = Some(format!("{role:?} 暂时无法绘制，将自动重试：{err}"));
                    }
                    continue;
                }
                let focus = w.ui.take_focus();
                if !w.visible || focus {
                    w.show(focus)?;
                    // A fullscreen browser can outrank an already topmost
                    // window. Repair z-order after the first peek frame.
                    if role == Role::Finder && self.ui.panel.is_none() {
                        w.keep_above(self.desktop.foreground_hwnd);
                    }
                }
                if role == Role::Dock && w.ui.frames == 1 {
                    started = true;
                }
            }
        }
        if let Some(error) = report {
            self.log(error);
        }
        if started {
            self.confirm_startup()
        }
        Ok(())
    }
    fn log(&self, s: impl std::fmt::Display) {
        let path = self.paths.profile.join("errors.log");
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{} {s}", chrono::Local::now().to_rfc3339());
        }
    }
    fn checkpoint(&self) {
        if let Err(error) = self.store.checkpoint() {
            self.log(format!("保存恢复副本失败：{error}"));
        }
    }
    fn report(&self, title: &str, error: impl std::fmt::Display) {
        self.log(format!("{title} {error}"));
        if !self.paths.test {
            self.shell.modal(true);
            platform::show_error(title, &error.to_string());
            self.shell.modal(false);
        }
    }
    fn save(&mut self, change: impl FnOnce(&mut model::Config)) -> bool {
        match self.store.set(change) {
            Ok(changed) => changed,
            Err(e) => {
                self.report("保存设置失败", e);
                false
            }
        }
    }
}
