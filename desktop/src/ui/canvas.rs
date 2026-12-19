//! Painter for the active DirectComposition tile. All positions are DPI-independent.
use super::composition::Target;
use crate::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
use windows::{
    core::{w, Interface},
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Imaging::*,
        },
        UI::Shell::SHCreateMemStream,
    },
};
use windows_numerics::Vector2;
use windows_sys::Win32::Foundation::HWND;
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct R(pub f32, pub f32, pub f32, pub f32);
impl R {
    pub fn slider_fraction(self, x: f32) -> f32 {
        ((x - self.0 - 14.) / (self.2 - 28.).max(1.)).clamp(0., 1.)
    }
    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
    pub fn cx(self) -> f32 {
        self.0 + self.2 * 0.5
    }
    pub fn cy(self) -> f32 {
        self.1 + self.3 * 0.5
    }
    pub fn pad(self, v: f32) -> Self {
        Self(self.0 + v, self.1 + v, self.2 - 2. * v, self.3 - 2. * v)
    }
    pub fn shift(self, x: f32, y: f32) -> Self {
        Self(self.0 + x, self.1 + y, self.2, self.3)
    }
    pub(super) fn rect(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.0,
            top: self.1,
            right: self.0 + self.2,
            bottom: self.1 + self.3,
        }
    }
    pub(super) fn round(self, r: f32) -> D2D1_ROUNDED_RECT {
        let r = r.min(self.2.min(self.3) * 0.5).max(0.);
        D2D1_ROUNDED_RECT {
            rect: self.rect(),
            radiusX: r,
            radiusY: r,
        }
    }
}
pub(super) fn color(c: u32) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((c >> shift) & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: channel(24),
    }
}
pub(super) fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
#[derive(Default)]
pub struct Canvas {
    pub(super) rims: RefCell<super::material::Rims>,
    cover: Option<(String, ID2D1BitmapBrush1, D2D_SIZE_U)>,
    icons: HashMap<String, ID2D1Bitmap1>,
    gradients: RefCell<HashMap<(u32, u32), ID2D1LinearGradientBrush>>,
    fonts: HashMap<(u8, u16), IDWriteTextFormat>,
    labels: Vec<Label>,
    clock: u64,
    clipped: Cell<bool>,
    target: Option<Target>,
    #[cfg(feature = "verification")]
    pub shot: Option<std::path::PathBuf>,
}
struct Label {
    value: String,
    style: (u8, u16),
    dim: (u32, u32, i32),
    layout: IDWriteTextLayout,
    last: u64,
}
impl Canvas {
    pub(crate) fn target(&self) -> &Target {
        self.target.as_ref().expect("draw outside of a frame")
    }
    pub fn begin(&mut self, hwnd: HWND, w: i32, h: i32, scale: f32) -> Result<()> {
        if w <= 0
            || h <= 0
            || i64::from(w) * i64::from(h) > 33554432
            || !scale.is_finite()
            || scale <= 0.
        {
            return Err("无效绘制区域".into());
        }
        if self.target.is_none() {
            self.target = Some(Target::new(hwnd, w, h, scale)?)
        }
        let t = self.target.as_mut().unwrap();
        t.resize(w, h, scale)?;
        #[cfg(feature = "verification")]
        let capture = self.shot.is_some();
        #[cfg(not(feature = "verification"))]
        let capture = false;
        t.begin(capture)?;
        self.clock += 1;
        Ok(())
    }
    pub fn present(&mut self) -> Result<()> {
        self.reset();
        #[cfg(feature = "verification")]
        let path = self.shot.take();
        #[cfg(not(feature = "verification"))]
        let path: Option<std::path::PathBuf> = None;
        self.target.as_mut().unwrap().present(path.as_deref())
    }
    pub fn clip(&self, r: R) {
        self.reset();
        unsafe {
            self.target()
                .dc
                .PushAxisAlignedClip(&r.rect(), D2D1_ANTIALIAS_MODE_ALIASED)
        }
        self.clipped.set(true);
    }
    pub fn reset(&self) {
        if self.clipped.replace(false) {
            unsafe { self.target().dc.PopAxisAlignedClip() }
        }
    }
    fn brush(&self, c: u32) -> &ID2D1SolidColorBrush {
        let b = &self.target().ink;
        unsafe { b.SetColor(&color(c)) }
        b
    }
    pub fn fill(&self, a: R, r: f32, c: u32) {
        if a.2 <= 0. || a.3 <= 0. || c >> 24 == 0 {
            return;
        }
        let dc = &self.target().dc;
        unsafe {
            if r <= 0. {
                dc.FillRectangle(&a.rect(), self.brush(c))
            } else if a.2 == a.3 && r * 2. >= a.2 {
                dc.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt(a.cx(), a.cy()),
                        radiusX: a.2 / 2.,
                        radiusY: a.3 / 2.,
                    },
                    self.brush(c),
                )
            } else {
                dc.FillRoundedRectangle(&a.round(r), self.brush(c))
            }
        }
    }
    pub fn line(&self, p: (f32, f32), q: (f32, f32), width: f32, c: u32) {
        let t = self.target();
        unsafe {
            t.dc.DrawLine(pt(p.0, p.1), pt(q.0, q.1), self.brush(c), width, &t.stroke)
        }
    }
    pub fn outline(&self, a: R, r: f32, width: f32, c: u32) {
        if a.2 <= width || a.3 <= width || c >> 24 == 0 {
            return;
        }
        unsafe {
            self.target().dc.DrawRoundedRectangle(
                &a.pad(width * 0.5).round(r - width * 0.5),
                self.brush(c),
                width,
                None,
            )
        }
    }
    pub fn edge(&self, a: R, r: f32, c: u32) {
        self.outline(a, r, 1., c)
    }
    pub fn gradient(&self, a: R, r: f32, c: u32, b: u32) {
        if a.2 < 0.1 || a.3 < 0.1 {
            return;
        }
        let rt: &ID2D1RenderTarget = &self.target().dc;
        let mut cache = self.gradients.borrow_mut();
        let run = if a.2 > 2. * a.3 {
            a.2 * 0.46
        } else {
            a.3.min(a.2) * 0.12
        };
        let p = pt(a.cx() - run, a.1);
        let q = pt(a.cx() + run, a.1 + a.3);
        unsafe {
            if !cache.contains_key(&(c, b)) {
                if cache.len() >= 48 {
                    cache.clear()
                }
                let Ok(stops) = rt.CreateGradientStopCollection(
                    &[
                        D2D1_GRADIENT_STOP {
                            position: 0.,
                            color: color(c),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.,
                            color: color(b),
                        },
                    ],
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) else {
                    return;
                };
                let Ok(g) = rt.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: p,
                        endPoint: q,
                    },
                    None,
                    &stops,
                ) else {
                    return;
                };
                cache.insert((c, b), g);
            }
            let g = &cache[&(c, b)];
            g.SetStartPoint(p);
            g.SetEndPoint(q);
            rt.FillRoundedRectangle(&a.round(r), g)
        }
    }
    pub fn shadow(&self, a: R, r: f32) {
        for (m, dy, c) in [
            (5., 1.8, 0x05113862),
            (3., 2., 0x07133157),
            (1.5, 1.5, 0x0911325a),
            (0.5, 1., 0x0e122541),
        ] {
            self.fill(a.pad(-m).shift(0., dy), r + m, c);
        }
    }
    fn decode(&self, url: &str) -> Option<ID2D1Bitmap1> {
        let t = self.target();
        let bytes = STANDARD
            .decode(url.split_once(',').map_or(url, |e| e.1))
            .ok()?;
        unsafe {
            let stream = SHCreateMemStream(Some(&bytes))?;
            let dec = t
                .wic()
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
                .ok()?;
            let frame = dec.GetFrame(0).ok()?;
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h).ok()?;
            if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 64000000 {
                return None;
            }
            let source: IWICBitmapSource = if w.max(h) > 256 {
                let scaler = t.wic().CreateBitmapScaler().ok()?;
                let s = 256. / w.max(h) as f32;
                scaler
                    .Initialize(
                        &frame,
                        ((w as f32 * s) as u32).max(1),
                        ((h as f32 * s) as u32).max(1),
                        WICBitmapInterpolationModeFant,
                    )
                    .ok()?;
                scaler.cast().ok()?
            } else {
                frame.cast().ok()?
            };
            let pbgra = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &source).ok()?;
            t.dc.CreateBitmapFromWicBitmap(
                &pbgra,
                Some(&super::composition::props(D2D1_BITMAP_OPTIONS_NONE)),
            )
            .ok()
        }
    }
    pub fn artwork(&mut self, r: R, key: &str, url: &str, small: bool) -> bool {
        if self.cover.as_ref().is_some_and(|(prev, _, _)| prev != key) {
            self.cover = None;
        }
        let dc = &self.target().dc;
        if self.cover.is_none() {
            if url.is_empty() {
                return false;
            }
            let Some(bitmap) = self.decode(url) else {
                return false;
            };
            let size = unsafe { bitmap.GetPixelSize() };
            if size.width == 0 || size.height == 0 {
                return false;
            }
            let Ok(brush) = (unsafe {
                dc.CreateBitmapBrush(
                    &bitmap,
                    Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                        interpolationMode: D2D1_INTERPOLATION_MODE_MULTI_SAMPLE_LINEAR,
                        ..Default::default()
                    }),
                    None,
                )
            }) else {
                return false;
            };
            self.cover = Some((key.into(), brush, size))
        }
        let (_, brush, dim) = self.cover.as_ref().unwrap();
        let (w, h) = (dim.width as f32, dim.height as f32);
        let fit = (r.2 / w).max(r.3 / h);
        let radius = if small { r.2 * 0.5 } else { 16. };
        unsafe {
            brush.SetTransform(&windows_numerics::Matrix3x2 {
                M11: fit,
                M22: fit,
                M31: r.cx() - w * fit / 2.,
                M32: r.cy() - h * fit / 2.,
                ..Default::default()
            });
            self.target()
                .dc
                .FillRoundedRectangle(&r.round(radius), brush)
        }
        self.edge(r, radius, 0x40ffffff);
        true
    }
    pub fn image(&mut self, a: R, key: &str, url: &str) -> bool {
        if url.is_empty() {
            return false;
        }
        if !self.icons.contains_key(key) {
            let Some(icon) = self.decode(url) else {
                return false;
            };
            if self.icons.len() >= 72 {
                self.icons.clear()
            }
            self.icons.insert(key.into(), icon);
        }
        unsafe {
            self.target().dc.DrawBitmap(
                &self.icons[key],
                Some(&a.rect()),
                1.,
                D2D1_INTERPOLATION_MODE_MULTI_SAMPLE_LINEAR,
                None,
                None,
            )
        }
        true
    }
    pub fn prune(&mut self, icons: &HashMap<String, String>) {
        self.icons.retain(|k, _| icons.contains_key(k))
    }
    fn make_format(&self, key: (u8, u16)) -> windows::core::Result<IDWriteTextFormat> {
        let dw = self.target().write();
        let (face, weight) = match key.0 {
            2 => (w!("Segoe MDL2 Assets"), DWRITE_FONT_WEIGHT_NORMAL),
            1 => (w!("Microsoft YaHei UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
            3 => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
            4 => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_NORMAL),
            5 => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_BOLD),
            _ => (w!("Microsoft YaHei UI"), DWRITE_FONT_WEIGHT_NORMAL),
        };
        unsafe {
            let fmt = dw.CreateTextFormat(
                face,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                key.1 as f32 / 4.,
                w!("zh-CN"),
            )?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if key.0 != 2 {
                let end = dw.CreateEllipsisTrimmingSign(&fmt)?;
                fmt.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &end,
                )?;
            }
            Ok(fmt)
        }
    }
    fn layout(
        &mut self,
        s: &str,
        style: (u8, u16),
        dim: (u32, u32, i32),
    ) -> windows::core::Result<IDWriteTextLayout> {
        if let Some(label) = self
            .labels
            .iter_mut()
            .find(|e| e.style == style && e.dim == dim && e.value == s)
        {
            label.last = self.clock;
            return Ok(label.layout.clone());
        }
        if !self.fonts.contains_key(&style) {
            if self.fonts.len() > 56 {
                self.fonts.clear()
            }
            let f = self.make_format(style)?;
            self.fonts.insert(style, f);
        }
        let v: Vec<u16> = s.encode_utf16().take(1024).collect();
        let layout = unsafe {
            let layout = self.target().write().CreateTextLayout(
                &v,
                &self.fonts[&style],
                dim.0 as f32 / 4.,
                dim.1 as f32 / 4.,
            )?;
            layout.SetTextAlignment(match dim.2 {
                1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            })?;
            layout
        };
        if self.labels.len() >= 128 {
            if let Some((i, _)) = self.labels.iter().enumerate().min_by_key(|(_, l)| l.last) {
                self.labels.swap_remove(i);
            }
        }
        self.labels.push(Label {
            value: s.into(),
            style,
            dim,
            layout: layout.clone(),
            last: self.clock,
        });
        Ok(layout)
    }
    pub fn text(&mut self, a: R, s: &str, px: f32, c: u32, font: u8, align: i32) {
        if s.is_empty() || a.2 < 1. || a.3 < 1. || px < 1. {
            return;
        }
        let style = (font, (px * 4.).round() as u16);
        let dim = ((a.2 * 4.).round() as u32, (a.3 * 4.).round() as u32, align);
        if let Ok(layout) = self.layout(s, style, dim) {
            unsafe {
                self.target().dc.DrawTextLayout(
                    pt(a.0, a.1),
                    &layout,
                    self.brush(c),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                )
            }
        }
    }
}
