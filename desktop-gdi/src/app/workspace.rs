//! The dedicated observer STA owns SHAppBarMessage. Keep an outstanding request
//! distinct from the last confirmed rectangle. Closing while a request is
//! still in flight must send "bar off", even after changing monitors.
use crate::model::geometry::{Monitor, Rect};
use serde_json::Value;

#[derive(Default)]
pub(super) struct Reservation {
    requested: Option<(String, Rect, f64)>,
    token: u32,
    pub rect: Option<Rect>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Notice {
    Stale,
    Unchanged,
    Positioned,
    Lost,
}

impl Reservation {
    pub fn current(&self, token: u32) -> bool {
        self.requested.is_some() && self.token == token
    }
    pub fn sync(&mut self, target: Option<&Monitor>, retry: bool) -> Option<(u32, String)> {
        let next = target.map(|m| (m.id.clone(), m.bounds, m.scale));
        if next == self.requested {
            if !retry || next.is_none() {
                return None;
            }
        } else {
            self.rect = None;
        }
        self.requested = next;
        // The C# line protocol accepts only nonnegative System.Int32 tokens.
        self.token = self.token % (i32::MAX as u32) + 1;
        let token = self.token;
        let Some(m) = target else {
            return Some((token, "bar off".into()));
        };
        let b = m.bounds;
        let x = (b.x + b.width / 2.).floor() as i32;
        let y = (b.y + b.height / 2.).floor() as i32;
        let h = (39. * m.scale).round() as i32;
        Some((token, format!("bar {token} {x} {y} {h}")))
    }
    pub fn notice(&mut self, v: Value) -> Notice {
        let Some((_, bounds, _)) = &self.requested else {
            return Notice::Stale;
        };
        if v["token"] != self.token {
            return Notice::Stale;
        }
        let area = serde_json::from_value::<Rect>(v).ok().filter(|r| {
            r.width > 0.
                && r.height > 0.
                && bounds.contains(r.x + r.width / 2., r.y + r.height / 2.)
        });
        if area.is_none() {
            self.rect = None;
            return Notice::Lost;
        }
        if self.rect == area {
            return Notice::Unchanged;
        }
        self.rect = area;
        Notice::Positioned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn screen(id: &str, x: f64, scale: f64) -> Monitor {
        let bounds = Rect::new(x, 0., 1920., 1080.);
        Monitor {
            id: id.into(),
            name: id.into(),
            primary: x == 0.,
            bounds,
            available: bounds,
            scale,
        }
    }
    fn notice(token: u32, x: i32) -> Value {
        json!({"event":"bar","token":token,"x":x,"y":0,"width":1920,"height":59})
    }
    #[test]
    fn monitor_change_close_and_late_reply() {
        let mut r = Reservation::default();
        let first = screen("right", 0., 1.);
        let other = screen("left", -1920., 1.5);
        let (one, line) = r.sync(Some(&first), false).unwrap();
        assert_eq!(line, "bar 1 960 540 39");
        assert!(r.sync(Some(&first), false).is_none());
        let (two, line) = r.sync(Some(&other), false).unwrap();
        assert_eq!(line, "bar 2 -960 540 59");
        assert_eq!(r.notice(notice(one, 0)), Notice::Stale);
        assert_eq!(r.notice(notice(two, -1920)), Notice::Positioned);
        assert_eq!(r.notice(notice(two, -1920)), Notice::Unchanged);
        assert_eq!(other.px(other.bar(r.rect)), r.rect.unwrap());
        let (three, _) = r.sync(Some(&first), false).unwrap();
        assert!(r.rect.is_none());
        assert_eq!(r.sync(None, false).unwrap().1, "bar off");
        assert_eq!(r.notice(notice(three, 0)), Notice::Stale);
        assert!(r.sync(None, true).is_none());
    }
    #[test]
    fn hidden_bar_releases_once_and_restores_after_maximize() {
        let mut r = Reservation::default();
        let s = screen("primary", 0., 1.);
        let (first, _) = r.sync(Some(&s), false).unwrap();
        assert_eq!(r.notice(notice(first, 0)), Notice::Positioned);
        assert_eq!(r.sync(None, false).unwrap().1, "bar off");
        assert!(r.rect.is_none());
        assert!(r.sync(None, false).is_none());
        assert!(r.sync(None, true).is_none());
        assert_eq!(r.notice(notice(first, 0)), Notice::Stale);
        let (next, line) = r.sync(Some(&s), false).unwrap();
        assert_eq!(line, format!("bar {next} 960 540 39"));
        assert_eq!(r.notice(notice(next, 0)), Notice::Positioned);
        assert!(r.sync(Some(&s), false).is_none());
    }

    #[test]
    fn failed_or_misplaced_reservation_can_be_reissued() {
        let mut r = Reservation::default();
        let s = screen("left", -1920., 1.5);
        let (old, _) = r.sync(Some(&s), false).unwrap();
        assert_eq!(r.notice(notice(old, 0)), Notice::Lost);
        let (next, _) = r.sync(Some(&s), true).unwrap();
        assert!(!r.current(old));
        assert!(r.current(next));
        assert_eq!(r.notice(json!({"token":next,"failed":true})), Notice::Lost);
        assert_eq!(r.notice(notice(next, -1920)), Notice::Positioned);
        assert_eq!(r.sync(None, false).unwrap().1, "bar off");
        assert!(r.rect.is_none());
    }
}
