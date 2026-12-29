//! A single popup owns a frame token. Keep the previous composition masked
//! from before a resize until the requested frame has actually painted.
use super::*;

#[derive(Debug, PartialEq)]
pub(super) enum Origin {
    Bar,
    Island,
    Forecast,
    Expanded,
    Dock(Option<String>),
    Center,
    Shortcut,
    Preview,
    Passive,
}
#[derive(Default)]
pub(super) struct Popup {
    serial: u64,
    icon: bool,
    inside: bool,
    checking: bool,
    target: Option<(Mode, f64)>,
}

impl App {
    pub(super) fn register_shortcut(&mut self) {
        self.ui.shortcut = if self.paths.test {
            None
        } else {
            self.shell.shortcut(self.store.text("folderShortcut"))
        };
        self.mark(Role::Settings);
        self.mark(Role::Quick);
    }
    fn popup_bounds(&self, p: &Panel) -> Rect {
        let origin = self
            .screens
            .others
            .iter()
            .find(|m| p.from_dock && self.screens.origin == Some(m.window.source));
        let m = origin.map_or(&self.desktop.screen, |s| &s.monitor);
        let data = if p.mode == Mode::Calendar {
            Value::Null
        } else {
            self.ui.quick(&self.store)
        };
        m.px(p.anchor(
            m.work(),
            self.bar(),
            origin.map_or(self.ui.dock, |s| s.geo),
            &self.store,
            &data,
        ))
    }
    pub(super) fn position_panel(&mut self) {
        if let Some(p) = &self.ui.panel {
            let bounds = self.popup_bounds(p);
            if let Some(win) = self.shell.windows.get_mut(&Role::Quick) {
                win.position(bounds);
            }
        }
    }
    pub(super) fn close_panel(&mut self) {
        self.cancel(Timer::Hover);
        self.panel.target = None;
        if let Some(old) = self.ui.panel.take() {
            self.readers(Some(old.mode), None);
            self.destroy(Role::Quick);
            // A temporary focus gap while the panel owned focus was ignored.
            // Recheck once after closing, even if the shell sends no new hook.
            if self.desktop.foreground_hwnd != 0 && !self.closing {
                self.schedule(Timer::Frame, 0);
            }
            self.mark(Role::Finder);
        }
    }
    pub(super) fn open_panel(&mut self, mode: Mode, x: f64, origin: Origin) -> Result<()> {
        if !x.is_finite() {
            return Ok(());
        }
        let dock = matches!(origin, Origin::Dock(_));
        let current = self.ui.panel.as_ref();
        if let Some(old) = current.filter(|p| {
            let active = if matches!(origin, Origin::Bar | Origin::Island | Origin::Forecast) {
                p.bar_mode()
            } else {
                p.mode
            };
            active == mode && p.from_dock == dock && (!p.preview || mode == Mode::Shelf)
        }) {
            let same_group = match &origin {
                Origin::Dock(g) => g == &old.group,
                _ => true,
            };
            let same_view = !matches!(origin, Origin::Forecast | Origin::Island)
                || old.forecast == (origin == Origin::Forecast);
            if same_group && same_view && (origin != Origin::Expanded || old.expanded) {
                if !matches!(origin, Origin::Preview | Origin::Passive) {
                    self.close_panel();
                }
                return Ok(());
            }
        }
        self.panel.serial += 1;
        let mut p = Panel::new(mode, x, self.panel.serial);
        p.preview = origin == Origin::Preview;
        p.from_center = origin == Origin::Center && mode != Mode::Controls;
        p.expanded = origin == Origin::Expanded;
        p.island = matches!(origin, Origin::Island | Origin::Forecast | Origin::Expanded);
        p.forecast = origin == Origin::Forecast;
        p.from_dock = dock;
        if p.preview && mode == Mode::Folders {
            // Only a shelf the user opened should survive a cancelled drag.
            p.shelf_x = current
                .filter(|p| p.mode == Mode::Shelf && !p.preview)
                .map(|p| p.x);
        }
        let focus = !p.preview && origin != Origin::Passive && !self.actions.dragging;
        if let Origin::Dock(g) = origin {
            p.group = g;
        }
        let old = self.ui.mode();
        self.cancel(Timer::Hover);
        self.panel.icon = p.preview;
        self.panel.inside = false;
        self.panel.checking = false;
        self.panel.target = None;
        self.ui.panel = Some(p);
        let bounds = self.popup_bounds(self.ui.panel.as_ref().unwrap());
        self.ensure(Role::Quick, bounds, None)?;
        let w = self.shell.windows.get_mut(&Role::Quick).unwrap();
        w.ui.reveal(None, focus);
        self.readers(old, Some(mode));
        self.mark(Role::Quick);
        self.mark(Role::Finder);
        Ok(())
    }
    fn readers(&mut self, old: Option<Mode>, next: Option<Mode>) {
        if old == next {
            return;
        }
        if old == Some(Mode::Bluetooth) {
            self.devices.networks.close_bluetooth();
        }
        if old.is_some_and(Mode::device) || next.is_some_and(Mode::device) {
            self.device_page(old, next);
        }
        if old == Some(Mode::Media) || next == Some(Mode::Media) {
            self.sync_media();
        }
    }
    pub(super) fn center_page(&mut self, m: Mode) -> Result<()> {
        let Some(p) = &self.ui.panel else {
            return Ok(());
        };
        if (p.from_center && m == Mode::Controls)
            || (p.mode == Mode::Controls
                && (m.detail() || m == Mode::Timer || (m == Mode::Media && self.music_enabled())))
        {
            self.open_panel(m, p.x, Origin::Center)?;
        }
        Ok(())
    }
    pub(super) fn sound_page(&mut self, page: Sound) {
        if let Some(p) = self
            .ui
            .panel
            .as_mut()
            .filter(|p| p.mode == Mode::Volume && p.sound != page)
        {
            p.sound = page;
            self.audio_page();
            self.position_panel();
            self.mark(Role::Quick);
        }
    }
    pub(super) fn escape(&mut self) -> Result<()> {
        if self.ui.is(Mode::Calendar)
            && self
                .shell
                .windows
                .get_mut(&Role::Quick)
                .is_some_and(|w| w.ui.back_to_calendar())
        {
            return Ok(());
        }
        if self.ui.is(Mode::Bluetooth)
            && self
                .shell
                .windows
                .get_mut(&Role::Quick)
                .is_some_and(|w| w.ui.back_to_devices())
        {
            return Ok(());
        }
        if let Some(p) = &self.ui.panel {
            if p.mode == Mode::Volume && p.sound == Sound::Mixer {
                self.sound_page(Sound::Output);
            } else if p.from_center {
                self.center_page(Mode::Controls)?;
            } else {
                self.close_panel();
            }
        }
        Ok(())
    }
    // A hover is not a click. Activating Quick during an external OLE drag
    // synchronously transfers foreground focus away from the drag source.
    pub(super) fn accept_shelf_preview(&mut self) {
        if let Some(p) = self
            .ui
            .panel
            .as_mut()
            .filter(|p| p.mode == Mode::Shelf && p.preview)
        {
            p.preview = false;
            self.cancel(Timer::Hover);
            self.panel.target = None;
            self.mark(Role::Quick);
            if let Some(w) = self.shell.windows.get_mut(&Role::Quick) {
                w.ui.reveal(None, true);
            }
        }
    }
    pub(super) fn begin_folder_drop(&mut self) -> bool {
        if self.ui.panel.as_ref().is_some_and(|p| p.preview) {
            if self.panel.checking {
                return false;
            }
            self.cancel(Timer::Hover);
            self.panel.icon = false;
            self.panel.inside = true;
            self.panel.checking = true;
        }
        true
    }
    pub(super) fn end_folder_drop(&mut self, frame: u64) {
        if self.ui.panel.as_ref().is_some_and(|p| p.frame == frame) {
            self.panel.checking = false;
            // DragLeave may have arrived while the worker owned this preview.
            if !self.panel.inside
                && !self.panel.icon
                && self.ui.panel.as_ref().is_some_and(|p| p.preview)
            {
                self.schedule(Timer::Hover, 300);
            }
        }
    }
    pub(super) fn file_hover(&mut self, r: Role, t: &Value) {
        if self.panel.checking {
            if r == Role::Quick && t.is_boolean() {
                self.panel.inside = t == true;
            }
            return;
        }
        let preview = self.ui.panel.as_ref().is_some_and(|p| p.preview);
        let mut target = None;
        match r {
            Role::Quick if preview && t.is_boolean() => self.panel.inside = t == true,
            Role::Finder => {
                if !t.is_null() {
                    let (Some(m @ (Mode::Shelf | Mode::Folders)), Some(x)) =
                        (Mode::parse(string(&t["mode"])), t["x"].as_f64())
                    else {
                        return;
                    };
                    target = Some((m, x));
                }
                if preview {
                    self.panel.icon = target.is_some_and(|(m, _)| self.ui.is(m));
                }
            }
            _ => return,
        }
        self.cancel(Timer::Hover);
        self.panel.target = None;
        if preview && (self.panel.inside || self.panel.icon) {
            return;
        }
        if let Some((m, x)) = target {
            if self.ui.is(m) {
                return;
            }
            self.panel.target = Some((m, x));
            self.schedule(Timer::Hover, if m == Mode::Folders { 220 } else { 360 });
        } else if preview {
            self.schedule(Timer::Hover, 300);
        }
    }
    pub(super) fn panel_timer(&mut self, key: Timer) -> Result<()> {
        if key == Timer::Hover {
            if let Some((mode, x)) = self.panel.target.take() {
                if self.store.on("top") {
                    let restore = mode == Mode::Shelf
                        && self.ui.panel.as_ref().is_some_and(|p| p.shelf_x.is_some());
                    let origin = if restore {
                        Origin::Passive
                    } else {
                        Origin::Preview
                    };
                    self.open_panel(mode, x, origin)?;
                }
            } else if let Some(p) = self.ui.panel.as_ref().filter(|p| p.preview) {
                if let Some(x) = p.shelf_x {
                    self.open_panel(Mode::Shelf, x, Origin::Passive)?;
                } else {
                    self.close_panel();
                }
            }
        }
        Ok(())
    }
}
