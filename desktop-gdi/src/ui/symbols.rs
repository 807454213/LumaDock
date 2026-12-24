//! Optical-size symbols. Coordinates use a 24-unit square and round terminals.
use super::*;
impl View {
    pub(super) fn icon(&mut self, r: R, id: &str, size: f32, c: u32) {
        let c = self.canvas.foreground(c);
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
            self.canvas
                .arc(a(u - r, v - r, r * 2., r * 2.), from, to - from, sw, c);
        };
        match id {
            "moon" => {
                arc(11.6, 12.4, 9., 13., 259.);
                arc(18.8, 5.2, 8.6, 82., 188.);
                line(19., 1., 19., 7.);
                line(16., 4., 22., 4.);
            }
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
            "headphones" => {
                arc(12., 12., 9., 180., 360.);
                line(3., 12., 3., 16.);
                line(21., 12., 21., 16.);
                for u in [3., 16.5] {
                    self.canvas.outline(a(u, 12., 4.5, 8.5), 2.1 * k, sw, c);
                }
            }
            "mouse" => {
                self.canvas.outline(a(5., 1.5, 14., 21.), 7. * k, sw, c);
                line(12., 6., 12., 10.);
            }
            "keyboard" => {
                self.canvas.outline(a(1., 5., 22., 14.), 2.6 * k, sw, c);
                for v in [9., 12.] {
                    for u in [5., 8.5, 12., 15.5, 19.] {
                        dot(u, v, 0.94);
                    }
                }
                line(8., 15.4, 16., 15.4);
            }
            "speaker" => {
                self.canvas.outline(a(4.5, 1.5, 15., 21.), 3. * k, sw, c);
                dot(12., 6., 1.5);
                ring(12., 14.6, 4.);
            }
            "gamepad" => {
                self.canvas.outline(a(1.4, 5., 21.2, 14.), 6. * k, sw, c);
                line(5., 12., 10., 12.);
                line(7.5, 9.5, 7.5, 14.5);
                dot(15.2, 13.4, 1.4);
                dot(18.2, 10.4, 1.4);
            }
            "phone" => {
                self.canvas.outline(a(5., 1.5, 14., 21.), 3. * k, sw, c);
                line(10., 19., 14., 19.);
            }
            "computer" => {
                self.canvas.outline(a(1.5, 3., 21., 14.), 2.6 * k, sw, c);
                line(12., 17., 12., 21.);
                line(7.8, 21., 16.2, 21.);
            }
            "watch" => {
                self.canvas.outline(a(5., 5., 14., 14.), 4. * k, sw, c);
                line(8., 1.7, 16., 1.7);
                line(8., 22.3, 16., 22.3);
                line(12., 8.6, 12., 12.);
                line(12., 12., 14.3, 13.6);
            }
            "rescan" => {
                arc(12., 12., 8.5, 17., 328.);
                line(19.2, 2., 19.2, 7.5);
                line(19.2, 7.5, 13.7, 7.5);
            }
            "bt-check" => {
                line(4., 12.3, 9.5, 17.6);
                line(9.5, 17.6, 20., 6.5);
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
            "charge" => {
                line(14., 2., 5., 13.);
                line(5., 13., 12., 13.);
                line(12., 13., 10., 22.);
                line(10., 22., 19., 10.);
                line(19., 10., 12., 10.);
                line(12., 10., 14., 2.);
            }
            "download" => {
                line(12., 2., 12., 15.);
                line(6., 10., 12., 16.);
                line(12., 16., 18., 10.);
                line(3., 16., 3., 21.);
                line(3., 21., 21., 21.);
                line(21., 21., 21., 16.);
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
