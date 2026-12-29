//! A Dock slot stays fixed even when an icon has a wide transparent border.
//! Only four scale/offset coefficients survive the initial read of the alpha channel.
use super::R;

#[derive(Clone, Copy, Debug)]
pub(super) struct Fit {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Fit {
    pub(super) fn place(self, r: R) -> R {
        R(
            r.0 + self.x * r.2,
            r.1 + self.y * r.3,
            r.2 * self.w,
            r.3 * self.h,
        )
    }
}

#[derive(Default)]
pub(super) struct Silhouette {
    bounds: Option<(usize, usize, usize, usize)>,
    solid: u32,
}
impl Silhouette {
    pub(super) fn row(&mut self, y: usize, bytes: &[u8]) {
        for (x, &a) in bytes.iter().skip(3).step_by(4).enumerate() {
            if a < 56 {
                continue;
            } // Exclude soft shadows and invisible padding.
            let b = self.bounds.get_or_insert((x, y, x + 1, y + 1));
            b.0 = b.0.min(x);
            b.2 = b.2.max(x + 1);
            b.3 = y + 1;
            self.solid += u32::from(a);
        }
    }
    pub(super) fn fit(&self, w: usize, h: usize) -> Option<Fit> {
        let (x, y, right, bottom) = self.bounds?;
        let (aw, ah) = ((right - x) as f32, (bottom - y) as f32);
        let span = aw.max(ah);
        if span < 4. || self.solid < 8 * 255 {
            return None;
        }
        let mass = (self.solid as f32 / (255. * span * span)).clamp(0., 1.);
        let extent = (0.99 - 0.15 * mass).min(0.958);
        let scale = (extent / span).min(1.58 / (w.max(h) as f32));
        Some(Fit {
            x: 0.5 - (right + x) as f32 * 0.5 * scale,
            y: 0.5 - (bottom + y) as f32 * 0.5 * scale,
            w: w as f32 * scale,
            h: h as f32 * scale,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(pad: usize, hollow: bool) -> R {
        let mut s = Silhouette::default();
        for y in 0..64 {
            let mut line = [0; 256];
            for x in 0..64 {
                let inside = (pad..64 - pad).contains(&x) && (pad..64 - pad).contains(&y);
                let hole = hollow && (16..48).contains(&x) && (16..48).contains(&y);
                line[x * 4 + 3] = if inside && !hole { 255 } else { 22 };
            }
            s.row(y, &line);
        }
        s.fit(64, 64).unwrap().place(R(0., 0., 64., 64.))
    }
    #[test]
    fn equal_artwork_ignores_padding_but_thin_shapes_get_more_room() {
        let full = sample(0, false);
        let padded = sample(10, false);
        assert!((full.2 - padded.2 * 44. / 64.).abs() < 0.01);
        assert!(sample(10, true).2 > padded.2);
        assert_eq!(padded.cx(), 32.);
        assert!(Silhouette::default().fit(64, 64).is_none());
    }
    #[test]
    fn off_center_non_square_png_keeps_aspect() {
        let mut s = Silhouette::default();
        for y in 0..24 {
            let mut row = [0; 192];
            row[8 * 4..32 * 4].fill(255);
            s.row(y, &row);
        }
        let r = s.fit(48, 24).unwrap().place(R(0., 0., 50., 50.));
        assert_eq!(r.2 / r.3, 2.);
        assert!((r.0 + 20. * r.2 / 48. - 25.).abs() < 0.001);
    }
}
