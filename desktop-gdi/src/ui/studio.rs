//! Direct2D and DirectWrite rasterize small, immutable layers. The only
//! presenter is the existing premultiplied DIB / UpdateLayeredWindow. No
//! desktop readback, GPU fence, swap chain or DirectComposition dependency.
use super::canvas::{Canvas, R};
use std::result::Result::Ok;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use std::{
    collections::{HashMap, VecDeque},
    ptr::null_mut,
};
use windows::{
    core::{w, Result},
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    },
};
use windows_numerics::Vector2;
use windows_sys::Win32::Graphics::GdiPlus::*;
// One cache on the UI apartment. A dormant thread owns no graphics
// objects. Destruction of the last window releases all COM and GDI layers.
pub(super) type Shared = Rc<RefCell<Option<Studio>>>;
const LAYER_LIMIT: usize = 2 * 1024 * 1024;
fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn color(c: u32) -> D2D1_COLOR_F {
    let ch = |n: u32| ((c >> n) & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: ch(16),
        g: ch(8),
        b: ch(0),
        a: ch(24),
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Ink {
    Paper,
    Ice,
    Pearl,
    Obsidian,
    Ocean,
    Black,
    Button,
    Selected,
    Focus,
    Gleam,
    Halo(u32),
    Tile(u32, u32),
    Jewel(u32, u32),
    Edge,
}
#[derive(PartialEq, Eq)]
enum Key {
    Text {
        style: (u8, u16),
        text: String,
        ink: u32,
        align: i32,
    },
    Artwork,
    Light(Ink),
    Mark(usize, u32),
}

// Called once per DirectWrite cache miss, before GDI+ borrows the buffer.
// Only discard fully transparent pixels, including for antialiased edges.
fn pack_glyphs(pixels: &mut Vec<u8>, w: u32, h: u32) -> (u32, u32, u32, u32) {
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    let stride = w as usize * 4;
    for (y, row) in pixels.chunks_exact(stride).enumerate() {
        let alpha = row[3..].iter().step_by(4);
        if let Some(x) = alpha.clone().position(|&a| a != 0) {
            left = left.min(x as u32);
            let last = alpha.rev().position(|&a| a != 0).unwrap();
            right = right.max(w - last as u32);
            top = top.min(y as u32);
            bottom = y as u32 + 1;
        }
    }
    if bottom == 0 {
        pixels.truncate(4);
        pixels.shrink_to_fit();
        return (0, 0, 1, 1);
    }
    let bytes = (right - left) as usize * 4;
    for y in top..bottom {
        let start = y as usize * stride + left as usize * 4;
        pixels.copy_within(start..start + bytes, (y - top) as usize * bytes);
    }
    pixels.truncate((bottom - top) as usize * bytes);
    pixels.shrink_to_fit();
    (left, top, right - left, bottom - top)
}

struct Layer {
    key: Key,
    size: (u32, u32),
    // Keep the logical layout size in the key even when the glyphs occupy
    // only a small part of the text box. Offsets are physical pixels.
    bounds: (u32, u32, u32, u32),
    raw: *mut GpBitmap,
    // GDI+ borrows this allocation. It must outlive the bitmap.
    buffer: Vec<u8>,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.raw.cast());
        }
    }
}
impl Layer {
    fn new(key: Key, (w, h): (u32, u32), mut pixels: Vec<u8>) -> Option<Self> {
        if w == 0 || h == 0 || pixels.len() != w as usize * h as usize * 4 {
            return None;
        }
        let bounds = if matches!(key, Key::Text { .. }) {
            pack_glyphs(&mut pixels, w, h)
        } else {
            (0, 0, w, h)
        };
        let (_, _, width, height) = bounds;
        let mut raw = null_mut();
        if unsafe {
            GdipCreateBitmapFromScan0(
                width as i32,
                height as i32,
                4 * width as i32,
                0xe200b,
                pixels.as_mut_ptr(),
                &mut raw,
            )
        } != 0
            || raw.is_null()
        {
            return None;
        }
        Some(Self {
            key,
            size: (w, h),
            bounds,
            raw,
            buffer: pixels,
        })
    }
    fn paint(&self, g: *mut GpGraphics, r: R, scale: f32, native: bool, opacity: f32) -> bool {
        unsafe {
            let mut state = 0;
            if GdipSaveGraphics(g, &mut state) != 0 {
                return false;
            }
            GdipResetWorldTransform(g);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            let x = (r.0 * scale).round() as i32;
            let y = (r.1 * scale).round() as i32;
            let ok = if native {
                GdipSetInterpolationMode(g, InterpolationModeNearestNeighbor);
                GdipDrawImageRectI(
                    g,
                    self.raw.cast(),
                    x + self.bounds.0 as i32,
                    y + self.bounds.1 as i32,
                    self.bounds.2 as i32,
                    self.bounds.3 as i32,
                )
            } else {
                GdipSetInterpolationMode(g, InterpolationModeBilinear);
                // Half a source pixel of bleed prevents a dark seam at the texture border.
                let inset = if matches!(self.key, Key::Light(kind) if !matches!(kind,Ink::Jewel(..)))
                {
                    1.
                } else {
                    0.
                };
                let mut attrs = null_mut();
                if opacity < 0.999 && GdipCreateImageAttributes(&mut attrs) == 0 {
                    let mut m = ColorMatrix::default();
                    for i in [0, 6, 12, 24] {
                        m.m[i] = 1.;
                    }
                    m.m[18] = opacity.clamp(0., 1.);
                    GdipSetImageAttributesColorMatrix(
                        attrs,
                        ColorAdjustTypeBitmap,
                        1,
                        &m,
                        std::ptr::null(),
                        ColorMatrixFlagsDefault,
                    );
                }
                let rc = GdipDrawImageRectRect(
                    g,
                    self.raw.cast(),
                    r.0 * scale,
                    r.1 * scale,
                    r.2 * scale,
                    r.3 * scale,
                    inset,
                    inset,
                    self.size.0 as f32 - inset * 2.,
                    self.size.1 as f32 - inset * 2.,
                    UnitPixel,
                    attrs,
                    0,
                    null_mut(),
                );
                if !attrs.is_null() {
                    GdipDisposeImageAttributes(attrs);
                }
                rc
            };
            GdipRestoreGraphics(g, state);
            ok == 0
        }
    }
}
// Held by the same per-path cache as plain icons. Only opacity and the
// destination rect change during magnification; the decoded input can drop.
pub(super) struct AuroraIcon {
    art: Layer,
    halo: Layer,
}
impl AuroraIcon {
    pub(super) fn make(image: *mut GpImage) -> Option<Self> {
        use super::aurora;
        let (mut w, mut h) = (0, 0);
        unsafe {
            if GdipGetImageWidth(image, &mut w) != 0
                || GdipGetImageHeight(image, &mut h) != 0
                || w == 0
                || h == 0
            {
                return None;
            }
        }
        let downsample = w > 256 || h > 256;
        let (w, h) = (w.min(256), h.min(256));
        let mut art = Layer::new(Key::Artwork, (w, h), vec![0; (w * h * 4) as usize])?;
        unsafe {
            let mut g = null_mut();
            if GdipGetImageGraphicsContext(art.raw.cast(), &mut g) != 0 {
                return None;
            }
            GdipSetCompositingMode(g, CompositingModeSourceCopy);
            GdipSetPageUnit(g, UnitPixel);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            GdipSetInterpolationMode(
                g,
                if downsample {
                    InterpolationModeHighQualityBicubic
                } else {
                    InterpolationModeNearestNeighbor
                },
            );
            let ok = GdipDrawImageRectI(g, image, 0, 0, w as i32, h as i32) == 0
                && GdipFlush(g, FlushIntentionSync) == 0;
            GdipDeleteGraphics(g);
            if !ok {
                return None;
            }
        }
        let pixels = aurora::finish(&mut art.buffer, w as usize, h as usize);
        let side = aurora::SIDE as u32;
        let halo = Layer::new(Key::Artwork, (side, side), pixels)?;
        Some(Self { art, halo })
    }
    pub(super) fn draw(&self, g: *mut GpGraphics, r: R, scale: f32, light: f32) -> bool {
        if light > 0.002 {
            self.halo
                .paint(g, r.zoom(super::aurora::SCALE), scale, false, light);
        }
        unsafe { GdipDrawImageRect(g, self.art.raw.cast(), r.0, r.1, r.2, r.3) == 0 }
    }
}
struct Surface {
    target: ID2D1RenderTarget,
    bitmap: IWICBitmap,
    size: (u32, u32),
}
impl Surface {
    fn new(factory: &ID2D1Factory, wic: &IWICImagingFactory, w: u32, h: u32) -> Result<Self> {
        unsafe {
            let bitmap =
                wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            };
            let target = factory.CreateWicBitmapRenderTarget(&bitmap, &props)?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self {
                target,
                bitmap,
                size: (w, h),
            })
        }
    }
    fn pixels(
        &self,
        (w, h): (u32, u32),
        paint: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<Vec<u8>> {
        unsafe {
            self.target.BeginDraw();
            self.target.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.,
                    top: 0.,
                    right: w as f32,
                    bottom: h as f32,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            self.target.Clear(None);
            let draw = paint(&self.target);
            self.target.PopAxisAlignedClip();
            self.target.EndDraw(None, None)?;
            draw?;
            let mut pixels = vec![0; (4 * w * h) as usize];
            let rc = WICRect {
                X: 0,
                Y: 0,
                Width: w as i32,
                Height: h as i32,
            };
            self.bitmap.CopyPixels(&rc, 4 * w, &mut pixels)?;
            Ok(pixels)
        }
    }
}
pub(super) struct Studio {
    pub(super) paper: PaperCache,
    layers: VecDeque<Layer>,
    used: usize,
    scratch: Option<Surface>,
    formats: HashMap<(u8, u16), IDWriteTextFormat>,
    factory: ID2D1Factory,
    write: IDWriteFactory,
    wic: IWICImagingFactory,
}
impl Studio {
    pub(super) fn shared() -> Shared {
        thread_local! {static CURRENT:RefCell<Weak<RefCell<Option<Studio>>>>=const{RefCell::new(Weak::new())};}
        CURRENT.with(|slot| {
            if let Some(h) = slot.borrow().upgrade() {
                return h;
            }
            let h = Rc::new(RefCell::new(Self::create()));
            slot.replace(Rc::downgrade(&h));
            h
        })
    }
    fn create() -> Option<Self> {
        unsafe {
            Some(Self {
                paper: PaperCache::default(),
                layers: VecDeque::new(),
                used: 0,
                scratch: None,
                formats: HashMap::new(),
                factory: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?,
            })
        }
    }
    pub(super) fn release_panel_buffers(&mut self) {
        self.paper = PaperCache::default();
        self.scratch = None;
    }
    fn surface(&mut self, dim: (u32, u32)) -> Option<&Surface> {
        let (w, h) = dim;
        if w == 0 || h == 0 || w > 3072 || h > 600 || w * h > 131072 {
            return None;
        }
        if self
            .scratch
            .as_ref()
            .is_none_or(|s| s.size.0 < w || s.size.1 < h)
        {
            self.scratch = Surface::new(
                &self.factory,
                &self.wic,
                w.max(384).next_multiple_of(64),
                h.max(96).next_multiple_of(32),
            )
            .ok();
        }
        self.scratch.as_ref()
    }
    fn find(&mut self, size: (u32, u32), same: impl Fn(&Key) -> bool) -> bool {
        if let Some(i) = self
            .layers
            .iter()
            .position(|l| l.size == size && same(&l.key))
        {
            if i > 0 {
                let layer = self.layers.remove(i).unwrap();
                self.layers.push_front(layer)
            }
            return true;
        }
        false
    }
    fn store(&mut self, layer: Layer) {
        self.used += layer.buffer.len();
        while self.layers.len() >= 180 || self.used > LAYER_LIMIT {
            let Some(stale) = self.layers.pop_back() else {
                break;
            };
            self.used -= stale.buffer.len();
        }
        self.layers.push_front(layer)
    }
    fn format(&mut self, style: (u8, u16)) -> Result<&IDWriteTextFormat> {
        if !self.formats.contains_key(&style) {
            let (face, weight) = match style.0 {
                2 => (w!("Segoe MDL2 Assets"), DWRITE_FONT_WEIGHT_NORMAL),
                3 => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
                4 => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_NORMAL),
                5 => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_BOLD),
                1 => (w!("Microsoft YaHei UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
                _ => (w!("Microsoft YaHei UI"), DWRITE_FONT_WEIGHT_NORMAL),
            };
            unsafe {
                let f = self.write.CreateTextFormat(
                    face,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    style.1 as f32 / 4.,
                    w!("zh-CN"),
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                if style.0 != 2 {
                    let end = self.write.CreateEllipsisTrimmingSign(&f)?;
                    f.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &end,
                    )?;
                }
                if self.formats.len() >= 36 {
                    self.formats.clear();
                }
                self.formats.insert(style, f);
            }
        }
        Ok(&self.formats[&style])
    }
    fn layout(
        &mut self,
        s: &str,
        style: (u8, u16),
        dim: (u32, u32),
        align: i32,
    ) -> Result<IDWriteTextLayout> {
        let f = self.format(style)?.clone();
        let mut v: Vec<_> = s.encode_utf16().take(1024).collect();
        if v.last().is_some_and(|x| (0xd800..=0xdbff).contains(x)) {
            v.pop();
        }
        unsafe {
            let t = self
                .write
                .CreateTextLayout(&v, &f, dim.0 as f32, dim.1 as f32)?;
            t.SetTextAlignment(match align {
                1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            })?;
            Ok(t)
        }
    }
    pub(super) fn measure(&mut self, s: &str, font: u8, scale: f32) -> Option<f32> {
        let label = self
            .layout(s, (font, (52. * scale).round() as u16), (2048, 90), 0)
            .ok()?;
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            label.GetMetrics(&mut m).ok()?;
        }
        Some((m.widthIncludingTrailingWhitespace / scale).ceil() + 3.)
    }
    fn text(
        &mut self,
        dim: (u32, u32),
        s: &str,
        style: (u8, u16),
        ink: u32,
        align: i32,
    ) -> Option<&Layer> {
        let cached = self.find(dim, |key| match key {
            Key::Text {
                style: k,
                text,
                ink: c,
                align: a,
            } => *k == style && *c == ink && *a == align && text == s,
            _ => false,
        });
        if !cached {
            // A single oversampled pass avoids embedded monochrome CJK strikes at
            // small sizes. Downsample premultiplied coverage before caching.
            let hi = style.1 <= 76 && !s.is_ascii() && dim.0 * dim.1 <= 32768;
            let k = if hi { 2 } else { 1 };
            let full = (dim.0 * k, dim.1 * k);
            let l = self
                .layout(s, (style.0, style.1 * k as u16), full, align)
                .ok()?;
            let mut buf = self
                .surface(full)?
                .pixels(full, |t| unsafe {
                    let b = t.CreateSolidColorBrush(&color(ink), None)?;
                    t.DrawTextLayout(pt(0., 0.), &l, &b, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                    Ok(())
                })
                .ok()?;
            if hi {
                let stride = full.0 as usize * 4;
                for y in 0..dim.1 as usize {
                    for x in 0..dim.0 as usize {
                        for channel in 0..4 {
                            let i = y * 2 * stride + x * 8 + channel;
                            let sum = u16::from(buf[i])
                                + u16::from(buf[i + 4])
                                + u16::from(buf[i + stride])
                                + u16::from(buf[i + stride + 4]);
                            buf[y * stride / 2 + x * 4 + channel] = ((sum + 2) / 4) as u8;
                        }
                    }
                }
                buf.truncate((dim.0 * dim.1 * 4) as usize);
                // Compact once, after finding the coverage of the glyphs.
            }
            self.store(Layer::new(
                Key::Text {
                    style,
                    text: s.chars().take(1024).collect(),
                    ink,
                    align,
                },
                dim,
                buf,
            )?)
        }
        self.layers.front()
    }

    fn field(&mut self, kind: Ink) -> Option<&Layer> {
        // Normalized colour fields; rounding, edge normals and highlights
        // are evaluated separately at the destination's actual pixel scale.
        let dim = match kind {
            Ink::Jewel(..) => (112, 112),
            Ink::Paper => (156, 178),
            Ink::Obsidian | Ink::Ocean | Ink::Pearl => (240, 56),
            Ink::Gleam | Ink::Focus => (128, 54),
            Ink::Edge => (188, 16),
            _ => (88, 88),
        };
        if !self.find(dim, |k| *k == Key::Light(kind)) {
            let mut pixels = self
                .surface(dim)?
                .pixels(dim, |t| field(t, kind, dim))
                .ok()?;
            if matches!(kind, Ink::Jewel(..)) {
                carve(&mut pixels, dim.0 as usize)
            }
            self.store(Layer::new(Key::Light(kind), dim, pixels)?)
        }
        self.layers.front()
    }
}
fn field(t: &ID2D1RenderTarget, kind: Ink, dim: (u32, u32)) -> Result<()> {
    let (w, h) = (dim.0 as f32, dim.1 as f32);
    let rect = D2D_RECT_F {
        left: 0.,
        top: 0.,
        right: w,
        bottom: h,
    };
    let stops = |values: &[(f32, u32)]| {
        let values: Vec<_> = values
            .iter()
            .map(|&(position, c)| D2D1_GRADIENT_STOP {
                position,
                color: color(c),
            })
            .collect();
        unsafe { t.CreateGradientStopCollection(&values, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    };
    let wash = |x: f32, y: f32, rx: f32, ry: f32, c: u32| -> Result<()> {
        let ramp = stops(&[
            (0., c),
            (0.45, super::motion::tint(c, 0.52)),
            (1., c & 0xffffff),
        ])?;
        unsafe {
            let b = t.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: pt(x * w, y * h),
                    gradientOriginOffset: pt(0., 0.),
                    radiusX: rx * w,
                    radiusY: ry * h,
                },
                None,
                &ramp,
            )?;
            t.FillRectangle(&rect, &b);
        }
        Ok(())
    };
    let ramp = |colors: &[(f32, u32)], dx: f32| -> Result<()> {
        let ramp = stops(colors)?;
        unsafe {
            let b = t.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: pt(w * (0.5 - dx * 0.5), 0.),
                    endPoint: pt(w * (0.5 + dx * 0.5), h),
                },
                None,
                &ramp,
            )?;
            t.FillRectangle(&rect, &b);
        }
        Ok(())
    };
    match kind {
        Ink::Paper => {
            ramp(
                &[(0., 0xf9e5edfc), (0.58, 0xf7e9e7ef), (1., 0xf5d6dfef)],
                0.45,
            )?;
            wash(0.01, 0., 0.88, 0.57, 0x64ffffff)?;
            wash(1.02, 0.2, 0.8, 0.54, 0x418dbdfc)?;
            wash(0.25, 0.86, 0.76, 0.62, 0x39ffdbcf)?;
            wash(0.98, 1., 0.58, 0.63, 0x348798cc)
        }
        Ink::Ice => {
            ramp(
                &[(0., 0x9cffffff), (0.62, 0x85ffffff), (1., 0x78fcfdff)],
                0.62,
            )?;
            wash(0.3, 0.05, 0.85, 0.9, 0x28ffffff)
        }
        Ink::Selected => {
            ramp(
                &[(0., 0xffddeeff), (0.56, 0xf2d9eaff), (1., 0xf5d0e6ff)],
                0.4,
            )?;
            wash(0.08, 0.04, 0.54, 0.78, 0x42ffffff)
        }
        Ink::Button => {
            ramp(
                &[
                    (0., 0xfeffffff),
                    (0.51, 0xbdf7fbff),
                    (0.95, 0x92e5efff),
                    (1., 0xd6f4fbff),
                ],
                0.1,
            )?;
            wash(0.92, 0.92, 0.68, 0.5, 0x9effffff)
        }
        Ink::Tile(a, b) | Ink::Jewel(a, b) => {
            ramp(&[(0., a), (0.92, b), (1., b)], 0.69)?;
            wash(0.25, -0.07, 0.72, 0.78, 0x68ffffff)?;
            wash(0.94, 1.14, 0.8, 0.45, 0x3f91dfff)
        }
        Ink::Black => {
            ramp(
                &[(0., 0xff181c25), (0.55, 0xff080a0e), (1., 0xff090a0d)],
                0.,
            )?;
            wash(0.16, -0.15, 0.33, 0.86, 0x1d97cfff)
        }
        Ink::Halo(tint) => wash(0.5, 0.5, 0.49, 0.49, tint),
        Ink::Gleam => wash(0.5, 0.5, 0.49, 0.49, 0xbff5ffff),
        Ink::Edge => wash(0.5, 0.55, 0.49, 0.56, 0xebffffff),
        Ink::Focus => {
            wash(0.5, 0.65, 0.49, 0.64, 0x744ebfff)?;
            wash(0.5, 0.86, 0.39, 0.35, 0x88d4fbff)
        }
        Ink::Ocean | Ink::Pearl | Ink::Obsidian => {
            let (a, b, c) = match kind {
                Ink::Obsidian => (0x21e6ebff, 0x101e2249, 0x19c5c8ff),
                Ink::Pearl => (0x79ffffff, 0x1baec4e2, 0x58faffff),
                _ => (0x62bcf5ff, 0x42264685, 0x5cb1dfff),
            };
            ramp(
                &[
                    (0., a),
                    (0.22, 0x11ffffff),
                    (0.51, b),
                    (0.86, 0x04aadbff),
                    (1., c),
                ],
                0.,
            )?;
            wash(0.11, -0.08, 0.38, 1.16, 0x21ffffff)?;
            wash(0.95, 1.04, 0.41, 1., 0x2081dfff)
        }
    }
}
impl Canvas {
    pub(super) fn light(&self, r: R, radius: f32, kind: Ink) -> bool {
        if self.night {
            let color = match kind {
                Ink::Selected => Some(0xff224778),
                Ink::Ice => Some(0x1e9ab6ed),
                Ink::Button => Some(0x329db4dd),
                _ => None,
            };
            if let Some(c) = color {
                self.fill(r, radius, c);
                return true;
            }
        }
        self.illuminate(r, r, radius, kind, 1.)
    }
    pub(super) fn illuminate(&self, clip: R, r: R, radius: f32, kind: Ink, opacity: f32) -> bool {
        if r.2 < 1. || r.3 < 1. || opacity <= 0.002 {
            return false;
        }
        let mut cache = self.studio.borrow_mut();
        let Some(tile) = cache.as_mut().and_then(|s| s.field(kind)) else {
            return false;
        };
        if radius <= 0. {
            return tile.paint(self.g, r, self.scale, false, opacity);
        }
        unsafe {
            let mut state = 0;
            if GdipSaveGraphics(self.g, &mut state) != 0 {
                return false;
            }
            self.shape(clip, radius);
            let ok = GdipSetClipPath(self.g, self.path, CombineModeIntersect) == 0
                && tile.paint(self.g, r, self.scale, false, opacity);
            GdipRestoreGraphics(self.g, state);
            ok
        }
    }
    pub(super) fn typeset(
        &self,
        r: R,
        text: &str,
        px: f32,
        ink: u32,
        font: u8,
        align: i32,
    ) -> bool {
        let dim = (
            (r.2 * self.scale).round() as u32,
            (r.3 * self.scale).round() as u32,
        );
        let style = (font, (px * self.scale * 4.).round() as u16);
        self.studio
            .borrow_mut()
            .as_mut()
            .and_then(|s| s.text(dim, text, style, ink, align))
            .is_some_and(|p| p.paint(self.g, r, self.scale, true, 1.))
    }
}

