//! Native premultiplied DIB. No window-sized readback or per-frame bitmap allocation.
use crate::{
    platform::{last_error, wide},
    Result,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::result::Result::Ok;
use std::{collections::HashMap, ptr::null_mut};
use windows::{
    core::Interface,
    Win32::{System::Com::IStream, UI::Shell::SHCreateMemStream},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus::*},
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy, Default, Debug)]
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
        Self(self.0 + v, self.1 + v, self.2 - v * 2., self.3 - v * 2.)
    }
    pub fn shift(self, x: f32, y: f32) -> Self {
        Self(self.0 + x, self.1 + y, self.2, self.3)
    }
    fn rect(self) -> RectF {
        RectF {
            X: self.0,
            Y: self.1,
            Width: self.2,
            Height: self.3,
        }
    }
}
pub struct Runtime(usize);
impl Runtime {
    pub fn start() -> Result<Self> {
        unsafe {
            let mut token = 0;
            if GdiplusStartup(
                &mut token,
                &GdiplusStartupInput {
                    GdiplusVersion: 1,
                    SuppressExternalCodecs: 1,
                    ..Default::default()
                },
                null_mut(),
            ) != 0
            {
                return Err("无法启动 Windows 图形服务".into());
            }
            Ok(Self(token))
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}
struct Image {
    raw: *mut GpImage,
    _stream: Option<IStream>,
}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.raw);
        }
    }
}
impl Image {
    fn load(s: &str) -> Option<Self> {
        let bytes = STANDARD.decode(s.split_once(',').map_or(s, |a| a.1)).ok()?;
        Self::decode(&bytes)
    }
    fn dock_fit(&self) -> Option<super::optics::Fit> {
        // Only inspect our detached 32-bit PNGs. Keep the original encoded
        // bytes and all system/custom icon files untouched.
        if self._stream.is_some() {
            return None;
        }
        let mut pixels = BitmapData::default();
        let mut silhouette = super::optics::Silhouette::default();
        unsafe {
            if GdipBitmapLockBits(
                self.raw.cast(),
                std::ptr::null(),
                ImageLockModeRead as u32,
                0xe200b,
                &mut pixels,
            ) != 0
            {
                return None;
            }
            let (w, h) = (pixels.Width as usize, pixels.Height as usize);
            if w <= 512
                && h <= 512
                && !pixels.Scan0.is_null()
                && pixels.Stride.unsigned_abs() as usize >= w * 4
            {
                // A negative stride describes a bottom-up DIB. Scan0 is row zero.
                for y in 0..h {
                    let row = pixels
                        .Scan0
                        .cast::<u8>()
                        .offset(y as isize * pixels.Stride as isize);
                    silhouette.row(y, std::slice::from_raw_parts(row, w * 4));
                }
            }
            GdipBitmapUnlockBits(self.raw.cast(), &mut pixels);
            silhouette.fit(w, h)
        }
    }
    fn decode(bytes: &[u8]) -> Option<Self> {
        unsafe {
            let stream = SHCreateMemStream(Some(bytes))?;
            let mut raw = null_mut();
            if GdipLoadImageFromStream(stream.as_raw(), &mut raw) != 0 {
                return None;
            }
            // Small PNGs are repeatedly sampled during magnification. Decode
            // once to the destination's premultiplied format. Only a detached
            // clone can outlive the source stream. Leave other formats alone.
            let (mut w, mut h, mut copy) = (0, 0, null_mut());
            if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                && GdipGetImageWidth(raw, &mut w) == 0
                && GdipGetImageHeight(raw, &mut h) == 0
                && (1..=512).contains(&w)
                && (1..=512).contains(&h)
                && GdipCloneBitmapAreaI(0, 0, w as i32, h as i32, 0xe200b, raw.cast(), &mut copy)
                    == 0
                && !copy.is_null()
            {
                GdipDisposeImage(raw);
                return Some(Self {
                    raw: copy.cast(),
                    _stream: None,
                });
            }
            Some(Self {
                raw,
                _stream: Some(stream),
            })
        }
    }
}
enum CachedIcon {
    Plain(Image),
    Aurora(Box<super::studio::AuroraIcon>),
    Unlit(Image),
}
#[derive(Default)]
pub struct Canvas {
    dc: HDC,
    old: HGDIOBJ,
    sheet: Option<Sheet>,
    dib: HBITMAP,
    ptr: *mut u8,
    bmp: *mut GpBitmap,
    pub(super) g: *mut GpGraphics,
    pen: *mut GpPen,
    pub(super) night: bool,
    pub(super) finish: super::Finish,
    scenes: [Option<Image>; 2],
    cover: Option<(String, Image)>,
    pub(super) rims: std::cell::RefCell<super::material::Rims>,
    size: (i32, i32),
    pub(super) scale: f32,
    #[cfg(feature = "verification")]
    displayed_alpha: std::cell::Cell<u8>,
    fmt: *mut GpStringFormat,
    utf16: Vec<u16>,
    widths: std::collections::VecDeque<(String, u8, f32)>,
    pub(super) studio: super::studio::Shared,
    pub(super) path: *mut GpPath,
    brush: *mut GpSolidFill,
    fonts: HashMap<(u8, u16), *mut GpFont>,
    icons: HashMap<String, (CachedIcon, Option<super::optics::Fit>)>,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if !self.pen.is_null() {
                GdipDeletePen(self.pen);
            }
            for font in self.fonts.values() {
                GdipDeleteFont(*font);
            }
            if !self.fmt.is_null() {
                GdipDeleteStringFormat(self.fmt);
            }
            if !self.brush.is_null() {
                GdipDeleteBrush(self.brush.cast());
            }
            if !self.path.is_null() {
                GdipDeletePath(self.path);
            }
            if !self.g.is_null() {
                GdipDeleteGraphics(self.g);
            }
            if !self.bmp.is_null() {
                GdipDisposeImage(self.bmp.cast());
            }
            if !self.dc.is_null() {
                SelectObject(self.dc, self.old);
                DeleteDC(self.dc);
            }
            if !self.dib.is_null() {
                DeleteObject(self.dib);
            }
        }
    }
}
impl Canvas {
    pub fn begin(&mut self, w: i32, h: i32, scale: f32) -> Result<()> {
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 33554432 {
            return Err("无效绘制区域".into());
        }
        unsafe {
            if self.size != (w, h) || self.scale != scale {
                *self = Self::default();
                self.dc = CreateCompatibleDC(null_mut());
                let bi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as _,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut ptr = null_mut();
                self.dib = CreateDIBSection(self.dc, &bi, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
                if self.dc.is_null() || self.dib.is_null() || ptr.is_null() {
                    return Err(last_error());
                }
                self.old = SelectObject(self.dc, self.dib);
                self.ptr = ptr.cast();
                if GdipCreateBitmapFromScan0(w, h, w * 4, 0xe200b, self.ptr, &mut self.bmp) != 0
                    || GdipGetImageGraphicsContext(self.bmp.cast(), &mut self.g) != 0
                    || GdipCreatePath(FillModeWinding, &mut self.path) != 0
                    || GdipCreatePen1(0, 1., UnitPixel, &mut self.pen) != 0
                    || GdipCreateSolidFill(0, &mut self.brush) != 0
                    || GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut self.fmt) != 0
                {
                    return Err("绘制表面创建失败".into());
                }
                GdipSetPenStartCap(self.pen, LineCapRound);
                GdipSetPenEndCap(self.pen, LineCapRound);
                GdipSetStringFormatLineAlign(self.fmt, StringAlignmentCenter);
                GdipSetStringFormatTrimming(self.fmt, StringTrimmingEllipsisCharacter);
                GdipSetSmoothingMode(self.g, SmoothingModeAntiAlias);
                GdipSetTextRenderingHint(self.g, TextRenderingHintAntiAliasGridFit);
                GdipSetInterpolationMode(self.g, InterpolationModeHighQualityBicubic);
                GdipSetPageUnit(self.g, UnitPixel);
                GdipScaleWorldTransform(self.g, scale, scale, MatrixOrderAppend);
                self.size = (w, h);
                self.scale = scale;
                self.studio = super::studio::Studio::shared();
            }
            GdipResetClip(self.g);
            // Alpha one keeps a fully transparent bar receptive to pointer input.
            GdipGraphicsClear(self.g, 0x01000000);
        }
        Ok(())
    }
    // Layered windows pass through only fully transparent pixels. The
    // normal bar's alpha-one input floor must not cover maximized windows.
    pub(super) fn clear_for_notification(&self) {
        unsafe {
            GdipGraphicsClear(self.g, 0);
        }
    }
    // Two halves meet at the Finder/Quick boundary. The top bar keeps its
    // original reserved height and transparent regions are never new windows.
    pub(super) fn bridge(&self, r: R, color: u32) {
        let R(x, y, w, h) = r;
        unsafe {
            let p = self.path;
            GdipResetPath(p);
            GdipAddPathBezier(p, x, y, x + 5., y + h * 0.80, x + 3., y + h, x - 14., y + h);
            GdipAddPathLine(p, x - 14., y + h, x + w + 14., y + h);
            GdipAddPathBezier(
                p,
                x + w + 14.,
                y + h,
                x + w - 3.,
                y + h,
                x + w - 5.,
                y + h * 0.80,
                x + w,
                y,
            );
            GdipClosePathFigure(p);
            GdipSetSolidFillColor(self.brush, color);
            GdipFillPath(self.g, self.brush.cast(), p);
        }
    }
    /// Reveal a rounded silhouette, keeping artwork and glyphs at native scale.
    /// Erase only outside the aperture in the existing premultiplied bitmap.
    pub(super) fn aperture(&self, w: f32, h: f32, f: f32) {
        let width = 116.0 + (w - 116.) * (1. - (1. - f).powi(7));
        let height = 14. + (h - 14.) * super::motion::ease(f);
        self.shape(R((w - width) * 0.5, -18., width, height + 18.), 22.);
        unsafe {
            GdipSetPathFillMode(self.path, FillModeAlternate);
            GdipAddPathRectangle(self.path, -2., -22., w + 4., h + 25.);
            GdipSetCompositingMode(self.g, CompositingModeSourceCopy);
            GdipSetSolidFillColor(self.brush, 0);
            GdipFillPath(self.g, self.brush.cast(), self.path);
            GdipSetCompositingMode(self.g, CompositingModeSourceOver);
            GdipSetPathFillMode(self.path, FillModeWinding);
        }
    }
    pub fn present(&self, hwnd: HWND, x: i32, y: i32, alpha: u8) -> Result<()> {
        unsafe {
            GdipFlush(self.g, FlushIntentionSync);
            #[cfg(feature = "verification")]
            self.displayed_alpha.set(alpha);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &POINT { x, y },
                &SIZE {
                    cx: self.size.0,
                    cy: self.size.1,
                },
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                return Err(last_error());
            }
            Ok(())
        }
    }
    pub fn clip(&self, r: R) {
        unsafe {
            GdipSetClipRect(self.g, r.0, r.1, r.2, r.3, CombineModeReplace);
        }
    }
    pub fn reset(&self) {
        unsafe {
            GdipResetClip(self.g);
        }
    }
    pub(super) fn shape(&self, a: R, r: f32) {
        unsafe {
            let R(x, y, w, h) = a;
            let d = (2. * r).min(w).min(h);
            let p = self.path;
            GdipResetPath(p);
            if d < 0.5 {
                GdipAddPathRectangle(p, x, y, w, h);
                return;
            }
            for (l, t, f) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                GdipAddPathArc(p, l, t, d, d, f, 90.);
            }
            GdipClosePathFigure(p);
        }
    }
    pub fn fill(&self, a: R, r: f32, c: u32) {
        if a.2 <= 0. || a.3 <= 0. {
            return;
        }
        unsafe {
            GdipSetSolidFillColor(self.brush, c);
            if r == 0. {
                GdipFillRectangle(self.g, self.brush.cast(), a.0, a.1, a.2, a.3);
            } else if a.2 == a.3 && r * 2. >= a.2 {
                GdipFillEllipse(self.g, self.brush.cast(), a.0, a.1, a.2, a.3);
            } else {
                self.shape(a, r);
                GdipFillPath(self.g, self.brush.cast(), self.path);
            }
        }
    }
    pub fn gradient(&self, a: R, r: f32, c: u32, b: u32) {
        if a.2 < 1. || a.3 < 1. {
            return;
        }
        unsafe {
            let mut brush = null_mut();
            if GdipCreateLineBrushFromRectWithAngle(
                &a.rect(),
                c,
                b,
                65.,
                1,
                WrapModeTileFlipXY,
                &mut brush,
            ) == 0
            {
                self.shape(a, r);
                GdipFillPath(self.g, brush.cast(), self.path);
                GdipDeleteBrush(brush.cast());
            }
        }
    }

    fn stroke(&self, width: f32, c: u32) {
        unsafe {
            GdipSetPenWidth(self.pen, width);
            GdipSetPenColor(self.pen, c);
        }
    }
    pub fn line(&self, p: (f32, f32), q: (f32, f32), width: f32, c: u32) {
        self.stroke(width, c);
        unsafe {
            GdipDrawLine(self.g, self.pen, p.0, p.1, q.0, q.1);
        }
    }
    pub fn arc(&self, a: R, from: f32, sweep: f32, width: f32, c: u32) {
        self.stroke(width, c);
        unsafe {
            GdipDrawArc(self.g, self.pen, a.0, a.1, a.2, a.3, from, sweep);
        }
    }
    pub fn outline(&self, a: R, r: f32, width: f32, c: u32) {
        if a.2 <= width || a.3 <= width || c >> 24 == 0 {
            return;
        }
        self.stroke(width, c);
        let b = a.pad(width * 0.5);
        unsafe {
            if a.2 == a.3 && r * 2. >= a.2 {
                GdipDrawEllipse(self.g, self.pen, b.0, b.1, b.2, b.3);
            } else {
                self.shape(b, (r - width * 0.5).max(0.));
                GdipDrawPath(self.g, self.pen, self.path);
            }
        }
    }
    pub fn edge(&self, a: R, r: f32, c: u32) {
        self.outline(a, r, 1., c)
    }
    pub(super) fn scenery(&mut self, r: R, radius: f32, night: bool) {
        // Only panel canvases decode these small embedded thumbnails. Never cache
        // a desktop wallpaper or sample the screen from the bar's render loop.
        let image = &mut self.scenes[usize::from(night)];
        if image.is_none() {
            *image = Image::decode(if night {
                include_bytes!("night.png")
            } else {
                include_bytes!("dawn.png")
            });
        }
        let Some(raw) = image.as_ref().map(|i| i.raw) else {
            return;
        };
        self.shape(r, radius);
        unsafe {
            let mut state = 0;
            if GdipSaveGraphics(self.g, &mut state) != 0 {
                return;
            }
            if GdipSetClipPath(self.g, self.path, CombineModeIntersect) == 0 {
                let scale = (r.2 / 448.).max(r.3 / 220.);
                let (w, h) = (448. * scale, 220. * scale);
                GdipDrawImageRect(self.g, raw, r.cx() - w * 0.5, r.cy() - h * 0.5, w, h);
            }
            GdipRestoreGraphics(self.g, state);
        }
    }
    // Keep at most one decoded cover separate from application icons.
    pub fn release_artwork(&mut self) {
        self.scenes = Default::default();
        self.cover = None;
    }
    pub fn artwork(&mut self, r: R, key: &str, url: &str, small: bool) -> bool {
        if self.cover.as_ref().is_some_and(|(id, _)| id != key) {
            self.cover = None
        }
        if self.cover.is_none() {
            if url.is_empty() {
                return false;
            }
            let Some(image) = Image::load(url) else {
                return false;
            };
            self.cover = Some((key.to_owned(), image));
        }
        let raw = self.cover.as_ref().unwrap().1.raw;
        let radius = if small { (r.2 * 0.5).min(12.) } else { 16. };
        self.shape(r, radius);
        unsafe {
            let (mut w, mut h, mut state) = (0, 0, 0);
            if GdipGetImageWidth(raw, &mut w) != 0
                || GdipGetImageHeight(raw, &mut h) != 0
                || w == 0
                || h == 0
                || GdipSaveGraphics(self.g, &mut state) != 0
            {
                return false;
            }
            let z = w.min(h) as f32;
            let ok = GdipSetClipPath(self.g, self.path, CombineModeIntersect) == 0
                && GdipDrawImageRectRect(
                    self.g,
                    raw,
                    r.0,
                    r.1,
                    r.2,
                    r.3,
                    (w as f32 - z) * 0.5,
                    (h as f32 - z) * 0.5,
                    z,
                    z,
                    UnitPixel,
                    std::ptr::null(),
                    0,
                    null_mut(),
                ) == 0;
            GdipRestoreGraphics(self.g, state);
            if ok {
                self.rim(r, radius, 0.36);
                self.edge(r, radius, 0x55ffffff)
            }
            ok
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
    pub fn image(&mut self, a: R, key: &str, url: &str) -> bool {
        self.app_image(a, key, url, None, false)
    }
    pub(super) fn app_image(
        &mut self,
        a: R,
        key: &str,
        url: &str,
        light: Option<f32>,
        balance: bool,
    ) -> bool {
        if url.is_empty() {
            return false;
        }
        let aurora = light.is_some();
        let needs_load = match self.icons.get(key) {
            None => true,
            Some((CachedIcon::Plain(_), _)) => aurora,
            Some(_) => !aurora,
        };
        if needs_load {
            let Some(image) = Image::load(url) else {
                return false;
            };
            let fit = image.dock_fit();
            let icon = if aurora {
                match super::studio::AuroraIcon::make(image.raw) {
                    Some(lit) => CachedIcon::Aurora(Box::new(lit)),
                    None => CachedIcon::Unlit(image),
                }
            } else {
                CachedIcon::Plain(image)
            };
            if self.icons.len() >= 128 && !self.icons.contains_key(key) {
                self.icons.clear();
            }
            self.icons.insert(key.into(), (icon, fit));
        }
        let Some((image, fit)) = self.icons.get(key) else {
            return false;
        };
        let a = if balance {
            fit.map_or(a, |fit| fit.place(a))
        } else {
            a
        };
        match image {
            CachedIcon::Aurora(im) => im.draw(self.g, a, self.scale, light.unwrap_or_default()),
            CachedIcon::Plain(im) | CachedIcon::Unlit(im) => unsafe {
                GdipDrawImageRect(self.g, im.raw, a.0, a.1, a.2, a.3) == 0
            },
        }
    }
    pub fn prune(&mut self, icons: &HashMap<String, String>) {
        self.icons.retain(|k, _| icons.contains_key(k));
    }
    fn face(&mut self, px: f32, font: u8) -> *mut GpFont {
        unsafe {
            let key = (font, (px * 2.).round() as u16);
            let face = *self.fonts.entry(key).or_insert_with(|| {
                let mut family = null_mut();
                let mut f = null_mut();
                for name in [
                    match font {
                        2 => "Segoe MDL2 Assets",
                        3 => "Segoe UI Semibold",
                        4 | 5 => "Segoe UI",
                        _ => "Microsoft YaHei UI",
                    },
                    "Microsoft YaHei",
                    "Segoe UI",
                ] {
                    if GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut family)
                        == 0
                    {
                        let rc = GdipCreateFont(
                            family,
                            key.1 as f32 * 0.5,
                            i32::from(font == 1 || font == 5),
                            UnitPixel,
                            &mut f,
                        );
                        GdipDeleteFontFamily(family);
                        if rc == 0 {
                            break;
                        }
                    }
                }
                f
            });
            face
        }
    }
    // Measure labels with the same layout engine as the painter, including the
    // actual advance of '%' in the chosen typeface. Bound this tiny cache
    // so changing the active window cannot accumulate its titles.
    pub fn bar_width(&mut self, s: &str, numeric: bool) -> f32 {
        let font = if numeric { 3 } else { 1 };
        if s.is_empty() {
            return 0.;
        }
        if let Some((_, _, w)) = self.widths.iter().find(|(v, k, _)| *k == font && v == s) {
            return *w;
        }
        if let Some(w) = self
            .studio
            .borrow_mut()
            .as_mut()
            .and_then(|p| p.measure(s, font, self.scale))
        {
            let w = w.min(190.);
            if s.len() <= 128 {
                if self.widths.len() >= 24 {
                    self.widths.pop_front();
                }
                self.widths.push_back((s.into(), font, w));
            }
            return w;
        }
        let face = self.face(13., font);
        self.utf16.clear();
        self.utf16.extend(s.encode_utf16().take(80));
        let mut size = RectF::default();
        let width = unsafe {
            GdipSetStringFormatAlign(self.fmt, StringAlignmentNear);
            if !face.is_null()
                && GdipMeasureString(
                    self.g,
                    self.utf16.as_ptr(),
                    self.utf16.len() as i32,
                    face,
                    &R(0., 0., 1200., 32.).rect(),
                    self.fmt,
                    &mut size,
                    null_mut(),
                    null_mut(),
                ) == 0
            {
                (size.Width.ceil() + 2.).min(190.)
            } else {
                (self.utf16.len() as f32 * 14. + 6.).min(190.)
            }
        };
        if s.len() <= 128 {
            if self.widths.len() >= 24 {
                self.widths.pop_front();
            }
            self.widths.push_back((s.into(), font, width));
        }
        width
    }
    pub fn text(&mut self, a: R, s: &str, px: f32, c: u32, font: u8, align: i32) {
        let c = self.foreground(c);
        if s.is_empty() || a.2 < 1. || a.3 < 1. {
            return;
        }
        if px >= 1. && self.typeset(a, s, px, c, font, align) {
            return;
        }
        let face = self.face(px, font);
        unsafe {
            if face.is_null() {
                return;
            }
            GdipSetSolidFillColor(self.brush, c);
            GdipSetStringFormatAlign(self.fmt, align);
            self.utf16.clear();
            self.utf16.extend(s.encode_utf16().take(1024));
            let v = &self.utf16;
            GdipDrawString(
                self.g,
                v.as_ptr(),
                v.len() as i32,
                face,
                &a.rect(),
                self.fmt,
                self.brush.cast(),
            );
        }
    }
    #[cfg(feature = "verification")]
    pub fn sample_alpha(&self, x: i32, y: i32) -> u8 {
        assert!((0..self.size.0).contains(&x) && (0..self.size.1).contains(&y));
        unsafe { *self.ptr.add(((y * self.size.0 + x) * 4 + 3) as usize) }
    }
    #[cfg(feature = "verification")]
    pub fn capture(&self, path: &std::path::Path) -> Result<()> {
        let (w, h) = self.size;
        let mut pixels =
            unsafe { std::slice::from_raw_parts(self.ptr, (w * h * 4) as usize) }.to_vec();
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
            let a = p[3];
            if a <= 1 {
                p.fill(0)
            } else if a < 255 {
                for ch in &mut p[..3] {
                    *ch = ((*ch as u32 * 255) / a as u32).min(255) as u8
                }
            }
        }
        for p in pixels.chunks_exact_mut(4) {
            p[3] = ((p[3] as u16 * self.displayed_alpha.get() as u16 + 127) / 255) as u8;
        }
        let mut enc = png::Encoder::new(std::fs::File::create(path)?, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }
}

