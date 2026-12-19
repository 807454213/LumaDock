//! Optical-size symbols. Coordinates use a 24-unit square and round terminals.
use super::*;
impl View {
    pub(super) fn icon(&mut self, r: R, id: &str, size: f32, c: u32) {
        let d = size.min(r.2).min(r.3).max(1.);
        let k = d / 24.;
        let x = r.cx() - d * 0.5;
        let y = r.cy() - d * 0.5;
        let sw = (2.05 * k).clamp(1.32, 3.8);
        let a = |x0: f32, y0: f32, w: f32, h: f32| R(x + x0 * k, y + y0 * k, w * k, h * k);
        let pt = |u: f32, v: f32| (x + u * k, y + v * k);
        let line = |u, v, p, q| self.canvas.line(pt(u, v), pt(p, q), sw, c);
        let dot = |u: f32, v: f32, r: f32| self.canvas.fill(a(u - r, v - r, r * 2., r * 2.), d, c);
        let ring = |u: f32, v: f32, r: f32| {
            self.canvas
                .outline(a(u - r, v - r, 2. * r, 2. * r).pad(-sw * 0.5), d, sw, c)
        };
        let arc = |u: f32, v: f32, r: f32, from: f32, to: f32| {
            let turns = (to - from).abs() / 16.;
            let n = turns.ceil().max(2.) as i32;
            let p = |i: i32| {
                let t = (from + (to - from) * i as f32 / n as f32).to_radians();
                pt(u + r * t.cos(), v + r * t.sin())
            };
            for i in 0..n {
                self.canvas.line(p(i), p(i + 1), sw, c)
            }
        };
        match id {
            "folders" => {
                self.canvas.outline(a(1., 6., 22., 15.5), 3. * k, sw, c);
                line(2.1, 8., 2.1, 5.2);
                line(2.1, 5.2, 3.6, 3.4);
                line(3.6, 3.4, 9., 3.4);
                line(9., 3.4, 12., 6.6);
                line(4., 10.4, 20., 10.4);
            }
            "shelf" => {
                for (u, v, p, q) in [
                    (12., 2.5, 22., 8.),
                    (22., 8., 12., 13.5),
                    (12., 13.5, 2., 8.),
                    (2., 8., 12., 2.5),
                    (2., 12.5, 12., 18.),
                    (12., 18., 22., 12.5),
                    (2., 17., 12., 22.),
                    (12., 22., 22., 17.),
                ] {
                    line(u, v, p, q)
                }
            }
            "desktop" => {
                arc(12., 9., 6.7, 180., 360.);
                line(5.3, 9., 5.3, 13.);
                line(18.7, 9., 18.7, 13.);
                line(5.3, 13., 3.2, 17.);
                line(18.7, 13., 20.8, 17.);
                line(3.2, 17., 20.8, 17.);
                arc(12., 19., 2.5, 28., 152.);
            }
            "controls" => {
                for (v, u) in [(6., 8.), (12., 16.), (18., 10.)] {
                    line(2., v, u - 2.75, v);
                    line(u + 2.75, v, 22., v);
                    ring(u, v, 2.46);
                }
            }
            "brightness" | "sun" => {
                ring(12., 12., 4.9);
                for i in 0..8 {
                    let t = i as f32 * std::f32::consts::FRAC_PI_4;
                    let (p, q) = t.sin_cos();
                    line(12. + 8.6 * p, 12. + 8.6 * q, 12. + 10.7 * p, 12. + 10.7 * q)
                }
            }
            "wifi" => {
                for radius in [6., 10.6, 15.4] {
                    arc(12., 20., radius, 229., 311.)
                }
                dot(12., 19., 1.65);
            }
            "bluetooth" => {
                for (u, v, p, q) in [
                    (5., 6., 18., 17.),
                    (18., 17., 11., 22.),
                    (11., 22., 11., 2.),
                    (11., 2., 18., 7.),
                    (18., 7., 5., 18.),
                ] {
                    line(u, v, p, q)
                }
            }
            "volume" | "mute" => {
                for (u, v, p, q) in [
                    (2., 9., 6., 9.),
                    (6., 9., 11.3, 4.),
                    (11.3, 4., 11.3, 20.),
                    (11.3, 20., 6., 15.),
                    (6., 15., 2., 15.),
                    (2., 15., 2., 9.),
                ] {
                    line(u, v, p, q)
                }
                if id == "volume" {
                    arc(11., 12., 5.9, -37., 37.);
                    arc(11., 12., 10.2, -41., 41.)
                } else {
                    line(16., 9., 22., 15.);
                    line(16., 15., 22., 9.)
                }
            }
            "battery" => {
                self.canvas
                    .outline(a(0., 5.7, 20.5, 12.6), 3.4 * k, (sw * 0.85).max(1.1), c);
                self.canvas.fill(a(21.8, 10., 2.2, 4.), k, c);
                self.canvas.fill(a(3.2, 8.8, 14.2, 6.4), 1.15 * k, c);
            }
            "hotspot" => {
                dot(12., 12., 2.1);
                for radius in [5.8, 10.] {
                    arc(12., 12., radius, -52., 52.);
                    arc(12., 12., radius, 128., 232.);
                }
            }
            "screen" | "awake" => {
                self.canvas.outline(a(1., 3., 22., 15.), 3. * k, sw, c);
                line(12., 18., 12., 21.);
                line(8., 21., 16., 21.);
            }
            "close" => {
                line(5., 5., 19., 19.);
                line(5., 19., 19., 5.);
            }
            "add" => {
                line(12., 3., 12., 21.);
                line(3., 12., 21., 12.);
            }
            "left" | "right" => {
                let (a, b) = if id == "left" { (15., 8.) } else { (9., 16.) };
                line(a, 5., b, 12.);
                line(a, 19., b, 12.);
            }
            "menu" | "power" => {
                arc(12., 12.7, 9.25, -54., 234.);
                line(12., 1.6, 12., 11.);
            }
            "screenshot" => {
                for (u, v, i, j) in [
                    (3., 3., 1., 1.),
                    (21., 3., -1., 1.),
                    (21., 21., -1., -1.),
                    (3., 21., 1., -1.),
                ] {
                    line(u, v, u + i * 5., v);
                    line(u, v, u, v + j * 5.);
                }
                self.canvas
                    .fill(a(7., 7., 10., 10.), 2. * k, c & 0xffffff | 0x25000000);
                self.canvas
                    .outline(a(7., 7., 10., 10.), 2. * k, sw * 0.7, c);
            }
            "calculator" => {
                self.canvas.outline(a(4., 1., 16., 22.), 3. * k, sw, c);
                line(8., 6.5, 16., 6.5);
                for v in [11., 14.6, 18.2] {
                    for u in [8.2, 12., 15.8] {
                        dot(u, v, 1.)
                    }
                }
            }
            "timer" => {
                ring(12., 13., 8.6);
                line(10., 1., 14., 1.);
                line(12., 9., 12., 13.);
                line(12., 13., 15., 14.5);
            }
            "trash" => {
                self.canvas.outline(a(4.5, 5., 15., 17.5), 2.8 * k, sw, c);
                line(2.5, 5.5, 21.5, 5.5);
                line(9., 2., 15., 2.);
                line(9., 10., 9., 18.);
                line(15., 10., 15., 18.);
            }
            _ => self.canvas.text(r, glyph(id), size, c, 2, 1),
        }
    }
}