// These 21 coverage masks come from the existing web icon set; see
// prepare-marks.ps1 and licenses/ICON-SOURCES.md. Store one monochrome
// atlas instead of keeping four colour copies of every mark in memory.
const NAMES: &str = include_str!("marks.txt");
fn shape_mask(index: usize, ink: u32) -> Option<Vec<u8>> {
    const SIDE: usize = 128;
    static ATLAS: std::sync::LazyLock<Option<Vec<u8>>> = std::sync::LazyLock::new(|| {
        let mut d = png::Decoder::new(&include_bytes!("marks.png")[..])
            .read_info()
            .ok()?;
        let mut out = vec![0; d.output_buffer_size()];
        let info = d.next_frame(&mut out).ok()?;
        (info.width as usize == NAMES.lines().count() * SIDE
            && info.height as usize == SIDE
            && info.color_type == png::ColorType::Grayscale
            && info.bit_depth == png::BitDepth::Eight)
            .then_some(out)
    });
    let atlas = ATLAS.as_ref()?;
    let mut result = Vec::with_capacity(SIDE * SIDE * 4);
    let ch = ink.to_le_bytes();
    for row in atlas.chunks_exact(SIDE * NAMES.lines().count()) {
        for &a in row.get(index * SIDE..(index + 1) * SIDE)? {
            let alpha = (u16::from(a) * u16::from(ch[3]) + 127) / 255;
            for c in &ch[..3] {
                result.push(((u16::from(*c) * alpha + 127) / 255) as u8);
            }
            result.push(alpha as u8)
        }
    }
    Some(result)
}
pub(super) fn brand(name: &str, path: &str) -> Option<(usize, &'static str)> {
    for v in [path.rsplit(['\\', '/']).next().unwrap_or_default(), name] {
        let key = v.to_ascii_lowercase();
        let key = key
            .strip_suffix(".exe")
            .or_else(|| key.strip_suffix(".lnk"))
            .or_else(|| key.strip_suffix(".url"))
            .unwrap_or(&key);
        let key = key.replace([' ', '-', '_'], "");
        if let Some((i, line)) = NAMES
            .lines()
            .enumerate()
            .find(|(_, line)| line.split('|').any(|s| s == key))
        {
            return Some((i, line.split('|').next()?));
        }
    }
    None
}
impl Canvas {
    pub(super) fn mark(&self, r: R, index: usize, color: u32) -> bool {
        let mut studio = self.studio.borrow_mut();
        let Some(studio) = studio.as_mut() else {
            return false;
        };
        let size = (128, 128);
        let key = Key::Mark(index, color);
        if !studio.find(size, |k| *k == key) {
            let Some(pixels) = shape_mask(index, color) else {
                return false;
            };
            let Some(tile) = Layer::new(key, size, pixels) else {
                return false;
            };
            studio.store(tile);
        }
        studio.layers[0].paint(self.g, r, self.scale, false, 1.)
    }
}

