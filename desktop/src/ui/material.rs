//! A small optical profile shared by controls of the same radius.
//! The normal bends a synthetic cool/warm light field at the curved edge.
//! 9-slicing keeps corner arcs circular during movement and works over alpha=0.
//! No wallpaper, screen or other application's pixels are ever sampled.
use super::{canvas::*, composition::props, BLUE};
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::{Common::D2D_SIZE_U, *};
pub(super) type Rims = HashMap<u32, ID2D1Bitmap1>;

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
        let r = r.min(a.2.min(a.3) * 0.5).max(2.);
        let t = self.target();
        let rad = (r * t.scale).round().clamp(3., 56.) as u32;
        let n = (rad * 2 + 4) as f32;
        let mut cache = self.rims.borrow_mut();
        if !cache.contains_key(&rad) {
            let data = optical_map(rad);
            let Ok(bmp) = (unsafe {
                t.dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: n as u32,
                        height: n as u32,
                    },
                    Some(data.as_ptr().cast()),
                    n as u32 * 4,
                    &props(D2D1_BITMAP_OPTIONS_NONE),
                )
            }) else {
                return;
            };
            if cache.len() >= 28 {
                cache.clear()
            }
            cache.insert(rad, bmp);
        }
        let map = &cache[&rad];
        let patches = |d: f32| {
            let width = rad as f32;
            [
                (0., r, 0., width),
                (r, d - 2. * r, width, 4.),
                (d - r, r, width + 4., width),
            ]
        };
        for (y, h, v, sh) in patches(a.3) {
            for (x, w, u, sw) in patches(a.2) {
                if w < 0.01 || h < 0.01 || (u == rad as f32 && v == rad as f32) {
                    continue;
                }
                let dst = R(a.0 + x, a.1 + y, w, h);
                unsafe {
                    t.dc.DrawBitmap(
                        map,
                        Some(&dst.rect()),
                        strength.clamp(0., 1.),
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        Some(&R(u, v, sw, sh).rect()),
                        None,
                    )
                }
            }
        }
    }

    pub fn frosted(&self, r: R, radius: f32) {
        self.shadow(r, radius);
        self.gradient(r, radius, 0xf7f6faff, 0xf2dae7f9);
        self.rim(r, radius, 0.74);
        self.edge(r, radius, 0xaeffffff);
    }
    pub fn inset(&self, r: R, radius: f32, hot: bool) {
        let (a, b) = if hot {
            (0xeaf3faff, 0xd7cee5ff)
        } else {
            (0xeaffffff, 0xcdf9fbff)
        };
        self.gradient(r, radius, a, b);
        self.edge(r, radius, 0xbaffffff);
    }
    pub fn lens(&self, r: R, radius: f32, hot: bool, active: bool) {
        if active {
            self.fill(r.shift(0., 1.6), radius, 0x221047aa);
            self.gradient(
                r,
                radius,
                if hot { 0xff53a8ff } else { 0xff358bff },
                if hot { BLUE } else { 0xff155be4 },
            );
            self.rim(r, radius, 0.39);
            self.edge(r, radius, 0x5f1864d7);
        } else {
            self.fill(r.shift(0., 1.), radius, 0x111b4271);
            self.gradient(
                r,
                radius,
                if hot { 0xf4ffffff } else { 0xd7ffffff },
                if hot { 0xe1e9f5ff } else { 0xd6eff5ff },
            );
            self.rim(r, radius, 0.62);
            self.edge(r, radius, 0xd4ffffff);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
