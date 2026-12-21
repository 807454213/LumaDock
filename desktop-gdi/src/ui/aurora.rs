//! One-time finishing pass for Dock artwork. All pixels are premultiplied BGRA.
//! The rim stays inside the source alpha. Only the separate hover layer can
//! emit light outside that silhouette.
pub(super) const SIDE: usize = 64;
const CORE: usize = 40;
const PAD: usize = (SIDE - CORE) / 2;
pub(super) const SCALE: f32 = SIDE as f32 / CORE as f32;

pub(super) fn fade(previous: f32, lit: bool, dt: f32) -> f32 {
    if lit {
        (previous + dt / 0.115).min(1.)
    } else {
        (previous - dt / 0.14).max(0.)
    }
}

// Box filter one axis, transposing on output. Padding contains the entire
// three-pass blur, so the exterior is transparent even for square artwork.
fn blur(src: &[f32], dst: &mut [f32]) {
    const R: usize = 4;
    for (y, row) in src.chunks_exact(SIDE).enumerate() {
        let mut sum = row[..R].iter().sum::<f32>();
        for x in 0..SIDE {
            if x + R < SIDE {
                sum += row[x + R];
            }
            if x > R {
                sum -= row[x - R - 1];
            }
            dst[x * SIDE + y] = sum / (2 * R + 1) as f32;
        }
    }
}

pub(super) fn finish(pixels: &mut [u8], w: usize, h: usize) -> Vec<u8> {
    let alpha: Vec<_> = pixels.chunks_exact(4).map(|p| p[3]).collect();
    let sample = |x: i32, y: i32| {
        if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
            alpha[y as usize * w + x as usize] as f32
        } else {
            0.
        }
    };
    let dx = (w as f32 / 56.).round().max(1.) as i32;
    let dy = (h as f32 / 56.).round().max(1.) as i32;
    let mut color = [0_f32; 3];
    let mut weight = 0.;
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let a = pixel[3] as f32;
        if a == 0. {
            continue;
        }
        // White tiles and black lettering should not dilute the app accent.
        let [b, g, r] = [pixel[0], pixel[1], pixel[2]];
        let chroma = (b.max(g).max(r) - b.min(g).min(r)) as f32;
        let k = chroma * chroma;
        weight += k;
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        let top = (a - sample(x, y - dy)).max(0.);
        let left = (a - sample(x - dx, y)).max(0.);
        let lower = (a - sample(x, y + dy).min(sample(x + dx, y))).max(0.);
        let light = (top * 0.46).max(left * 0.29).max(lower * 0.11) / 255.;
        for (channel, sum) in pixel.iter_mut().take(3).zip(&mut color) {
            let v = *channel as f32;
            *sum += k * v / a;
            *channel = (v + (a - v) * light - v * (lower * 0.075 / 255.)).round() as u8;
        }
    }
    if weight < 1. {
        color = [1., 0.80, 0.52];
    } else {
        let peak = color.iter().copied().fold(0., f32::max);
        color = color.map(|v| 0.12 + 0.88 * v / peak);
    }
    let mut mask = vec![0.; SIDE * SIDE];
    let mut temp = vec![0.; SIDE * SIDE];
    for y in 0..CORE {
        for x in 0..CORE {
            let u = (2 * x + 1) * w / (2 * CORE);
            let v = (2 * y + 1) * h / (2 * CORE);
            mask[(y + PAD) * SIDE + x + PAD] = alpha[v * w + u] as f32;
        }
    }
    for _ in 0..3 {
        blur(&mask, &mut temp);
        blur(&temp, &mut mask);
    }
    let mut halo = Vec::with_capacity(SIDE * SIDE * 4);
    for v in mask {
        let a = (v * 0.63).round() as u8;
        halo.extend(color.map(|c| (c * a as f32).round() as u8));
        halo.push(a);
    }
    halo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_an_icon_quickly_never_flashes_on_exit() {
        let one_frame = fade(0., true, 0.016);
        let leaving = fade(one_frame, false, 0.016);
        assert!(leaving < one_frame && one_frame < 0.2);
        assert_eq!(fade(leaving, false, 0.14), 0.);
        assert_eq!(fade(0., true, 0.115), 1.);
    }

    #[test]
    fn light_follows_cutouts_without_filling_them_or_recoloring_the_center() {
        let mut image = [12, 42, 208, 255].repeat(64 * 64);
        image[4 * 1100..4 * 1104].fill(0);
        image[4 * 1104..4 * 1105].copy_from_slice(&[5, 15, 40, 48]);
        let before = image.clone();
        let glow = finish(&mut image, 64, 64);
        assert!(image[4 * (1100 + 64)] > 12);
        assert_eq!(image[4 * 2000..4 * 2001], before[4 * 2000..4 * 2001]);
        for (new, old) in image.chunks_exact(4).zip(before.chunks_exact(4)) {
            assert_eq!(new[3], old[3]);
            assert!(new[..3].iter().all(|c| *c <= new[3]));
        }
        let at = |x| &glow[(SIDE * 32 + x) * 4..(SIDE * 32 + x + 1) * 4];
        assert_eq!(at(0), [0, 0, 0, 0]);
        assert!(at(10)[2] > at(10)[0] && at(10)[3] > at(6)[3]);
        assert!(at(10)[3] < at(16)[3]);
    }
    #[test]
    fn empty_art_has_no_hidden_tile() {
        assert!(finish(&mut [0; 4], 1, 1).iter().all(|&c| c == 0));
    }
}