// Shape the light field once, including the one-pixel grazing highlight and
// contact shadow. Cached premultiplied pixels scale as one sprite per tile.
fn carve(pixels: &mut [u8], side: usize) {
    let half = side as f32 * 0.5;
    let size = half * 0.9;
    let r = size * 0.49;
    for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
        let x = (i % side) as f32 + 0.5 - half;
        let y = (i / side) as f32 + 0.5 - half;
        let dist = |y: f32| {
            let u = x.abs() - size + r;
            let v = y.abs() - size + r;
            r - u.max(0.).hypot(v.max(0.)) - u.max(v).min(0.)
        };
        let d = dist(y);
        let cover = (0.5 + d * 0.72).clamp(0., 1.);
        let glow = (-d.max(0.) * 0.66).exp();
        let shine = (0.33 - y * 0.004 - x * 0.002).max(0.) * glow;
        let shade = (1. - cover) * 0.29 * (1. + dist(y - 1.6) / 4.2).clamp(0., 1.).powi(2);
        for (ch, fog) in px[..3].iter_mut().zip([56., 29., 12.]) {
            *ch = ((f32::from(*ch) * (1. - shine) + 255. * shine) * cover + fog * shade).round()
                as u8;
        }
        px[3] = ((cover + shade) * 255.).round() as u8;
    }
}