// A single short, physical-pixel sheet per window. Stretch only the straight
// section during magnification; moving highlights are composited afterwards.
struct Sheet {
    key: (bool, bool, i32, i32, u32, u8),
    surface: Box<Canvas>,
    // The bar is always painted first over a window cleared to alpha one.
    // After the first draw cache that exact composite in the existing DIB.
    bar_ready: bool,
}
impl Canvas {
    pub(super) fn base_sheet(
        &mut self,
        r: R,
        radius: f32,
        p: &serde_json::Value,
        bar: bool,
    ) -> bool {
        let opacity = super::n(&p[if bar { "barOpacity" } else { "dockOpacity" }]);
        if opacity < 0.1 {
            self.sheet = None;
            return true;
        }
        let side = !bar
            && p["position"] != "bottom"
            && matches!(super::s(&p["position"]), "left" | "right");
        let scale = self.scale;
        let px = |d: f32| (d * scale).round() as i32;
        let (span, thickness) = if side {
            (px(r.3), px(r.2))
        } else {
            (px(r.2), px(r.3))
        };
        let pad = if bar { 0 } else { px(7.) };
        let cap = px(radius + 8.);
        let length = if bar { span } else { px(540.) };
        let cross = thickness + 2 * pad;
        if span <= cap * 2
            || length <= cap * 2
            || cross < 1
            || (length + 2 * pad) as i64 * cross as i64 > 420_000
        {
            return false;
        }
        let colour = match super::s(&p["theme"]) {
            "ink" => 1,
            "pearl" => 2,
            "dawn" => 3,
            "night" => 4,
            "sea" => 5,
            "matte" => 6,
            "moon" => 7,
            _ => 0,
        };
        let key = (bar, side, length, thickness, opacity.to_bits(), colour);
        let swap = |a, b| if side { (b, a) } else { (a, b) };
        let ox = px(r.0) - pad;
        let oy = px(r.1) - pad;
        let full_bar = bar && (ox, oy) == (0, 0) && self.size.0 == length && self.size.1 >= cross;
        if self
            .sheet
            .as_ref()
            .is_none_or(|s| s.key != key || (s.bar_ready && !full_bar))
        {
            let mut tmp = Box::new(Canvas::default());
            let (w, h) = swap(length + 2 * pad, cross);
            if tmp.begin(w, h, scale).is_err() {
                return false;
            }
            let d = pad as f32 / scale;
            let local = R(
                d,
                d,
                (w - 2 * pad) as f32 / scale,
                (h - 2 * pad) as f32 / scale,
            );
            super::bar::glass(&mut tmp, local, radius, p, bar);
            unsafe {
                GdipFlush(tmp.g, FlushIntentionSync);
            }

            *tmp.rims.get_mut() = Default::default();
            self.sheet = Some(Sheet {
                key,
                surface: tmp,
                bar_ready: false,
            });
        }
        let sheet = self.sheet.as_mut().unwrap();
        let src = sheet.surface.bmp;
        let bytes = (length * cross * 4) as usize;
        unsafe {
            if full_bar && sheet.bar_ready {
                if GdipFlush(self.g, FlushIntentionSync) != 0 {
                    return false;
                }
                std::ptr::copy_nonoverlapping(sheet.surface.ptr, self.ptr, bytes);
                return true;
            }
            let mut state = 0;
            if GdipSaveGraphics(self.g, &mut state) != 0 {
                return false;
            }
            GdipResetWorldTransform(self.g);
            GdipSetPixelOffsetMode(self.g, PixelOffsetModeHalf);
            GdipSetInterpolationMode(self.g, InterpolationModeNearestNeighbor);
            let result = if bar {
                GdipDrawImageRectI(self.g, src.cast(), ox, oy, length, cross) == 0
            } else {
                let end = cap + pad;
                let mid = span - 2 * cap;
                let base = length - 2 * cap;
                [
                    (0, end, 0, end),
                    (end, mid, end, base),
                    (end + mid, end, end + base, end),
                ]
                .into_iter()
                .all(|(x, w, u, sw)| {
                    let (a, b) = swap(x, 0);
                    let (w, h) = swap(w, cross);
                    let (l, t) = swap(u, 0);
                    let (sw, sh) = swap(sw, cross);
                    GdipDrawImageRectRectI(
                        self.g,
                        src.cast(),
                        ox + a,
                        oy + b,
                        w,
                        h,
                        l,
                        t,
                        sw,
                        sh,
                        UnitPixel,
                        std::ptr::null(),
                        0,
                        null_mut(),
                    ) == 0
                })
            };
            GdipRestoreGraphics(self.g, state);
            if full_bar && result && GdipFlush(self.g, FlushIntentionSync) == 0 {
                std::ptr::copy_nonoverlapping(self.ptr, sheet.surface.ptr, bytes);
                sheet.bar_ready = true;
            }
            result
        }
    }
}

