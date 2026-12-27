//! A window keeps only a few tiny premultiplied edge profiles. Magnification
//! changes destination lengths, never the size of a screen-sized backing store.
use super::{
    canvas::{Canvas, R},
    Ink, BLUE,
};
use std::{
    collections::VecDeque,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Graphics::GdiPlus::*;

const MAX_BYTES: usize = 96 * 1024;
const MAX_TILES: usize = 12;
struct Tile {
    radius: i32,
    opacity: u8,
    bitmap: *mut GpBitmap,
    // GDI+ borrows the buffer passed to CreateBitmapFromScan0 until disposal.
    pixels: Vec<u8>,
}
impl Drop for Tile {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.bitmap.cast());
        }
    }
}
#[derive(Default)]
pub(super) struct Rims(VecDeque<Tile>);
impl Rims {
    fn get(&mut self, radius: i32, opacity: u8) -> Option<&Tile> {
        if let Some(idx) = self
            .0
            .iter()
            .position(|t| (t.radius, t.opacity) == (radius, opacity))
        {
            if idx != 0 {
                let old = self.0.remove(idx)?;
                self.0.push_front(old);
            }
        } else {
            let n = radius * 2 + 4;
            let mut pixels = optical_map(radius as u32);
            for ch in &mut pixels {
                *ch = ((u16::from(*ch) * u16::from(opacity) + 127) / 255) as u8;
            }
            let mut bitmap = null_mut();
            if unsafe {
                GdipCreateBitmapFromScan0(
                    n,
                    n,
                    n * 4,
                    0xe200b, /* PixelFormat32bppPARGB */
                    pixels.as_mut_ptr(),
                    &mut bitmap,
                )
            } != 0
            {
                return None;
            }
            let mut used = self.0.iter().map(|t| t.pixels.len()).sum::<usize>() + pixels.len();
            while self.0.len() >= MAX_TILES || used > MAX_BYTES {
                if let Some(old) = self.0.pop_back() {
                    used -= old.pixels.len()
                } else {
                    break;
                }
            }
            self.0.push_front(Tile {
                radius,
                opacity,
                bitmap,
                pixels,
            });
        }
        self.0.front()
    }
}
// Compute the two cuts once, in device pixels. Adjacent segments share
// endpoints even when the DPI or icon animation positions are fractional.
fn cuts(lo: f32, len: f32, scale: f32, r: i32) -> [(i32, i32, i32, i32); 3] {
    let a = (lo * scale).round() as i32;
    let b = ((lo + len) * scale).round() as i32;
    let cap = r.min((b - a).max(0) / 2);
    [
        (a, cap, 0, r),
        (a + cap, b - a - 2 * cap, r, 4),
        (b - cap, cap, r + 4, r),
    ]
}
// BGRA premultiplied. Interior pixels are transparent so the chosen tint
// and per-window opacity can change without regenerating an entire plate.
fn optical_map(rad: u32) -> Vec<u8> {
    let n = rad * 2 + 4;
    let r = rad as f32;
    let half = n as f32 / 2.;
    let mut out = vec![0; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            let a = (u.abs() - 2.).max(0.);
            let b = (v.abs() - 2.).max(0.);
            let d = (a * a + b * b).sqrt().max(0.001);
            let inset = r - d;
            let t = (inset / (r * 0.53).clamp(3., 12.)).clamp(0., 1.);
            if inset <= -0.5 || t >= 1. {
                continue;
            }
            let nx = u.signum() * a / d;
            let ny = v.signum() * b / d;
            let normal = 1. - t;
            let bend = (1. - normal * normal).sqrt();
            let key = -(nx * 0.51 + ny * 0.86);
            let caustic = (0.5 + 0.5 * (bend * 8.6 + nx * 1.9 + ny * 0.52).cos()) * normal * normal;
            let glint = (1. - inset / 1.65).clamp(0., 1.) * (0.42 + 0.38 * key.abs() + 0.23 * key);
            // The brightest corner can exceed 1 on a partial coverage pixel.
            // Keep its shadow nonnegative before premultiplication.
            let glint = glint.min(1.);
            let inner = (normal * normal * 0.13 + caustic * 0.21) * (1. - glint);
            let light = (glint + inner * (0.68 + key * 0.3)).clamp(0., 1.);
            let dark = (0.20 + ny * 0.04) * normal * normal * (1. - glint) * (1. - caustic);
            let alpha = (light + dark) * (inset + 0.5).clamp(0., 1.);
            let linear = light / (light + dark).max(0.001);
            let color = [
                0.48 + linear * 0.52,
                0.26 + linear * 0.74,
                0.15 + linear * 0.85,
                1.,
            ];
            let i = ((y * n + x) * 4) as usize;
            for (j, c) in color.iter().enumerate() {
                out[i + j] = (c * alpha * 255.).round() as u8;
            }
        }
    }
    out
}
impl Canvas {
    pub fn rim(&self, a: R, r: f32, strength: f32) {
        if a.2 < 4. || a.3 < 4. || strength <= 0. {
            return;
        }
        let radius = (r.min(a.2.min(a.3) * 0.5) * self.scale)
            .round()
            .clamp(3., 56.) as i32;
        let opacity = (strength.clamp(0., 1.) * 255.).round() as u8;
        let mut cache = self.rims.borrow_mut();
        let Some(map) = cache.get(radius, opacity) else {
            return;
        };
        let xs = cuts(a.0, a.2, self.scale, radius);
        let ys = cuts(a.1, a.3, self.scale, radius);
        unsafe {
            let mut state = 0;
            if GdipSaveGraphics(self.g, &mut state) != 0 {
                return;
            }
            GdipResetWorldTransform(self.g);
            GdipSetPixelOffsetMode(self.g, PixelOffsetModeHalf);
            GdipSetInterpolationMode(self.g, InterpolationModeNearestNeighbor);
            for (y, h, v, sh) in ys {
                for (x, w, u, sw) in xs {
                    if w <= 0 || h <= 0 || (u == radius && v == radius) {
                        continue;
                    }
                    GdipDrawImageRectRectI(
                        self.g,
                        map.bitmap.cast(),
                        x,
                        y,
                        w,
                        h,
                        u,
                        v,
                        sw,
                        sh,
                        UnitPixel,
                        null(),
                        0,
                        null_mut(),
                    );
                }
            }
            GdipRestoreGraphics(self.g, state);
        }
    }
    // Map only interface inks. Artwork, weather illustrations, switch thumbs
    // and application icons retain their original colors and animation alpha.
    pub(super) fn foreground(&self, c: u32) -> u32 {
        if !self.night {
            return c;
        }
        let rgb = match c | 0xff000000 {
            super::INK | 0xff284568 | 0xff304563 | 0xff354d6a | 0xff385170 => 0xf2f5ff,
            super::MUTED | 0xff617794 | 0xff91a1b7 | 0xff879cb6 => 0xc5cee4,
            BLUE | 0xff0959bd | 0xff095bd5 | 0xff0a57bf | 0xff1161be | 0xff125cca | 0xff1261ea
            | 0xff154b9d | 0xff1567d8 | 0xff1766ce | 0xff235996 | 0xff396cab => {
                if self.finish.lime() {
                    0xc5fa85
                } else {
                    0x96ceff
                }
            }
            0xff007354 | 0xff009674 | 0xff06876a | 0xff087957 => 0x6dedd0,
            0xffae3545 | 0xffb32940 | 0xffb42e4c | 0xffb52e51 | 0xffbc323b | 0xffc04b39
            | 0xff995d71 => 0xffa7b3,
            0xffa15a0b => 0xffca88,
            _ => return c,
        };
        (c & 0xff000000) | rgb
    }
    pub(super) fn tone(&self, day: u32, night: u32) -> u32 {
        if self.night {
            night
        } else {
            day
        }
    }
    pub fn frosted(&self, r: R, radius: f32) {
        self.shadow(r, radius);
        if self.finish.split() {
            return self.duo_paper(r, radius);
        }
        if self.night {
            self.gradient(r, radius, 0xfb2b3553, 0xfa1b223c);
            self.edge(r, radius, 0x50ffffff);
            return;
        }
        if !self.light(r, radius, Ink::Paper) {
            self.gradient(r, radius, 0xfcf6faff, 0xf9e3ecfc);
        }
        self.rim(r, radius, 0.23);
        self.edge(r, radius, 0xaeffffff);
    }
    pub fn inset(&self, r: R, radius: f32, hot: bool) {
        if self.finish.split() {
            let (a, b) = match self.finish {
                super::Finish::Matte => (0xff262b39, 0xff212634),
                super::Finish::Moon => (0x31e1ebff, 0x1aa9b7fb),
                _ => (0xbaffffff, 0x84f0f9ff),
            };
            self.gradient(r, radius, a, b);
            if hot {
                self.fill(r, radius, self.tone(0x400f5ca4, 0x19ffffff));
            }
            self.edge(
                r,
                radius,
                self.tone(
                    0xcaffffff,
                    if self.finish == super::Finish::Moon {
                        0x49ffffff
                    } else {
                        0x15ffffff
                    },
                ),
            );
            return;
        }
        if self.night {
            self.fill(r, radius, if hot { 0x3a9bb9ef } else { 0x1e98b1e9 });
            self.edge(r, radius, if hot { 0x629fbcea } else { 0x40b9c9ea });
            return;
        }
        let (a, b) = if hot {
            (0xf4ffffff, 0xe6eff6ff)
        } else {
            (0xdbffffff, 0xadfafcff)
        };
        if hot || !self.light(r, radius, Ink::Ice) {
            self.gradient(r, radius, a, b);
        }
        if hot {
            self.rim(r, radius, 0.22);
        }
        self.edge(r, radius, 0xafffffff);
    }
    pub fn lens(&self, r: R, radius: f32, hot: bool, active: bool) {
        if self.night && !active {
            self.inset(r, radius, hot);
            return;
        }
        if active {
            self.fill(r.shift(0., 1.6), radius, 0x221047aa);
            if !self.light(
                r,
                radius,
                Ink::Tile(if hot { 0xff338dff } else { 0xff238aff }, BLUE),
            ) {
                self.gradient(
                    r,
                    radius,
                    if hot { 0xff53a8ff } else { 0xff358bff },
                    if hot { BLUE } else { 0xff155be4 },
                );
            }
            self.rim(r, radius, 0.19);
            self.edge(r, radius, 0x5f1864d7);
        } else {
            self.fill(r.shift(0., 1.), radius, 0x111b4271);
            if hot || !self.light(r, radius, Ink::Button) {
                self.gradient(
                    r,
                    radius,
                    if hot { 0xf4ffffff } else { 0xd7ffffff },
                    if hot { 0xe1e9f5ff } else { 0xd6eff5ff },
                );
            }
            self.rim(r, radius, 0.23);
            self.edge(r, radius, 0xd4ffffff);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patches_share_endpoints_when_the_dock_moves() {
        for dpi in [1., 1.25, 1.5, 1.75, 2., 2.5] {
            for pos in [-9.8, 0., 0.49, 123.6] {
                for len in [9., 13.2, 25.5, 28., 88.1, 819.] {
                    let [left, center, right] = cuts(pos, len, dpi, 14);
                    assert_eq!(left.0 + left.1, center.0);
                    assert!(center.1 >= 0);
                    assert_eq!(center.0 + center.1, right.0);
                    assert_eq!(right.0 + right.1, ((pos + len) * dpi).round() as i32);
                    assert_eq!(left.1, right.1);
                }
            }
        }
    }

    #[test]
    fn bitmap_cache_stays_bounded_through_zoom_and_theme_changes() {
        let _gdiplus = super::super::Runtime::start().unwrap();
        let mut cache = Rims::default();
        for radius in (3..=56).chain((3..=56).rev()) {
            let tile = cache.get(radius, 140).unwrap().bitmap;
            assert_eq!(cache.get(radius, 140).unwrap().bitmap, tile);
            cache.get(radius, 226).unwrap();
            assert!(cache.0.len() <= MAX_TILES);
            assert!(cache.0.iter().map(|t| t.pixels.len()).sum::<usize>() <= MAX_BYTES);
        }
    }

    #[test]
    fn optical_edges_have_no_opaque_center_or_invalid_premultiplied_pixels() {
        for r in 3..=56 {
            let n = (r * 2 + 4) as usize;
            let b = optical_map(r);
            assert_eq!(b.len(), n * n * 4);
            assert_eq!(b[((n / 2) * n + n / 2) * 4 + 3], 0);
            assert!(b
                .chunks_exact(4)
                .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
            assert!(b.chunks_exact(4).any(|p| p[3] > 105));
        }
    }
}