// Only the empty panel glass is reusable. Bounds and DPI are part of the
// key along with the finish: resizing a popup replaces its canvas, but
// must not invalidate the shared cache. Never cache controls or filenames.
type PaperKey = (i32, i32, u32, bool, bool, super::Finish);
#[derive(Default)]
pub(super) struct PaperCache {
    items: VecDeque<(PaperKey, Vec<u8>)>,
}
impl PaperCache {
    pub(super) fn restore(&mut self, key: PaperKey, dst: &mut [u8]) -> bool {
        if let Some(i) = self
            .items
            .iter()
            .position(|x| x.0 == key && x.1.len() == dst.len())
        {
            let item = self.items.remove(i).unwrap();
            dst.copy_from_slice(&item.1);
            self.items.push_front(item);
            return true;
        }
        false
    }
    pub(super) fn remember(&mut self, key: PaperKey, src: &[u8]) {
        const MAX: usize = 2 * 1024 * 1024;
        if src.len() > MAX {
            return;
        }
        while self.items.len() >= 3
            || self.items.iter().map(|i| i.1.len()).sum::<usize>() + src.len() > MAX
        {
            self.items.pop_back();
        }
        self.items.push_front((key, src.to_vec()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Apartment;
    use crate::ui::Finish;
    use crate::ui::Runtime;

    #[test]
    fn packed_text_round_trips_full_alpha_fringe_and_alignment() {
        for points in [&[][..], &[11], &[5, 39], &[11, 15, 21, 26], &[0, 7, 32, 39]] {
            let mut original = vec![0; 8 * 5 * 4];
            for &i in points {
                original[4 * i + 3] = 1;
            }
            let mut pixels = original.clone();
            let (x, y, w, h) = pack_glyphs(&mut pixels, 8, 5);
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            let mut back = vec![0; original.len()];
            for (i, row) in pixels.chunks_exact(w as usize * 4).enumerate() {
                let start = (y as usize + i) * 32 + x as usize * 4;
                back[start..start + row.len()].copy_from_slice(row);
            }
            assert_eq!(back, original);
        }
    }
    #[test]
    fn shared_studio_uses_dwrite_and_releases_last_window() {
        let _com = Apartment::worker().unwrap();
        let _rt = Runtime::start().unwrap();
        let a = Studio::shared();
        let b = Studio::shared();
        assert!(Rc::ptr_eq(&a, &b));
        let watch = Rc::downgrade(&a);
        {
            let mut cache = a.borrow_mut();
            let engine = cache.as_mut().expect("Direct2D + DirectWrite");
            let caption = engine
                .text((139, 32), "日历与天气", (1, 58), 0xff163054, 0)
                .unwrap();
            assert!(caption.buffer.chunks_exact(4).any(|p| p[3] > 140));
            let raw = caption.raw;
            assert_eq!(
                engine
                    .text((139, 32), "日历与天气", (1, 58), 0xff163054, 0)
                    .unwrap()
                    .raw,
                raw
            );
            for i in 0..58 {
                let style = Ink::Jewel(0xffabcdef, 0xff183655 + i);
                let layer = engine.field(style).expect("WIC texture");
                assert!(layer
                    .buffer
                    .chunks_exact(4)
                    .all(|p| p[..3].iter().all(|c| *c <= p[3])));
            }
            engine
                .paper
                .remember((2, 2, 1, false, false, Finish::Classic), &[22; 16]);
            assert!(engine.scratch.is_some());
            engine.release_panel_buffers();
            assert!(engine.scratch.is_none() && engine.paper.items.is_empty());
            assert!(!engine.layers.is_empty());
            assert!(engine.used <= LAYER_LIMIT);
            assert_eq!(
                engine.used,
                engine.layers.iter().map(|e| e.buffer.len()).sum::<usize>()
            );
        }
        drop(a);
        drop(b);
        assert!(watch.upgrade().is_none());
    }
    #[test]
    fn legacy_glyphs_match_aliases_and_alpha_is_premultiplied() {
        assert_eq!(brand("访达", "").unwrap().1, "finder");
        assert_eq!(brand("", r"C:\Example\msedge.EXE").unwrap().1, "edge");
        assert!(brand("my custom app", "").is_none());
        assert_eq!(NAMES.lines().count(), 21);
        for i in 0..NAMES.lines().count() {
            let p = shape_mask(i, 0xff3266aa).unwrap();
            assert!(p.chunks_exact(4).any(|q| q[3] > 220));
            assert!(p
                .chunks_exact(4)
                .all(|q| q[0] <= q[3] && q[1] <= q[3] && q[2] <= q[3]));
        }
    }
    #[test]
    fn dpi_and_layout_invalidate_the_blank_plate() {
        let mut p = PaperCache::default();
        let a = (4, 4, 1f32.to_bits(), false, false, Finish::Sea);
        let mut out = [0u8; 64];
        p.remember(a, &[42; 64]);
        assert!(!p.restore((4, 4, 1.5f32.to_bits(), false, false, a.5), &mut out));
        assert!(!p.restore((4, 4, a.2, true, false, a.5), &mut out));
        assert!(!p.restore((4, 4, a.2, false, true, a.5), &mut out));
        assert!(!p.restore((4, 4, a.2, false, false, Finish::Classic), &mut out));
        assert!(p.restore(a, &mut out));
        assert_eq!(out, [42; 64]);
        for i in 0..6 {
            p.remember((i, 10, a.2, false, false, a.5), &vec![0; 800000]);
        }
        assert_eq!(p.items.len(), 2);
    }
    #[test]
    fn transparent_plate_and_lens_across_windows_scaling_steps() {
        let _com = Apartment::worker().unwrap();
        let _rt = Runtime::start().unwrap();
        for dpi in [1., 1.25, 1.5, 2.] {
            let mut c = Canvas::default();
            c.begin((dpi * 416.) as i32, (dpi * 184.) as i32, dpi)
                .unwrap();
            let bounds = R(8., 12., 390., 72.);
            let p = serde_json::json!({"dockOpacity":48,"position":"bottom","theme":"ink"});
            assert!(c.base_sheet(bounds, 25., &p, false));
            assert!(c.base_sheet(bounds.pad(1.), 25., &p, false));
            assert!(c.refract_track(R(46., 24., 28., 18.), true));
            assert!(!c.refract_track(R(-5., 24., 28., 18.), false));
            assert!(c.typeset(R(60., 102., 120., 32.), "麦克风输入", 13., 0xffffffff, 1, 1));
            c.studio.replace(None);
            assert!(!c.typeset(R(60., 102., 120., 32.), "回退", 13., 0xffffffff, 1, 1));
            c.text(R(60., 102., 120., 32.), "回退", 13., 0xffffffff, 1, 1);
        }
    }
}