// Refract only the app's own track under a moving thumb. The source is the
// just-painted DIB; no readback from another window or the screen. Sample
// into a small independent buffer so the warp cannot feed back on itself.
impl Canvas {
    pub(super) fn refract_track(&self, thumb: R, pressed: bool) -> bool {
        let (width, height) = self.size;
        let s = self.scale;
        let (x0, y0) = ((thumb.0 * s).round() as i32, (thumb.1 * s).round() as i32);
        let (w, h) = ((thumb.2 * s).round() as i32, (thumb.3 * s).round() as i32);
        if self.ptr.is_null()
            || !(4..=180).contains(&w)
            || !(4..=120).contains(&h)
            || x0 < 0
            || y0 < 0
            || x0 > width - w
            || y0 > height - h
            || self.studio.borrow().is_none()
        {
            return false;
        }
        let pixels = unsafe {
            if GdipFlush(self.g, FlushIntentionSync) != 0 {
                return false;
            }
            std::slice::from_raw_parts(self.ptr, (width * height * 4) as usize)
        };
        let mut result = vec![0u8; (w * h * 4) as usize];
        let a = w as f32 * 0.5;
        let b = h as f32 * 0.5;
        let radius = a.min(b);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 + 0.5 - a, y as f32 + 0.5 - b);
                let dx = (u.abs() - (a - radius)).max(0.);
                let dy = (v.abs() - (b - radius)).max(0.);
                let d = radius - dx.hypot(dy);
                if d < 0. {
                    continue;
                }
                let z = (1. - d / radius).clamp(0., 1.);
                let bend = if pressed { 0.59 } else { 0.76 } - 0.24 * z.powi(3);
                let sx = x0 + (a + u * bend).clamp(0., w as f32 - 1.) as i32;
                let sy = y0 + (b + v * bend).clamp(0., h as f32 - 1.) as i32;
                let src = ((sy * width + sx) * 4) as usize;
                let i = ((y * w + x) * 4) as usize;
                let cover = (d + 0.3).clamp(0., 1.);
                let frost = if pressed { 0.27 } else { 0.67 } - 0.18 * z * z;
                for c in 0..4 {
                    result[i + c] = ((f32::from(pixels[src + c]) * (1. - frost) + 255. * frost)
                        * cover)
                        .round() as u8;
                }
            }
        }
        // The surrounding GDI+ clip remains active for scrolled preferences.
        unsafe {
            let mut bm = null_mut();
            if GdipCreateBitmapFromScan0(w, h, w * 4, 0xe200b, result.as_mut_ptr(), &mut bm) != 0 {
                return false;
            }
            let mut state = 0;
            let ok = GdipSaveGraphics(self.g, &mut state) == 0;
            let painted = if ok {
                GdipResetWorldTransform(self.g);
                GdipSetInterpolationMode(self.g, InterpolationModeNearestNeighbor);
                GdipSetPixelOffsetMode(self.g, PixelOffsetModeHalf);
                let ret = GdipDrawImageRectI(self.g, bm.cast(), x0, y0, w, h);
                GdipRestoreGraphics(self.g, state);
                ret == 0
            } else {
                false
            };
            GdipDisposeImage(bm.cast());
            painted
        }
    }
}

