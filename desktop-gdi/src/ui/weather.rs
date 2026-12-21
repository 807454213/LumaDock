//! Small vector forecasts drawn in the panel's existing GDI+ canvas.
use super::{Canvas, MUTED, R, V};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Sky {
    Sun,
    MostlyClear,
    PartlyCloudy,
    Overcast,
    Fog,
    Drizzle,
    Rain,
    HeavyRain,
    Shower,
    Freezing,
    Snow,
    Storm,
    Hail,
    Unknown,
}

// Keep caption and icon in one lookup, including the missing-data fallback.
pub(super) fn weather_condition(code: &V) -> (&'static str, Sky) {
    use Sky::*;
    let Some(value) = code
        .as_f64()
        .filter(|n| n.fract() == 0. && (0.0..=99.0).contains(n))
    else {
        return ("未知", Unknown);
    };
    match value as u8 {
        0 => ("晴", Sun),
        1 => ("大部晴朗", MostlyClear),
        2 => ("多云", PartlyCloudy),
        3 => ("阴", Overcast),
        45 => ("雾", Fog),
        48 => ("雾凇", Fog),
        51 | 53 | 55 => ("毛毛雨", Drizzle),
        56 | 57 => ("冻毛毛雨", Freezing),
        61 => ("小雨", Rain),
        63 => ("中雨", Rain),
        65 => ("大雨", HeavyRain),
        66 | 67 => ("冻雨", Freezing),
        71 => ("小雪", Snow),
        73 => ("中雪", Snow),
        75 => ("大雪", Snow),
        77 => ("雪粒", Snow),
        80 | 81 => ("阵雨", Shower),
        82 => ("强阵雨", HeavyRain),
        85 | 86 => ("阵雪", Snow),
        95 => ("雷暴", Storm),
        96 | 99 => ("雷暴伴冰雹", Hail),
        97 => ("强雷暴", Storm),
        _ => ("未知", Unknown),
    }
}

impl Sky {
    pub(super) fn draw(self, c: &Canvas, r: R) {
        use Sky::*;
        let k = r.2.min(r.3) / 24.;
        let point = |x: f32, y: f32| (r.cx() + (x - 12.) * k, r.cy() + (y - 12.) * k);
        let rect = |x: f32, y: f32, w: f32, h: f32| {
            let (x, y) = point(x, y);
            R(x, y, w * k, h * k)
        };
        let dot =
            |x: f32, y: f32, d: f32, col| c.fill(rect(x - d, y - d, d * 2., d * 2.), k * d, col);
        let line = |x, y, u, v, weight: f32, col| c.line(point(x, y), point(u, v), weight * k, col);
        let sun = |x: f32, y: f32, radius: f32| {
            for i in 0..8 {
                let (a, b) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                let p = radius * 1.36;
                let q = radius * 1.75;
                line(x + p * a, y + p * b, x + q * a, y + q * b, 1.85, 0xffe99208);
            }
            c.gradient(
                rect(x - radius, y - radius, 2. * radius, 2. * radius),
                radius * k,
                0xffffd54c,
                0xffff940c,
            );
        };
        let cloud = |x: f32, base: f32, w: f32, ink| {
            let unit = w / 20.;
            dot(x + 9. * unit, base - 6.35 * unit, 6.35 * unit, ink);
            dot(x + 15.5 * unit, base - 4.5 * unit, 4.5 * unit, ink);
            c.fill(
                rect(x, base - 8. * unit, 19. * unit, 8. * unit),
                k * 4. * unit,
                ink,
            );
        };
        const LIGHT: u32 = 0xff76addc;
        const DARK: u32 = 0xff587699;
        const WATER: u32 = 0xff1979e6;
        match self {
            Sun => sun(12., 12., 5.8),
            MostlyClear => {
                sun(9.5, 10., 4.8);
                cloud(8., 21., 15., LIGHT);
            }
            PartlyCloudy => {
                sun(8., 8., 3.7);
                cloud(3., 21., 20., LIGHT);
            }
            Overcast => {
                cloud(1., 16., 18., DARK);
                cloud(5., 21., 18., 0xff91aac6);
            }
            Fog => {
                cloud(2., 13., 19., 0xff8fa8bd);
                line(2., 16., 17., 16., 2., DARK);
                line(7., 20., 22., 20., 2., DARK);
            }
            Unknown => {
                line(6., 12., 18., 12., 2., MUTED);
            }
            _ => {
                if self == Shower {
                    sun(6., 7., 3.);
                    cloud(4., 15., 19., LIGHT);
                } else {
                    cloud(
                        2.,
                        14.5,
                        20.,
                        if matches!(self, Storm | Hail | HeavyRain) {
                            0xff506589
                        } else {
                            DARK
                        },
                    );
                }
                match self {
                    Storm | Hail => {
                        let bolt = 0xffec9200;
                        line(13.5, 11., 9.8, 16.6, 2.6, bolt);
                        line(9.8, 16.6, 14.2, 16.6, 2.6, bolt);
                        line(14.2, 16.6, 10.6, 22., 2.6, bolt);
                        if self == Hail {
                            dot(5.5, 18.5, 1.6, WATER);
                            dot(18.5, 19., 1.6, WATER);
                        }
                    }
                    Snow => {
                        for x in [7., 17.] {
                            for i in 0..3 {
                                let (dx, dy) = (i as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
                                line(
                                    x - 3. * dx,
                                    19.5 - 3. * dy,
                                    x + 3. * dx,
                                    19.5 + 3. * dy,
                                    1.45,
                                    0xff248cc5,
                                );
                            }
                        }
                    }
                    Drizzle => {
                        for x in [6., 12., 18.] {
                            dot(x, 18., 1.25, WATER);
                        }
                    }
                    Freezing => {
                        line(8., 17., 6., 21., 2., WATER);
                        dot(12., 18., 1.7, 0xff57bceb);
                        line(18., 17., 16., 21., 2., WATER);
                    }
                    _ => {
                        let len = if self == HeavyRain { 5. } else { 3. };
                        for x in [7., 13., 19.] {
                            line(x, 17., x - len * 0.45, 17. + len, 2.1, WATER);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn forecast_icons_match_the_captions() {
        use Sky::*;
        for (n, expected) in [
            (0, Sun),
            (1, MostlyClear),
            (2, PartlyCloudy),
            (3, Overcast),
            (45, Fog),
            (51, Drizzle),
            (61, Rain),
            (65, HeavyRain),
            (80, Shower),
            (66, Freezing),
            (71, Snow),
            (95, Storm),
            (99, Hail),
            (4, Unknown),
        ] {
            assert_eq!(weather_condition(&json!(n)).1, expected);
        }
        assert_eq!(weather_condition(&V::Null), ("未知", Unknown));
    }
}
