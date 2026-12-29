//! Short-lived, time based effects for the existing UI thread. Hit regions
//! always use the unanimated geometry. There is no animation worker/timer.
use super::*;

pub(super) fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

pub(super) fn tap(t: f32, dock: bool) -> f32 {
    let (low, peak) = if dock { (0.89, 1.065) } else { (0.86, 1.08) };
    if t < 0.42 {
        low + (peak - low) * ease(t / 0.42)
    } else {
        peak + (1. - peak) * ease((t - 0.42) / 0.58)
    }
}

pub(super) fn jump(t: f32) -> f32 {
    let (from, to, y0, y1) = if t < 0.36 {
        (0., 0.36, 0., 0.30)
    } else if t < 0.72 {
        (0.36, 0.72, 0.30, 0.05)
    } else if t < 0.85 {
        (0.72, 0.85, 0.05, 0.10)
    } else {
        (0.85, 1., 0.10, 0.)
    };
    let u = ((t - from) / (to - from)).clamp(0., 1.);
    y0 + (y1 - y0) * u * u * (3. - 2. * u)
}

pub(super) fn tint(c: u32, amount: f32) -> u32 {
    let alpha = ((c >> 24) as f32 * amount.clamp(0., 1.)).round() as u32;
    (alpha << 24) | (c & 0xffffff)
}

impl R {
    pub(super) fn zoom(self, s: f32) -> Self {
        let (w, h) = (self.2 * s, self.3 * s);
        Self(self.cx() - w * 0.5, self.cy() - h * 0.5, w, h)
    }
}

#[derive(Default)]
pub(super) struct Effects {
    pub enabled: bool,
    pub clicks: bool,
    pub previous: String,
    pub velocity: f32,
    pub dock_axis: Option<f32>,
    pub island: Option<(u64, Instant)>,
    pub badge: Option<Instant>,
    pub meter: Option<(&'static str, f32)>,
    pub page: Option<Instant>,
    pub sound_tab: Option<String>,
    pub unfold: Option<Instant>,
    pub reveal: Option<Instant>,
    pub present_at: Option<Instant>,
}

impl Effects {
    pub fn reveal_frame(&mut self, now: Instant, period: Duration) -> u8 {
        self.present_at = None;
        if let Some(start) = self.reveal {
            let f = now.saturating_duration_since(start).as_secs_f32() / 0.145;
            if f < 1. && self.enabled {
                // Show the current content immediately. Subsequent frames can
                // composite this same DIB until another paint is actually due.
                self.present_at = Some(now + period);
                return (145. + 110. * ease(f)).round() as u8;
            }
            self.reveal = None;
        }
        255
    }
}

impl View {
    pub(super) fn activity_meter(&mut self, mode: &'static str, percent: f32, dt: f32) -> f32 {
        let target = percent.clamp(0., 100.) * 0.01;
        let value = match self.fx.meter {
            Some((last, current))
                if self.fx.enabled && last == mode && (current - target).abs() > 0.003 =>
            {
                self.animate();
                target + (current - target) * (-dt * 34.).exp()
            }
            _ => target,
        };
        self.fx.meter = Some((mode, value));
        value
    }
    pub(super) fn tap_factor(&mut self, id: &str) -> f32 {
        if !self.fx.clicks {
            return 1.;
        }
        if self.pressed.as_ref().is_some_and(|p| p.0.id == id) {
            return 0.91;
        }
        if !id.is_empty() && self.click == id {
            let t = self.click_time.elapsed().as_secs_f32() / 0.185;
            if t < 1. {
                self.animate();
                return tap(t, false);
            }
        }
        1.
    }
    pub(super) fn hover_amount(&mut self, id: &str, hot: bool) -> f32 {
        if !self.fx.enabled {
            return if hot { 1. } else { 0. };
        }
        let t = self.hover_time.elapsed().as_secs_f32() / 0.155;
        if t < 1. && (id == self.hover || id == self.fx.previous) {
            self.animate();
            if hot {
                ease(t)
            } else {
                1. - ease(t)
            }
        } else if hot {
            1.
        } else {
            0.
        }
    }
    pub(super) fn page_enter(&mut self) -> f32 {
        if let Some(start) = self.fx.page {
            let t = start.elapsed().as_secs_f32() / 0.18;
            if self.fx.enabled && t < 1. {
                self.animate();
                return ease(t);
            }
            self.fx.page = None;
        }
        1.
    }
}

// Closed form of an underdamped spring. No integrator drift after long
// UI stalls; retargeting midway through a transition preserves velocity.
pub(super) fn spring(current: f32, velocity: &mut f32, target: f32, dt: f32) -> f32 {
    let x = current - target;
    let t = dt.clamp(0., 0.08);
    let decay = (-25. * t).exp();
    let (sin, cos) = (23. * t).sin_cos();
    let slope = (*velocity + 25. * x) / 23.;
    let offset = decay * (x * cos + slope * sin);
    *velocity = decay * (*velocity * cos - (25. * slope + 23. * x) * sin);
    if offset.abs() < 0.23 && velocity.abs() < 6. {
        *velocity = 0.;
        target
    } else {
        target + offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_island_settles_across_frame_rates() {
        for fps in [30., 60., 90., 144.] {
            let (mut w, mut speed) = (118., 0.);
            for i in 0..(fps * 2.) as usize {
                w = spring(w, &mut speed, if i < 5 { 282. } else { 148. }, 1. / fps);
                assert!((90.0..304.0).contains(&w));
            }
            assert_eq!((w, speed), (148., 0.));
        }
    }
    #[test]
    fn click_overshoots_and_settles() {
        for dock in [true, false] {
            assert!(tap(0., dock) < 0.91 && tap(0.42, dock) > 1.06);
            assert_eq!(tap(1., dock), 1.);
            assert_eq!(tap(1.6, dock), 1.);
        }
        assert!(jump(0.36) > jump(0.85) && jump(0.85) > jump(0.72));
        assert_eq!(jump(1.), 0.);
        assert_eq!(tint(0x88ffffff, 0.), 0x00ffffff);
    }
    #[test]
    fn panel_uses_bounded_deadlines_and_no_disabled_ticks() {
        let start = Instant::now();
        let period = Duration::from_millis(16);
        let mut fx = Effects {
            enabled: true,
            reveal: Some(start),
            ..Effects::default()
        };
        let first = fx.reveal_frame(start, period);
        assert!((128..255).contains(&first));
        assert!(fx.reveal_frame(start + period * 2, period) > first);
        assert_eq!(fx.reveal_frame(start + period * 10, period), 255);
        assert!(fx.present_at.is_none() && fx.reveal.is_none());
        fx.enabled = false;
        fx.reveal = Some(start);
        assert_eq!(fx.reveal_frame(start, period), 255);
        assert!(fx.present_at.is_none() && fx.reveal.is_none());
    }
}