impl Canvas {
    // First paint after begin(). The DIB belongs to this canvas and is
    // synchronously flushed before either borrowing its bytes or restoring.
    pub(super) fn paper(&mut self, r: R, settings: bool) {
        let (w, h) = self.size;
        let len = (w * h * 4) as usize;
        let key = (
            w,
            h,
            self.scale.to_bits(),
            settings,
            self.night,
            self.finish,
        );
        if len > 2 * 1024 * 1024 || self.ptr.is_null() || self.studio.borrow().is_none() {
            return self.frosted(r, 26.);
        }
        unsafe {
            if GdipFlush(self.g, FlushIntentionSync) == 0
                && self.studio.borrow_mut().as_mut().is_some_and(|s| {
                    s.paper
                        .restore(key, std::slice::from_raw_parts_mut(self.ptr, len))
                })
            {
                return;
            }
        }
        self.frosted(r, 26.);
        unsafe {
            if GdipFlush(self.g, FlushIntentionSync) == 0 {
                if let Some(s) = self.studio.borrow_mut().as_mut() {
                    s.paper
                        .remember(key, std::slice::from_raw_parts(self.ptr, len));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::bar::glass;
    use serde_json::json;

    #[test]
    fn png_pixels_survive_releasing_the_input_stream() {
        let _com = crate::platform::Apartment::worker().unwrap();
        let _runtime = Runtime::start().unwrap();
        let src = crate::services::icons::rgba_uri(
            2,
            &[255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 0, 0, 255, 255],
        )
        .unwrap();
        let image = Image::load(&src).expect("small transparent PNG");
        assert!(image._stream.is_none());
        drop(src);
        for (x, y, expected) in [
            (0, 0, 0xffff0000),
            (1, 0, 0x8000ff00),
            (0, 1, 0),
            (1, 1, 0xff0000ff),
        ] {
            let mut value = 0;
            assert_eq!(
                unsafe { GdipBitmapGetPixel(image.raw.cast(), x, y, &mut value) },
                0
            );
            assert_eq!(value, expected);
        }
    }
    #[test]
    fn aurora_hover_only_lights_the_surround_and_drops_with_the_icon() {
        let _com = crate::platform::Apartment::worker().unwrap();
        let _runtime = Runtime::start().unwrap();
        let mut c = Canvas::default();
        let mut rgba = vec![0; 64 * 64 * 4];
        for y in 8..56 {
            for x in 8..56 {
                let i = 4 * (y * 64 + x);
                rgba[i..i + 4].copy_from_slice(&[11, 155, 241, 255]);
            }
        }
        let src = crate::services::icons::rgba_uri(64, &rgba).unwrap();
        for dpi in [1, 2] {
            let mut sample = |light| {
                let width = 96 * dpi;
                c.begin(width, width, dpi as f32).unwrap();
                assert!(c.app_image(R(16., 16., 64., 64.), "app", &src, light, false));
                unsafe {
                    GdipFlush(c.g, FlushIntentionSync);
                    let offset = |x| 4 * ((48 * width + x) * dpi) as usize;
                    (
                        *c.ptr.add(offset(21) + 3),
                        *c.ptr.add(offset(24) + 2),
                        *c.ptr.add(offset(48) + 2),
                    )
                }
            };
            let orig = sample(None);
            let rest = sample(Some(0.));
            let hot = sample(Some(1.));
            // Canvas::begin keeps alpha 1 for hit-testing transparent areas.
            assert_eq!(orig.0, 1);
            assert_eq!(rest.0, orig.0);
            assert!(rest.1 > orig.1);
            assert_eq!(rest.2, orig.2);
            assert!(hot.0 > rest.0);
            assert_eq!(sample(Some(0.)), rest);
            assert_eq!(sample(None), orig);
            assert_eq!(c.icons.len(), 1);
            c.prune(&HashMap::new());
            assert!(c.icons.is_empty());
        }
    }
    #[test]
    fn panel_frost_keeps_text_behind_it_faint_across_dpi_and_cache_hits() {
        let _com = crate::platform::Apartment::worker().unwrap();
        let _runtime = Runtime::start().unwrap();
        let mut c = Canvas::default();
        for dpi in [1., 1.25, 1.5, 2.] {
            for (w, h, settings) in [(372., 492., false), (660., 768., true)] {
                let (width, height) = ((w * dpi) as i32, (h * dpi) as i32);
                for _ in 0..2 {
                    c.begin(width, height, dpi).unwrap();
                    c.paper(R(7., 5., w - 14., h - 12.), settings);
                    unsafe {
                        GdipFlush(c.g, FlushIntentionSync);
                        let alpha = |x: i32, y: i32| *c.ptr.add(((y * width + x) * 4 + 3) as usize);
                        // The desktop contributes at most 4% in the reading area.
                        for ix in 1..10 {
                            for iy in 1..10 {
                                assert!(alpha(ix * width / 10, iy * height / 10) >= 245);
                            }
                        }
                        assert!(alpha(1, 1) < 16);
                    }
                }
            }
        }
    }
    #[test]
    fn bar_reuse_is_pixel_exact_and_never_saves_overlays() {
        let _com = crate::platform::Apartment::worker().unwrap();
        let _runtime = Runtime::start().unwrap();
        let mut c = Canvas::default();
        for dpi in [1., 1.25, 1.5, 2.] {
            let (w, h) = ((640. * dpi) as i32, (39. * dpi) as i32);
            let plate = R(0., 0., 640., 34.);
            for opacity in [28, 100, 0] {
                let prefs = json!({"barOpacity":opacity,"theme":"ink"});
                let mut samples = vec![];
                for _ in 0..2 {
                    c.begin(w, h, dpi).unwrap();
                    assert!(c.base_sheet(plate, 11., &prefs, true));
                    unsafe {
                        GdipFlush(c.g, FlushIntentionSync);
                        samples
                            .push(std::slice::from_raw_parts(c.ptr, (w * h * 4) as usize).to_vec());
                    }
                    c.fill(R(40., 4., 52., 30.), 12., 0xffffffff);
                }
                assert!(samples[0] == samples[1]);
                assert_eq!(c.sheet.is_some(), opacity != 0);
            }
        }
    }
    #[test]
    fn glass_tracks_device_pixels_and_respects_zero_opacity_and_clipping() {
        let _runtime = Runtime::start().unwrap();
        for dpi in [1.0, 1.25, 1.5, 2.0] {
            let mut c = Canvas::default();
            let w = (180. * dpi) as i32;
            let h = (64. * dpi) as i32;
            c.begin(w, h, dpi).unwrap();
            let plate = R(8., 8., 164., 48.);
            let alpha = |c: &Canvas, x: i32, y: i32| {
                assert!(x >= 0 && y >= 0 && x < w && y < h);
                unsafe {
                    GdipFlush(c.g, FlushIntentionSync);
                    *c.ptr.add(((y * w + x) * 4 + 3) as usize)
                }
            };
            let x = w / 2;
            let y = (8. * dpi) as i32;
            for bar in [true, false] {
                glass(
                    &mut c,
                    plate,
                    20.,
                    &json!({"dockOpacity":0,"barOpacity":0}),
                    bar,
                );
            }
            assert!(alpha(&c, x, y) <= 1);
            assert!(alpha(&c, x, h / 2) <= 1);
            // Native clipping must survive the temporary device-pixel transform.
            c.clip(R(0., 0., 90., 64.));
            c.rim(plate, 20., 0.95);
            assert!(alpha(&c, x - 8, y) > 90, "scale {dpi}");
            assert!(alpha(&c, x + 8, y) <= 1, "scale {dpi}");
            assert!(alpha(&c, x - 8, h / 2) <= 1);
            c.fill(R(96., 20., 30., 25.), 3., 0xffffffff);
            assert!(alpha(&c, x + 20, h / 2) <= 1);
            c.reset();
            c.fill(R(96., 20., 30., 25.), 3., 0xffffffff);
            assert!(alpha(&c, x + 20, h / 2) > 245);
            assert!(c.bar_width("100%", true) > c.bar_width("1%", true));
            assert!(c.bar_width("通知中心", false) >= 50.);
        }
    }
}
