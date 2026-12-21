//! Decode at most the 288px PNG from the local SMTC helper. Compute the
//! island's hue from one 48px crop and discard both source and pixels.
use super::icons::rgba_uri;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde_json::{json, Value};
fn tint(rgba: &[u8]) -> Option<String> {
    let mut bins = [[0.; 4]; 12];
    for px in rgba.chunks_exact(4) {
        if px[3] < 210 {
            continue;
        }
        let (r, g, b) = (px[0] as f64, px[1] as f64, px[2] as f64);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let range = hi - lo;
        if range < 25. || hi < 48. {
            continue;
        }
        let hue = if hi == r {
            (g - b) / range
        } else if hi == g {
            2. + (b - r) / range
        } else {
            4. + (r - g) / range
        };
        let bin = &mut bins[((hue * 2. + 12.5).floor() as usize) % 12];
        let weight = range * (1. - (hi + lo - 255.).abs() / 510.);
        for (dst, n) in bin.iter_mut().zip([1., r, g, b]) {
            *dst += n * weight;
        }
    }
    let best = bins.iter().reduce(|a, b| if b[0] > a[0] { b } else { a })?;
    let max = best[1].max(best[2]).max(best[3]);
    let min = best[1].min(best[2]).min(best[3]);
    if max == min {
        return None;
    }
    let c = |i: usize| (131. + (best[i] - min) * 124. / (max - min)).round() as u8;
    Some(format!("#{:02x}{:02x}{:02x}", c(1), c(2), c(3)))
}
pub fn tile(uri: &str) -> Option<Value> {
    let raw = uri.strip_prefix("data:image/png;base64,")?;
    if raw.len() > 1024 * 1024 {
        return None;
    }
    let bytes = BASE64.decode(raw).ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let (w, h) = reader.info().size();
    let edge = w.min(h) as usize;
    if w > 288 || h > 288 || edge == 0 {
        return None;
    }
    let mut raw = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut raw).ok()?;
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return None,
    };
    let left = (w as usize - edge) / 2;
    let top = (h as usize - edge) / 2;
    let mut small = Vec::with_capacity(48 * 48 * 4);
    let range = |p: usize| p * edge / 48..((p + 1) * edge).div_ceil(48);
    for y in 0..48 {
        for x in 0..48 {
            let mut sums = [0u32; 4];
            let mut count = 0;
            for row in range(y) {
                for col in range(x) {
                    let i = ((top + row) * w as usize + left + col) * channels;
                    for c in 0..channels {
                        sums[c] += u32::from(raw[i + c]);
                    }
                    if channels == 3 {
                        sums[3] += 255;
                    }
                    count += 1;
                }
            }
            small.extend(sums.map(|n| (n / count) as u8));
        }
    }
    Some(json!({"url":rgba_uri(48,&small)?,"tint":tint(&small)}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cover_preserves_tint_without_full_size_payload() {
        let track = rgba_uri(128, &[220, 40, 60, 255].repeat(128 * 128)).unwrap();
        let mini = tile(&track).unwrap();
        assert_eq!(mini["tint"], "#ff8391");
        assert!(mini["url"].as_str().unwrap().len() < track.len());
        assert!(tile("file:///x").is_none());
    }
}
