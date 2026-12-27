use super::geometry::Rect;
use serde_json::Value;

/// Only true fullscreen affects the bottom Dock. Maximized windows may
/// stop below the AppBar and must still be recognized on this monitor.
#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) struct Foreground {
    pub fullscreen: bool,
    pub maximized: bool,
}

impl Foreground {
    pub fn read(frame: &Value, screen: Rect) -> Self {
        if frame["pid"] == std::process::id() || !screen.intersects(frame) {
            return Self::default();
        }
        Self {
            fullscreen: frame["fullscreen"] == true,
            maximized: frame["maximized"] == true,
        }
    }

    pub fn hides_bar(self, always_show: bool) -> bool {
        !always_show && (self.fullscreen || self.maximized)
    }
}

use std::time::{Duration, Instant};

/// Overlay mode releases the Windows work area just once. Peeking only
/// changes visibility, so the maximized window behind the bar never resizes.
#[derive(Default)]
pub(crate) struct BarReveal {
    pub overlay: bool,
    last_hold: Option<Instant>,
}

impl BarReveal {
    pub fn tucked_at(
        &mut self,
        overlay: bool,
        bar: Rect,
        pointer: (f64, f64),
        engaged: bool,
        now: Instant,
    ) -> bool {
        self.overlay = overlay;
        if !overlay {
            self.last_hold = None;
            return false;
        }
        // Physical pixels relative to the selected monitor. Only the very
        // top edge can start a peek; the whole bar can maintain it.
        let (x, y) = pointer;
        let inside = bar.contains(x, y);
        if engaged || (inside && (y < bar.y + 2. || self.last_hold.is_some())) {
            self.last_hold = Some(now);
        } else if self
            .last_hold
            .is_some_and(|t| now.duration_since(t) >= Duration::from_millis(200))
        {
            self.last_hold = None;
        }
        self.last_hold.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SCREEN: Rect = Rect {
        x: -1920.,
        y: -240.,
        width: 1920.,
        height: 1080.,
    };

    #[test]
    fn top_edge_reveals_then_whole_bar_holds_until_leave() {
        let mut peek = BarReveal::default();
        let bar = Rect::new(0., 0., 1920., 59.);
        let now = Instant::now();
        let tick = |ms| now + Duration::from_millis(ms);
        for pos in [(-1., 0.), (1920., 0.), (100., -1.), (100., 2.), (400., 30.)] {
            assert!(peek.tucked_at(true, bar, pos, false, now));
        }
        assert!(!peek.tucked_at(true, bar, (1919., 0.), false, now));
        assert!(!peek.tucked_at(true, bar, (600., 58.), false, tick(500)));
        assert!(!peek.tucked_at(true, bar, (600., 60.), false, tick(600)));
        assert!(!peek.tucked_at(true, bar, (600., 15.), false, tick(650)));
        assert!(peek.tucked_at(true, bar, (600., 90.), false, tick(850)));
        assert!(peek.overlay);
        assert!(peek.tucked_at(true, bar, (600., 15.), false, tick(900)));
        assert!(!peek.tucked_at(true, bar, (600., 1.), false, tick(950)));
    }

    #[test]
    fn menu_and_drag_hold_overlay_without_reserving_or_leaking_peek() {
        let mut peek = BarReveal::default();
        let bar = Rect::new(0., 0., 1920., 39.);
        let now = Instant::now();
        let outside = (100., 400.);
        assert!(!peek.tucked_at(true, bar, (100., 0.), false, now));
        let later = now + Duration::from_secs(10);
        assert!(!peek.tucked_at(true, bar, outside, true, later));
        assert!(peek.overlay);
        assert!(peek.tucked_at(
            true,
            bar,
            outside,
            false,
            later + Duration::from_millis(250)
        ));
        assert!(!peek.tucked_at(true, bar, (100., 0.), false, later + Duration::from_secs(1)));
        assert!(!peek.tucked_at(false, bar, outside, false, later + Duration::from_secs(1)));
        assert!(!peek.overlay);
        assert!(peek.tucked_at(
            true,
            bar,
            (100., 20.),
            false,
            later + Duration::from_secs(1)
        ));
    }

    #[test]
    fn every_fullscreen_app_hides_the_bar_without_title_or_process_lookup() {
        for app in [
            "chrome.exe",
            "msedge.exe",
            "firefox.exe",
            "bilibili.exe",
            "powerpnt.exe",
            "vlc.exe",
            "cs2.exe",
            "unknown.exe",
            "",
        ] {
            let frame = json!({"pid":0,"left":-1920,"right":0,"top":-240,"bottom":840,
                "path":app,"fullscreen":true});
            let active = Foreground::read(&frame, SCREEN);
            assert!(active.fullscreen && active.hides_bar(false), "{app}");
            assert!(!active.hides_bar(true), "{app}");
        }
    }

    #[test]
    fn maximize_survives_work_area_change_without_forcing_dock_to_hide() {
        let mut frame = json!({"pid":0,"left":-1920,"right":0,"top":-201,"bottom":800,
            "maximized":true,"fullscreen":false});
        for top in [-201, -240] {
            frame["top"] = json!(top);
            let active = Foreground::read(&frame, SCREEN);
            assert!(!active.fullscreen);
            assert!(active.hides_bar(false));
            assert!(!active.hides_bar(true));
        }
        frame["maximized"] = json!(false);
        assert!(!Foreground::read(&frame, SCREEN).hides_bar(false));
        frame["right"] = json!(-960);
        assert!(!Foreground::read(&frame, SCREEN).hides_bar(false));
    }

    #[test]
    fn adjacent_monitor_own_windows_and_no_foreground_restore_the_bar() {
        for (full, max) in [(true, false), (false, true), (true, true)] {
            let mut frame = json!({"pid":0,"left":0,"right":1920,"top":0,"bottom":1080,
                "fullscreen":full,"maximized":max});
            assert_eq!(Foreground::read(&frame, SCREEN), Foreground::default());
            frame["left"] = json!(-1920);
            frame["right"] = json!(0);
            assert!(Foreground::read(&frame, SCREEN).hides_bar(false));
            frame["pid"] = json!(std::process::id());
            assert_eq!(Foreground::read(&frame, SCREEN), Foreground::default());
        }
        assert_eq!(
            Foreground::read(&Value::Null, SCREEN),
            Foreground::default()
        );
    }
}
