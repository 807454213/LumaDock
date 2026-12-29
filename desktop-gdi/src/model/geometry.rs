//! The shell always talks in physical pixels. Layout and renderer messages
//! use DIP relative to one monitor. Never scale global negative origins.
use super::Config;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    pub fn right(self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(self) -> f64 {
        self.y + self.height
    }
    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn intersects(self, f: &Value) -> bool {
        f["right"].as_f64().is_some_and(|x| x > self.x)
            && f["left"].as_f64().is_some_and(|x| x < self.right())
            && f["bottom"].as_f64().is_some_and(|y| y > self.y)
            && f["top"].as_f64().is_some_and(|y| y < self.bottom() - 1.)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub primary: bool,
    pub bounds: Rect,
    pub available: Rect,
    pub scale: f64,
}
impl Monitor {
    pub fn settings_rect(&self) -> Rect {
        let a = self.work();
        let w = 664_f64.min(a.width);
        let h = 775_f64.min(a.height);
        self.px(Rect::new(
            a.x + (a.width - w) / 2.,
            a.y + (a.height - h) / 2.,
            w,
            h,
        ))
    }
    pub fn can_reach_title(&self, rect: Rect) -> bool {
        let a = self.available;
        rect.right().min(a.right()) - rect.x.max(a.x) >= 64.
            && (rect.y + 48. * self.scale).min(a.bottom()) - rect.y.max(a.y) >= 16.
    }
    pub fn local(&self, r: Rect) -> Rect {
        let s = self.scale;
        Rect::new(
            (r.x - self.bounds.x) / s,
            (r.y - self.bounds.y) / s,
            r.width / s,
            r.height / s,
        )
    }
    pub fn px(&self, r: Rect) -> Rect {
        let s = self.scale;
        Rect::new(
            self.bounds.x + (r.x * s).round(),
            self.bounds.y + (r.y * s).round(),
            (r.width * s).round(),
            (r.height * s).round(),
        )
    }
    pub fn work(&self) -> Rect {
        self.local(self.available)
    }
    pub fn bar(&self, reserved: Option<Rect>) -> Rect {
        if let Some(rect) = reserved.filter(|r| {
            self.bounds
                .contains(r.x + r.width / 2., r.y + r.height / 2.)
        }) {
            return self.local(rect);
        }
        let a = self.work();
        Rect::new(a.x, a.y, a.width, 39.)
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Dock {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub side: bool,
    pub step: f64,
    pub size: f64,
    pub span: f64,
    pub thick: f64,
    pub depth: f64,
    pub inset: f64,
}
impl Dock {
    pub fn new(c: &Config, area: Rect, apps: usize) -> Self {
        let side = c.text("position") != "bottom";
        let length = if side { area.height } else { area.width };
        let n = apps as f64 + if c.on("calendar") { 3. } else { 2. };
        let desired = c.num("size");
        let margin = (desired * (c.num("zoom") - 1.) * 0.8).ceil() + 14.;
        let step = (desired + c.num("gap"))
            .min(((length - 38. - 2. * margin) / n).floor())
            .max(1.);
        let size = desired.min((step - 4.).max(12.));
        let span = n * step + 38.;
        let thick = size + 26.;
        let inset = c.num("dockInset");
        let depth = thick + 208. + (inset - 8.).max(0.);
        let len = length.min(span + 2. * margin);
        let (x, y, w, h) = if side {
            let x = if c.text("position") == "left" {
                area.x
            } else {
                area.right() - depth
            };
            (x, area.y + ((area.height - len) / 2.).round(), depth, len)
        } else {
            (
                area.x + ((area.width - len) / 2.).round(),
                area.bottom() - depth,
                len,
                depth,
            )
        };
        Self {
            x,
            y,
            w,
            h,
            side,
            step,
            size,
            span,
            thick,
            depth,
            inset,
        }
    }
    pub fn rect(self) -> Rect {
        Rect::new(self.x, self.y, self.w, self.h)
    }
    pub fn plate(self, left: bool) -> Rect {
        if self.side {
            Rect::new(
                if left {
                    self.inset
                } else {
                    self.w - self.inset - self.thick
                },
                (self.h - self.span) / 2.,
                self.thick,
                self.span,
            )
        } else {
            Rect::new(
                (self.w - self.span) / 2.,
                self.h - self.inset - self.thick,
                self.span,
                self.thick,
            )
        }
    }
    pub fn slot(self, index: usize, left: bool) -> (f64, f64) {
        let offset = 13. + (index as f64 + 0.5) * self.step;
        let p = self.plate(left);
        if self.side {
            (p.x + p.width / 2., p.y + offset)
        } else {
            (p.x + offset, p.y + p.height / 2.)
        }
    }
    /// The work area may stop short of the physical edge (e.g. taskbar).
    /// Project only the outer strip onto the Dock, never a neighbouring screen.
    pub fn pointer_hit(
        self,
        m: &Monitor,
        point: (f64, f64),
        hit: Rect,
        left: bool,
        full: bool,
    ) -> bool {
        let (x, y) = point;
        let px = (x * m.scale).round();
        let py = (y * m.scale).round();
        if !m.bounds.contains(m.bounds.x + px, m.bounds.y + py) {
            return false;
        }
        let local = (x - self.x, y - self.y);
        if hit.contains(local.0, local.1) {
            return true;
        }
        if !full {
            return false;
        }
        let rim = 3. * m.scale;
        if self.side {
            let at_edge = if left {
                px < rim
            } else {
                px >= m.bounds.width - rim
            };
            at_edge && hit.contains(if left { 0. } else { self.w - 1. }, local.1)
        } else {
            py >= m.bounds.height - rim && hit.contains(local.0, self.h - 1.)
        }
    }

    // The pointer can cross the margin on its way to a revealed Dock, but
    // the margin itself belongs to the desktop. Never move the hidden edge.
    pub fn input_region(self, left: bool, hidden: bool) -> Rect {
        let mut r = self.hit(left, hidden, false);
        if !hidden {
            if self.side {
                if left {
                    r.x += self.inset;
                }
                r.width -= self.inset;
            } else {
                r.height -= self.inset;
            }
        }
        r
    }
    pub fn hit(self, left: bool, hidden: bool, hover: bool) -> Rect {
        let depth = if hover {
            self.depth
        } else if hidden {
            3.
        } else {
            self.thick + self.inset
        };
        let span = self.span + 4.;
        if self.side {
            Rect::new(
                if left { 0. } else { self.w - depth },
                (self.h - span) / 2.,
                depth,
                span,
            )
        } else {
            Rect::new((self.w - span) / 2., self.h - depth, span, depth)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Shelf,
    Trash,
    Group,
    Power,
    Timer,
    Media,
    Folders,
    Controls,
    Calendar,
    Wifi,
    Bluetooth,
    Volume,
    Brightness,
    Battery,
}
impl Mode {
    pub fn parse(s: &str) -> Option<Self> {
        serde_json::from_value(Value::String(s.into())).ok()
    }
    pub fn key(self) -> &'static str {
        use Mode::*;
        match self {
            Shelf => "shelf",
            Trash => "trash",
            Group => "group",
            Power => "power",
            Timer => "timer",
            Media => "media",
            Folders => "folders",
            Controls => "controls",
            Calendar => "calendar",
            Wifi => "wifi",
            Bluetooth => "bluetooth",
            Volume => "volume",
            Brightness => "brightness",
            Battery => "battery",
        }
    }
    pub fn device(self) -> bool {
        matches!(
            self,
            Self::Controls
                | Self::Wifi
                | Self::Bluetooth
                | Self::Volume
                | Self::Brightness
                | Self::Battery
        )
    }
    pub fn detail(self) -> bool {
        self.device() && self != Self::Controls
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    #[default]
    Output,
    Input,
    Mixer,
}
#[derive(Clone, Debug)]
pub struct Panel {
    pub mode: Mode,
    pub x: f64,
    pub frame: u64,
    pub from_dock: bool,
    pub from_center: bool,
    pub expanded: bool,
    pub island: bool,
    pub forecast: bool,
    pub preview: bool,
    pub shelf_x: Option<f64>,
    pub group: Option<String>,
    pub sound: Sound,
}
impl Panel {
    // A device page reached through Control Center still belongs to that button.
    pub fn bar_mode(&self) -> Mode {
        if self.from_center {
            Mode::Controls
        } else {
            self.mode
        }
    }
    pub fn new(mode: Mode, x: f64, frame: u64) -> Self {
        Self {
            mode,
            x,
            frame,
            from_dock: false,
            from_center: false,
            expanded: false,
            island: false,
            forecast: false,
            preview: false,
            shelf_x: None,
            group: None,
            sound: Sound::Output,
        }
    }
    pub fn anchor(&self, area: Rect, bar: Rect, dock: Dock, cfg: &Config, content: &Value) -> Rect {
        let count = |v: &Value| v.as_array().map_or(0, Vec::len);
        let folders = cfg.folder_paths.len();
        let (w, mut h): (f64, f64) = match self.mode {
            Mode::Brightness => {
                let count = count(&content["hardware"]["brightness"]["items"]);
                let rows = if count == 0 { 2 } else { count };
                let extra = if content["hardware"]["brightness"]["error"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
                {
                    34.
                } else {
                    0.
                };
                (372., (70. + rows as f64 * 103. + extra).clamp(176., 560.))
            }
            Mode::Controls => (
                378.,
                (if content["devices"]["error"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
                    || content["hotspot"]["error"]
                        .as_str()
                        .is_some_and(|s| !s.is_empty())
                {
                    452.
                } else {
                    399.
                }) + if content["media"]["title"]
                    .as_str()
                    .is_some_and(|t| !t.is_empty())
                {
                    84.
                } else {
                    0.
                },
            ),
            Mode::Volume => {
                let audio = &content["hardware"]["volume"];
                let rows = |k: &str| count(&audio[k]).clamp(1, 5) as f64;
                (
                    372.,
                    match self.sound {
                        Sound::Input => 232. + (rows("inputs") - 1.) * 53.,
                        Sound::Output => 318. + (rows("items") - 1.) * 53.,
                        Sound::Mixer => 88. + rows("sessions") * 72.,
                    },
                )
            }
            Mode::Battery => {
                let b = &content["hardware"]["battery"];
                let mut height = 319.
                    + (b["plans"]
                        .as_object()
                        .map_or(1, |p| p.len())
                        .saturating_sub(1)
                        .min(4)
                        * 37) as f64;
                if b.is_object() {
                    if b["ac"] != true && b["minutes"].as_f64().unwrap_or(0.) > 0. {
                        height += 40.;
                    }
                    if b["profile"].as_str().is_none_or(str::is_empty) || b["saver"] == true {
                        height += 28.;
                    }
                    if b["error"].as_str().is_some_and(|s| !s.is_empty()) {
                        height += 44.;
                    }
                }
                (372., height)
            }
            Mode::Shelf => (
                372.,
                match cfg.shelf_paths.len() {
                    0 => 265.,
                    n => (145. + (n.min(6) * 55) as f64).min(475.),
                },
            ),
            Mode::Trash => (372., 156.),
            Mode::Timer => (372., 264.),
            Mode::Power => (
                372.,
                if content["deadline"].as_i64().unwrap_or(0) > 0 {
                    222.
                } else {
                    260.
                },
            ),
            Mode::Calendar => (372., 492.),
            Mode::Wifi | Mode::Bluetooth => (372., 524.),
            Mode::Media => {
                let m = &content["media"];
                let mut h = 132.;
                if m["source"].as_str().is_some_and(|s| !s.is_empty()) {
                    h = 248.;
                    if m["seek"] == true
                        || m["duration"].as_f64().unwrap_or(0.) > 0.
                        || m["percent"] == true
                    {
                        h += 45.;
                    }
                }
                if self.island && !self.expanded && h >= 248. {
                    (372., if h > 248. { 249. } else { 209. })
                } else if self.expanded && h >= 248. {
                    (396., h + if h > 248. { 124. } else { 146. })
                } else {
                    (372., h)
                }
            }
            Mode::Folders => {
                let rows = folders.div_ceil(2).min(6) as f64;
                (
                    if folders > 1 { 368. } else { 268. },
                    if folders == 0 {
                        94.
                    } else if self.preview {
                        101. + rows * 46.
                    } else {
                        101. + rows * 52.
                    },
                )
            }
            Mode::Group => (
                372.,
                102. + count(&content["group"]["members"]).div_ceil(4).min(4) as f64 * 90.,
            ),
        };
        let w = w.min(bar.width).min(area.width);
        h = h.min((area.height - 40.).max(1.));
        let mut x = bar.x + self.x - w / 2.;
        let mut y = if cfg.on("top") {
            bar.bottom()
        } else {
            area.y + 8.
        };
        if self.from_dock {
            if dock.side {
                x = if cfg.text("position") == "left" {
                    area.x + dock.thick + dock.inset
                } else {
                    area.right() - dock.thick - w - dock.inset
                };
                y = dock.y + (dock.h - h) / 2.;
            } else {
                y = area.bottom() - dock.thick - h - dock.inset;
            }
        }
        Rect::new(
            x.round().clamp(area.x, (area.right() - w).max(area.x)),
            y.round().clamp(area.y, (area.bottom() - h).max(area.y)),
            w,
            h,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitor_origins_and_hit_zones() {
        let mon = Monitor {
            id: "a".into(),
            name: "a".into(),
            primary: false,
            scale: 1.5,
            bounds: Rect::new(-1920., -240., 1920., 1080.),
            available: Rect::new(-1920., -181., 1920., 960.),
        };
        assert_eq!(mon.px(mon.work()), mon.available);
        assert!(mon.can_reach_title(mon.settings_rect()));
        assert!(mon.can_reach_title(Rect::new(-130., 110., 700., 600.)));
        assert!(!mon.can_reach_title(Rect::new(-25., 110., 700., 600.)));
        assert!(!mon.can_reach_title(Rect::new(-1200., -850., 700., 900.)));
        let mut c = Config::default();
        for side in ["left", "bottom", "right"] {
            c.prefs["position"] = Value::from(side);
            let d = Dock::new(&c, mon.work(), 6);
            let (x, y) = d.slot(1, side == "left");
            assert!(d.hit(side == "left", false, false).contains(x, y));
            assert!(!d.hit(side == "left", true, false).contains(x, y));
            assert_eq!(d.span, d.step * 9. + 38.);
        }
        let rect = mon.bar(Some(Rect::new(-1920., -240., 1920., 59.)));
        assert_eq!(rect.y, 0.);
        let bar = mon.px(rect);
        assert!(
            bar.intersects(&serde_json::json!({"left":-1920,"right":-1800,"top":-212,"bottom":10}))
        );
        assert!(!bar
            .intersects(&serde_json::json!({"left":-1920,"right":-1800,"top":-181,"bottom":10})));
    }
    #[test]
    fn inset_moves_plate_and_input_but_not_wake_strip() {
        for pos in ["left", "right", "bottom"] {
            let left = pos == "left";
            for inset in [0, 8, 32] {
                let mut c = Config::default();
                c.prefs["position"] = Value::from(pos);
                c.prefs["dockInset"] = Value::from(inset);
                let g = Dock::new(&c, Rect::new(-1300., 0., 1280., 720.), 6);
                let p = g.plate(left);
                let edge = if left {
                    p.x
                } else if g.side {
                    g.w - p.right()
                } else {
                    g.h - p.bottom()
                };
                assert_eq!(edge, inset as f64);
                let input = g.input_region(left, false);
                let (x, y) = g.slot(0, left);
                assert!(input.contains(x, y));
                let hot = g.input_region(left, true);
                assert_eq!(if g.side { hot.width } else { hot.height }, 3.);
                assert!(if left {
                    hot.x == 0.
                } else if g.side {
                    hot.right() == g.w
                } else {
                    hot.bottom() == g.h
                });
                assert_eq!(if g.side { input.width } else { input.height }, g.thick);
            }
        }
    }
    #[test]
    fn fullscreen_work_area_gap_and_dpi_seams_are_half_open() {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let m = Monitor {
                id: "test".into(),
                name: String::new(),
                primary: false,
                scale,
                bounds: Rect::new(-1920., -240., 1920., 1080.),
                available: Rect::new(-1890., -201., 1847., 998.),
            };
            let mut c = Config::default();
            for pos in ["left", "right", "bottom"] {
                c.prefs["position"] = Value::from(pos);
                let g = Dock::new(&c, m.work(), 6);
                let left = pos == "left";
                let (x, y) = g.slot(1, left);
                let edge = |offset: f64| match pos {
                    "left" => (offset / scale, g.y + y),
                    "right" => ((1919. - offset) / scale, g.y + y),
                    _ => (g.x + x, (1079. - offset) / scale),
                };
                for hidden in [true, false] {
                    let hit = g.hit(left, hidden, false);
                    assert!(!g.pointer_hit(&m, edge(-1.), hit, left, true));
                    assert!(g.pointer_hit(&m, edge(0.), hit, left, true));
                    assert!(!g.pointer_hit(&m, edge(0.), hit, left, false));
                    assert!(!g.pointer_hit(&m, edge(10.), hit, left, true));
                }
            }
        }
    }

    #[test]
    fn popup_follows_rows_and_leaves_room_for_footer_buttons() {
        let mut c = Config::default();
        let area = Rect::new(0., 0., 1920., 1080.);
        let dock = Dock::new(&c, area, 6);
        let height = |c: &Config, mode| {
            Panel::new(mode, 60., 1)
                .anchor(area, Rect::new(0., 0., 1920., 39.), dock, c, &Value::Null)
                .height
        };
        c.folder_paths = vec!["C:\\One".into()];
        assert!(height(&c, Mode::Folders) >= 51. + 31. + 7. + 26. + 15.);
        c.shelf_paths = vec!["C:\\One".into()];
        let short = height(&c, Mode::Shelf);
        c.shelf_paths = vec!["C:\\More".into(); 200];
        assert!(height(&c, Mode::Shelf) > short);
        assert!(height(&c, Mode::Shelf) <= 475.);
    }
    #[test]
    fn panel_fits_small_display() {
        let c = Config::default();
        let area = Rect::new(0., 0., 355., 460.);
        let d = Dock::new(&c, area, 6);
        for mode in [
            "wifi",
            "power",
            "timer",
            "group",
            "media",
            "volume",
            "calendar",
            "controls",
            "shelf",
            "folders",
            "battery",
            "brightness",
            "trash",
            "bluetooth",
        ] {
            let p = Panel::new(Mode::parse(mode).unwrap(), 299., 1);
            let r = p.anchor(area, Rect::new(0., 0., 355., 39.), d, &c, &Value::Null);
            assert!(r.right() <= 355. && r.bottom() <= 460.);
            assert_eq!(r.y, 39.);
        }
    }
}
